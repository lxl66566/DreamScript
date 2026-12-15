//! Id table lifecycle: allocation, refcounts, interning, and the staged-fn walk.

use super::*;

/// The `Ref` words a payload owns, read-only — the same words the death
/// cascade extracts and decs (lists per element, closures per capture,
/// cells per held word, maps per key and value word, chans per buffered
/// element, arenas per live slot word). Only local words answer: a
/// foreign word's count sits on its own heap, so the walk never crosses.
fn owned_ref_words(payload: &Object, owner: FiberId, out: &mut Vec<RefId>) {
    fn local<'a, I>(words: &'a I, owner: FiberId) -> impl Iterator<Item = RefId> + 'a
    where
        I: ?Sized,
        &'a I: IntoIterator<Item = &'a Value>,
    {
        words.into_iter().filter_map(move |word| match word {
            Value::Ref(id) if id.fiber() == owner => Some(*id),
            _ => None,
        })
    }
    match payload {
        Object::List(data) => out.extend(local(&data.elems, owner)),
        Object::Closure(closure) => out.extend(local(&closure.captures, owner)),
        Object::Cell(data) => out.extend(local(&data.words, owner)),
        Object::Map(data) => {
            out.extend(local(&data.keys, owner));
            out.extend(local(&data.values, owner));
        },
        Object::Chan(data) => out.extend(local(&data.elems, owner)),
        Object::Arena(data) => {
            for slot in &data.slots {
                if let Some(words) = &slot.words {
                    out.extend(local(words, owner));
                }
            }
        },
        Object::Str(_) | Object::Bytes(_) => {},
    }
}

impl Objects {
    /// An empty heap owned by `owner`.
    #[must_use]
    pub fn new(owner: FiberId) -> Self {
        Self {
            owner,
            interned: InternMap::default(),
            table: Vec::new(),
            heap: Heap::default(),
            free_head: None,
            live: 0,
            materialized: 0,
            arena_mint: 0,
            pending: VecDeque::new(),
            scratch: DeathScratch::default(),
            fires: Vec::new(),
            fires_stamp: 0,
            candidates: Vec::new(),
            cycle_gate: 0,
            collect_cycles: true,
            cycle: CycleScratch::default(),
            spans: SpanPool::default(),
            #[cfg(feature = "diag")]
            borrows: Vec::new(),
        }
    }

    /// The owning fiber (the pool index the store's words carry).
    #[must_use]
    pub fn owner(&self) -> FiberId {
        self.owner
    }

    /// Opts this store in or out of the cycle collector (on by default).
    /// The host face is [`crate::Vm::set_cycle_collection`], which drives
    /// every store; this is the per-store half.
    pub fn set_cycle_collection(&mut self, on: bool) {
        self.collect_cycles = on;
        if !on {
            self.cycle_gate = 0;
        }
    }

    /// How many candidate registrations wait for the next pass (the
    /// introspection tests' witness; drained whole by every pass).
    #[must_use]
    #[cfg(test)]
    pub(crate) fn candidates_buffered(&self) -> usize {
        self.candidates.len()
    }

    /// Pops the oldest queued cross-heap operation, if any — the routing
    /// face's drain loop.
    pub(crate) fn pending_pop(&mut self) -> Option<ForeignOp> {
        self.pending.pop_front()
    }

    /// How many cross-heap operations wait on this store for the router.
    /// The length is the queue's own, so it cannot drift from it.
    #[must_use]
    pub(crate) fn queued(&self) -> usize {
        self.pending.len()
    }

    /// Whether channel element deaths wait on this store for a fire door.
    #[must_use]
    pub(crate) fn fires_pending(&self) -> bool {
        !self.fires.is_empty()
    }

    /// Bumps the stamp: the one act every fire queue site shares, the
    /// door's nonzero answer naming a boundary drain worth running.
    pub(crate) fn note_fire(&mut self) {
        self.fires_stamp = self.fires_stamp.wrapping_add(1);
    }

    /// Clears the stamp: every drain's first act, so the fires the drain
    /// itself queues (a hook's own deaths) re-arm it for the next door
    /// instead of stranding a stale nonzero word every boundary pays for.
    pub(crate) fn clear_fire_stamp(&mut self) {
        self.fires_stamp = 0;
    }

    /// Takes every queued channel fire: the drive doors' input. The
    /// cascade queued the deaths its own walk observed; the door fires
    /// each hook under a hosted drive and releases its held edge counts
    /// after the hook returns.
    pub(crate) fn take_fires(&mut self) -> Vec<ChanFire> {
        std::mem::take(&mut self.fires)
    }

