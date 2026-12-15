//! The VM-side heap object store: the objects raw `Ref` words name.
//!
//! Identity is the id table: a `Value::Ref` word's id part is an index
//! into `table`, and every live entry names one counted block of the ds-rt heap —
//! header plus payload in one allocation, the `repr(C)` layout a later JIT
//! can inline. The count lives in the block header, RCINC/RCDEC route
//! through ds-rt's rc surface, and a count reaching zero frees the object:
//! the id threads the table's free list (the next allocation claims it —
//! the dec-to-alloc pairing runs inside this table, so no alloc-at uop
//! exists in the ISA) while the block's memory pools in ds-rt's
//! size-class freelist (LIFO, depth-capped) for the next compatible
//! allocation, the `alloc_at` pattern. Free order is deterministic: drops
//! happen in program order, and both free lists are
//! last-freed-first-reused.
//!
//! A list is one object with its element words inline; see `[Object::List]`. The element words are
//! plain [`Value`]s, so one kind serves every element type. Ownership of `Ref` elements is exact:
//! storing one into a list (the `list_push` construction append, the
//! `list_concat` shared-element copies, the `list_get` checked read-out)
//! acquires a count, and freeing a list drops one count per `Ref`
//! element it holds. Producer natives that build lists of fresh objects
//! (`split`, `fs_list`) store without acquiring — the fresh object's
//! birth count is the list's. String interning acquires too: a `KSTR`
//! load claims a count of the interned object, and a dying interned
//! string removes its intern entry so the next load of the same content
//! reborns a fresh object. A `KSTR_BORROW` load claims no count: the
//! intern map pins its canonical copy for the store's life (see
//! [`Objects::intern_borrow`]), so the borrowed word outlives every
//! count churn around it.
//!
//! The store drives each block's count lifecycle through ds-rt's split
//! dec: a unique death observed at `rc_dec_count` runs the store's death
//! work first (unbind the intern entry, extract the owned `Ref` words,
//! thread the id) and owes exactly one `rc_dispose`, which drops the
//! payload's Rust memory and pools the block. The death cascade runs on
//! an explicit work stack — a composite's owned counts drop in a loop
//! instead of native recursion, so a deeply nested structure dies in
//! bounded stack (the heap bounds the stack, and the free order stays
//! the recursive depth-first one: each owner's children fully before
//! the next sibling).
//!
//! Counts are non-atomic: one `Objects` store belongs to one fiber on
//! one thread. Words self-describe their owner, so a store can
//! hold a foreign word — a list on one heap owning a count on another —
//! and the count mutations that reach past the store's own heap are
//! the bracketed delivery classes plus the death cascade, which route
//! through the pending-foreign queue: the store queues the cross-heap
//! inc/dec and the routing face (the `Heaps` router over the pool)
//! route through the pending-foreign queue: the store queues the cross-heap
//! inc/dec and the routing face (the `Heaps` router over the pool) drains
//! it, so no `Objects` method reaches another store. The `diag` feature
//! arms ds-rt's balance tripwires (rc underflow/overflow asserts) and the
//! borrow-at-death check: the native-call staging seam stages each `Ref`
//! argument's word onto the owning store's borrow row and the window's
//! flush removes it, so a firing funnel assert is a dangling borrow (a
//! body freed a word its staging still borrows), a firing tripwire a
//! balance bug.

use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    fmt,
    hash::{BuildHasherDefault, Hasher},
    ptr::NonNull,
};

use ds_rt::{Heap, RcHeader, Reference, drop_deinit};

use crate::{
    claims::ClaimTable,
    fiber::{Fiber, FiberId},
    loader::StagedSite,
    module::VersionIdx,
    value::{FuncRef, RefId, Value},
    vm::{StaleReferenceCause, Trap},
};

mod arena;
mod cell;
mod chan;
mod headers;
mod heaps;
mod hooks;
mod intern;
mod list;
mod map;
mod rc;
mod reads;
mod scratch;
mod stage;
mod table;
mod text;

