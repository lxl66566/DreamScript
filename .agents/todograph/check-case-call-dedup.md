---
id: check-case-call-dedup
description: case_call and applied_case_call duplicate the whole argument-slot matching loop; extract one match_args_to_slots helper both call
status: done
priority: 3
type: task
tags: [M2, refactor]
created_at: 2026-12-03T20:22:40.029768943Z
updated_at: 2026-12-04T00:00:00.000000000Z
---
Verified 2026-12-04 (lane front-review): crates/ds-check/src/type_of/call/case.rs:10 vs :201 carry ~60 near-verbatim lines (arity errors at :105/:155 vs :383/:421, the unit-case-called-as-function refusal :70 vs :342, the no-field tail). A wording fix must land twice today and the two construction paths drift. Extract one match_args_to_slots(case_name, slots, args, span) -> (written, broken, expr_tys) helper; behavior-preserving, the diagnostic goldens are the proof.

## Landed (2026-12-04, lane checkdedup)
One `match_args_to_slots(case_name, slots, args, span)` helper on `Bodies` owns the whole per-argument loop and the missing tail; both construction shapes call it. The card's `-> (written, broken, expr_tys)` return shape did not survive the goldens: a two-phase split (helper matches all args, caller walks the exprs after) reorders diagnostics against the original interleaved per-argument walk — argument i's body errors must precede argument i+1's match refusal — so the helper owns the expr walk too and returns nothing. The two slot shapes differ in more than spelling: the minted case's written slot type solves lazily per matched argument (its failure diagnostic must stay in per-argument order, so pre-solving the slot list is not behavior-preserving), while the application's slots arrive solved; a private `SlotTy::{Declared, Solved}` enum carries both. The dead middle `Span` element in case_call's slot tuples (never read by either loop) is gone; the named-slot lookup predicates were equivalent and unified to the `== Some(as_str())` form. `cargo nextest run -p ds-check`: 588 passed.
