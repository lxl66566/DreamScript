//! The fork-join worker pool:
//! a worker thread owns whole fibers and never shares them. The host
//! drive extracts a fork child from its pool — the fiber (segment,
//! arena, heap store, call chain) with its claim ledger beside it — and
//! hands the cargo to a youpipe scoped task; the worker drives the
//! fiber to death on a worker VM over a `Send + Sync` code snapshot of
//! the version table (the same rows, ids, and slots the host resolves
//! through), and the cargo comes home before any death walk, ledger
//! write, or delivery runs — all of those fire on the host exactly as
//! the sequential interlock drive runs them. The transfer is ownership
//! only: the host pool slot stands vacated for the drive's duration, so
//! the non-atomic counts and block headers stay confined — the
//! same contract ds-rt's `Heap`/`Arena` and `Objects` carry their
//! `unsafe impl Send` under.
//!
//! What is per-worker: the CALL-site inline caches, the KSTR
//! intern rows, and the deinit-hook directories of the worker VM (each
//! derived from immutable code, correctness never depending on cache
//! state), and the nurseries (a fresh ledger stub per cargo, real
//! worker-local nurseries for a nested combinator). What is refused:
//! the world surface never reaches a worker (the snapshot strips the
//! platform tables, so a world call refuses with the standard
//! unresolved-callee trap — the pool's purity contract).
//!
//! The entry staging box: a fresh child's foreign `Ref` entry words name
//! stores that did not move with the cargo, so the fork boundary copies
//! each into the child's own store (one minted object per distinct word,
//! the child's segment word rewritten to the copy) before the cargo
//! moves — the copy is share by the copy-before-write value semantics,
//! and the shapes a copy cannot answer soundly (a chan, a shared cell, a
//! hook-fact-carrying payload, an arena payload, a cycle or a walk past
//! the depth budget) keep the sequential interlock, byte-identical by
//! construction. The checker's confinement refusal holds the
//! fiber-confined words (a checked reference, a shared cell — scalar
//! pairs the copy walk cannot see) out of every source-spelled entry
//! before the gate ever reads them.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use crate::{
    claims::ClaimTable,
    fiber::{Fiber, FiberId, FiberState, Segment},
    module::CodeSnapshot,
    nursery::{ChildOutcome, Nursery, NurseryId},
    object::{ChanFire, Objects, PayloadSnapshot, span_holds_ref},
    reactor::Reactor,
    value::{RefId, Value, Word},
    vm::{DriveOutcome, Vm},
};

/// One pool drive's identity: worker VMs are cached per thread and
/// re-keyed whenever the drive moves, so a cached context never serves a
/// second drive against a stale snapshot.
static DRIVE_ID: AtomicU64 = AtomicU64::new(0);

/// The next drive's identity.
pub(crate) fn next_drive_id() -> u64 {
    DRIVE_ID.fetch_add(1, Ordering::Relaxed) + 1
}

thread_local! {
    /// The per-thread worker VM cache: one execution context per youpipe
    /// worker thread, rebuilt when the drive identity moves (the snapshot
    /// is per-drive). The host thread's own slot serves the tasks youpipe
    /// steals back to the joining thread — a distinct context from the
    /// host VM being driven, so no reentrancy touches it.
    static WORKER_VM: RefCell<Option<(u64, Vm)>> = const { RefCell::new(None) };
}

/// The thread's worker VM for one drive: a context cached under the drive
/// identity, built on first use and rebuilt whenever the identity moves.
/// The key carries the whole resolution input — `build` is the only route
/// to the drive's snapshot — so a wrong key builds a fresh context rather
/// than answering the previous drive's.
fn worker_vm(slot: &mut Option<(u64, Vm)>, drive: u64, build: impl FnOnce() -> Vm) -> &mut Vm {
    if slot.as_ref().is_none_or(|(id, _)| *id != drive) {
        *slot = Some((drive, build()));
    }
    &mut slot.as_mut().expect("the slot was just keyed").1
}

/// The ownership-transfer unit: one whole fork child — its fiber, its
/// claim ledger, its pool identity, and the host nursery it reports its
/// death into. `Send` is compiler-proved over the substrate (`Objects`,
/// `Heap`, `Arena`); nothing in the cargo aliases host state, the pool
/// slot having been vacated.
pub(crate) struct ForkCargo {
    pub(crate) fiber: Fiber,
    pub(crate) claims: ClaimTable,
    pub(crate) child: FiberId,
}

