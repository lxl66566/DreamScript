//! The frame metadata word and the tail-chain backtrace model.

/// A code position: instruction index within a function's body. Multiply by
/// 4 for the byte offset into the fixed-width 32-bit code stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CodePc(pub u32);

/// Index into a module's function table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FuncId(pub u32);

/// Model of the metadata word contents: return address, frame size,
/// TCO-chain state. One word group at the frame base (see the layout
/// diagram in `layout.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameMetadata {
    /// Where the caller resumes when this frame returns.
    pub return_pc: CodePc,
    /// Total physical words of this frame ([`crate::FrameLayout::frame_size`]),
    /// with the top bit the runtime arena flag: set at the frame's first
    /// arena allocation (which serves its entry mark) and cleared by the
    /// return-side close and every tail-transfer frame-size write, so the
    /// packed metadata stays one 16-byte frame word (a frame's word
    /// count is far below the flag's range). Runtime state; the word
    /// never serializes.
    pub frame_size: u32,
    /// Tail-chain state for honest backtraces under TCO.
    pub tail: TailChain,
}

impl FrameMetadata {
    /// Whether this frame allocated arena temporaries: the return-side
    /// close pops the entry mark exactly once, and a tail transfer's
    /// frame-size write clears the flag for the reused frame.
    #[must_use]
    pub fn arena_active(&self) -> bool {
        self.frame_size & ARENA_FLAG != 0
    }

    /// Marks the frame as arena-active at its first arena allocation.
    pub fn mark_arena_active(&mut self) {
        self.frame_size |= ARENA_FLAG;
    }

    /// Clears the arena flag after the entry mark popped.
    pub fn clear_arena_active(&mut self) {
        self.frame_size &= !ARENA_FLAG;
    }
}

/// The runtime arena flag rides `frame_size`'s top bit.
const ARENA_FLAG: u32 = 1 << 31;

impl FrameMetadata {
    /// CALLT metadata update: the frame is reused, so the return address is
    /// preserved (the tail call still returns to this frame's caller), the
    /// frame size becomes the callee's, and the tail chain grows by one
    /// elided logical frame.
    pub fn enter_tail_call(&mut self, callee_frame_size: u32) {
        self.frame_size = callee_frame_size;
        self.tail.record_tail_call();
    }
}

/// Per-frame TCO-chain counter: how many logical frames this physical
/// frame has elided via tail calls since the normal call that created it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TailChain {
    /// Elided-frame count. Saturates at `u32::MAX`; a saturated counter
    /// reads as "at least `u32::MAX` elided frames" — an honest lower
    /// bound, since a long-running tail loop can outgrow any fixed counter.
    pub elided: u32,
}

impl TailChain {
    /// Records one elided frame. O(1); allocates nothing: the CALLT fast
    /// path touches only this counter.
    pub fn record_tail_call(&mut self) {
        self.elided = self.elided.saturating_add(1);
    }

    /// Lazily materializes elided logical frames from the debug side chain,
    /// oldest first: each record yields one logical frame (the calling
    /// function at its call site), ending at the live frame.
    ///
    /// Recording is per-fiber and off by default; when enabled, the VM
    /// appends one [`ElisionRecord`] per elision to the frame's side chain.
    /// Frames elided while recording was off are not recoverable: a debugger
    /// renders `elided - <frames answered here>` additional unnamed elided
    /// frames, and the count alone (no records at all) is always available.
    ///
    /// A side chain holding more records than the counter names is refused
    /// whole: this answers no frames for the frame rather than guessing which
    /// end its surplus sits at, so the caller's remainder never goes negative
    /// and the count alone stays usable. The refusal is profile-independent,
    /// so the release door a gate never exercises answers what debug does.
    pub fn materialize<'a>(
        &self,
        records: &'a [ElisionRecord],
    ) -> impl Iterator<Item = (FuncId, CodePc)> + 'a {
        let records: &[ElisionRecord] =
            if records.len() as u64 > u64::from(self.elided) { &[] } else { records };
        records.iter().map(|r| (r.caller, r.call_pc))
    }
}

