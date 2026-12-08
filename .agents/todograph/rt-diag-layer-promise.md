---
id: rt-diag-layer-promise
description: C1 promises rc==1 uniqueness checks plus a borrow counter as the diagnostic layer; ds-rt's diag is two count tripwires and the borrow witness has no home
status: done
priority: 3
type: decision
tags: [memory, diagnostic]
assignee: lane-rcaudit
created_at: 2026-12-04T09:21:19.574604006Z
updated_at: 2026-12-05T23:06:34.053432607Z
done_at: 2026-12-05T23:06:34.053432607Z
---
### Current state

Landed 2026-12-06, lane rt-diag-impl (branch `lane/rt-diag-impl`, commits `9b9765d8` feat + the docs commit). All four slices in.

Ruling: option (c) accepted - machine-made by the manager, 2026-12-06. The C1 sentence now names what ships (tripwires, the dispose guard, the frame-grain borrow witness) and binds the block-grain counter's return to the first measured borrow-class incident; the sequencing row, M4's scope, the plan's risk row, walk.rs's comment, and memory-arc's gates row carry the same wording.

What shipped: ds-rt's dispose guard (flags bit 1, asserted clear at `rc_dispose` entry, the collector's bit 0 untouched) catches double dispose and dispose-without-death; ds-vm's borrow witness stages each native call's `Ref` arguments onto their owning stores' borrow rows at the staging seams (`invoke_native`, both CALLG arms) and pops them at the flush, the dec-death funnel (`run_cascade`) asserting no dying id inside an open row - a native body freeing its own staged word panics instead of dangling. Fixtures: ds-rt's guard shapes; ds-vm's dispatch-level firing, clean, and duplicate-staging twins; rc_diag.rs's seeded balanced-program mirror.

One deviation from the ruling's letter, recorded: the borrow rows ride the owning store (the same frame grain and claim-lifetime discipline as the claim ledgers), not the callinfo record - `Heaps` instances are per-call (92 construction sites) and swap away under hosted drives while the funnel lives inside `Objects`, so the store is the one state both the staging seams and the death funnel meet. The witness's reach is unchanged.

Out of scope stays out: the block-grain counter waits on the measured trigger now recorded in C1; `rt-rc-dispose-borrow-window`'s `&mut self` shape is untouched and orthogonal.

Pins: ds-rt `--all-features` 46/46 and `--no-default-features` 42/42; ds-vm diag pins 297/297 (lib, rc_diag, teardown_deinit, cell_rc, cancelled_block_teardown, crossstore_fires); clippy all-features and no-features clean; fmt clean. The not-diag statements stay verbatim (cfg-split at the three staging seams); note the host's cargo layout makes rlib file hashes source-sensitive (a comment-only edit perturbs them), so byte-identity was pinned as "the not-diag source statements verbatim" rather than artifact hashes.

C1's closing promise ("The `rc==1` uniqueness checks plus a borrow counter ship as the diagnostic layer", repeated in the memory slice's item list) has no implementation in the tree. Facts: `ds-rt`'s `diag` feature arms two asserts only — the count underflow tripwire in `Heap::rc_dec_count` and the overflow tripwire in `RcHeader::inc`; the reuse pool's tombstone (a pooled block's `rc` word) is what makes the underflow assert reachable. The `rc==1` uniqueness asserts and the borrow counter were retired with the idle `RcRef` surface (commit 09d10d40: "alloc_box with its clone/deref/borrow guards, `rc_dec_raw`, and the diag borrow counter retire with it (the D-ruling's diagnostic layer re-adds the counter over the store surface when in-place windows land)"), so the retirement's own condition — in-place windows over the store surface — landed afterward (`CellData`'s shared store, the capture-store window, the `var` re-store) without the counter returning. The crate's own metadata kept promising both until this lane corrected it to the two tripwires. Reach of the gap, per the same commit's rationale: the count balance is still witnessed by the tree's tripwires and by the `diag`-armed fuzz mirrors, while a *borrow* imbalance — a payload read while another owner may free it — has no runtime witness at all, which is the class the arena/raw-pointer aliasing contract leans on the placement proof to cover alone. Options: (1) build the layer over the store surface as the retirement commit intended — `rc==1` asserts at the destructive doors plus a borrow counter on the read funnels, gated by `diag`, with the fuzz mirrors drawing from it; (2) amend C1's sentence to the diagnostic layer the tree actually carries (tripwires plus the fuzz mirrors) and drop the borrow counter from the arc; (3) track it as a queue item with a measured trigger, since the poisoned `DS_CACHE`/golden pattern is what a borrow witness would catch. Needs the author's ruling because it rewrites a C1 sentence either way.