    /// Whether any standing hook fact names `row`: the install sweep's
    /// judge, so a hot swap never reuses a version row a standing fact
    /// still pins. Every fact carrier judges — the queued fires, the
    /// chan's buffer rows and parked senders, and the list's, map's
    /// (both sides), cell's, closure capture's, and arena slot's own
    /// rows — a fact minted by a row no frame names any more keeps the
    /// row standing until its fire resolves through it.
    #[must_use]
    pub(crate) fn names_version(&self, row: VersionIdx) -> bool {
        let names = |hook: Option<&ChanHook>| hook.is_some_and(|h| h.version == row);
        self.fires.iter().any(|fire| fire.hook.version == row)
            || self.table.iter().any(|slot| match slot {
                Slot::Live(header) => match self.heap.payload::<Object>(*header) {
                    Object::List(data) => data.hooks.iter().any(|hook| names(hook.as_ref())),
                    Object::Map(data) => {
                        data.hooks.iter().any(|hook| names(hook.as_ref()))
                            || data.key_hooks.iter().any(|hook| names(hook.as_ref()))
                    },
                    Object::Cell(data) => names(data.hook.as_ref()),
                    Object::Closure(closure) => {
                        closure.hooks.iter().any(|hook| hook.version == row)
                    },
                    Object::Arena(data) => data.slots.iter().any(|slot| names(slot.hook.as_ref())),
                    Object::Chan(data) => {
                        data.hooks.iter().any(|hook| names(hook.as_ref()))
                            || data
                                .senders
                                .iter()
                                .any(|sender| names(sender.hook.as_ref()))
                    },
                    _ => false,
                },
                Slot::Free(_) => false,
            })
    }

    /// Acquires one count for a stored `Ref` word, routing by the word's
    /// owner: a local word incs here, a foreign word queues onto the
    /// pending list (the router drains it onto the owning heap).
    pub(super) fn acquire_stored(&mut self, word: RefId) {
        if word.fiber() == self.owner {
            self.inc(word.id())
                .expect("a stored local reference is live");
        } else {
            self.pending.push_back(ForeignOp::Inc(word));
        }
    }

    /// Acquires one count per `Ref` word of a span a store is about to
    /// adopt, routing each word like [`Objects::acquire_stored`]. A word
    /// naming no live object refuses the whole span: the counts the trial
    /// already took release through [`Objects::release_stored`], so a
    /// refused store leaves no edge behind for the span it never adopts.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] naming the word that refused.
    pub(super) fn acquire_span(&mut self, words: &[Value]) -> Result<(), Trap> {
        for (at, value) in words.iter().enumerate() {
            let Value::Ref(word) = *value else { continue };
            let acquired = if word.fiber() == self.owner {
                self.inc(word.id())
            } else {
                self.pending.push_back(ForeignOp::Inc(word));
                Ok(())
            };
            if let Err(trap) = acquired {
                for earlier in words[..at].iter().rev() {
                    if let Value::Ref(word) = *earlier {
                        self.release_stored(word);
                    }
                }
                return Err(trap);
            }
        }
        Ok(())
    }

    /// Releases one count a stored `Ref` word carried, routing by the
    /// word's owner the same way [`Objects::acquire_stored`] acquires.
    pub(super) fn release_stored(&mut self, word: RefId) {
        if word.fiber() == self.owner {
            self.dec(word.id())
                .expect("a stored local reference is live");
        } else {
            self.pending.push_back(ForeignOp::Dec(word));
        }
    }

    /// How many objects are live (a freed id counts only when reused).
    #[must_use]
    pub fn len(&self) -> usize {
        self.live
    }

    /// The payload words this store has materialized: every allocation and
    /// payload growth charges its own words and a free credits none back,
    /// so the count bounds the live payload from above and a capped drive
    /// reads it as one total.
    #[must_use]
    pub fn materialized_words(&self) -> u64 {
        self.materialized
    }

    /// Charges `words` payload words to the store's materialized count.
    pub(super) fn charge_words(&mut self, words: u64) {
        self.materialized = self.materialized.saturating_add(words);
    }

    /// Charges one word per `Value` the span carries.
    pub(super) fn charge_span(&mut self, words: usize) {
        self.charge_words(u64::try_from(words).unwrap_or(u64::MAX));
    }

    /// Whether the heap holds no live object.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// A cleared element-span buffer with room for at least `words` words:
    /// the builder-side door to the store's span pool. The builder fills
    /// it in element order and hands it to the fresh object, whose death
    /// returns it.
    pub(crate) fn span_buffer(&mut self, words: usize) -> Vec<Value> {
        self.spans.take(words)
    }

    /// How many element-span buffers the store keeps for reuse: the span
    /// pool's retained length, never more than its per-capacity cap.
    #[must_use]
    pub fn spans_buffered(&self) -> usize {
        self.spans.len()
    }

    /// The payload of the live object `obj` names, if it names one.
    pub(super) fn payload_of(&self, obj: u32) -> Option<&Object> {
        match self.table.get(obj as usize) {
            Some(Slot::Live(header)) => Some(self.heap.payload::<Object>(*header)),
            _ => None,
        }
    }

