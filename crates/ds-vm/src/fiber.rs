//! Fibers as interpreter data: the VM pool, per-fiber segments, and
//! the switching vocabulary. A fiber is not an OS thread — the pool is
//! single-threaded, spawn allocates a pool entry with a fresh segment, and
//! a switch swaps segment, call-chain, and heap-store ownership between
//! the running fiber's pool slot and the VM's execution context: three
//! buffer swaps, no word or object ever copied (a constant-time switch).
//!
//! # Segments: one flat block per fiber
//!
//! A fiber's value-stack segment is one flat word buffer behind a
//! logical-length cursor. Growth extends the buffer — the 1Mi-word stack
//! ceiling bounds it at one 16 MiB block — and may reallocate, which no
//! live structure observes: frames, claims, and teardown all address
//! words by index (`fp` offsets), so a moved buffer is invisible outside
//! the segment. This mirrors the runtime's per-fiber arenas: arena marks
//! are per-fiber and fiber switching needs no arena action; here the
//! segment is per-fiber and switching needs no segment action beyond the
//! ownership swap.
//!
//! Truncation (a frame pop) only moves the length cursor; the allocation
//! stays, so a parked fiber keeps its high-water footprint and spawn
//! reuse re-grows into the kept block. Reclamation is pool-slot reuse:
//! a fresh run's root frame starts from a freed buffer.
//!
//! # Resume points and resumers
//!
//! A parked fiber records where to continue (its module version, function,
//! and the instruction after the call that parked it) plus the fiber (or
//! the host) that resumed it. The switching mechanics — park, enter,
//! complete — live in the dispatcher (`crate::vm`); this module is the data
//! representation and the per-fiber TCO/stack-limit accounting surface.

use std::collections::VecDeque;

use ds_abi::CodePc;
use ds_rt::Arena;

use crate::{module::VersionIdx, nursery::NurseryId, object::Objects, value::Word, vm::CallInfo};

/// A fiber's identity in the VM pool. Index 0 is reserved for the root
/// fiber a [`crate::Vm::run`] entry drives ([`FIBER_ROOT`]); spawns take
/// the slots above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FiberId(pub u32);

/// The root fiber: the entry function a `run` call drives. Its resumer is
/// always the host.
pub const FIBER_ROOT: FiberId = FiberId(0);

impl FiberId {
    /// The pool index this id names.
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// Where a fiber stands in the switch lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiberState {
    /// Spawned, never entered: its resume point is its entry function.
    Ready,
    /// Executing; only one fiber at a time holds this state.
    Running,
    /// Parked at a control call (`fiber_resume`, the nursery joins, the
    /// splice's park): its resume point is the instruction after that
    /// call, and a resume delivers its payload word onto the call site's
    /// overlay.
    Suspended,
    /// Parked by the host's suspension request at a taken backward branch:
    /// its resume point is the branch instruction itself, and a resume
    /// re-takes the branch with the frame frozen in between, so the
    /// branch decides the same; no call site stands, so a resume drops
    /// its payload instead of writing an overlay word.
    Preempted,
    /// Parked on a world op: the op
    /// would block, so the fiber parks with a resume point shaped like
    /// `Suspended`'s (after the op for a plain call, the pending
    /// return's continuation for a tail call), but only the scheduler
    /// wakes it — the readiness (or the wait's deadline) completes the
    /// op, stages the answer, and moves the fiber back to `Suspended`
    /// on the run queue. Not resumable by the ordinary drive
    /// discipline: a nursery's cancel cut takes it through
    /// deregistration first, delivering the cancel sentinel at the
    /// resume-shaped point.
    WorldParked,
    /// Ran to completion (entry-frame RET or HALT); its pool slot is
    /// spawn-reusable.
    Dead,
}

/// Where a parked fiber continues: the version-table row of the module
/// version it was executing, the function, and the instruction after the
/// call that parked it. The row costs no count and the table pins it while
/// the fiber's resume point stands.
#[derive(Debug)]
pub(crate) struct ResumePoint {
    pub(crate) version: VersionIdx,
    pub(crate) func: u32,
    pub(crate) pc: CodePc,
    /// The position a trap that strands this park reports at: the call
    /// site that parked for a world or channel park (the pending return
    /// site for a tail park in a caller's context), the parked pc
    /// itself for the preempts and suspensions whose resume is the
    /// position. The trap report reads it alone — no execution does.
    pub(crate) park: CodePc,
}

