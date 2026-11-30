---
id: r2-perf-compiler
description: P1 effects tables scan per body; P2 the fixpoint rescans whole tables; P3 instance resolution has no memo; P4-P7 import walks and demand clones
status: open
priority: 2
type: task
tags: [review-2026-12-01, perf]
created_at: 2026-11-30T21:41:43.905291921Z
updated_at: 2026-11-30T21:41:43.905291921Z
---
Review 2026-12-01 items P1-P7 (P8-P10 in r3-perf-residual). P1: Effects::rows_under linear per body; covering_row/row_at full scans per hover (effects.rs:342-377, import.rs:1315/1396). P2: the effect-fixpoint is whole-table rescans per round (effects.rs:838-864). P3: instance resolution per dot-call without memo (type_of/solve.rs:605-620, instance_solve.rs:119-144). P4: the export fixpoint re-runs candidates with string-linear table probes (import.rs:568-604, :615/1040/1224/1309/1390). P5: linked-surface member lookup is Vec find per candidate (import/graph.rs:108-110/208-210). P6: collect_demands clones whole tables per round with no round cap (lib.rs:1476-1500). P7: instance_name builds a whole Shapes per instance with O(fns) duplicate scan (func/instance.rs:723-736, func/member.rs:705-718). Measure with a compile-time probe on a large package before/after; only run the exclusive bench lock if a number must arbitrate.