    /// The block header of the live object `obj` names.
    pub(super) fn header_of(&self, obj: u32) -> Result<NonNull<RcHeader>, Trap> {
        match self.table.get(obj as usize) {
            Some(Slot::Live(header)) => Ok(*header),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// The live reference count of object `obj`.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live object.
    #[must_use = "the count is the witness"]
    pub fn rc_at(&self, obj: u32) -> Result<u32, Trap> {
        Ok(self.heap.rc_count(self.header_of(obj)?))
    }

    /// Claims one id for a fresh block of `object`: the free list first
    /// (the dec-to-alloc pairing), the table tail otherwise. The block's
    /// birth count is 1 — the caller owns the object.
    #[allow(clippy::let_and_return)]
    pub(super) fn alloc(&mut self, object: Object) -> u32 {
        self.charge_words(object.counted_words());
        let header = self.heap.alloc_store(object, Some(drop_deinit::<Object>()));
        let id = if let Some(id) = self.free_head {
            let Slot::Free(next) = self.table[id as usize] else {
                unreachable!("the free list head is a freed slot");
            };
            self.free_head = (next != NO_FREE).then_some(next);
            self.table[id as usize] = Slot::Live(header);
            id
        } else {
            let id = u32::try_from(self.table.len()).expect("object table exceeds u32");
            self.table.push(Slot::Live(header));
            id
        };
        self.live += 1;
        // the pass's one allocation-side trigger: a single loaded word —
        // zero names the collector off or the buffer empty (the state a
        // cycle-free program's every allocation loads, tests, and
        // skips), nonzero counts allocations since the first
        // registration, gated against the cadence and the buffer's
        // pressure. The fresh id is safe: its birth count is the
        // caller's, a witness no scan can subtract.
        if self.cycle_gate != 0 {
            self.cycle_gate = self.cycle_gate.saturating_add(1);
            if self.cycle_gate >= SCAN_ALLOCATIONS || self.candidates.len() > MAX_CANDIDATES {
                self.cycle_gate = 0;
                if !self.candidates.is_empty() {
                    self.collect_cycles_pass();
                }
            }
        }
        id
    }

    /// Interns `text`: one live object per distinct content, so string
    /// constants and host-provided arguments share objects — and the
    /// claim acquires a count (each `KSTR` load owns its own reference).
    /// The row also holds its own canonical pin, one same-heap count
    /// beside the claimants': the object dies only at the release doors,
    /// so a claimant's dec-to-zero churn never frees it mid-frame and a
    /// cached row entry serves on the pin alone. Concatenation
    /// (`alloc_str`) deliberately does not intern: its results are
    /// transient by construction and content equality is what EQSTR
    /// answers.
    pub fn intern(&mut self, text: &str) -> u32 {
        if let Some(&Interned { id, pinned }) = self.interned.get(text) {
            if !pinned {
                self.interned
                    .get_mut(text)
                    .expect("the row just read")
                    .pinned = true;
                self.inc(id).expect("an interned object is live");
            }
            self.inc(id).expect("an interned object is live");
            return id;
        }
        let id = self.alloc_str(text.to_owned());
        self.inc(id).expect("a fresh object is live");
        self.interned
            .insert(text.into(), Interned { id, pinned: true });
        id
    }

    /// Interns `text` for a borrow load (KSTR_BORROW): the caller claims
    /// no count, so the map's canonical pin is the whole support. A
    /// fresh alloc keeps the birth count for the pin; already-interned
    /// content just gains the pin if it lacks one — a surviving
    /// unpinned row's remaining count belongs to its claimants and
    /// could dec away mid-borrow, so the pin inc keeps the object live
    /// whatever they do. A pinned object never decs to zero, so its row
    /// never unbinds and the id serves every later load; the claiming
    /// twin (`intern`) pins the same way with the caller's claim beside
    /// it, and the release doors free what the pins alone held.
    pub fn intern_borrow(&mut self, text: &str) -> u32 {
        if let Some(&Interned { id, pinned }) = self.interned.get(text) {
            if !pinned {
                self.interned
                    .get_mut(text)
                    .expect("the row just read")
                    .pinned = true;
                self.inc(id).expect("an interned object is live");
            }
            return id;
        }
        let id = self.alloc_str(text.to_owned());
        self.interned
            .insert(text.into(), Interned { id, pinned: true });
        id
    }

    /// Releases the intern map's canonical pin counts, the borrow
    /// interns' and the claiming rows' alike: the owner's frames never
    /// run again (a death door or a completed drive), so no borrow word
    /// survives to need them and no claiming row's canonical copy
    /// outlives its door. A pin whose object holds
    /// other claimants' counts survives their deaths; a last pin decs to
    /// zero, frees, and unbinds the row, so the next intern of the same
    /// content starts fresh. Idempotent — the pin bits clear as they
    /// collect, so the door and `die_current` may both fire.
    pub fn release_pins(&mut self) {
        let mut pinned = Vec::new();
        for row in self.interned.values_mut() {
            if row.pinned {
                row.pinned = false;
                pinned.push(row.id);
            }
        }
        for id in pinned {
            // a Str object carries no Ref payload, so the death cascade
            // never queues cross-heap work
            let _ = self.dec(id);
        }
    }

    /// `rc_inc`: the reference in the slot naming `obj` gains one
    /// owner.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live object:
    /// hand-assembled code or a host argument carried a bogus `Ref` word.
    pub fn inc(&mut self, obj: u32) -> Result<(), Trap> {
        self.heap.rc_inc_raw(self.header_of(obj)?);
        Ok(())
    }

    /// `rc_dec`: one owner drops. A unique death frees the object —
    /// a string unbinds its intern entry, a list drops one count per
    /// `Ref` element it holds — and threads the id onto the free list
    /// (the next compatible allocation claims it) while the block's
    /// memory pools in ds-rt's size-class reuse.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live object
    /// (a double drop of a freed object lands here: the id is `Free`).
    pub fn dec(&mut self, obj: u32) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        if self.heap.rc_dec_count(header) {
            self.free(obj, header);
        } else {
            // a dec leaving the count above zero is the one hint a
            // cycle's binding churn gives: flag the object a candidate
            self.register_candidate(obj, header);
        }
        Ok(())
    }

    /// The unique death: unbinds the intern entry, threads the id onto
    /// the free list, extracts the payload's owned `Ref` words, then
    /// disposes the block (ds-rt runs the payload's death hook and pools
    /// the memory). The death cascade runs on an explicit work stack —
    /// a composite's owned counts drop in a loop instead of native
    /// recursion, so a deeply nested structure dies in bounded stack
    /// (the heap bounds the stack, and the free order stays the
    /// recursive depth-first one: each owner's children fully before
    /// the next sibling). The stack and the child set ride the store's
    /// scratch buffers.
    pub(super) fn free(&mut self, obj: u32, header: NonNull<RcHeader>) {
        let mut dying = std::mem::take(&mut self.scratch.dying);
        let mut zeros = std::mem::take(&mut self.scratch.zeros);
        let mut spill = std::mem::take(&mut self.scratch.words);
        dying.push((obj, header));
        self.run_cascade(&mut dying, &mut zeros, &mut spill, None);
        self.scratch.dying = dying;
        self.scratch.zeros = zeros;
        self.scratch.words = spill;
    }

    /// The diag borrow witness's funnel half: a unique death asserts the
    /// dying id sits in no open borrow row before the cascade runs. A
    /// staged word holds its frame's claim through its window, so no
    /// honest dec can free it there - a firing assert names a dangling
    /// borrow (the payload a window still serves just lost its owner).
    #[cfg(feature = "diag")]
    fn diag_assert_unborrowed(&self, id: u32) {
        let word = RefId::new(self.owner, id);
        assert!(
            !self.borrows.contains(&word),
            "ds-vm diag: object {id} died inside an open native-call borrow window (a body freed \
             a word its staging still borrows)"
        );
    }

    /// Frees a collected garbage set whole: every member seeds the
    /// cascade at its current count, the cascade skipping decs whose
    /// target dies in the same pass (a member's count is internal edge
    /// noise — its own seed frees it). A collector cascade also stages
    /// hook fires with the garbage members filtered from the held spans,
    /// so a door releases only counts on survivors. A dangling child
    /// outside the set still panics: the shadow counts guarantee every
    /// freed object's external edges are gone, so a miss is a balance
    /// bug like any other.
    fn free_collected(&mut self, garbage: &[u32], skip: &CollectedSet) {
        let mut dying = std::mem::take(&mut self.scratch.dying);
        let mut zeros = std::mem::take(&mut self.scratch.zeros);
        let mut spill = std::mem::take(&mut self.scratch.words);
        for &id in garbage {
            // every member is live: the pass runs no dec before its frees
            let header = self
                .header_of(id)
                .expect("a garbage member stays live into its own free");
            dying.push((id, header));
        }
        self.run_cascade(&mut dying, &mut zeros, &mut spill, Some(skip));
        self.scratch.dying = dying;
        self.scratch.zeros = zeros;
        self.scratch.words = spill;
    }

    /// The death cascade's one body, shared by the unique death and the
    /// collector's pass. `collected` names the garbage set of a
    /// collector-driven walk: its members are skipped as child decs (they
    /// free from their own seeds) and filtered from staged fires' held
    /// spans, and a hook fire so staged answers `collected` so the door
    /// skips the stale-span gate (the staged words may name members this
    /// pass freed; the hook must fire exactly once). `None` is the
    /// ordinary walk, whose strict child panic stays.
    fn run_cascade(
        &mut self,
        dying: &mut Vec<(u32, NonNull<RcHeader>)>,
        zeros: &mut Vec<(u32, NonNull<RcHeader>)>,
        spill: &mut Vec<Value>,
        collected: Option<&CollectedSet>,
    ) {
        while let Some((id, header)) = dying.pop() {
            // the fires this death's arms queue: one stamp bump per dying
            // object that queued one, the payload borrow inside the match
            // holding `self`, so the bump lands after it
            let mut queued = false;
            #[cfg(feature = "diag")]
            self.diag_assert_unborrowed(id);
            // an interned entry pointing here must not outlive the object:
            // the next intern of the same content allocates a fresh one
            if let Object::Str(s) = self.heap.payload::<Object>(header)
                && self.interned.get(&*s.text).is_some_and(|row| row.id == id)
            {
                self.interned.remove(&*s.text);
            }
            let next = self.free_head.unwrap_or(NO_FREE);
            self.free_head = Some(id);
            self.table[id as usize] = Slot::Free(next);
            self.live -= 1;
            // the owned words leave the payload before it dies, so the
            // block's death hook drops only empty containers; a list's or
            // a closure's element vector moves out whole, a map's
            // interleaved pairs drain into the spill buffer
            spill.clear();
            let owned = match self.heap.payload_mut::<Object>(header) {
                // a span with no `Ref` word owes no dec walk, and the flag
                // spares the per-word scan that would find nothing: the
                // buffer drops whole either way
                Object::List(data) => {
                    let elems = std::mem::take(&mut data.elems);
                    let hooks = std::mem::take(&mut data.hooks);
                    if hooks.is_empty() {
                        if data.holds_ref {
                            elems
                        } else {
                            // a span with no `Ref` word owes no dec walk; its
                            // buffer still returns to the pool
                            self.spans.release(elems);
                            Vec::new()
                        }
                    } else {
                        // a fact-carrying element holds its words back from
                        // the plain dec: its hook fires under a hosted drive
                        // the cascade cannot host, the fire releasing the
                        // element's own edge counts after the hook returns
                        // (the fire-before-release door order). The
                        // fact-free elements dec exactly as before, in
                        // element order beside the fires.
                        let stride = data.stride.max(1);
                        let mut released = Vec::new();
                        for (index, chunk) in elems.chunks(stride).enumerate() {
                            match hooks.get(index).cloned().flatten() {
                                Some(hook) => {
                                    queued = true;
                                    stage_fire(&mut self.fires, hook, chunk.to_vec(), collected);
                                },
                                None => released.extend_from_slice(chunk),
                            }
                        }
                        released
                    }
                },
                Object::Closure(closure) => {
                    // a fact-carrying closure holds its capture block back
                    // from the plain dec: the captured values' hooks fire
                    // under a hosted drive the cascade cannot host, the
                    // fires releasing the block's captured edge counts after
                    // the last hook returns. The fact-free closure decs
                    // exactly as before.
                    let hooks = std::mem::take(&mut closure.hooks);
                    if hooks.is_empty() {
                        std::mem::take(&mut closure.captures)
                    } else {
                        let mut words = std::mem::take(&mut closure.captures);
                        let mut held = held_ref_words(&words, collected);
                        let last = hooks.len() - 1;
                        for (index, hook) in hooks.into_iter().enumerate() {
                            // every fact reads the same block for its own
                            // window: only the last fire releases the
                            // block's counts, so no earlier hook borrows
                            // a word the drive already dropped
                            let span = if index == last {
                                std::mem::take(&mut words)
                            } else {
                                words.clone()
                            };
                            let release =
                                if index == last { std::mem::take(&mut held) } else { Vec::new() };
                            queued = true;
                            self.fires.push(ChanFire {
                                hook,
                                words: span,
                                held: release,
                                collected: collected.is_some(),
                            });
                        }
                        Vec::new()
                    }
                },
                Object::Cell(data) => {
                    // a fact-carrying container holds its words back from
                    // the plain dec: the held value's hook fires under a
                    // hosted drive the cascade cannot host, the fire
                    // releasing its held edge counts after the hook
                    // returns. The fact-free container decs exactly as
                    // before.
                    match std::mem::take(&mut data.hook) {
                        Some(hook) => {
                            stage_fire(
                                &mut self.fires,
                                hook,
                                std::mem::take(&mut data.words),
                                collected,
                            );
                            Vec::new()
                        },
                        None => std::mem::take(&mut data.words),
                    }
                },
                Object::Map(data) => {
                    // a fact-carrying side holds its words back from the
                    // plain dec: the hook fires under a hosted drive the
                    // cascade cannot host, the fire releasing that side's
                    // own edge counts after the hook returns (the fire-
                    // before-release door order). The fact-free words dec
                    // exactly as before, in entry order beside the fires.
                    let vstride = data.vstride;
                    let hooks = std::mem::take(&mut data.hooks);
                    let key_hooks = std::mem::take(&mut data.key_hooks);
                    for (row, key) in data.keys.drain(..).enumerate() {
                        match key_hooks.get(row).cloned().flatten() {
                            Some(hook) => {
                                queued = true;
                                stage_fire(&mut self.fires, hook, vec![key], collected);
                            },
                            None => spill.push(key),
                        }
                        let value: Vec<Value> = data.values.drain(..vstride).collect();
                        match hooks.get(row).cloned().flatten() {
                            Some(hook) => {
                                queued = true;
                                stage_fire(&mut self.fires, hook, value, collected);
                            },
                            None => spill.extend(value),
                        }
                    }
                    Vec::new()
                },
                Object::Chan(data) => {
                    // fact-carrying elements and parked-sender facts hold
                    // back from the cascade: their hooks fire under a
                    // hosted drive the cascade cannot host, each fire
                    // releasing its held edge counts after the hook
                    // returns (the fire-before-release door order). The
                    // fact-free elements dec exactly as before.
                    let stride = data.stride.max(1);
                    let hooks = std::mem::take(&mut data.hooks);
                    let elems: Vec<Value> = std::mem::take(&mut data.elems).into();
                    // the queue entries' facts die with the channel:
                    // their words ride no count (the parked frames kept
                    // their own), so only the fact queues. The drain is
                    // the queue's, not the buffer's: a channel whose
                    // buffer carries no fact still owes its parked
                    // senders'.
                    for sender in data.senders.drain(..) {
                        if let Some(hook) = sender.hook {
                            queued = true;
                            self.fires.push(ChanFire::count_free(
                                hook,
                                sender.payload,
                                collected.is_some(),
                            ));
                        }
                    }
                    if hooks.is_empty() {
                        elems
                    } else {
                        let mut released: Vec<Value> = Vec::new();
                        for (index, words) in elems.chunks(stride).enumerate() {
                            match hooks.get(index).cloned().flatten() {
                                Some(hook) => {
                                    queued = true;
                                    stage_fire(&mut self.fires, hook, words.to_vec(), collected);
                                },
                                None => released.extend_from_slice(words),
                            }
                        }
                        released
                    }
                },
                Object::Arena(data) => {
                    // the live element words leave the payload before it
                    // dies, one owned count per `Ref` word exactly like a
                    // list's; the retired slots hold nothing. A slot
                    // carrying the element's hook fact holds its words
                    // back from the plain dec: the fire releases them
                    // after the hook returns (the fire-before-release
                    // door order), the fact-free slots dec as before.
                    for slot in &mut data.slots {
                        let Some(words) = slot.words.take() else {
                            continue;
                        };
                        match slot.hook.take() {
                            Some(hook) => {
                                queued = true;
                                stage_fire(&mut self.fires, hook, words, collected);
                            },
                            None => spill.extend(words),
                        }
                    }
                    Vec::new()
                },
                Object::Str(_) | Object::Bytes(_) => Vec::new(),
            };
            if queued {
                self.note_fire();
            }
            let words: &[Value] = if owned.is_empty() { spill } else { &owned };
            // the block's death hook (the payload's own drop glue) runs,
            // then the memory pools for the next compatible allocation
            self.heap.rc_dispose::<Object>(header);
            // one owned count per Ref word drops here: lists per
            // element, maps per key and value word, closures per capture.
            // The dec is split so a zero queues the object instead of
            // recursing; a stored reference is live by construction, and
            // the id check keeps the double-drop tripwire
            for word in words.iter().copied() {
                let Value::Ref(child) = word else {
                    continue;
                };
                if child.fiber() != self.owner {
                    // a foreign-held word: the count sits on the owning
                    // heap, so the dec queues for the router to drain
                    self.pending.push_back(ForeignOp::Dec(child));
                    continue;
                }
                if collected.is_some_and(|skip| skip.holds(child.id())) {
                    // the target dies whole in this same pass: its own
                    // seed frees it, the count it holds is internal edge
                    // noise, and the slot may already be threaded
                    continue;
                }
                let child_header = match self.table.get(child.id() as usize) {
                    Some(Slot::Live(header)) => *header,
                    _ => panic!("a stored element reference is live"),
                };
                if self.heap.rc_dec_count(child_header) {
                    zeros.push((child.id(), child_header));
                } else if collected.is_none() {
                    // the same hint the dec funnel saw: a survivor of a
                    // nonzero dec may close a cycle of its own
                    self.register_candidate(child.id(), child_header);
                }
            }
            // the element span a composite moved out of its payload
            // returns to the store's span pool once its owned counts have
            // dropped: the pool hands it out cleared, and no live object
            // references it
            self.spans.release(owned);
            // reverse push pops in owned order: the first child's whole
            // subtree frees before the next sibling
            dying.extend(zeros.drain(..).rev());
        }
    }

    /// The collection pass: trial deletion over shadow counts. The
    /// buffered candidates seed a closed scan set S (each root still live
    /// under its mark, plus its transitive local children — exactly the
    /// words the death cascade extracts). Every object in S carries a
    /// shadow count seeded from its real count; one shadow drops per
    /// internal edge (a word of S held by a member of S), and a count
    /// from anywhere else — a local non-member, a foreign word, a frame
    /// claim, an intern pin — is a witness that subtracts from nothing.
    /// The objects whose shadow survives seed an alive closure (a live
    /// referrer keeps everything it reaches), and the rest is garbage:
    /// real counts never moved, so there is no restore phase — the set
    /// frees whole with the cascade skipping internal decs, and a
    /// survivor only clears its mark, free to re-buffer on a later dec.
    fn collect_cycles_pass(&mut self) {
        let mut roots = std::mem::take(&mut self.candidates);
        let mut scan = std::mem::take(&mut self.cycle.scan);
        let mut flags = std::mem::take(&mut self.cycle.alive_flags);
        let mut work = std::mem::take(&mut self.cycle.work);
        let mut kids = std::mem::take(&mut self.cycle.kids);
        // the closed set: still-live marked roots, then their local
        // children read-only. A stale root — freed or reused since its
        // registration — carries no mark and drops out here. The header
        // mark doubles as the in-scan flag below: a root's mark clears as
        // it enters the scan stack, and every scanned member sets its own,
        // so a member pushed by several parents scans once and the
        // registration dedup stays silent (nothing registers inside a
        // pass).
        for &root in &roots {
            if let Ok(header) = self.header_of(root)
                && self.heap.is_candidate(header)
            {
                self.heap.clear_candidate(header);
                work.push(root);
            }
        }
        while let Some(id) = work.pop() {
            let Ok(header) = self.header_of(id) else {
                continue;
            };
            if self.heap.is_candidate(header) {
                continue;
            }
            self.heap.set_candidate(header);
            scan.push((id, self.heap.rc_count(header)));
            kids.clear();
            owned_ref_words(self.heap.payload::<Object>(header), self.owner, &mut kids);
            work.extend(kids.iter().map(|word| word.id()));
        }
        // the pairs sort: every id lookup below is a binary search over
        // the sorted scan, the shadow counts riding beside their ids
        scan.sort_unstable_by_key(|&(key, _)| key);
        // one shadow subtraction per internal edge
        for at in 0..scan.len() {
            let (id, _) = scan[at];
            let header = self
                .header_of(id)
                .expect("a scanned object stays live within the pass");
            kids.clear();
            owned_ref_words(self.heap.payload::<Object>(header), self.owner, &mut kids);
            for word in &kids {
                if let Ok(hit) = scan.binary_search_by_key(&word.id(), |&(key, _)| key) {
                    scan[hit].1 -= 1;
                }
            }
        }
        // the alive closure: a surviving shadow passes through to
        // everything it reaches
        let mut wave = std::mem::take(&mut self.cycle.alive);
        flags.clear();
        flags.resize(scan.len(), false);
        for &(id, shadow) in &scan {
            if shadow > 0 {
                wave.push(id);
            }
        }
        while let Some(id) = wave.pop() {
            let Ok(at) = scan.binary_search_by_key(&id, |&(key, _)| key) else {
                continue;
            };
            if flags[at] {
                continue;
            }
            flags[at] = true;
            let Ok(header) = self.header_of(id) else {
                continue;
            };
            kids.clear();
            owned_ref_words(self.heap.payload::<Object>(header), self.owner, &mut kids);
            for word in &kids {
                if let Ok(hit) = scan.binary_search_by_key(&word.id(), |&(key, _)| key)
                    && !flags[hit]
                {
                    wave.push(word.id());
                }
            }
        }
        // the scan stack drained with the closed set, so its buffer
        // carries the garbage set out (ascending by id: the scan pairs
        // sorted)
        for (at, &(id, _)) in scan.iter().enumerate() {
            if !flags[at] {
                work.push(id);
            }
        }
        let garbage: &[u32] = &work;
        if garbage.is_empty() {
            // survivors: clear the marks, the next nonzero dec re-buffers
            for &(id, _) in &scan {
                if let Ok(header) = self.header_of(id) {
                    self.heap.clear_candidate(header);
                }
            }
        } else {
            // a survivor clears its mark: the buffer drained whole, so a
            // marked survivor outside it would never re-buffer (the
            // registration dedups on the mark) and every later scan would
            // skip it as an already-in-scan member — the cycle it forms
            // next would leak past every pass. A garbage member dies with
            // its block, whose next allocation resets the header flags.
            for (at, &(id, _)) in scan.iter().enumerate() {
                if flags[at]
                    && let Ok(header) = self.header_of(id)
                {
                    self.heap.clear_candidate(header);
                }
            }
            self.free_collected(garbage, &CollectedSet::new(&scan, &flags));
        }
        // every buffer returns cleared with its capacity retained — no
        // stale id may survive into the next pass. The candidate buffer
        // returns empty too: nothing registers inside the pass (the
        // cascade's collected guard silences the candidate hint, and no
        // dec funnel runs here).
        debug_assert_eq!(self.candidates, [] as [u32; 0]);
        scan.clear();
        flags.clear();
        work.clear();
        kids.clear();
        wave.clear();
        roots.clear();
        self.cycle.scan = scan;
        self.cycle.alive_flags = flags;
        self.cycle.alive = wave;
        self.cycle.work = work;
        self.cycle.kids = kids;
        self.candidates = roots;
    }

    /// Registers `obj` a cycle candidate after a dec left its count above
    /// zero: only the container kinds whose free() extracts `Ref` words
    /// (list, map, closure, cell, chan, arena) buffer — strings and bytes
    /// hold none, keeping pinned intern rows out — and the header's bit 0
    /// dedups, so a live object sits in the buffer at most once.
    #[inline]
    fn register_candidate(&mut self, obj: u32, header: NonNull<RcHeader>) {
        if !self.collect_cycles || self.heap.is_candidate(header) {
            return;
        }
        if matches!(
            self.heap.payload::<Object>(header),
            Object::Str(_) | Object::Bytes(_)
        ) {
            return;
        }
        self.heap.set_candidate(header);
        if self.candidates.is_empty() {
            // re-arm the allocation gate: the cadence counts from the
            // buffer's first registration, and the pass (which drains
            // the buffer) leaves the gate resting at zero
            self.cycle_gate = 1;
        }
        self.candidates.push(obj);
    }

    /// Allocates a fresh closure object (the header FuncRef plus the
    /// capture block), owned by the caller. The capture words are adopted
    /// as-is: a moved-in `Ref` word keeps its count — the object owns it
    /// now — while copyable words are plain copies.
    pub fn alloc_closure(&mut self, func: FuncRef, captures: Vec<Value>) -> u32 {
        self.alloc_closure_hooked(func, captures, Vec::new())
    }

    /// [`alloc_closure`](Self::alloc_closure) with the captured
    /// deinit-carrying values' hook facts, one per claim in capture order:
    /// every fact fires at the object's death cascade, its own window
    /// naming its claim's words inside the capture block.
    pub(crate) fn alloc_closure_hooked(
        &mut self,
        func: FuncRef,
        captures: Vec<Value>,
        hooks: Vec<ChanHook>,
    ) -> u32 {
        self.alloc(Object::Closure(Closure {
            func,
            captures,
            hooks,
        }))
    }

    /// The closure object's header word plus its capture block.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no closure object
    /// (out of range, or the object is not a closure).
    pub fn closure_at(&self, obj: u32) -> Result<(FuncRef, &[Value]), Trap> {
        match self.payload_of(obj) {
            Some(Object::Closure(closure)) => Ok((closure.func, &closure.captures)),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Replaces closure object `obj`'s capture word at `idx` with
    /// `word`, returning the word it displaced. The mut window a closure
    /// body's assignment to its own captured binding lowers onto: the
    /// caller owns both count moves around the swap (the incoming word's
    /// acquire, the displaced word's release).
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no closure object;
    /// [`Trap::CaptureIndex`] when `idx` names no word of the block.
    pub fn replace_capture(&mut self, obj: u32, idx: usize, word: Value) -> Result<Value, Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload_mut::<Object>(header) {
            Object::Closure(closure) => closure
                .captures
                .get_mut(idx)
                .map(|slot| std::mem::replace(slot, word))
                .ok_or(Trap::CaptureIndex { obj, idx }),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Visits every heap-held callable word — closure headers, closure
    /// captures, list elements, map keys and values — letting the caller
    /// inspect or rewrite each in place (the slot swap's staged-word
    /// re-check). The first `Err` short-circuits the walk.
    pub(crate) fn for_each_staged_fn<E>(
        &mut self,
        visit: &mut impl FnMut(StagedSite, &mut FuncRef) -> Result<(), E>,
    ) -> Result<(), E> {
        let owner = self.owner.0;
        for slot in &self.table {
            let Slot::Live(header) = *slot else {
                continue;
            };
            match self.heap.payload_mut::<Object>(header) {
                Object::Closure(closure) => {
                    visit(
                        StagedSite::ClosureHeader { fiber: owner },
                        &mut closure.func,
                    )?;
                    for word in &mut closure.captures {
                        if let Value::Fn(func) = word {
                            visit(StagedSite::ClosureCapture { fiber: owner }, func)?;
                        }
                    }
                },
                Object::List(list) => {
                    for word in &mut list.elems {
                        if let Value::Fn(func) = word {
                            visit(StagedSite::ListElement { fiber: owner }, func)?;
                        }
                    }
                },
                Object::Arena(arena) => {
                    for slot in &mut arena.slots {
                        for word in slot.words.iter_mut().flatten() {
                            if let Value::Fn(func) = word {
                                visit(StagedSite::ArenaElement { fiber: owner }, func)?;
                            }
                        }
                    }
                },
                Object::Map(map) => {
                    for key in &mut map.keys {
                        if let Value::Fn(func) = key {
                            visit(StagedSite::MapWord { fiber: owner }, func)?;
                        }
                    }
                    for word in &mut map.values {
                        if let Value::Fn(func) = word {
                            visit(StagedSite::MapWord { fiber: owner }, func)?;
                        }
                    }
                },
                Object::Cell(data) => {
                    for word in &mut data.words {
                        if let Value::Fn(func) = word {
                            visit(StagedSite::CellWord { fiber: owner }, func)?;
                        }
                    }
                },
                // a channel's buffered payload words never stage a
                // callable in lowered code (the chan_send lowering
                // refuses a closure payload like a collection element)
                Object::Chan(_) | Object::Str(_) | Object::Bytes(_) => {},
            }
        }
        Ok(())
    }
}
