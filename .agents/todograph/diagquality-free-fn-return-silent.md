---
id: diagquality-free-fn-return-silent
description: A converted top-level fn's unsolvable written return type is dropped, and the explicit-return refusal then claims the declaration spells none
status: open
priority: 2
type: task
tags: [audit, diagnostics, ds-check]
created_at: 2026-12-04T15:11:27.000000000Z
updated_at: 2026-12-04T15:11:27.000000000Z
---
A bodied top-level `fn` converts onto `ItemKind::Local` with a lambda initializer, so its written return type never reaches `fn_decl`'s return refusal (crates/ds-check/src/type_of/item.rs): `tag int` plus `type pair[t] = (t, t)` and `fn f() -> pair { 0 }` checks clean, because the local's lambda path (crates/ds-check/src/type_of/lambda.rs) solves the written return to nothing and falls back to an unannotated body, and the same body's explicit `return 0` then refuses DS2008 "this declaration spells none, so annotate the declaration's return" — the type is written but dropped, and the surviving diagnostic names the wrong cause. Slice: carry the converted declaration's written return into its lambda (or the local's declaration row) so an unsolvable return answers the solve refusal at its own spelling, and the explicit-return refusal names the written type rather than "none". Probe on main@6c99a7b8 through `ds check --no-ambient` (2026-12-04): both sources above, the first clean and the second DS2008 at the `return`.
