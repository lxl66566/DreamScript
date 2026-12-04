---
id: vm-object-split
description: crates/ds-vm/src/object.rs is 2849 lines; split over its clear object-family boundaries (headers, arena, intern rows, hooks)
status: in_progress
priority: 3
type: task
tags: [M3, refactor]
assignee: lane-vmstruct
created_at: 2026-12-03T20:23:06.487875445Z
updated_at: 2026-12-03T21:37:06Z
done_at: 2026-12-03T21:37:06Z
---
Hygiene length scan 2026-12-04: object.rs is the second-largest file in the workspace. The families (RcHeader/counts, the cycle collector's buffered candidates, arena slots, intern rows, ChanHook stamps) already read as sections; split into a module directory with one file per family. Pure moves, no RcHeader or format change (memory-arc STOP).
## Landed (2026-12-04, lane vmstruct)

The families split out of object.rs (2849 -> 272 lines, now docs + imports + the store core) into the object/ directory with no external import-path change: headers.rs (Closure/Str/CharIndex/Object bodies + span_holds_ref), hooks.rs (ChanHook stamps, HookGuard band, ChanFire), intern.rs (Interned/InternMap/InternHasher rows), table.rs (NO_FREE, Slot, ForeignOp), scratch.rs (DeathScratch, SpanPool, CycleScratch + their cadence/pool consts), reads.rs (ChanSender/ChanPop/MapHit/ElementSpan answers), tests.rs (the former inline mod tests, dedented one level), and the kind payloads moved home into the existing kind files (CellData -> cell.rs, ChanData -> chan.rs, ArenaData/ArenaSlot -> arena.rs, MapData/ROW_NONE -> map.rs, ListData -> list.rs). Pure moves; the only edits are visibility restorations: items that were private in object.rs (object-subtree-visible) become pub(super) in their new files, and object.rs re-imports each family through the existing glob pattern (pub use for pub items, pub(crate) use for pub(crate) items) so crate::object:: paths are byte-stable. memory-arc STOP held: no RcHeader field or format change. vm-execute-split's precondition (the quanta door dedup, landed in 11833c1d) is now met; the execute.rs split may start.

## Landed (2026-12-04, lane vmstruct)

The families split out of object.rs (2849 -> 272 lines, now docs + imports + the store core) into the object/ directory with no external import-path change: headers.rs (Closure/Str/CharIndex/Object bodies + span_holds_ref), hooks.rs (ChanHook stamps, HookGuard band, ChanFire), intern.rs (Interned/InternMap/InternHasher rows), table.rs (NO_FREE, Slot, ForeignOp), scratch.rs (DeathScratch, SpanPool, CycleScratch + their cadence/pool consts), reads.rs (ChanSender/ChanPop/MapHit/ElementSpan answers), tests.rs (the former inline mod tests, dedented one level), and the kind payloads moved home into the existing kind files (CellData -> cell.rs, ChanData -> chan.rs, ArenaData/ArenaSlot -> arena.rs, MapData/ROW_NONE -> map.rs, ListData -> list.rs). Pure moves; the only edits are visibility restorations: items that were private in object.rs (object-subtree-visible) become pub(super) in their new files, and object.rs re-imports each family through the existing glob pattern (pub use for pub items, pub(crate) use for pub(crate) items) so crate::object:: paths are byte-stable. memory-arc STOP held: no RcHeader field or format change. vm-execute-split's precondition (the quanta door dedup, landed in 11833c1d) is now met; the execute.rs split may start.

Pin-gate verdict (2026-12-04, lane vmstruct): the committed pin table does not reproduce on this host for any tree -- pristine main 684d00ae fails the same bake with the same per-kernel drifts (+0.45% .. +4.51%). Measured tree-vs-tree on the same host and command, this split is Ir-equivalent to main: 7/9 kernels differ by at most ~3.1k Ir out of billions and the worst (claiming_cats) by 0.027%, all inside the harness's own 0.1% band. The re-baseline itself belongs to the active kernel-remeasure work, not to this card.
