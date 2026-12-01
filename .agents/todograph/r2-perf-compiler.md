---
id: r2-perf-compiler
description: P1 effects tables scan per body; P2 the fixpoint rescans whole tables; P3 instance resolution has no memo; P4-P7 import walks and demand clones
status: done
priority: 2
type: task
tags: [review-2026-12-01, perf]
assignee: lane-l
created_at: 2026-11-30T21:41:43.905291921Z
updated_at: 2026-11-30T23:22:58.911883792Z
done_at: 2026-11-30T23:22:58.911883792Z
---
Review 2026-12-01 items P1-P7 (P8-P10 in r3-perf-residual). P1: Effects::rows_under linear per body; covering_row/row_at full scans per hover (effects.rs:342-377, import.rs:1315/1396). P2: the effect-fixpoint is whole-table rescans per round (effects.rs:838-864). P3: instance resolution per dot-call without memo (type_of/solve.rs:605-620, instance_solve.rs:119-144). P4: the export fixpoint re-runs candidates with string-linear table probes (import.rs:568-604, :615/1040/1224/1309/1390). P5: linked-surface member lookup is Vec find per candidate (import/graph.rs:108-110/208-210). P6: collect_demands clones whole tables per round with no round cap (lib.rs:1476-1500). P7: instance_name builds a whole Shapes per instance with O(fns) duplicate scan (func/instance.rs:723-736, func/member.rs:705-718). Measure with a compile-time probe on a large package before/after; only run the exclusive bench lock if a number must arbitrate.

Done 2026-12-01 (lane-l, r2-perfc, ff48c1eb). Measured on a generated probe (/tmp/perfc-probe: 300 impls over 24-field structs, 700 dot-call bodies, 10 generic fns, 600-deep call chain, 15.4K lines; debug `ds check`, 3 runs, median, fixed generator seed):
- P2 landed: probe 23.05s -> 20.61s. The same package minus the wide bodies sits flat at 2.4s, so the win is the fixpoint's chain rescan (the full-minus-no-chain 2.5s gap closes); the effects solve is now a worklist over reverse edges.
- P1 landed in the same commit: expr_rows is one span-sorted vector; rows_under (per exported body, link gate) reads the file's contiguous run, covering_row/row_at binary-search the scan start and early-exit on tightest length. Not measurable through `ds check` (rows_under only runs on link/save compiles); kept because it also deletes the hash map and its per-expression hashing.
- P3 dropped after implementing and measuring: instance_solve is 0.5% of the dispatch-dense probe's total (perf over 30K samples; serving 8.4K dot-calls over 300 instances), so a session memo had no measurable win; reverted.
- P4 dropped after implementing: the functions-table probes live on the export/link path (absent from `ds check`; <1% of `ds run` at 1.7K functions), so indexing cannot show end-to-end; reverted. Residual on P4: the fixpoint's real cost is re-running `of_def`/WordSolver per round — bounding that needs dependency-tracked shrinking, a design change, not an index.
- P6 dropped after implementing and A/B-measuring (`ds run`, interleaved 3x3): in-place iteration was slower than the snapshot rounds (medians 20.77 vs 20.35) — demands chains are not a bottleneck at this scale; reverted. Residual: a real worklist (reverse edges) if deep evidence chains ever dominate lowering.
- P5/P7 left: P5's member-surface Vec finds sit on decode/equality invariants with per-selection lookups over small surfaces; P7's instance_name dup scan is O(instances x functions) and only bites at thousands of instances — both unmeasured here, left on the card.
- Pre-existing reds on main at 1d957b9d (not touched by this lane, verified by stash): ds-check conformance_gate x2 + resolve conformance_types_hybrid + effects nursery (defs 7 vs 8), ds-cli package/link x13 + ambient_dsmod x5 + source x4 + package::tests x1 ("the checked-in ambient artifact does not verify" — the checked-in ambient blob is stale), ds-lower widen_span x1. My tree adds no failures; the two ds-cli repl tests green.
