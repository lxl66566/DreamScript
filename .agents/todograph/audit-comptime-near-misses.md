---
id: audit-comptime-near-misses
description: "The comptime-tables audit's clean sweeps: read-precedence asymmetry, digest dedup, fn_lambda fallback, the variable-receiver transit door"
status: done
priority: 3
type: task
tags: [audit, M6, ds-check, ds-lower]
assignee: lane-comptime
created_at: 2026-12-05T23:13:25.714809629Z
updated_at: 2026-12-06T19:59:55.864589879Z
done_at: 2026-12-06T19:59:55.864589879Z
---
Suspicions the comptime-tables audit (lane/audit-comptime, 2026-12-06) ran to ground without a repro; recorded so the next audit does not re-derive them.

(1) Read-precedence asymmetry: the affine audit's `binder_fact` (crates/ds-check/src/linearity/walk.rs) interleaves the folded instance rows and the once-check's written copy rows per path depth (longest prefix first, instance before copy at each depth), while the lowering's `copy_record_at` (crates/ds-lower/src/func/plan/discover.rs) and `copy_record` (func/facts.rs) check every instance depth before any copy depth. A span's innermost copy is invariant across walks, so with complete rows both orders hit the same row; the orders diverge only when the exact-depth instance row is missing while a shallower instance row and a deeper copy row coexist — no construction found (an expansion walk records the same innermost path the once-check's nested copy does, and missing rows already fall back by design). If a future change lets walks record at shallower paths than the source's innermost copy, audit this seam first.

(2) `call_callee_keys`' transitive callee digest dedups 64-bit Hash128 folds (crates/ds-lower/src/func/instance.rs): a collision would fold two distinct callee shapes into one caller key — over-sharing, both shapes take one body, never a miscompile; the same conservative direction the shape-class key already takes. Not probed beyond reading.

(3) `fn_lambda`'s by-name fallback (type_of/mod.rs) only fires when the def's registered binder span matches no top-level item — a stale registration path — and same-package duplicate names refuse at resolution, so no wrong-body binding was constructible.

(4) A generic fn whose only edge to a loop-holding member body is a variable-receiver member dispatch never joins `transit_walk_bodies` (the seed inserts nothing for a variable-solved list): the member body keeps its ONE shape and refuses typed at lowering. This is the documented door in the transit comment, not a defect — recorded as the boundary of what the worklist composes.

Clean sweeps worth keeping: the once-check's per-instance marking composes with written-loop nesting in both orders (written over per-instance and per-instance over written over per-instance unroll, audit, and run exactly — probed with 2x2, 2x2x2 counts); `comptime_copy_counts`' max-fold covers the audit at the largest expansion; the member/dispatch seeds' span+name identity has no collision path (trait default bodies key by the trait's own name span, distinct from any impl item span).

Landed note (lane-comptime, 2026-12-07; re-verification machine-made against 716c7c5e, probe evidence e2e through the ds binary):

(1) verified-as-is. Both sites re-read and the asymmetry stands as recorded; the recording invariant behind the no-construction claim confirmed at `record_scope` (crates/ds-check/src/type_of/record.rs): written-copy and instance rows both key the walk's current innermost `comptime_path`, so a deeper copy row implies a same-depth instance row and both read orders answer the same row. No change.

(2) verified-as-is. Sites re-read (`call_callee_keys`, `callee_key_digest` in crates/ds-lower/src/func/instance.rs); sort+dedup over 64-bit folds with the conservative over-sharing direction exactly as recorded. No change.

(3) verified-as-is. `fn_lambda` (crates/ds-check/src/type_of/mod.rs) matches the def's own binder span first; the by-name fallback only fires on a span miss, and same-package duplicate names keep the first def and report at collection (crates/ds-check/src/decls/reserve.rs). No change.

(4) probed end-to-end; mechanism corrected, door verified-as-is. The card's transit-seed fact is real — `seed_member_instance` (crates/ds-check/src/type_of/call/select/dispatch.rs) records no site row for a solved list still naming a variable, so `transit_walk_bodies` misses the free-fn-to-member edge — but it is not the operative door. Experiment: a temporary change recording variable-naming member site rows let the checker compose the chain and expand the member body under both entering shapes (the instance loop tables gained both shapes' rows), yet the program still refused identically. The binding mechanism is demand-side: the wrapper's generic body is a runtime-evidence demand source naming the member (the demand walk records the pair for the free fn's body), `member_is_demanded` plans the member's ONE Raw-word body at its own declaration (crates/ds-lower/src/lib.rs), and the per-instance loop inside that ONE body refuses at emission (the scopeless arm in crates/ds-lower/src/func/loop.rs) — even though every actual entering site dispatched statically into the checker-expanded per-shape instances. That is the already-ruled ONE-entry refusal ("a variable written receiver's ONE Raw-word body keeps its refusal"), so the door is correct-as-is; the temporary transit-row change was reverted (no user-visible gain alone). Pin: `the_generic_wrappers_member_dispatch_holds_the_door` (crates/ds-cli/tests/member_run_door.rs) — the check accepts, the run refuses naming the ONE body's door. Residual for a future slice, needs its own card: demand-side composition — a member whose only bodies are per-shape instances could skip declaration-side ONE-body planning when no evidence-form dispatch ever materializes; the demand runs at declaration and cannot know future entering sites, so this is a design change, not a bug fix.