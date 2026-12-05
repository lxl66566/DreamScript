---
id: generic-application-union-spellings
description: An applied struct-shaped case payload accepts no struct pattern
status: done
priority: 3
type: task
tags: [checker, lowering]
assignee: lane-r1-genunion
created_at: 2026-12-04T09:47:43.774935666Z
updated_at: 2026-12-05T05:45:00.344308191Z
done_at: 2026-12-05T05:45:00.344308191Z
---
Two probes from the examples round find no spelling at this tip:

- `enum marked[t] { value { at: t, label: string } idle }` with `match m { value { at, label } => ... }` refused DS2001 (the arm does not destructure a struct), while a nominal enum of the same case shape accepted the struct pattern; the applied case bound positionally (`value(at, label)`) only.
- The companion probe — a union holding two applications of one generic enum head constructing a payloaded case — split out to its own card behind this one.

Ruled (machine, 2026-12-05): an applied payloaded case's struct pattern reads the application-derived solved-slot struct signature — the per-application minted atom the call form and the member arms already point at — not the def-keyed StructShape.

Landed (machine, 2026-12-05): the `Pattern::Struct` arm in crates/ds-check/src/type_of/pattern.rs reads the atom's own `AtomKind::Struct` signature when the atom carries no def row (a minted applied case), solving each named slot's expression once; puns and plain bindings keep their spellings, an unknown field rejects naming the payload's own shape, positional (tuple) payloads keep the not-a-struct refusal, and `case_cover` still derives the atom so the match closes with both arms. Pins: crates/ds-check/tests/enum_cases.rs (beside `a_union_holding_an_application_closes_case_wise`), crates/ds-lower/tests/applied_union_read_e2e.rs (a struct-pattern arm over a union holding one application runs on the VM), and crates/ds-lower/tests/generic_enum_values_e2e.rs (the brace pattern on a generic payloaded case, previously refused, now lands reading the application's own mint). The lowerer needed no new logic: the checker's directed-tag record already drives `pattern_head_atom`, and `union_member_read` supports applied case atoms.