/// One pooled fiber: its value-stack segment, its call chain, its heap
/// object store, and its switch state. While the fiber runs, segment,
/// call chain, and store live in the VM's execution context and the slot
/// holds scratch; every other time they live here.
#[derive(Debug)]
pub(crate) struct Fiber {
    /// The fiber's value-stack segment (one flat word block).
    pub(crate) segment: Segment,
    /// The fiber's frame arena: the bytes behind its designated
    /// concatenation temporaries. It lives in the pool slot and never
    /// swaps into the drive context (only the running fiber's own ops
    /// touch it; a death door is the only cross-fiber access), so a
    /// fiber switch performs no arena action.
    pub(crate) arena: Arena,
    /// The fiber's heap object store: the id table, the free list, the
    /// intern map, and ds-rt's block pools — one store per fiber, so a
    /// block and its count are only ever touched by the thread driving
    /// that fiber. The slot's store persists across pool reuse: a
    /// foreign-held object outlives its dead owner, and the next spawn
    /// continues the id space.
    pub(crate) objects: Objects,
    /// The fiber's frame chain (the running fiber's is swapped into the VM).
    pub(crate) callinfo: Vec<CallInfo>,
    /// High-water mark of this fiber's segment, the per-fiber TCO criterion.
    pub(crate) max_len: usize,
    /// Where a Ready/Suspended fiber continues.
    pub(crate) resume: Option<ResumePoint>,
    /// Lifecycle state.
    pub(crate) state: FiberState,
    /// The fiber that resumed this one; `None` = the host.
    pub(crate) resumer: Option<FiberId>,
    /// The nursery this fiber was spawned into (the child-of link);
    /// `None` = the root fiber or a detached spawn (no live root nursery —
    /// the host is the supervisor).
    pub(crate) nursery: Option<NurseryId>,
    /// The timeout race this fiber waits on as its owner, `None` when it
    /// stands in none. Every reader validates the id against the slot
    /// (open, a race, this owner), so a value left behind by an ended
    /// race names nothing.
    pub(crate) race: Option<NurseryId>,
    /// The fiber's private error-trace ring: the failing frame's
    /// position per `?` error leg the fiber took, innermost first,
    /// bounded (the oldest hop drops past the cap). Nothing an error
    /// value carries — the trace is the trap layer's diagnostic alone.
    pub(crate) err_ring: VecDeque<ErrHop>,
    /// The fiber's first dispatch is still pending: the entry seam's one
    /// dispatch consult rides it, since a back edge may legally target
    /// pc 0 of the entry frame. The entry push arms it, the first
    /// dispatch consumes it, and a compiled entry's ride-end park re-arms
    /// it (the resume restarts the body whole).
    pub(crate) first_dispatch: bool,
    /// The capture width the spawn staged past the entry frame's
    /// parameters (zero for a plain entry): the entry seam's staged-word
    /// count past the parameters, the same words the interpreted body
    /// reads from its leading local slots.
    pub(crate) entry_captures: usize,
}

/// One recorded error-leg hop: the frame's module version, function
/// index, and the propagation mark's pc. The renderer resolves source
/// only through the version's span table, so the hop itself names no
/// source.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ErrHop {
    pub(crate) version: VersionIdx,
    pub(crate) func: u32,
    pub(crate) pc: u32,
}

/// The error-trace ring's hop cap: past it, the oldest hop drops — the
/// trace stays a bounded window over the deepest propagation chain.
pub(crate) const ERR_RING_CAP: usize = 64;

impl Fiber {
    /// An empty fiber: no segment, no frames, nothing resumable. The pool's
    /// root slot starts here and every spawn overwrites its slot wholesale
    /// (a reused slot keeps its allocation and its store — the objects
    /// stay).
    pub(crate) fn empty(id: FiberId) -> Self {
        Self {
            segment: Segment::new(),
            arena: Arena::new(),
            callinfo: Vec::new(),
            objects: Objects::new(id),
            max_len: 0,
            resume: None,
            state: FiberState::Ready,
            resumer: None,
            nursery: None,
            race: None,
            err_ring: VecDeque::new(),
            first_dispatch: false,
            entry_captures: 0,
        }
    }

    /// Whether a switch may enter this fiber: never started or parked
    /// with a continuation to enter. A trapped fiber (left `Running`
    /// with no resume point when its drive ended in a `Trap`) and a dead
    /// one answer false.
    pub(crate) fn resumable(&self) -> bool {
        matches!(
            self.state,
            FiberState::Ready | FiberState::Suspended | FiberState::Preempted
        ) && self.resume.is_some()
    }
}

