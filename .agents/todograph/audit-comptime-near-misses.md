---
id: audit-comptime-near-misses
description: "The comptime-tables audit's clean sweeps: read-precedence asymmetry, digest dedup, fn_lambda fallback, the variable-receiver transit door"
status: in_progress
priority: 3
type: task
tags: [audit, M6, ds-check, ds-lower]
assignee: lane-comptime
created_at: 2026-12-05T23:13:25.714809629Z
updated_at: 2026-12-06T19:41:30.252699983Z
---
Suspicions the comptime-tables audit (lane/audit-comptime, 2026-12-06) ran to ground without a repro; recorded so the next audit does not re-derive them.

(1) Read-precedence asymmetry: the affine audit's `binder_fact` (crates/ds-check/src/linearity/walk.rs) interleaves the folded instance rows and the once-check's written copy rows per path depth (longest prefix first, instance before copy at each depth), while the lowering's `copy_record_at` (crates/ds-lower/src/func/plan/discover.rs) and `copy_record` (func/facts.rs) check every instance depth before any copy depth. A span's innermost copy is invariant across walks, so with complete rows both orders hit the same row; the orders diverge only when the exact-depth instance row is missing while a shallower instance row and a deeper copy row coexist — no construction found (an expansion walk records the same innermost path the once-check's nested copy does, and missing rows already fall back by design). If a future change lets walks record at shallower paths than the source's innermost copy, audit this seam first.

(2) `call_callee_keys`' transitive callee digest dedups 64-bit Hash128 folds (crates/ds-lower/src/func/instance.rs): a collision would fold two distinct callee shapes into one caller key — over-sharing, both shapes take one body, never a miscompile; the same conservative direction the shape-class key already takes. Not probed beyond reading.

(3) `fn_lambda`'s by-name fallback (type_of/mod.rs) only fires when the def's registered binder span matches no top-level item — a stale registration path — and same-package duplicate names refuse at resolution, so no wrong-body binding was constructible.

(4) A generic fn whose only edge to a loop-holding member body is a variable-receiver member dispatch never joins `transit_walk_bodies` (the seed inserts nothing for a variable-solved list): the member body keeps its ONE shape and refuses typed at lowering. This is the documented door in the transit comment, not a defect — recorded as the boundary of what the worklist composes.

Clean sweeps worth keeping: the once-check's per-instance marking composes with written-loop nesting in both orders (written over per-instance and per-instance over written over per-instance unroll, audit, and run exactly — probed with 2x2, 2x2x2 counts); `comptime_copy_counts`' max-fold covers the audit at the largest expansion; the member/dispatch seeds' span+name identity has no collision path (trait default bodies key by the trait's own name span, distinct from any impl item span).