/// The cargo's homecoming: the fiber as the worker left it (Dead for a
/// completed run, frames kept for a trapped one — the host runs the
/// death walk, a Preempted one resumes at its parked instruction), the
/// ledger, the outcome the worker's stub recorded, the queued channel
/// fires the worker VM still held (a refusal that queued between
/// dispatch boundaries rides home instead of stranding in the cached
/// worker context, where a same-drive cargo would gate it out against a
/// replaced slot), and the identity of the thread that drove the fiber
/// (the ran-on-a-worker witness).
pub(crate) struct ForkReturn {
    pub(crate) fiber: Fiber,
    pub(crate) claims: ClaimTable,
    pub(crate) child: FiberId,
    pub(crate) chan_fires: Vec<ChanFire>,
    pub(crate) outcome: Option<ChildOutcome>,
    pub(crate) worker_thread: std::thread::ThreadId,
}

/// Whether a fresh child's entry routes worker-side as it stands: its
/// whole segment must hold words the worker can route — the scalars, plus a `Ref`
/// word naming the child's own store, never an arena word (one cannot
/// exist at spawn). The store rides the cargo, so an own-store word's
/// routing lands worker-side; a word naming another slot routes to a
/// store that did not move — a foreign read or dec the protocol
/// refuses. The proof is the closed world: every `Ref` word reachable
/// from the entry words through the child's own store names the child's
/// own slot too, because a block read is the one non-bounce way a ride
/// acquires a word — a worker-runnable block copy (a list's elements, a
/// map's rows, a closure's captures, a cell's held span) hands the
/// inner word into the child's possession, while every delivery seam
/// (the channel, the control and cell natives, a fork result) bounces
/// home before it stages. A fresh child's segment words are exactly its
/// parameters and captures (the rest zero-initialized), so the scan is
/// the sendability gate; the walk refuses an unresolvable id — the
/// sequential drive takes that child and answers exactly what it
/// always answered.
/// The fork-join admission stages foreign entry words instead of
/// refusing them (`stage_plan`); this strict walk stays the multithread
/// executor's batch gate, whose ready children ride as they stand.
pub(crate) fn poolable(fiber: &Fiber, self_id: FiberId) -> bool {
    let mut pending: Vec<u32> = Vec::new();
    let mut seen: HashSet<u32> = HashSet::new();
    for at in 0..fiber.segment.len() {
        match fiber.segment.get(at) {
            Some(Word::Slot(Value::Ref(word))) => {
                if word.fiber() != self_id {
                    return false;
                }
                pending.push(word.id());
            },
            Some(Word::Slot(Value::Arena(_))) => return false,
            _ => {},
        }
    }
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(words) = fiber.objects.payload_ref_words(id) else {
            return false;
        };
        for word in words {
            if let Value::Ref(word) = word {
                if word.fiber() != self_id {
                    return false;
                }
                pending.push(word.id());
            }
        }
    }
    true
}

/// The nesting budget of the staging walk: the graph depth a staged entry
/// may carry. A deeper nesting, or a cycle (which never bottoms out), keeps
/// the sequential drive — the walk stays on the host stack, bounded.
const STAGE_DEPTH: usize = 64;

/// One fresh child's admission decision at the fork boundary.
pub(crate) enum StagePlan {
    /// Every segment word routes worker-side already (the scalars, plus a
    /// `Ref` word naming the child's own store): the cargo moves as is.
    Route,
    /// Some segment words name foreign stores: the (segment position,
    /// foreign word) pairs the staging box copies, one minted object per
    /// distinct foreign word, the child's words rewritten to the copies.
    Stage(Vec<(usize, RefId)>),
}

