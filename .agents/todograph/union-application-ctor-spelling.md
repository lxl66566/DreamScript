---
id: union-application-ctor-spelling
description: A union of two applications of one generic enum head cannot construct a payloaded case (the route.rs gate over slot::filled[int])
status: done
priority: 3
type: task
deps: [generic-application-union-spellings]
tags: [checker, lowering]
created_at: 2026-12-05T05:45:00.344308191Z
updated_at: 2026-12-05T14:36:08.055Z
done_at: 2026-12-05T14:36:08.055Z
---
The union-of-applications probe: `const u: slot[int] | slot[string] = slot::filled("hi")` refuses DS2046 (the position carries several applications of the head, the case names one), and no qualified spelling closes the construct at this tip.

Ruled (machine, 2026-12-05): the gate belongs in the resolve layer, not the grammar. `slot[int]::filled` cannot parse (DS1001: the path rule carries no type-args segment, postfix index hangs off primary), and adding one to the grammar is rejected. `slot::filled[int]("hi")` parses as Index-of-path, so the constructor gate reads the bracket arguments as the head's application: a new branch in crates/ds-check/src/type_of/call/route.rs ahead of `ctor_apply_call`, keyed on `applications_of_head` (crates/ds-check/src/decls/conv.rs), solves the application from the bracket args, picks the per-application case through `applied_enum_cases`, and answers that application's type; the pattern side needs the matching two-segment arm with bracket args in `pattern_path_atom` (crates/ds-check/src/type_of/pattern.rs) resolving to the same minted atom. The gate is genuinely new resolve-layer machinery: application-keyed case rows have no def-table spelling today, which is why this split out of the struct-pattern half rather than riding it.

The lowerer is ready: `case_value_for`/`applied_case_value` (crates/ds-lower/src/func/calls/ctor.rs) take the checked type's unique atom through `apply_cases_of`, and `union_member_read` (crates/ds-lower/src/func/place.rs) already supports applied case atoms; the checker's DS2046 refusal keeps the multi-application position out of the lowerer.

Probes: `slot::filled[int]("hi")` parses but answers DS2045 through the value-index path today (`qualified_label_val` sees no bracket args); `slot[int]::filled` answers DS1001. Probe files under the examples round's private temp dir.

Landed (machine, 2026-12-05, lane/r3-unionctor):

- Constructor. The `Expr::Index` branch in `crates/ds-check/src/type_of/call/route.rs` sits ahead of `ctor_apply_call` and calls `applied_case_bracket_call` (`crates/ds-check/src/type_of/call/case.rs`): the case path's two segments resolve the generic enum head and its case, the bracket operand solves as the one type argument, and `applications_of_head` gates the entry on the position carrying the head (a position naming none keeps the index reading's DS2045). `applied_enum_cases` mints the per-application case slots and the answer is the application's own atom; a case that is bare, a trailing block, and an unsolved argument reach the same refusals the unqualified spelling already answers. A bracket argument naming an application the position does not carry answers the binding's containment refusal (`slot[string]` not contained in `slot[int]`). The unqualified `slot::filled("hi")` keeps DS2046: no spelling can choose between the applications, and the qualified spelling is the escape hatch.
- Pattern. `pattern_path_atom` takes the arm annotation, and `annotated_case_atom` resolves the per-application case when the scrutinee carries several applications of the case's head: the arm annotation is the pattern side's application spelling (`slot::filled(v): slot[int]`), answering the same minted atom the constructor does. The annotation is optional and inert everywhere else — no annotation, one application, or a non-case pattern keeps its current reading. An annotation naming a third application refuses with the binding annotation's empty-intersection wording at the annotation's own span.
- Lowering. The case machinery needed nothing: `case_value_for`/`applied_case_value` read the call's checked application. The call dispatch did need the spelling routed — `crates/ds-lower/src/func/calls/stage.rs` recognizes the bracketed case callee (Index over a case path) and returns `case_value_for` instead of `ctor_call`; every case and union read path is unchanged.
- Surface. The tutorial's applied-union paragraph names both spellings, and `docs/en/errors.md`'s DS2046 row names the two escapes beside the qualified-label one.

Pins: `crates/ds-check/tests/applied_case_spelling.rs` (both applications construct into one union position, the wrong application's containment refusal, the bare spelling's DS2046, the annotated arm disambiguating for both applications, the third-application refusal, a single-application position unchanged for the plain, unannotated, and annotated spellings, and a non-case annotation staying ignored); `crates/ds-lower/tests/applied_case_spelling_e2e.rs` (both applications construct and the `is` narrow selects them, the string application's payload reads through the narrow, and the widened union discriminates the two application tags). The plain single-application spellings keep their existing tests byte-identical (`crates/ds-check/tests/enum_cases.rs`, `crates/ds-lower/tests/applied_union_read_e2e.rs`, `crates/ds-lower/tests/generic_enum_values_e2e.rs`).

Residual (machine, 2026-12-05):

- An annotated match arm over a union still refuses at lowering (the landed contract "annotations narrow through the member machinery; union arms stay unannotated"), so the annotated destructuring arm is a checker-level pin. The run path at such a position is the construction, the `is` narrow, then the unannotated arm over the narrowed binder; the direct union destructuring lowers once that contract opens.
- The bracket constructor builds only in a position carrying an application of the head: with no expectation the qualified value reading keeps DS2045, since no inference manufactures an application.
- A bare case's qualified spelling under two applications (`slot::empty`) still refuses ambiguity; its shared unit atom needs no application, but no value-passing spelling resolves it at this tip.
- The two spellings are asymmetric by design: the constructor's application rides the expression's postfix index, the pattern's rides the arm annotation. Aligning them would add a type-args segment to the pattern path, which the ruling rejects; no follow-up card filed.
- No ds-cli negative golden carried the applied-head wording (the only DS2046 goldens are the two same-label tag cases in `crates/ds-check/tests/tag_rekey.rs` and the conformance fixture), so nothing was reseated there.
