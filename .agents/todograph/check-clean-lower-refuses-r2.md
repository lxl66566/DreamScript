---
id: check-clean-lower-refuses-r2
description: Six checker-clean constructs refuse at run DS4009 'the checker accepted it' (r2 batch over the check/lower trust boundary)
status: open
priority: 3
type: task
tags: [audit, ds-check]
created_at: 2026-12-09T20:16:15.465692935Z
updated_at: 2026-12-09T20:16:15.465692935Z
---
Six checker-clean constructs refuse at run with DS4009 "the checker accepted it" (r2 batch over the trust boundary; each `ds check` clean, `ds run` refuses at the user span; probes under probes/lane-checkprobe2/): d1_suffixed_literal.ds (`const x = 42u32`); d2_named_args_fn_call.ds (`add(a: 1, b: 2)` — the parser accepts the form); d3_tuple_scrutinee_union.ds (`match (1, maybe)` with `maybe: int | none`); d4_union_list_equality.ds (`xs == ys` over `list[int | none]`); d5b_generic_fn_value_uncalled.ds (`const g = id` — the called shape already refuses at the check's call-site gate, DS2001 on `$t#201`, so only the uncalled binding crosses); d6_var_binding_box_borrow.ds (`var v = b.get()` over `box[freed]` with a deinit-carrying held value). Five of the six are tutorial/status-documented "refuses at lowering" seams; the r1 precedent probe-checkrun-ds4009-parity (landed dfc42683) moved the handler family's equivalents to the check verb on the same charter sentence (compile-time errors belong at the check; a checker-clean file must run). Expected: each gate lifts to the check verb, or the boundary is re-documented as a first-class check refusal with its own code; observed: clean check, DS4009 at run. Machine-made, 2026-12-10.