#[cfg(test)]
mod cycle_tests;
#[cfg(all(test, feature = "diag"))]
mod diag_tests;
#[cfg(test)]
mod tests;

pub(crate) use arena::*;
pub(crate) use cell::*;
pub(crate) use chan::*;
pub(crate) use headers::*;
pub use heaps::*;
pub(crate) use hooks::*;
use intern::*;
use list::*;
use map::*;
pub use reads::*;
pub(crate) use scratch::CollectedSet;
use scratch::*;
pub(crate) use stage::*;
pub(crate) use table::*;

impl Objects {
    /// Queues one fact-carrying element's fire on the store-level queue:
    /// the span's words stay live (the fire owns their `Ref` counts, held
    /// back from the plain release), the dispatch boundary's drain fires
    /// the hook under a hosted drive and releases them after it returns.
    fn queue_element_fire(&mut self, hook: ChanHook, words: &[Value]) {
        self.note_fire();
        stage_fire(&mut self.fires, hook, words.to_vec(), None);
    }

    /// The rows an element store must leave behind: an empty row vector
    /// pads back to the element count at the first fact-carrying store
    /// (the channel buffer's hooks rule), the incoming row arms at its
    /// element index.
    fn arm_row(hooks: &mut Vec<Option<ChanHook>>, count: usize, at: usize, hook: Option<ChanHook>) {
        if hook.is_none() && hooks.is_empty() {
            return;
        }
        hooks.resize_with(count, || None);
        hooks[at] = hook;
    }

    /// The `Ref` words of object `id`'s payload: the owned-edge words whose
    /// counts the object holds — a list's elements, a closure's captures, a
    /// map's key and value words, a cell's held span, a chan's buffered
    /// words, an arena container's live slots — and an empty span for the
    /// wordless kinds (a string, a bytes payload). A parked sender's staged
    /// span stays the parked frame's own words (the chan holds no count on
    /// it), so it is not an edge here, exactly the death cascade's buffer
    /// alone. The eligibility gate's worker-locality walk reads it as a
    /// pure borrow: no count moves, nothing queues. `None` names no live
    /// object (a free or absent id).
    pub(crate) fn payload_ref_words(&self, id: u32) -> Option<Vec<Value>> {
        let words: Vec<Value> = match self.payload_of(id)? {
            Object::List(data) if data.holds_ref => data
                .elems
                .iter()
                .filter(|word| matches!(word, Value::Ref(_)))
                .copied()
                .collect(),
            Object::Closure(closure) => closure
                .captures
                .iter()
                .filter(|word| matches!(word, Value::Ref(_)))
                .copied()
                .collect(),
            Object::Map(data) => data
                .keys
                .iter()
                .chain(data.values.iter())
                .filter(|word| matches!(word, Value::Ref(_)))
                .copied()
                .collect(),
            Object::Cell(data) => data
                .words
                .iter()
                .filter(|word| matches!(word, Value::Ref(_)))
                .copied()
                .collect(),
            Object::Chan(data) => data
                .elems
                .iter()
                .filter(|word| matches!(word, Value::Ref(_)))
                .copied()
                .collect(),
            Object::Arena(data) => data
                .slots
                .iter()
                .filter_map(|slot| slot.words.as_ref())
                .flatten()
                .filter(|word| matches!(word, Value::Ref(_)))
                .copied()
                .collect(),
            // a wordless kind, or a list the holds-a-`Ref` fact clears
            _ => Vec::new(),
        };
        Some(words)
    }
}

