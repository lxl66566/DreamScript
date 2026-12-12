//! The structured stop conditions: every refusal the dispatcher and the frame
//! operations raise, as an enum and never a panic.

use super::*;

/// The reentrancy-sensitive door a [`Trap::ReentrancyRefused`] came
/// through: every door names its own cause, so the report reads the
/// real refusal, never one gate's story for all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReentrancyDoor {
    /// The lambda of a hosted native call (a container combinator's
    /// body, a channel fire's hook, a teardown hook) ended its fiber
    /// instead of returning to the drive: a halt, a fiber switch whose
    /// resumer chain never came back, or a nursery cancel.
    LambdaEnded,
    /// The hosted call's lambda parked its fiber at the host (a yield
    /// with no in-language resumer): a Rust-side drive cannot suspend.
    LambdaHostPark,
    /// The hosted call's lambda parked its fiber on a world op (a net
    /// wait, a sleep opened mid-native): a Rust-side drive cannot
    /// suspend, so the park refuses instead of stranding the drive.
    LambdaWorldPark,
    /// A timer race refused to start under a hosted drive: the race
    /// parks its caller on the deadline wheel, which the Rust-side
    /// drive standing behind the call cannot answer.
    HostedRace,
    /// A teardown hook's drive observed a cancel request aimed at its
    /// own fiber: the cut would kill the fiber whose death walk is
    /// driving the hook, so the observation refuses instead.
    TeardownCancel,
    /// A teardown hook's drive called a fork-join combinator: the
    /// combinator parks its call site, and a parked hook would strand
    /// the teardown pass.
    TeardownForkJoin,
    /// A teardown hook's drive called a nursery control seam (a join,
    /// an open, a spawn, a boundary, a cancel): the pass must not
    /// drive another nursery's children to death inside its own walk,
    /// and a spawn would strand its child outside every standing
    /// drive's child snapshot.
    TeardownNurserySeam,
    /// An intercepted native's placeholder body ran: the dispatcher
    /// intercepts every call site ahead of the body, so only
    /// hand-assembled code that bypassed the interception reaches it.
    InterceptedBody,
}

/// Which half of the checked reference's O(1) check refused the deref.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaleReferenceCause {
    /// The arena id names another arena object: object ids are reused, so
    /// the arena the reference was minted against died and a later one took
    /// its id.
    Reused,
    /// The arena object stands, but the slot moved past the generation the
    /// reference remembered: the element was removed (and the slot possibly
    /// reused since).
    Retired {
        /// The slot's generation now.
        current: u32,
    },
}

/// The range a [`Trap::OutOfRange`] word missed. The checker holds every
/// source program inside these ranges, so only a hand-assembled frame
/// stages a word outside one, and the report names the range itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissedRange {
    /// The Unicode scalar range, `0..=0x10FFFF` less the surrogate block:
    /// the code points a char spells.
    CodePoint,
    /// A byte's own range, `0..=255`.
    Byte,
    /// A text's live bytes: an offset below the text's start, or at or
    /// past its byte length.
    TextBytes {
        /// The text's byte length.
        len: usize,
    },
    /// A text's live bytes, but at a byte inside a multi-byte code point:
    /// only a code point's leading byte begins a char.
    InsideCodePoint,
}

/// The union whose staged member span a body reads back: the span holds
/// the members' payload words side by side, in whatever order the solved
/// member set sorted them into, so its layout admits exactly the members
/// and no foreign word shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedUnion {
    /// The split/join separator's `char | string` union: the char
    /// member's code point in the integer slot, the string member's
    /// text behind a reference.
    CharString,
}

