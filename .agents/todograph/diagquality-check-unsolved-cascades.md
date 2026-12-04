---
id: diagquality-check-unsolved-cascades
description: Checker solve refusals name the written type but no action and repeat after the resolver's unknown-name report
status: done
priority: 2
type: task
tags: [audit, diagnostics, ds-check]
assignee: lane-checkdiag
created_at: 2026-12-04T14:24:00.000000000Z
updated_at: 2026-12-04T15:11:27.000000000Z
done_at: 2026-12-04T15:11:27.000000000Z
---
The solve-failure family names the written type but never the spelling that would satisfy it: crates/ds-check/src/type_of/item.rs:139 (impl target), :329 and :666 (binding annotation), :465 (return type), crates/ds-check/src/type_of/ctor.rs:502 and :694 (type argument), and crates/ds-check/src/type_of/call/select/type_keyed.rs:246 (type-keyed receiver) all end at `does not solve against the package declarations`. Probes show the resolver already reported the root cause and the solve refusal then repeats as a second diagnostic: `const x: bogus = 1` answers DS2004 `unknown type` followed by DS2001 `annotation ... does not solve`, and `impl draw for *const int` answers the conversion refusal followed by `impl target ... does not solve`. The field siblings carry the same gap without the cascade: crates/ds-check/src/type_of/call/case.rs:82, type_of/ctor.rs:173, type_of/place/field.rs:124, type_of/place/assign.rs:426, and type_of/call/select/route.rs:441 say `field ... does not solve`/`a field ... does not solve` and leave the reader to infer the declared-field spelling. Slice: append one shared action (`spell a declared type name`; `name a declared field`) and suppress the solve refusal when the resolver already reported at that span, so one root cause renders once; pin the impl-target, annotation, and type-argument repros. The `fn_type_args::bracketed_fn_types_refuse_at_their_own_spans` expectation spells the current type-argument text and moves with it.

Landed (2026-12-04, lane/checkdiag): every solve refusal in the two families ends with the shared action `spell a declared type name`, and its primary span is the name the solve stopped on (`solve_span`), not the whole written type (`fn(bogus) -> int` now points at `bogus`). The derived cascade is suppressed at the source: `check_bodies` builds `ReportedSpans` from the resolve diagnostics and the declaration pass's own primaries, and `solve_here` answers `None` marked reported under a covered spelling, so `const x: bogus = 1`, `struct s { f: bogus }` plus the field read, and `impl draw for *const int` each render one diagnostic. `lists.rs` and `fn_type_args.rs` moved their `list[x]` count expectation to the resolver's lone DS2004, and `type_of.rs`'s `Self` parameter case keeps the resolver refusal alone. Pins: `tests/solve_refusals.rs` (resolver-alone, action plus span for annotation/impl target/type argument, field-at-declaration, tuple-cap door, conversion-refusal-alone).
