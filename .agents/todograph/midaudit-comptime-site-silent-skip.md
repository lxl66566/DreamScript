---
id: midaudit-comptime-site-silent-skip
description: evaluate silently skips a comptime call site whose function the collection missed, deferring a mislabeled refusal to the lowering
status: done
priority: 3
type: task
tags: [ds-comptime, error-path]
assignee: lane-cttail
created_at: 2026-12-04T04:39:23.760111961Z
updated_at: 2026-12-04T04:59:08.127732683Z
done_at: 2026-12-04T04:59:08.127732683Z
---
Fresh-eyes audit of the middle layer (lane/midaudit).

crates/ds-comptime/src/lib.rs:202-204: the staged-site loop does `let Some(function) = fns.iter().find(|f| f.def == site.def) else { continue; }`. collect_sites (is_comptime via `decls.fns`) and comptime_functions (via `package.lookup_value` + binding shape) use different lookup paths for the same predicate, so an inconsistency between them makes the site vanish without a diagnostic; the runtime lowering then refuses with "the evaluator recorded no answer for this site; run the comptime evaluator before lowering" (crates/ds-lower/src/func/calls/stage.rs:417-420) — a mislabeled cause naming the wrong seam for what is the evaluator's own collection bug.

Proposed slice: make the miss an honest internal-consistency diagnostic (or a debug_assert plus a ComptimeEvalRefusal naming the site), and note the two collection predicates that must agree. Behavior-preserving for every consistent package.