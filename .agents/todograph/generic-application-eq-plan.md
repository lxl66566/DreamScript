---
id: generic-application-eq-plan
description: A generic struct or enum application anywhere inside an equality plan refuses DS4009, though the checker accepts and status.md claims structural equality crosses it
status: open
priority: 2
type: task
tags: [M3, lowering, correctness]
created_at: 2026-12-02T13:51:33.708Z
updated_at: 2026-12-02T13:51:33.708Z
---
Current state (found 2026-12-02, lane G audit, base 2002cf8b).

`==`/`!=` over any equality plan that reaches a generic application atom refuses at the lowering while the checker accepts the source and `ds run` exits 1 with `error[DS4009]: an equality plan is outside the M3 runtime contract (the value's checked type and runtime representation disagree); the checker accepted it, the uop set does not cover it yet`. Probe binary: the worktree's own `ds run` with a private `DS_CACHE`.

Repros, all check-clean, all refusing at the same seam:

- bare generic struct application: `struct gpair[t] { a: int, b: t }`, `const x: gpair[int] = gpair { a: 1, b: 2 }`, `const y: gpair[int] = gpair { a: 1, b: 2 }`, `x == y`.
- bare single-case generic enum application (constructible since 2026-12-02): `enum pair[t] { both(int, int) }`, `both(1, 2) == both(1, 2)`.
- an application as a struct field: `struct holder { g: gpair[int] }`, `holder { g: gpair { a: 1, b: 2 } } == holder { g: gpair { a: 1, b: 2 } }`; the same over `struct holder { w: multi[int] }` with `enum multi[t] { one(int), two }`.
- an application as a tuple element: `(gpair { a: 1, b: 2 }, 3) == (gpair { a: 1, b: 2 }, 3)`, and `(keep(1), 3) == (keep(1), 3)` over `enum solo[t] { keep(t) }`.

Observed: DS4009 at the comparison, no run. Expected: `true` (`false` when a field differs), since `docs/en/status.md` M3 "Calls and values" claims the bare-tuple whole-span element leg as "construction, const destructuring, calls/returns, structural equality, and generic instantiation crossing every word" over "a struct, nested tuple, or generic application", and the tutorial rules equality as one structural `==` over all data. A multi-case application as the *whole* operand does answer (its equality rides the tag dispatch), so only the flattened-plan route is closed.

Owning site: `crates/ds-lower/src/func/op.rs`. `eq_word_plan`'s `Shape::Struct`/`Shape::Tuple` arm forwards to `atom_word_plan`, whose match on the atom's *declaration* kind takes `AtomKind::Struct`/`AtomKind::Tuple` to `payload_word_plan` and sends everything else — a generic application's `AtomKind::Apply` included — to `span_word_plan`, which plans only `Shape::Word` and `Shape::Tuple`; an application's own shape is `Shape::Struct` (generic struct, single-case enum application) or `Shape::Union` (multi-case application), so it lands on the `_ => Err(mismatch("an equality plan"))` arm. The same forwarding runs from `type_word_plan`'s atom arm (a written field type) and from `collection_ty_word` (a list/map/box element), so one site covers every repro above.

Next slice: teach the plan the application's solved field signature — `Shapes::apply_fields_of` for the Struct-shaped case (the same rows the shape layer's `solved_struct_fields` lays out, so the plan stays paired word for word with `word_addrs`) and the application's case atoms' region for the Union-shaped one, mirroring `payload_word_plan`'s struct arm. Then pin end to end: a bare application operand, an application as a struct field, as a tuple element, and as a list element, each over a generic struct and a single-case generic enum, with a differing-field false case; no checker change, and no ds-pins/artifact reseat expected.
