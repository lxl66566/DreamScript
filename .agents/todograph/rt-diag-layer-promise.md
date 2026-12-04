---
id: rt-diag-layer-promise
description: C1 promises rc==1 uniqueness checks plus a borrow counter as the diagnostic layer; ds-rt's diag is two count tripwires and the borrow witness has no home
status: open
priority: 3
type: decision
tags: [memory, diagnostic]
assignee: lane-rcaudit
created_at: 2026-12-04T09:21:19.574604006Z
updated_at: 2026-12-04T09:21:19.587740578Z
---
C1's closing promise ("The `rc==1` uniqueness checks plus a borrow counter ship as the diagnostic layer", repeated in the memory slice's item list) has no implementation in the tree. Facts: `ds-rt`'s `diag` feature arms two asserts only — the count underflow tripwire in `Heap::rc_dec_count` and the overflow tripwire in `RcHeader::inc`; the reuse pool's tombstone (a pooled block's `rc` word) is what makes the underflow assert reachable. The `rc==1` uniqueness asserts and the borrow counter were retired with the idle `RcRef` surface (commit 09d10d40: "alloc_box with its clone/deref/borrow guards, `rc_dec_raw`, and the diag borrow counter retire with it (the D-ruling's diagnostic layer re-adds the counter over the store surface when in-place windows land)"), so the retirement's own condition — in-place windows over the store surface — landed afterward (`CellData`'s shared store, the capture-store window, the `var` re-store) without the counter returning. The crate's own metadata kept promising both until this lane corrected it to the two tripwires. Reach of the gap, per the same commit's rationale: the count balance is still witnessed by the tree's tripwires and by the `diag`-armed fuzz mirrors, while a *borrow* imbalance — a payload read while another owner may free it — has no runtime witness at all, which is the class the arena/raw-pointer aliasing contract leans on the placement proof to cover alone. Options: (1) build the layer over the store surface as the retirement commit intended — `rc==1` asserts at the destructive doors plus a borrow counter on the read funnels, gated by `diag`, with the fuzz mirrors drawing from it; (2) amend C1's sentence to the diagnostic layer the tree actually carries (tripwires plus the fuzz mirrors) and drop the borrow counter from the arc; (3) track it as a queue item with a measured trigger, since the poisoned `DS_CACHE`/golden pattern is what a borrow witness would catch. Needs the author's ruling because it rewrites a C1 sentence either way.