/// A per-fiber value-stack segment: one flat word buffer behind a
/// logical-length cursor. Growth extends the buffer and may reallocate,
/// which no live structure observes — every read is index-based, so a
/// moved buffer is invisible outside the segment. A slot access is one
/// index and one bounds check.
#[derive(Debug)]
pub(crate) struct Segment {
    words: Vec<Word>,
    len: usize,
}

impl Segment {
    /// An empty segment; the first growth allocates the block.
    pub(crate) fn new() -> Self {
        Self {
            words: Vec::new(),
            len: 0,
        }
    }

    /// Logical word count.
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Grows to `new_len`, extending the buffer with the inert zero word.
    /// Never shrinks; the extension keeps every existing word's value.
    #[inline]
    pub(crate) fn grow_to(&mut self, new_len: usize) {
        if self.words.len() < new_len {
            self.words
                .resize(new_len, Word::Slot(crate::value::Value::I64(0)));
        }
        self.len = new_len;
    }

    /// Appends one word.
    pub(crate) fn push(&mut self, word: Word) {
        let at = self.len;
        self.grow_to(at + 1);
        self[at] = word;
    }

    /// Drops the words past `new_len` (a frame pop). The allocation stays:
    /// parked fibers keep their footprint; only pool reuse or
    /// [`Segment::clear`] frees it.
    pub(crate) fn truncate(&mut self, new_len: usize) {
        self.len = self.len.min(new_len);
    }

    /// Frees the buffer (a fresh run's root frame starts from nothing).
    pub(crate) fn clear(&mut self) {
        self.words = Vec::new();
        self.len = 0;
    }

    /// Words physically allocated: the address space a stability
    /// assertion can name, including words a frame pop truncated past
    /// (the allocation is retained, so its words stay meaningful).
    pub(crate) fn capacity(&self) -> usize {
        self.words.len()
    }

    /// The address of word `i`, for stability assertions across switch
    /// round-trips; a growth may reallocate and move the buffer.
    pub(crate) fn word_addr(&self, i: usize) -> usize {
        (&raw const self[i]) as usize
    }

    /// The word at `i` when the logical segment covers it: the teardown
    /// pass reads dying frames' words this way, and a frame region past
    /// the current length (never written, or truncated away) answers
    /// `None` instead of indexing past the cursor.
    pub(crate) fn get(&self, i: usize) -> Option<&Word> {
        (i < self.len()).then(|| &self[i])
    }
}

impl std::ops::Index<usize> for Segment {
    type Output = Word;

    fn index(&self, i: usize) -> &Word {
        &self.words[i]
    }
}

impl std::ops::IndexMut<usize> for Segment {
    fn index_mut(&mut self, i: usize) -> &mut Word {
        &mut self.words[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(i: usize) -> Word {
        Word::Slot(crate::value::Value::I64(
            i64::try_from(i).expect("test index fits"),
        ))
    }

    #[test]
    fn growth_extends_the_flat_block_and_keeps_words() {
        let mut seg = Segment::new();
        seg.grow_to(10);
        assert_eq!(seg.capacity(), 10);
        seg[3] = word(3);
        // grow past the first allocation: the buffer may move, the words
        // survive
        seg.grow_to(600);
        assert_eq!(seg[3], word(3), "the word survives the growth realloc");
        seg[301] = word(301);
        assert_eq!(seg[301], word(301), "any index addresses the flat block");
    }

    #[test]
    fn a_frame_span_crosses_any_index_boundary() {
        let mut seg = Segment::new();
        seg.grow_to(512);
        // write a frame-sized span across the 256-word line and read it back
        for i in 254..258 {
            seg[i] = word(i);
        }
        for i in 254..258 {
            assert_eq!(seg[i], word(i));
        }
    }

    #[test]
    fn truncate_keeps_the_allocation_and_regrow_reuses_it() {
        let mut seg = Segment::new();
        seg.grow_to(512);
        let words = seg.capacity();
        seg[7] = word(7);
        seg.truncate(4);
        assert_eq!(seg.len(), 4);
        assert_eq!(seg.capacity(), words, "a pop frees no allocation");
        seg.grow_to(512);
        assert_eq!(
            seg.capacity(),
            words,
            "regrow within capacity appends nothing"
        );
        assert_eq!(seg[7], word(7), "the retained block answers stale words");
        seg.clear();
        assert_eq!(seg.capacity(), 0);
        assert_eq!(seg.len(), 0);
    }
}