/// A structured stop condition raised as an enum error, never a panic (the
/// per-entry stack-limit compare is the only stack exit).
#[derive(Clone, Debug, PartialEq)]
pub enum Trap {
    /// A frame entry needs more stack words than the limit allows.
    StackOverflow {
        /// Words the entering frame needed.
        needed: usize,
        /// The configured stack limit.
        limit: usize,
    },
    /// Nested hosted calls (a container combinator's lambda running
    /// another combinator) drove the dispatch loop again inside the
    /// outer drive's Rust frames one time past the reentry depth bound
    /// — the recursion the value stack's own limit never sees, because
    /// every nested level reuses the same frames. Answered before the
    /// host's real stack runs out, so the trap machinery, the kept
    /// frames, and the deinit hooks all stand.
    ReentryOverflow {
        /// The reentry depth the refused call would have reached.
        depth: u32,
        /// The configured reentry depth bound.
        limit: u32,
    },
    /// An i64 add/sub/mul/div/mod left the i64 range.
    IntegerOverflow,
    /// DIVI64/MODI64 with a zero divisor.
    DivideByZero,
    /// SHLI64/SHRI64 with a shift amount outside `0..64` (shifts trap past the
    /// bit width; wrapping stays the explicit operators).
    OversizedShift,
    /// CVTF2I on a NaN or a value outside the i64 range.
    CvtOutOfRange,
    /// A run entry resolved through no current module slot.
    UnknownFunction {
        /// The entry module's name.
        module: String,
        /// The entry function's name.
        func: String,
    },
    /// A pool FuncRef resolved to no function in the target module's
    /// current slot. Also the host-side fiber-routing failure
    /// ([`Vm::resume_fiber`]), with the virtual module `fiber` naming the
    /// rejected pool index.
    UnknownCallee {
        /// The target module's name.
        module: String,
        /// The target function-table index.
        func: u32,
    },
    /// A scalar FuncRef word named a module id the registry never
    /// assigned: hand-assembled code or a host argument carried a bogus
    /// callable word.
    UnknownModule {
        /// The word's module id.
        module: u32,
    },
    /// A world call reached an op the installed platform does not serve:
    /// install-time validation refuses such call sites, so this fires
    /// only under bypassed validation.
    UnservedWorldOp {
        /// The unserved op's index in the platform's fixed table.
        op: u32,
    },
    /// A bound extern's C-ABI call refused at the marshaling backstop
    /// over a staged word outside the scalar slice, or a signature
    /// wider than the enumerated transmute serves — shapes the lowering
    /// refuses for source programs ahead of the run, so this names
    /// hand-assembled code or a corrupted pool, never a source program.
    BoundMarshaling {
        /// The refused export's name.
        symbol: String,
        /// Why the marshaling refused.
        reason: &'static str,
    },
    /// A bound call addressed an export the artifact's enumeration
    /// reports while the platform loader resolves no address for it —
    /// a PE forwarder into a missing DLL, an ELF name exported at a
    /// non-default version. The artifact binds its resolvable exports;
    /// only this call site refuses, before any foreign frame runs.
    MissingBoundSymbol {
        /// The artifact's manifest name.
        artifact: String,
        /// The refused export's name.
        symbol: String,
    },
    /// A bound call addressed an export the object format records as
    /// data rather than a callable (an ELF `STT_OBJECT` or `STT_TLS`
    /// global): the loader resolves a data address for the name, and
    /// calling it would transmute that address into a function pointer.
    /// The export binds beside the callable ones; only this call site
    /// refuses, before any foreign frame runs, naming the export and
    /// its recorded kind.
    BoundDataSymbol {
        /// The refused export's name.
        symbol: String,
        /// The object format's recorded kind spelling.
        kind: &'static str,
    },
    /// A call or run passed the wrong argument count.
    ArityMismatch {
        /// Parameter count the callee's layout declares.
        expected: usize,
        /// Argument count the call staged.
        given: usize,
    },
    /// A slot holds (or a uop produces) a value of the wrong static type.
    SlotTypeMismatch {
        /// The offending slot index.
        slot: u8,
        /// The slot's static type.
        expected: SlotType,
        /// The value's type.
        actual: SlotType,
    },
    /// A staged word sits outside the range its operation serves: a code
    /// point outside the Unicode scalar range, a list element outside a
    /// byte's range, a text offset past the text's bytes or inside a
    /// multi-byte code point. The checker holds source programs to every
    /// one of these ranges, so only a hand-assembled frame reaches the
    /// refusal.
    OutOfRange {
        /// The offending slot index.
        slot: u8,
        /// The refused word.
        given: i64,
        /// The range the word missed.
        range: MissedRange,
    },
    /// A union's staged member span held neither member's word layout: the
    /// span must hold one member's payload word beside the other's, in
    /// either order, and the staged pair admits no member. The checker
    /// stages every source program's span in the members' own shapes, so
    /// only a hand-assembled frame reaches the refusal; the report names
    /// the span's contract — the union and its members — never one
    /// slot's required kind (the wildcard kind would admit every word
    /// and answer nothing).
    UnionSpanShape {
        /// The staged span's first slot.
        slot: u8,
        /// The union whose member layouts the span must stage.
        union: StagedUnion,
        /// The word kinds the span's words staged.
        staged: [SlotType; 2],
    },
    /// A runtime-evidence dispatch read the dead sentinel: the entering
    /// site staged no chain for a demand whose variable its branch never
    /// mentions, so the code reading it ran under a narrowing that
    /// branch cannot satisfy — reachable only through a checker gap,
    /// never a silent wrong call.
    DeadEvidenceChain {
        /// The frame slot holding the sentinel word.
        slot: u8,
    },
    /// A uop addressed a slot outside its function's frame.
    SlotOutOfRange {
        /// The addressed slot index.
        slot: u8,
        /// The function's slot count.
        frame_slots: usize,
    },
    /// The ABI's own call-site layout check rejected the call pair.
    CallLayout(SlideError),
    /// Control left the function's code stream.
    InvalidPc {
        /// The offending instruction index.
        pc: u32,
        /// The function's instruction count.
        code_len: u32,
    },
    /// `FUNCF`'s slot count disagrees with the function's layout.
    FrameSlotsMismatch {
        /// The `FUNCF` operand.
        funcef: u16,
        /// The layout's slot count.
        layout: usize,
    },
    /// The entry descriptor's word 0 disagrees with the function table index.
    /// Debug-only integrity tripwire: release builds drop the compare.
    EntryWordMismatch {
        /// The descriptor's word 0.
        resolved: usize,
        /// The function's table index.
        expected: usize,
    },
    /// A pool index is out of range for the current module version's pool.
    /// Install proves every pool operand's index (module.rs's body
    /// validation refuses the module there), so no dispatch path raises
    /// this; the variant stays the trap a future seam would name.
    PoolIndex {
        /// The offending pool index.
        kidx: u16,
    },
    /// A pool entry was loaded by an opcode of the wrong kind. Install
    /// proves every pool operand's kind, so the dispatch arms raise this
    /// only as the corrupted-pool tripwire.
    PoolKind {
        /// The offending pool index.
        kidx: u16,
        /// The kind the opcode requires.
        expected: ConstKind,
        /// The kind the entry holds.
        found: ConstKind,
    },
    /// A CALLG evidence word names no builtin instance. Lowering only
    /// mints known instance ids, so this names a corrupted stream.
    UnknownInstance {
        /// The staged evidence word.
        evidence: i64,
    },
    /// A body word does not decode: the stream is not canonical. Load
    /// rejects these, so this is defensive.
    BadEncoding {
        /// The instruction index of the word.
        pc: u32,
        /// Why the word does not decode.
        cause: DecodeError,
    },
    /// A frame base or slot holds a value word where the metadata word must
    /// be (or vice versa): hand-assembled code corrupted the layout.
    MetaWordCorrupt {
        /// The frame base whose metadata word is wrong.
        fp: usize,
    },
    /// A Ref word named no object (out of range, or the object is not the
    /// required kind — a non-string read as a string, a non-list read as
    /// a list): hand-assembled code or a host argument carried a bogus
    /// reference.
    UnknownObject {
        /// The bogus object-table index.
        obj: u32,
    },
    /// A staged hook-fact stamp does not decode: the index, window, or
    /// guard band the stamp's tag promises is missing or holds the wrong
    /// word kind. Lowered code mints stamps only in the shape the doors
    /// decode, so this names hand-assembled code or a stale stamp — no
    /// object id exists to name.
    MalformedHookStamp,
    /// A result span (RETSPAN's, or a fallible native's tag+payload
    /// span) is wider than the caller's outgoing-argument area, so the
    /// caller could never receive it whole.
    RetSpanTooWide {
        /// The span's word count.
        span: u16,
        /// The caller's outgoing-argument slot count.
        caller_area: u16,
    },
    /// A list's per-element stride contract broke: an append staged an
    /// element span whose width disagrees with the non-empty list's
    /// stride (or a one-word-element native met a wider list). Lowered
    /// code cannot trip this — the checker holds one element type per
    /// list value — so it names hand-assembled code or a host argument.
    ElementStride {
        /// The list object's table id.
        obj: u32,
        /// The list's own stride.
        stride: usize,
        /// The width the call staged.
        given: usize,
    },
    /// CAPTURE_STORE addressed a word past a closure object's capture
    /// block. Lowered code cannot trip this — the lowerer derives the
    /// index from the capture list it lowered the block with — so it
    /// names hand-assembled code.
    CaptureIndex {
        /// The closure object's table id.
        obj: u32,
        /// The addressed capture index.
        idx: usize,
    },
    /// A map store staged a fresh row under a reference word foreign to
    /// the map's heap: the content probe reads a stored key's payload on
    /// the map's own store and ids are per-store, so the row would be
    /// storable yet unfindable by any content probe — the store refuses
    /// before any count moves. A content-equal foreign probe still
    /// overwrites an existing row (the stored key never changes), and
    /// foreign value words stay storable.
    ForeignMapKey {
        /// The map object's table id.
        obj: u32,
        /// The refused key word.
        key: RefId,
    },
    /// A shared-count owning container refused the copy its read or
    /// mutation needs: the held value carries a deinit claim, and the
    /// copy would duplicate the hook fact beside the original's — one
    /// death firing the hook twice. The honest shapes move the
    /// container (the take at its last use) instead of copying through
    /// a shared holder; the static layer cannot prove the runtime
    /// count, so the door traps loud naming the container.
    ClaimCopy {
        /// The container object's table id.
        obj: u32,
    },
    /// An indexed mutation (an element store, a removal, an insertion)
    /// named an index outside the list's live element range: the
    /// checked reads answer the `none` member because the caller can
    /// extract a miss, but a mutating member and an assignment place
    /// keep no extractable miss channel — the place must resolve or
    /// halt, so the out-of-range index traps loud naming it.
    ListIndex {
        /// The list object's table id.
        obj: u32,
        /// The rejected index.
        index: i64,
        /// The list's live element count.
        len: usize,
    },
    /// An arena concatenation or its packed handle hit a field limit: a
    /// slice at or past the 24-bit length field, an offset at it, or a
    /// chunk index at the 16-bit field. Lowered code traps at the
    /// allocation boundary; hand-assembled code at the packing.
    ArenaExhausted {
        /// The field that filled.
        field: ArenaPackError,
    },
    /// An arena word reached a count-bearing site - a reference-count
    /// op's operand, a counted argument read, or a native's reference
    /// argument. The placement proof keeps every designated temporary
    /// away from each site, so lowered code never trips it; hand-assembled
    /// code does, and the trap is the misclassification tripwire.
    ArenaHandoff {
        /// The slot the word came from.
        slot: u8,
    },
    /// A hand-packed arena handle or ARENA_RESTORE cursor named memory its
    /// arena cannot serve or rewind to: a chunk index past the arena's
    /// growth, or a range or rewind target below an already-restored
    /// position. The arena names the misuse class itself.
    ArenaHandle {
        /// The arena's own misuse class.
        class: ds_rt::ArenaMisuse,
    },
    /// String content reached a text operation as invalid UTF-8.
    /// Unreachable from lowered code (every string source is UTF-8 by
    /// construction); the name keeps a corrupted range a structured
    /// refusal instead of an unchecked conversion.
    Utf8Content,
    /// The bare trap primitive's deliberate trap: a `die` spelling's message-bearing abort. The
    /// engine reports nothing itself — what the trap prints and which exit code
    /// follows is the host's own policy.
    Die {
        /// The message the spelling staged.
        message: String,
    },
    /// The `exit(code)` deliberate process status: like `Die`, the engine
    /// decides nothing — the code rides the trap out and the host's
    /// exit-code policy applies above it. A negative status traps at
    /// the seam and a wider one wraps to its low
    /// byte, so the carried word is always the portable 0..=255
    /// status.
    Exit {
        /// The requested process status.
        code: i64,
    },
    /// A print/println write failed at the output sink.
    OutputWrite {
        /// The class of the underlying io failure.
        kind: std::io::ErrorKind,
    },
    /// A reentrancy-sensitive door refused: a Rust-side drive loop (a
    /// hosted native call's lambda, a teardown hook's pass) cannot
    /// suspend, and the door's outcome would leave the frame chain it
    /// stands on parked or dead. The [`ReentrancyDoor`] payload names
    /// the door, so the report reads the real cause, never one gate's
    /// story for all of them; the frames stay for [`Vm::backtrace`].
    ReentrancyRefused {
        /// The door whose refusal this is.
        door: ReentrancyDoor,
    },
    /// The IO scheduler found nothing runnable and nothing waiting: every fiber is parked
    /// on a wait that no reactor interest and no deadline can answer.
    /// A net wait always registers one or the other, so for those this
    /// names a scheduler bug; a channel wait registers neither (the
    /// waking peer is a fiber, and none can run), so a program whose
    /// every fiber sits parked on a channel no live fiber can serve
    /// deadlocks here by design — the honest degenerate: no sender, no
    /// answer.
    SchedulerDeadlock,
    /// `chan_new(cap)` with a negative bound: zero is the rendezvous bound — the buffer
    /// holds nothing and every hand-off pairs a parked sender's staged
    /// span with a receiving fiber — so only a bound below zero names
    /// no buffer and no rendezvous.
    ChanCapacity {
        /// The refused bound.
        cap: i64,
    },
    /// A send onto a closed channel: `chan_close` is the channel's
    /// terminal fact — recv drains then answers `none`, and a send
    /// after it names a sender the close's own discipline let race
    /// past the stop. The staged payload's hook fact fires at the
    /// refusal, so no element strands.
    ChanClosed,
    /// An arena handle named no live element (the read-side aliasing
    /// container): the copy carried a retired slot's generation, an
    /// index the arena never held, or a reused slot's old one — the
    /// deterministic trap the removal makes of every handle copy taken
    /// before it. Lowered code reaches it plainly (a handle is a copyable
    /// int-backed scalar), so unlike most traps this is source-reachable
    /// by honest programs.
    DanglingArenaHandle {
        /// The handle's slot index half.
        index: u32,
        /// The handle's generation half, the one the check refused.
        generation: u32,
    },
    /// A checked reference names no live element: the arena id was reused by
    /// a later arena object, or the element's slot moved past the remembered
    /// generation. Source-reachable by honest programs (a reference is a
    /// copyable value that outlives its element), so the trap is
    /// deterministic on every run and never a stale read.
    StaleReference {
        /// The reference's backing arena object id.
        arena: u32,
        /// The reference's slot index.
        slot: u32,
        /// The arena object's identity mint the reference remembered.
        mint: u32,
        /// The slot's generation the reference remembered.
        generation: u32,
        /// Which half of the check refused.
        cause: StaleReferenceCause,
    },
    /// The store's arena identity mint saturated: this fiber minted the
    /// full identity space, and the next arena construction would wrap
    /// into an identity a live arena already carries — the reuse the
    /// deref's mint check leans on never happening — so the
    /// construction refuses and every minted identity stays unique.
    ArenaMintExhausted,
    /// `cancel(payload)`: the fiber's own deliberate failure. The
    /// payload is the error value's whole word span — word 0 the
    /// failing member's tag, the rest its payload words in declaration
    /// order (the native channel's flat span shape); the trap never
    /// resumes — the trap path ledgers the outcome into the fiber's
    /// nursery and raises the cancel flag, and the boundary seam unions
    /// the payload out at the nursery's join.
    NurseryCancelled {
        /// The failing value's word span: the member tag plus its
        /// payload words.
        payload: Vec<Value>,
    },
    /// A nursery boundary's first-failure payload sits outside the
    /// caller's return-union containment set, so the join refuses to
    /// union it out; the payload rides for the trap report.
    NurseryUncontained {
        /// The payload span the boundary refused.
        payload: Vec<Value>,
    },
    /// A fork-join combinator at a tail dispatch
    /// site (CALLTG): the tail call returns the reused frame at the
    /// call, but the join's answer arrives through the drive's delivery
    /// onto a parked site — the fork combinators need the CALLG site,
    /// and hand-assembled code traps here instead.
    TailForkJoin,
    /// A budgeted drive ([`Vm::run_with_budget`]) consumed its whole
    /// step budget: a compile-time evaluation whose body never
    /// terminates while its stack stays flat (a loop forgetting its
    /// decrement). The unbounded drives never raise it.
    OutOfFuel,
    /// A budgeted drive ([`Vm::run_with_budget`]) materialized past its
    /// object-heap word cap: a compile-time evaluation whose body
    /// allocates payloads without bound (a list grown every iteration, a
    /// string doubled by concatenation) while its stack stays flat. The
    /// unbounded drives never raise it.
    OutOfHeap {
        /// The payload words the drive materialized past its entry, one
        /// per `Value` the store's payloads hold.
        words: u64,
        /// The drive's word cap.
        cap: u64,
    },
    /// The host's shutdown event cut the drive: the host's own registered interest — the CLI's
    /// signalfd — woke the reactor, every parked fiber answered the
    /// cancel sentinel at its resume-shaped point with its deinit
    /// hooks fired, and the drive hands control back. The engine
    /// decides nothing here: no message, no exit code — the host that
    /// installed the interest owns the status it answers, per the die
    /// split.
    Shutdown,
    /// The host's interrupt event cut the drive: the flag a host arms
    /// ([`Vm::set_interrupt_flag`]) stood at the running fiber's next
    /// quanta edge, so the drive ends like any other trap — the frames
    /// stay kept for [`Vm::backtrace`], the partial run's deinit hooks
    /// fire exactly once at the host's release door, and the fiber is
    /// not resumable where it stands. The engine decides nothing here
    /// and latches nothing: no message, no exit code, no shutdown, and
    /// no nursery flag moves — the host that armed the flag owns the
    /// answer (a REPL rolls the submission's frame back and re-parks, a
    /// batch cuts).
    Interrupt,
    /// A REPL entry met the root fiber in the wrong session state:
    /// [`Vm::repl_start`](crate::repl::Vm::repl_start) needs an empty
    /// root, `repl_resume` and `repl_drop_binding` a parked one. The
    /// refusal is the state itself, never a callable, so the trap names
    /// the entry the host chose.
    ReplState {
        /// The entry the session state refused.
        entry: crate::repl::ReplEntry,
    },
    /// An owning container's construction routed through the parked
    /// drive form: the walk router's context store is the scratch, so
    /// the construction span's cross-heap ops would strand there while
    /// the drain probes the owner's pool slot, and the fresh container
    /// would adopt a foreign word's edge without ever taking its count.
    /// A parked fiber's construction swaps its store into the context
    /// first, so this names an engine-side caller bug, never a source
    /// program.
    ParkedConstruction,
}