/// Plans one fresh child's admission at the fork boundary: the whole
/// entry segment must route worker-side after staging — the scalars as
/// they stand, every foreign `Ref` word copied into the child's own store
/// by the staging box (the copy the cargo moves), every arena word and
/// every unresolvable id refused. The copy walk refuses what a copy
/// cannot answer soundly: the identity-bearing kinds (a chan, a shared
/// cell, an arena payload), the hook-fact-carrying payloads (one
/// element's death firing twice), cycles, and depth past the budget.
/// `None` keeps the sequential drive for the child.
pub(crate) fn stage_plan(pool: &[Fiber], child: FiberId) -> Option<StagePlan> {
    let fiber = &pool[child.index()];
    let mut foreign: Vec<(usize, RefId)> = Vec::new();
    let mut own_pending: Vec<u32> = Vec::new();
    let mut own_seen: HashSet<u32> = HashSet::new();
    for at in 0..fiber.segment.len() {
        match fiber.segment.get(at) {
            Some(Word::Slot(Value::Ref(word))) if word.fiber() != child => {
                foreign.push((at, *word));
            },
            Some(Word::Slot(Value::Ref(word))) => own_pending.push(word.id()),
            Some(Word::Slot(Value::Arena(_))) => return None,
            _ => {},
        }
    }
    while let Some(id) = own_pending.pop() {
        if !own_seen.insert(id) {
            continue;
        }
        let words = fiber.objects.payload_ref_words(id)?;
        for word in words {
            match word {
                Value::Ref(word) if word.fiber() != child => return None,
                Value::Ref(word) => own_pending.push(word.id()),
                _ => {},
            }
        }
    }
    if foreign.is_empty() {
        return Some(StagePlan::Route);
    }
    let mut seen: HashSet<RefId> = HashSet::new();
    for &(_, word) in &foreign {
        let mut path: Vec<RefId> = Vec::new();
        plan_foreign(pool, word, &mut seen, &mut path, 0)?;
    }
    Some(StagePlan::Stage(foreign))
}

/// The plan walk over one foreign word's transitive payload: every
/// reachable object must snapshot into a stageable shape. `seen` holds the
/// fully walked words (a shared subtree copies once), `path` the walk's
/// own descent (a revisit on it is a cycle — the sequential drive keeps
/// it, the copy's termination never resting on the shape's own discipline).
fn plan_foreign(
    pool: &[Fiber],
    word: RefId,
    seen: &mut HashSet<RefId>,
    path: &mut Vec<RefId>,
    depth: usize,
) -> Option<()> {
    if depth > STAGE_DEPTH || seen.contains(&word) {
        return if depth > STAGE_DEPTH { None } else { Some(()) };
    }
    if path.contains(&word) {
        return None;
    }
    let store = &pool[word.fiber().index()].objects;
    let snap = store.payload_snapshot(word.id()).ok()??;
    path.push(word);
    for inner in snapshot_words(&snap) {
        match *inner {
            Value::Arena(_) => {
                path.pop();
                return None;
            },
            Value::Ref(inner) => {
                plan_foreign(pool, inner, seen, path, depth + 1)?;
            },
            _ => {},
        }
    }
    path.pop();
    seen.insert(word);
    Some(())
}

/// The `Ref` words one snapshot's payload carries (the walk's edges).
fn snapshot_words(snap: &PayloadSnapshot) -> Vec<&Value> {
    use crate::object::PayloadSnapshot;
    match snap {
        PayloadSnapshot::Str(_) | PayloadSnapshot::Bytes(_) => Vec::new(),
        PayloadSnapshot::List { elems, .. } => elems.iter().collect(),
        PayloadSnapshot::Map { keys, values, .. } => keys.iter().chain(values.iter()).collect(),
        PayloadSnapshot::Cell { words } => words.iter().collect(),
        PayloadSnapshot::Closure { captures, .. } => captures.iter().collect(),
    }
}

/// Applies one child's staged admission to its extracted fiber: mints the
/// copies into the child's own store (the cargo moves them), rewrites each
/// staged segment word to its copy's word, and answers the (foreign word,
/// copy word) pairs the boundary must settle — the child's acquired share
/// of each foreign object releases (one claim row and one count per
/// occurrence), the copies' birth counts becoming the child's own edges.
/// The plan walk already refused every unstageable shape, so the copy walk
/// here cannot refuse.
pub(crate) fn stage_apply(
    segment: &mut Segment,
    objects: &mut Objects,
    child: FiberId,
    pool: &[Fiber],
    plan: StagePlan,
) -> Vec<(RefId, RefId)> {
    let StagePlan::Stage(foreign) = plan else {
        return Vec::new();
    };
    let mut memo: HashMap<RefId, u32> = HashMap::new();
    let mut settled: Vec<(RefId, RefId)> = Vec::with_capacity(foreign.len());
    for (at, word) in foreign {
        let id = copy_word(objects, pool, word, child, &mut memo, 0)
            .expect("the plan walk staged every shape");
        let copy = RefId::new(child, id);
        segment[at] = Word::Slot(Value::Ref(copy));
        settled.push((word, copy));
    }
    settled
}

