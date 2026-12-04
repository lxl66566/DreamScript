---
id: diagquality-check-unsolved-cascades
description: Checker solve refusals name the written type but no action and repeat after the resolver's unknown-name report
status: open
priority: 2
type: task
tags: [audit, diagnostics, ds-check]
assignee: lane-msgquality
created_at: 2026-12-04T14:24:00.000000000Z
updated_at: 2026-12-04T14:24:00.000000000Z
---
The solve-failure family names the written type but never the spelling that would satisfy it: crates/ds-check/src/type_of/item.rs:139 (impl target), :329 and :666 (binding annotation), :465 (return type), crates/ds-check/src/type_of/ctor.rs:502 and :694 (type argument), and crates/ds-check/src/type_of/call/select/type_keyed.rs:246 (type-keyed receiver) all end at `does not solve against the package declarations`. Probes show the resolver already reported the root cause and the solve refusal then repeats as a second diagnostic: `const x: bogus = 1` answers DS2004 `unknown type` followed by DS2001 `annotation ... does not solve`, and `impl draw for *const int` answers the conversion refusal followed by `impl target ... does not solve`. The field siblings carry the same gap without the cascade: crates/ds-check/src/type_of/call/case.rs:82, type_of/ctor.rs:173, type_of/place/field.rs:124, type_of/place/assign.rs:426, and type_of/call/select/route.rs:441 say `field ... does not solve`/`a field ... does not solve` and leave the reader to infer the declared-field spelling. Slice: append one shared action (`spell a declared type name`; `name a declared field`) and suppress the solve refusal when the resolver already reported at that span, so one root cause renders once; pin the impl-target, annotation, and type-argument repros. The `fn_type_args::bracketed_fn_types_refuse_at_their_own_spans` expectation spells the current type-argument text and moves with it.
