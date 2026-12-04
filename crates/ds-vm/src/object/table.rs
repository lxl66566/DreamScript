//! The id table's entries and the cross-heap count queue: a live id names its ds-rt block, a freed
//! id threads the free list.

use super::*;

/// The free-list end sentinel: no `Free` word points past it.
pub(super) const NO_FREE: u32 = u32::MAX;

/// One id-table entry: a live id names the header of its ds-rt block
/// (the payload sits at the block's fixed payload offset, and the kind
/// lives in the payload), or a freed id threads the free list.
#[derive(Clone, Copy, Debug)]
pub(super) enum Slot {
    Live(NonNull<RcHeader>),
    Free(u32),
}

/// One cross-heap count operation the store cannot apply itself: the
/// word names another fiber's heap, so the store queues it and the
/// routing face drains it (the order within one cascade is preserved,
/// FIFO).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ForeignOp {
    /// Acquire one count on the owning heap.
    Inc(RefId),
    /// Release one count on the owning heap.
    Dec(RefId),
}