/// The heap: the id table over ds-rt's counted blocks, the table's free
/// list threading freed ids, and the string intern map.
///
/// `Send` (it moves whole with its fiber under the fork-join ownership transfer) but not `Sync`:
/// the block headers and counts are confined state, sound only while exactly one thread holds the
/// store — the same contract ds-rt's `Heap` carries.
pub struct Objects {
    /// The owning fiber: the local/foreign test every count mutation on
    /// a stored word runs against (the pool index is the word's owner
    /// axis, stable across slot reuse).
    owner: FiberId,
    interned: InternMap,
    table: Vec<Slot>,
    heap: Heap,
    free_head: Option<u32>,
    live: usize,
    /// The payload words every allocation and payload growth has charged
    /// since the store's birth: one per `Value` a payload holds, a
    /// string's or a bytes payload's bytes at one word per `Value`
    /// rounded up. A free credits nothing back, so the count bounds the
    /// store's live payload from above — a capped drive reads it whole
    /// instead of walking the table.
    materialized: u64,
    /// The next arena identity mint this store hands out, monotone and
    /// saturating: the object id space reuses ids, the mint never does —
    /// the saturated word (every identity minted) refuses the next arena
    /// allocation instead of wrapping into a live identity.
    arena_mint: u32,
    pending: VecDeque<ForeignOp>,
    scratch: DeathScratch,
    /// The channel element deaths the cascade observed: their hooks fire
    /// under a hosted drive (the cascade has none), each fire releasing
    /// its held edge counts after the hook returns.
    fires: Vec<ChanFire>,
    /// The queued-fire stamp the pages' fires doors test: bumped at every
    /// queued fire (the cascade's stages, the VM's own queues), cleared
    /// at every drain. A nonzero word names a boundary drain worth
    /// running; a stale nonzero word costs one no-op drain — a missed
    /// bump would defer a hook's fire past its boundary, the divergence
    /// the stamp exists to close. The field's address is the context's
    /// stamp face, the doors' one tested word, so it reads `pub(crate)`.
    pub(crate) fires_stamp: u64,
    /// The buffered cycle candidates: eligible-kind ids a nonzero dec
    /// flagged, at most one entry per live object (the header's bit 0
    /// dedups). Drained whole by every collection pass.
    candidates: Vec<u32>,
    /// The allocation-side gate, one word for the whole per-allocation
    /// cost: zero means the collector is off or the buffer is empty —
    /// the state every allocation of a cycle-free program loads, tests,
    /// and skips — and nonzero counts allocations since the buffer's
    /// first registration, the pass's cadence gate.
    cycle_gate: u32,
    /// Whether the store runs the cycle collector (the host's opt-out,
    /// default on; a pin harness turns it off for deterministic counts).
    collect_cycles: bool,
    /// The collector's reused work buffers.
    cycle: CycleScratch,
    /// The element spans dying objects hand back, reused by the next
    /// builder of the same capacity class.
    spans: SpanPool,
    /// The `Ref` words staged under open native-call borrow windows: the
    /// diag borrow witness's rows. A staged word holds its frame's claim
    /// through its window, so a death of one inside the window is a
    /// dangling borrow - the death funnel asserts before cascading. Rows
    /// ride the owning store (a foreign staged word's row its own store),
    /// so every dec path meets the witness however the router is built.
    #[cfg(feature = "diag")]
    borrows: Vec<RefId>,
}

// SAFETY: the store's raw pointers (the table's block headers, the death
// scratch) point into the `Heap` that moves with the store, and the
// fork-join pool transfers the whole fiber — store, heap, and ledger —
// exclusively: the host pool slot is vacated for the drive's duration,
// so no second thread can reach the store while it is away.
unsafe impl Send for Objects {}

impl fmt::Debug for Objects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Objects")
            .field("live", &self.live)
            .finish_non_exhaustive()
    }
}

impl Drop for Objects {
    /// The store dies whole: every live block disposes exactly once (its
    /// payload's Rust memory drops, the block pools or releases), with no
    /// count moves — sibling blocks are dying in the same walk, so owned
    /// words owe nothing.
    fn drop(&mut self) {
        for slot in &mut self.table {
            if let Slot::Live(header) = *slot {
                self.heap.rc_dispose::<Object>(header);
                *slot = Slot::Free(NO_FREE);
            }
        }
    }
}
