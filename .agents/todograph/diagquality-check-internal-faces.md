---
id: diagquality-check-internal-faces
description: Checker wrappers leak internal thiserror text under a generic message, and an unreachable conversion fallback still ships
status: open
priority: 2
type: task
tags: [audit, diagnostics, ds-check]
assignee: lane-msgquality
created_at: 2026-12-04T14:24:00.000000000Z
updated_at: 2026-12-04T14:24:00.000000000Z
---
Three check doors wrap every remaining typed error into one generic message and the wrong code: crates/ds-check/src/decls/instance.rs:458 mints DS2010 with `instance declaration rejected: {other}`, crates/ds-check/src/decls/reserve.rs:87 mints `instance environment closure rejected: {other}`, and crates/ds-check/src/decls/foreign.rs:263 mints `linked instance declaration rejected: {other}`. The interpolation is thiserror's internal face (`type id ... is not declared in this universe`, `atom ... already has a declared shape`), names no source shape, offers no action, and discards the encapsulated `Error::code()`. `crates/ds-check/src/type_of/expr.rs:24`'s `invalid_expr` still renders `the expression was rejected at conversion` with a `rejected expression` label, although a tree holding `Expr::Invalid` never leaves parse; the conversion placeholder already emitted its own root cause. Slice: route each typed error through its own code and a user-facing message (or mark the invariant face internal like DS4030), and delete or document the unreachable conversion refusal. The wrapper is mirrored at the CLI lowering seam (crates/ds-cli/src/source.rs:1351 and :1358 render `error.to_string()` under a fixed label), so review the two wrappers together.
