---
id: diagquality-check-internal-faces
description: Checker wrappers leak internal thiserror text under a generic message, and an unreachable conversion fallback still ships
status: done
priority: 2
type: task
tags: [audit, diagnostics, ds-check]
assignee: lane-checkdiag
created_at: 2026-12-04T14:24:00.000000000Z
updated_at: 2026-12-04T15:11:27.000000000Z
done_at: 2026-12-04T15:11:27.000000000Z
---
Three check doors wrap every remaining typed error into one generic message and the wrong code: crates/ds-check/src/decls/instance.rs:458 mints DS2010 with `instance declaration rejected: {other}`, crates/ds-check/src/decls/reserve.rs:87 mints `instance environment closure rejected: {other}`, and crates/ds-check/src/decls/foreign.rs:263 mints `linked instance declaration rejected: {other}`. The interpolation is thiserror's internal face (`type id ... is not declared in this universe`, `atom ... already has a declared shape`), names no source shape, offers no action, and discards the encapsulated `Error::code()`. `crates/ds-check/src/type_of/expr.rs:24`'s `invalid_expr` still renders `the expression was rejected at conversion` with a `rejected expression` label, although a tree holding `Expr::Invalid` never leaves parse; the conversion placeholder already emitted its own root cause. Slice: route each typed error through its own code and a user-facing message (or mark the invariant face internal like DS4030), and delete or document the unreachable conversion refusal. The wrapper is mirrored at the CLI lowering seam (crates/ds-cli/src/source.rs:1351 and :1358 render `error.to_string()` under a fixed label), so review the two wrappers together.

Landed (2026-12-04, lane/checkdiag): the local declaration door answers the one typed error it can actually reach with its own code — an impl head whose tuple exceeds the solver cap renders DS2012 at the head naming the cap and the action — and every other class renders the checker's own DS2061 (`InternalCheckError`) face, `internal checker error: ...; report this compile as a bug`, at the impl site; the closure pass keeps no invented span, and the linked door keeps the row span. The typed-error `Display` never reaches a user message. The unreachable `invalid_expr` refusal is deleted: an `Expr::Invalid` arm answers a poisoned empty value with no second report. The CLI lowering wrapper is LowerError's own face (its `Internal` variant already carries DS4030), so it takes no change here. Pins: `decls::instance::tests::a_typed_error_no_door_answers_renders_the_internal_face` (code, message, span) and `tests/solve_refusals.rs::the_impl_head_tuple_cap_answers_its_own_code` (one DS2012 at the head, no door wrapper plus body copy).
