---
id: diagquality-free-fn-return-silent
description: A converted top-level fn's unsolvable written return type is dropped, and the explicit-return refusal then claims the declaration spells none
status: done
priority: 2
type: task
tags: [audit, diagnostics, ds-check]
created_at: 2026-12-04T15:11:27.000000000Z
updated_at: 2026-12-04T15:11:27.000000000Z
done_at: 2026-12-04T15:11:27.000000000Z
---
A bodied top-level `fn` converts onto `ItemKind::Local` with a lambda initializer, so its written return type never reaches `fn_decl`'s return refusal (crates/ds-check/src/type_of/item.rs): `tag int` plus `type pair[t] = (t, t)` and `fn f() -> pair { 0 }` checks clean, because the local's lambda path (crates/ds-check/src/type_of/lambda.rs) solves the written return to nothing and falls back to an unannotated body, and the same body's explicit `return 0` then refuses DS2008 "this declaration spells none, so annotate the declaration's return" — the type is written but dropped, and the surviving diagnostic names the wrong cause. Slice: carry the converted declaration's written return into its lambda (or the local's declaration row) so an unsolvable return answers the solve refusal at its own spelling, and the explicit-return refusal names the written type rather than "none". Probe on main@6c99a7b8 through `ds check --no-ambient` (2026-12-04): both sources above, the first clean and the second DS2008 at the `return`.

Landed 2026-12-04 (lane/diagsilent): the converted declaration's lambda already carries the written return (`Expr::fn_decl_lambda`), so the refusal lands where the lambda solves it — an unsolvable written return reports DS2001 "return type `X` does not solve against the package declarations; spell a declared type name" at the return type's own spelling, and the body walks with no return union under an explicit `ret_unresolved` scope fact: an explicit `return` under it adds no "this declaration spells none" answer (the same suppression covers a block fn's own-name check, which no longer claims a written return is absent). Pinned in crates/ds-check/tests/solve_refusals.rs: `a_free_fn_s_unsolvable_return_refuses_at_its_spelling` (both card sources, one DS2001 at `pair`) and `a_free_fn_s_solvable_return_stays_clean` (solvable and explicit-return legs). Residual: `fn_decl`'s impl-member unsolvable return keeps its follow-on containment `not contained in never` beside the DS2001 (a pre-existing cascade, unchanged); generic alias applications (`type rw[t] = list[t]`, `rw[int]`) do not solve anywhere — the free-fn return now reports that honestly, and the solve's alias branch still answers `None` for a parameterized alias.
