//! The store's reused scratch: the death cascade's buffers, the element-span pool, and the cycle
//! collector's working buffers.

use super::*;

/// The death cascade's working buffers, reused across deaths so a
/// steady-state death allocates nothing: `dying` is the depth-first work
/// stack, `zeros` one level's children, and `words` the spill buffer a
/// map's interleaved pairs drain into. A list's or a closure's element
/// vector needs no spill — it moves out of the payload whole.
#[derive(Debug, Default)]
pub(super) struct DeathScratch {
    pub(super) dying: Vec<(u32, NonNull<RcHeader>)>,
    pub(super) zeros: Vec<(u32, NonNull<RcHeader>)>,
    pub(super) words: Vec<Value>,
}

/// Element-span buffers a dying object hands back, one LIFO bucket per
/// capacity class: the store's element-side buffer free list, the twin
/// of the block pool behind the id table. A builder takes a cleared
/// buffer with room for its span and the object's death returns it after
/// the span moves out of the payload, so a steady-state build allocates
/// no element span of its own.
///
/// The classes are powers of two words, so every span a builder asks for
/// comes back at its class's capacity: a list whose element span grows a
/// word per build keeps taking the buffer its own predecessor returned,
/// and the span never leaves the pool to be mapped and unmapped.
///
/// Retention is bounded three times over — only spans of up to
/// [`SPAN_POOL_MAX_CAPACITY`] words are kept, each bucket holds at most
/// [`SPAN_POOL_PER_BUCKET`] buffers, and the pool retains at most
/// [`SPAN_POOL_MAX_RETAINED_WORDS`] words across its buckets — and the
/// pool frees whole with the store.
#[derive(Debug, Default)]
pub(super) struct SpanPool {
    pub(super) buckets: [Vec<Vec<Value>>; SPAN_POOL_CLASSES],
}

impl SpanPool {
    /// The class a span of `words` words belongs to: its capacity's power
    /// of two, `None` for an empty span or one past the widest kept
    /// class.
    pub(super) fn class_of(words: usize) -> Option<usize> {
        if words == 0 || words > SPAN_POOL_MAX_CAPACITY {
            return None;
        }
        Some(words.next_power_of_two().trailing_zeros() as usize)
    }

    /// The words a class's buffers hold.
    pub(super) fn class_capacity(class: usize) -> usize {
        1 << class
    }

    /// A cleared buffer with room for at least `words` words: the class's
    /// kept buffer, a fresh span of that class otherwise. A kept buffer
    /// answers every request of its class whole.
    pub(super) fn take(&mut self, words: usize) -> Vec<Value> {
        match Self::class_of(words) {
            Some(class) => self.buckets[class]
                .pop()
                .unwrap_or_else(|| Vec::with_capacity(Self::class_capacity(class))),
            None => Vec::with_capacity(words),
        }
    }

    /// Keeps `buffer`, the span its owner's death just moved out of the
    /// payload, for the next build of its class: a shrunk capacity is
    /// widened to the class so the buffer answers that class's requests,
    /// and a pool at either cap drops it instead. The words still in it
    /// drop here: a handed-out buffer holds no stale word.
    pub(super) fn release(&mut self, mut buffer: Vec<Value>) {
        let Some(class) = Self::class_of(buffer.capacity()) else {
            return;
        };
        let capacity = Self::class_capacity(class);
        buffer.clear();
        if buffer.capacity() < capacity {
            buffer.reserve_exact(capacity);
        }
        if self.buckets[class].len() >= SPAN_POOL_PER_BUCKET
            || self.retained_words() + capacity > SPAN_POOL_MAX_RETAINED_WORDS
        {
            return;
        }
        self.buckets[class].push(buffer);
    }

    /// The words the pool keeps across its buckets.
    pub(super) fn retained_words(&self) -> usize {
        self.buckets
            .iter()
            .enumerate()
            .map(|(class, bucket)| bucket.len() * Self::class_capacity(class))
            .sum()
    }

    /// How many buffers the pool keeps across its buckets.
    pub(super) fn len(&self) -> usize {
        self.buckets.iter().map(Vec::len).sum()
    }
}

/// The cycle collector's working buffers, reused across passes so a
/// steady-state scan allocates nothing: `scan` is the closed set S as
/// (id, shadow) pairs in DFS discovery order, sorted ascending by id once
/// the scan closes — the sort is the pass's only index, answering every
/// id lookup below by binary search with no hash anywhere — `alive_flags`
/// is the alive closure's membership riding scan's positions, `alive` the
/// closure's worklist, `work` the scan's depth-first stack (its drained
/// buffer carries the garbage set out, ascending by id), and `kids` the
/// owned-words walk buffer, cleared per member of the three walks. Every
/// buffer is cleared on a pass's way out with its capacity retained, so
/// no stale id survives into the next pass.
#[derive(Debug, Default)]
pub(super) struct CycleScratch {
    pub(super) scan: Vec<(u32, u32)>,
    pub(super) alive_flags: Vec<bool>,
    pub(super) alive: Vec<u32>,
    pub(super) work: Vec<u32>,
    pub(super) kids: Vec<RefId>,
}

/// The pass's garbage set as one lookup: the sorted scan pairs beside the
/// alive flags, so the cascade's staging asks "does this word name a
/// member this pass frees" with a binary search over the pairs — no map,
/// no per-word hash. Built only for the free phase, borrowing the pass's
/// local buffers; both slices outlive it in the scratch restore.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CollectedSet<'a> {
    scan: &'a [(u32, u32)],
    alive: &'a [bool],
}

impl<'a> CollectedSet<'a> {
    /// Assembles the lookup from the pass's sorted scan pairs and alive
    /// flags.
    pub(super) fn new(scan: &'a [(u32, u32)], alive: &'a [bool]) -> Self {
        Self { scan, alive }
    }

    /// Whether `id` names a garbage member of the pass: a scan member
    /// whose alive flag stayed clear.
    pub(crate) fn holds(&self, id: u32) -> bool {
        match self.scan.binary_search_by_key(&id, |&(key, _)| key) {
            Ok(at) => !self.alive[at],
            Err(_) => false,
        }
    }
}

/// Allocations between two collection passes, counted from the buffer's
/// first registration: the pass's cadence gate.
pub(super) const SCAN_ALLOCATIONS: u32 = 8192;

/// The candidate buffer's ceiling: a scan fires early once this many
/// registrations wait, whatever the allocation cadence.
pub(super) const MAX_CANDIDATES: usize = 1024;

/// The widest element span [`SpanPool`] keeps, in words: a closure's
/// capture block, a short list's element span, and the whole-span copies
/// the container producers build up to a list the consumer closes over.
pub(super) const SPAN_POOL_MAX_CAPACITY: usize = 16_384;

/// The pool's capacity classes, [`SPAN_POOL_MAX_CAPACITY`] included:
/// class `n`'s buffers hold `1 << n` element words.
pub(super) const SPAN_POOL_CLASSES: usize = SPAN_POOL_MAX_CAPACITY.trailing_zeros() as usize + 1;

/// Buffers kept per capacity class: the span pool's retention cap.
pub(super) const SPAN_POOL_PER_BUCKET: usize = 8;

/// Element words the pool retains across its buckets: the cap that bounds
/// a run whose spans keep growing instead of repeating.
pub(super) const SPAN_POOL_MAX_RETAINED_WORDS: usize = 1 << 16;
