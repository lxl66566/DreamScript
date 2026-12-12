---
id: check-union-interpolation-multiword
description: The tutorial's interpolation-over-union promise refuses every multi-word union at the check with the keyed-chain staging sentence
status: open
priority: 3
type: task
tags: [audit, ds-check]
created_at: 2026-12-09T20:16:15.502266657Z
updated_at: 2026-12-09T20:16:15.502266657Z
---
The tutorial promises interpolation holes over "a show carrier staged at its own span (a union receiver through its covering impls; a union or optional operand without one is an error)". Observed on main 5c4ed129: `"${u}"` over `int | string`, `"${o}"` over `int | none`, and `"${b}"` over `int | bool` all refuse at the check — `error[DS2001]: the show dispatch's keyed union chain stages the receiver as a single word; ... spans a tag word beside its payload` (probes/lane-checkprobe2/c9_union_covering_impls.ds, c9b_union_single_word.ds). Every union over non-tag atoms spans a tag word plus payload, so the promised covering-impls surface is unreachable for ordinary unions; the checker and lower agree (no DS4009 seam), so the gap is the documented promise. Expected: the tutorial sentence narrows to the unions the keyed chain can stage, or the uop plan grows the tagged chain; observed: the promise reads unconditional and the check refuses. Sibling gate sharing the same sentence: a trait-typed parameter over 2+ impls refuses at its body dispatch (c2_trait_param_two_impls.ds, c2b_trait_param_same_width.ds — even `int | bool`), which is the landed form of the link round's link-trait-param-dispatch-ds4009 face; its wording is a lower-contract sentence shown to language users. Machine-made, 2026-12-10.