/// Mints the staging copy of one foreign word into the child's store,
/// memoized per foreign word (a word staged twice shares one copy — its
/// second occurrence's edge count acquired on the copy).
fn copy_word(
    objects: &mut Objects,
    pool: &[Fiber],
    word: RefId,
    child: FiberId,
    memo: &mut HashMap<RefId, u32>,
    depth: usize,
) -> Option<u32> {
    if depth > STAGE_DEPTH {
        return None;
    }
    if let Some(&id) = memo.get(&word) {
        objects.inc(id).expect("the staged copy stays live");
        return Some(id);
    }
    let store = &pool[word.fiber().index()].objects;
    let snap = store
        .payload_snapshot(word.id())
        .expect("the plan walk staged every shape")?;
    let id = match snap {
        PayloadSnapshot::Str(_)
        | PayloadSnapshot::Bytes(_)
        | PayloadSnapshot::Cell { .. }
        | PayloadSnapshot::Closure { .. } => objects.mint_snapshot(snap),
        PayloadSnapshot::List { elems, stride } => {
            let mut staged = Vec::with_capacity(elems.len());
            for inner in elems {
                staged.push(copy_inner(objects, pool, inner, child, memo, depth + 1));
            }
            let holds_ref = span_holds_ref(&staged);
            objects.alloc_list_strided_holding(staged, stride, holds_ref)
        },
        PayloadSnapshot::Map {
            keys,
            values,
            vstride,
        } => {
            let keys: Vec<Value> = keys
                .into_iter()
                .map(|key| copy_inner(objects, pool, key, child, memo, depth + 1))
                .collect();
            let values: Vec<Value> = values
                .into_iter()
                .map(|word| copy_inner(objects, pool, word, child, memo, depth + 1))
                .collect();
            objects.mint_snapshot(PayloadSnapshot::Map {
                keys,
                values,
                vstride,
            })
        },
    };
    memo.insert(word, id);
    Some(id)
}

/// One payload word of a copy under staging: a foreign word copies (its
/// memoized mint), anything else rides as it stands (a fresh child's
/// store holds nothing of its own to reach, so the scalar words carry).
fn copy_inner(
    objects: &mut Objects,
    pool: &[Fiber],
    word: Value,
    child: FiberId,
    memo: &mut HashMap<RefId, u32>,
    depth: usize,
) -> Value {
    match word {
        Value::Ref(inner) if inner.fiber() != child => {
            let id = copy_word(objects, pool, inner, child, memo, depth)
                .expect("the plan walk staged every shape");
            Value::Ref(RefId::new(child, id))
        },
        other => other,
    }
}

/// One cargo's stop bits: the pump raises, the worker's quanta cadence
/// reads. Relaxed is the whole contract — the doors decide when a ride
/// stops, never what an outcome is; every observable crosses the
/// batch's thread join, where coherence is free.
#[derive(Default, Debug)]
struct CargoBits {
    cancel: AtomicBool,
    shutdown: AtomicBool,
}

/// The batch's shared door set: per-cargo stop bits (the protocol's
/// per-cargo flags), a trapped sibling's published death, and the done
/// count the pump's wake answers. The pump is the host's raising arm —
/// it reads the host's own doors and raises the per-cargo bits, never
/// touching the VM; the workers read only their own bits.
#[derive(Debug)]
pub(crate) struct BatchDoors {
    bits: Vec<CargoBits>,
    trapped: AtomicBool,
    done: AtomicUsize,
    /// The pump's wait guard: the workers take it around their notify so
    /// a raise landing between the pump's done check and its wait can
    /// never be missed.
    wake: Mutex<()>,
    signal: Condvar,
}

impl BatchDoors {
    pub(crate) fn new(cargos: usize) -> Self {
        Self {
            bits: (0..cargos).map(|_| CargoBits::default()).collect(),
            trapped: AtomicBool::new(false),
            done: AtomicUsize::new(0),
            wake: Mutex::new(()),
            signal: Condvar::new(),
        }
    }

    /// Whether cargo `at`'s stop door stands raised.
    #[inline]
    pub(crate) fn fired(&self, at: usize) -> bool {
        let bits = &self.bits[at];
        bits.cancel.load(Ordering::Relaxed) || bits.shutdown.load(Ordering::Relaxed)
    }