/// One elided logical frame, recorded on the debug side chain when
/// per-fiber debug recording is enabled. Self-contained, so records
/// can be read or truncated independently of each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElisionRecord {
    /// The function that performed the tail call — the elided frame. The
    /// next record's `caller` (the live frame, for the last record) names
    /// this frame's callee, so the chain needs no separate target word.
    pub caller: FuncId,
    /// The CALLT instruction's code position.
    pub call_pc: CodePc,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_chain_counts_and_saturates() {
        let mut t = TailChain::default();
        assert_eq!(t.elided, 0);
        t.record_tail_call();
        t.record_tail_call();
        assert_eq!(t.elided, 2);
        let mut full = TailChain { elided: u32::MAX };
        full.record_tail_call();
        assert_eq!(full.elided, u32::MAX);
    }

    #[test]
    fn enter_tail_call_preserves_return_pc() {
        let mut m = FrameMetadata {
            return_pc: CodePc(7),
            frame_size: 5,
            tail: TailChain::default(),
        };
        m.enter_tail_call(9);
        assert_eq!(m.return_pc, CodePc(7));
        assert_eq!(m.frame_size, 9);
        assert_eq!(m.tail.elided, 1);
    }

    #[test]
    fn the_arena_flag_rides_the_frame_size_word() {
        let mut m = FrameMetadata {
            return_pc: CodePc(7),
            frame_size: 5,
            tail: TailChain::default(),
        };
        assert!(!m.arena_active());
        m.mark_arena_active();
        assert!(m.arena_active());
        assert_eq!(
            m.frame_size & !(1 << 31),
            5,
            "the word count survives the flag"
        );
        // a tail transfer's frame-size write clears the flag for the
        // reused frame
        m.enter_tail_call(9);
        assert!(!m.arena_active());
        m.mark_arena_active();
        m.clear_arena_active();
        assert!(!m.arena_active());
    }

    /// The arena flag rides the frame-size word's top bit, so the widest
    /// encodable frame is what keeps the word count and the flag in one word.
    #[test]
    fn the_widest_encodable_frame_keeps_clear_of_the_arena_flag() {
        use crate::layout::{FrameLayout, SlotType};
        let cap = usize::from(crate::uop::MAX_FRAME_SLOTS);
        let widest = FrameLayout::new(vec![SlotType::I64; cap], 0, 0).expect("the cap's width");
        assert!(
            widest.frame_size() < ARENA_FLAG,
            "the word count leaves the flag's bit alone"
        );
        let mut m = FrameMetadata {
            return_pc: CodePc(0),
            frame_size: widest.frame_size(),
            tail: TailChain::default(),
        };
        m.mark_arena_active();
        assert!(m.arena_active());
        m.clear_arena_active();
        assert_eq!(
            m.frame_size,
            widest.frame_size(),
            "the word count survives the flag"
        );
        // a tail transfer's frame-size write clears the flag for the reused frame
        m.mark_arena_active();
        m.enter_tail_call(widest.frame_size());
        assert!(!m.arena_active());
        assert_eq!(m.frame_size, widest.frame_size());
    }

    /// Three recorded elisions: functions 0..2 at distinct call sites.
    fn three_records() -> [ElisionRecord; 3] {
        [
            ElisionRecord {
                caller: FuncId(0),
                call_pc: CodePc(3),
            },
            ElisionRecord {
                caller: FuncId(1),
                call_pc: CodePc(4),
            },
            ElisionRecord {
                caller: FuncId(2),
                call_pc: CodePc(5),
            },
        ]
    }

    #[test]
    fn materialize_replays_recorded_frames_oldest_first() {
        let records = three_records();
        let mut tail = TailChain::default();
        for _ in &records {
            tail.record_tail_call();
        }
        let frames: Vec<_> = tail.materialize(&records).collect();
        assert_eq!(frames, vec![
            (FuncId(0), CodePc(3)),
            (FuncId(1), CodePc(4)),
            (FuncId(2), CodePc(5))
        ]);
        // frames elided before recording was enabled stay unrecorded:
        // the remainder reports them unnamed
        let older = TailChain { elided: 5 };
        let named = u32::try_from(older.materialize(&records).count()).expect("three frames");
        assert_eq!(named, 3);
        assert_eq!(older.elided - named, 2);
    }

    /// Every record at the exact boundary: a side chain holding exactly the
    /// elided count names every frame and leaves no unnamed remainder.
    #[test]
    fn materialize_names_every_record_at_the_exact_boundary() {
        let records = three_records();
        let tail = TailChain {
            elided: u32::try_from(records.len()).expect("three records"),
        };
        let named = u32::try_from(tail.materialize(&records).count()).expect("three frames");
        assert_eq!(named, 3);
        assert_eq!(tail.elided.checked_sub(named), Some(0));
    }

    /// Over-input names no frame: the frame refuses the whole side chain, so
    /// the caller's remainder keeps the count alone instead of underflowing.
    #[test]
    fn materialize_refuses_more_records_than_the_counter_names() {
        let records = three_records();
        let tail = TailChain { elided: 2 };
        let named = u32::try_from(tail.materialize(&records).count()).expect("three records");
        assert_eq!(named, 0);
        assert_eq!(tail.elided.checked_sub(named), Some(2));
    }
}