    /// Raises every cargo's cancel bit: a trapped sibling's death (the
    /// batch's first-failure discipline propagating mid-flight) or the
    /// pump's own judgment.
    pub(crate) fn raise_cancel_all(&self) {
        for bits in &self.bits {
            bits.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Raises every cargo's shutdown bit: the pump's only mid-batch
    /// shutdown sources are the flag door's standing read and a
    /// pre-dispatch wake — the reactor interest's wake is the
    /// sequential drive's quanta observation and has no pump here.
    pub(crate) fn raise_shutdown_all(&self) {
        for bits in &self.bits {
            bits.shutdown.store(true, Ordering::Relaxed);
        }
    }

    /// A worker's trapped death, published for the pump to turn into
    /// every sibling's cancel raise.
    pub(crate) fn publish_trapped(&self) {
        self.trapped.store(true, Ordering::Relaxed);
    }

    /// The pump consumes a trapped notice.
    fn take_trapped(&self) -> bool {
        self.trapped.swap(false, Ordering::Relaxed)
    }

    /// A cargo came home.
    pub(crate) fn mark_done(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
        // the lock-paired notify: the pump checks done under the lock
        // before waiting, so a notify without it could slip that gap
        let _guard = self.wake.lock().expect("the pump's wake mutex");
        self.signal.notify_all();
    }

    /// The cargos home so far.
    fn done(&self) -> usize {
        self.done.load(Ordering::Relaxed)
    }

    /// The pump's beat: bounded sleep, woken early by a homecoming.
    fn wait_beat(&self, beat: Duration) {
        let guard = self.wake.lock().expect("the pump's wake mutex");
        if self.done() < self.bits.len() {
            let _ = self.signal.wait_timeout(guard, beat);
        }
    }
}

/// The bounded pump's beat: the poll granularity of the host's raise
/// paths (the flag door's standing read, a trapped sibling's published
/// death) while the batch runs. The stop bound is one beat plus one
/// quanta — a ride parks at its next cadence edge after the raise — and
/// the beat only ever costs a batch that outlives it: a finished batch
/// breaks before the first wait.
const PUMP_BEAT: Duration = Duration::from_millis(1);

/// Runs one cargo on this thread's worker VM (building or re-keying the
/// context against the drive's snapshot first): place the fiber at its
/// own pool index with a fresh ledger stub, drive it to death — the
/// sequential drive's inner loop minus the cancel flag (a pooled child
/// has no siblings on the worker; a nested combinator's failure raises
/// its own worker-local nursery's flag, never the stub's) — then stash
/// and extract the cargo for the ride home. `shadow` arms the
/// host-shadow dispatcher mode: a multithread-executor cargo parks the
/// host-owned seams Preempted for the host to re-execute instead of
/// running them worker-side (the fork pool's cargos keep the purity
/// contract, which needs no park). `door` arms the batch pump's stop
/// bits: a raised door parks the ride at its next quanta edge.
pub(crate) fn exec_cargo(
    cargo: ForkCargo,
    drive: u64,
    code: &CodeSnapshot,
    limit: usize,
    shadow: bool,
    door: Option<&(Arc<BatchDoors>, usize)>,
) -> ForkReturn {
    WORKER_VM.with_borrow_mut(|slot| {
        let vm = worker_vm(slot, drive, || Vm::with_limit(code.to_registry(), limit));
        run_on_worker(vm, cargo, shadow, door)
    })
}

/// Ships one batch of cargos through a youpipe scope with the bounded
/// pump standing on the host thread. The scope lives on a runner thread
/// — the pool injects its joining thread into the work, so the scope
/// must not sit on the host's own stack — and the host stays free to
/// pump: each beat it reads the host's flag door, the reactor
/// interest's own zero-timeout drain (`shutdown_probe`), and any
/// trapped sibling's notice, and raises the per-cargo stop bits. Every
/// ride stops at its next quanta edge after a raise, so cancel and
/// shutdown latency is one beat plus one quanta. A worker panic is a VM
/// bug: it propagates to the caller exactly a youpipe task's does
/// (`resume_panic`).
pub(crate) fn exec_batch(
    cargos: Vec<ForkCargo>,
    drive: u64,
    code: &CodeSnapshot,
    limit: usize,
    doors: &Arc<BatchDoors>,
    shutdown_flag: Option<&Arc<AtomicBool>>,
    shutdown_woken: bool,
    mut shutdown_probe: Option<&mut dyn Reactor>,
) -> Vec<ForkReturn> {
    // a pre-raised interest never lets the batch start real driving
    if shutdown_woken {
        doors.raise_shutdown_all();
    }
    let total = cargos.len();
    let indexed: Vec<(usize, ForkCargo)> = cargos.into_iter().enumerate().collect();
    std::thread::scope(|scope| {
        let runner = scope.spawn(|| {
            youpipe::scope(|s| {
                s.pipe(indexed)
                    .map(|(at, cargo)| {
                        let door = (Arc::clone(doors), at);
                        exec_cargo(cargo, drive, code, limit, true, Some(&door))
                    })
                    .collect()
            })
        });
        // the bounded pump: the host's raising arm while the batch runs
        loop {
            if doors.done() == total || runner.is_finished() {
                break;
            }
            let probe_wake = match shutdown_probe.as_mut() {
                Some(probe) => crate::reactor::poll_shutdown_wake(&mut **probe),
                None => false,
            };
            if shutdown_flag.is_some_and(|flag| flag.load(Ordering::Relaxed)) || probe_wake {
                doors.raise_shutdown_all();
            }
            if doors.take_trapped() {
                doors.raise_cancel_all();
            }
            doors.wait_beat(PUMP_BEAT);
        }
        match runner.join() {
            Ok(returns) => returns,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    })
}

/// The worker-side drive of one cargo. The placement pads the worker
/// pool to the child's index (empty fibers, never dead, so nothing
/// reuses the slot) and the nurseries to a fresh stub that takes the
/// child's record; the fiber's nursery link is pointed at the stub — the
/// host restores its own at reinsertion.
fn run_on_worker(
    vm: &mut Vm,
    cargo: ForkCargo,
    shadow: bool,
    door: Option<&(Arc<BatchDoors>, usize)>,
) -> ForkReturn {
    let child = cargo.child;
    // the host-shadow dispatcher mode and the stop door are per cargo
    // run: the cached worker VM serves both cargo flavors on one thread,
    // so the flags always state the cargo's own contract
    vm.shadow_dispatch = shadow;
    vm.cargo_door = door.cloned();
    while vm.pool.len() <= child.index() {
        let id = FiberId(u32::try_from(vm.pool.len()).expect("pool index fits u32"));
        vm.pool.push(Fiber::empty(id));
    }
    while vm.claims.len() < vm.pool.len() {
        let id = FiberId(u32::try_from(vm.claims.len()).expect("claim index fits u32"));
        vm.claims.push(ClaimTable::new(id));
    }
    let stub = NurseryId(u32::try_from(vm.nurseries.len()).expect("nursery count fits u32"));
    // the stub owns nothing: it exists to take the child's records, and a
    // worker never runs a release door over its pool
    vm.nurseries.push(Nursery::open(None));
    vm.nurseries[stub.index()].push_child(child);
    let mut fiber = cargo.fiber;
    fiber.nursery = Some(stub);
    vm.pool[child.index()] = fiber;
    vm.claims[child.index()] = cargo.claims;
    loop {
        if vm.pool[child.index()].state == FiberState::Dead || !vm.pool[child.index()].resumable() {
            break;
        }
        let (active, pc) = vm.switch_in(child, Value::Tag(crate::native::PLATFORM_NONE));
        match vm.execute_host_step::<false>(active, pc, usize::MAX) {
            // the host-shadow bounce and the pump's raised door: the
            // host-owned seams and the stop door park the instruction
            // Preempted in shadow mode (nothing else parks), so the ride
            // ends and the host re-executes the instruction
            Ok(DriveOutcome::Yielded(_)) if shadow => break,
            // a quiet end: the fiber died (the loop's head sees Dead) or
            // parked at the host (the bounce back in, exactly the
            // sequential drive's re-entry)
            Ok(DriveOutcome::Died(_) | DriveOutcome::Yielded(_)) => {},
            Ok(DriveOutcome::Frame(_)) => {
                unreachable!("a pooled child hosts no reentry frame")
            },
            Ok(DriveOutcome::Interlock(_)) => {
                unreachable!("execute_host_step drains interlocks before returning")
            },
            // the pool's purity contract: the world surface never
            // reaches a worker, so a world park cannot arise — the
            // world call refused before it ever tried the op
            Ok(DriveOutcome::WorldPark(_)) => {
                unreachable!("a pooled child never touches the world")
            },
            Err((trap, _at)) => {
                // the trapped child keeps its frames: the host's death
                // walk fires the hooks and drains the ledger, exactly
                // the sequential trapped-child tail. The death is
                // published for the pump: the siblings' stop doors rise
                // within a beat, the batch's first failure cutting its
                // running siblings mid-flight
                if let Some((flags, _)) = &door {
                    flags.publish_trapped();
                }
                vm.host_release();
                vm.trap_child(child, &trap);
                break;
            },
        }
    }
    let outcome = vm.nurseries[stub.index()].outcome(child);
    vm.host_release();
    let fiber = std::mem::replace(&mut vm.pool[child.index()], Fiber::empty(child));
    let claims = std::mem::replace(&mut vm.claims[child.index()], ClaimTable::new(child));
    // the loss queue rides home with the cargo: the fires its words name
    // resolve through stores that are back on the host by the time the
    // homecoming drains them, never through this cached context's
    // replaced slots
    let chan_fires = std::mem::take(&mut vm.chan_fires);
    vm.shadow_dispatch = false;
    vm.cargo_door = None;
    if let Some((flags, _)) = &door {
        flags.mark_done();
    }
    ForkReturn {
        fiber,
        claims,
        chan_fires,
        child,
        outcome,
        worker_thread: std::thread::current().id(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mechanical face: everything that moves is `Send`
    /// where the compiler can prove it — the cargo over the `Objects`
    /// `Send` substrate, and the homecoming with the outcome.
    #[test]
    fn the_cargo_moves_are_send() {
        fn assert_send<T: Send>() {}
        assert_send::<ForkCargo>();
        assert_send::<ForkReturn>();
        assert_send::<Fiber>();
        assert_send::<ClaimTable>();
        assert_send::<Arc<BatchDoors>>();
    }

    /// The worker-VM memo keys on the drive identity alone: a standing key
    /// answers the cached context, a moved one builds a fresh context — the
    /// drive's snapshot, the builder's only input, never crossed over.
    #[test]
    fn the_worker_vm_memo_rekeys_when_the_drive_moves() {
        let builds = std::cell::Cell::new(0_u32);
        let build = || {
            builds.set(builds.get() + 1);
            Vm::new(crate::module::ModuleRegistry::new())
        };
        let mut slot: Option<(u64, Vm)> = None;
        // a marker on the cached context: a freshly built context carries the
        // builtin install alone, generation one
        worker_vm(&mut slot, 1, build).registry = crate::module::ModuleRegistry::new();
        assert_eq!(
            worker_vm(&mut slot, 1, build).registry.generation(),
            0,
            "a standing key answers the cached context"
        );
        assert_eq!(builds.get(), 1, "the builder ran once for one drive");
        assert_ne!(
            worker_vm(&mut slot, 2, build).registry.generation(),
            0,
            "a moved key builds a fresh context"
        );
        assert_eq!(builds.get(), 2, "the moved key rebuilt");
        assert_eq!(
            worker_vm(&mut slot, 2, build).registry.generation(),
            1,
            "the second drive's own context stands"
        );
        assert_eq!(builds.get(), 2, "the second drive's key stands");
    }

    /// The homecoming's fires lane: the extraction takes the worker VM's
    /// loss queue with the cargo, so a refusal that queued between
    /// dispatch boundaries rides home instead of stranding in the cached
    /// worker context — where a same-drive cargo would gate it out
    /// against a replaced slot instead of releasing anything.
    #[test]
    fn the_worker_return_carries_the_queued_fires() {
        let mut vm = Vm::new(crate::module::ModuleRegistry::new());
        vm.objects.note_fire();
        vm.chan_fires.push(ChanFire::count_free(
            crate::object::ChanHook {
                version: crate::module::VersionIdx(0),
                module: 0,
                func: 3,
                width: 1,
                guard: None,
            },
            vec![Value::I64(7)],
            false,
        ));
        let cargo = ForkCargo {
            fiber: Fiber::empty(FiberId(0)),
            claims: ClaimTable::new(FiberId(0)),
            child: FiberId(0),
        };
        let ret = run_on_worker(&mut vm, cargo, false, None);
        assert_eq!(
            ret.chan_fires.len(),
            1,
            "the queued fire rode home with the cargo"
        );
        assert!(
            vm.chan_fires.is_empty(),
            "the worker VM's loss queue drained with the cargo"
        );
    }
}
