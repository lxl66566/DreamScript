---
id: deinit-copy-double-fire
description: "A borrowed ~Copyable value copied into a fresh span armed a second deinit claim and fired the hook twice; the owning positions now refuse DS3005 and the lowering refuses any claim copy the placement does not own"
status: done
priority: 2
type: task
tags: [M3, correctness, linearity, lowering]
assignee: lane-v
created_at: 2026-12-02T00:00:00.000000Z
updated_at: 2026-12-02T00:00:00.000000Z
done_at: 2026-12-02T00:00:00.000000Z
---
Measured 2026-12-02 on main 1395cf8a through `ds run` under a private `DS_CACHE`. `fn take(x: res) -> int { var y = x; y.id }` printed `dying 7`, `got 7`, `dying 7` and exited 0 — the callee's `var` slot fired the one hook once at its own scope end and the caller's owning binding fired it again. The generic twin `fn id[t](x: t) -> t { x }` at a concrete `res` site answered `got 9` then `dying 9` twice, while the monomorphic `fn id2(x: res) -> res { x }` correctly refused DS3005 at the checker.

Diagnosis: a claim double-registration, not a count or a missing spend. A default parameter is a borrow, so the callee's frame registers the parameter word borrowed and owns no claim; the `var` path widens the borrowed words into a fresh span and `rc_bind` then arms a claim there unconditionally. The return path staged an in-place hand-off for the same reason. The count half is already right (`widen_into` copies `Ref | Raw` through `copied`), and a consuming twin fires once. The `id` leg is the same registration with a second cause: the generic body's walk classifies an unconstrained type variable copyable, so the borrow escape is invisible until a site substitutes a `~Copyable` type.

Fix, in two layers.
- Checker (`crates/ds-check/src/linearity/walk.rs`): a borrowed `~Copyable` read now refuses DS3005 wherever the destination is a fresh owning span — the `var` initializer (`Lin::local`), a tuple/list/struct literal item (`Lin::owning_read`), and a free bodied generic callee whose written answer is the same bare type parameter the argument binds (the generic body's identity shape) (`refuse_borrowed_var_answer`, reading the site's solved argument type and the `Decls::bodied_fns` set so a bodiless extern stays admissible). A `const` alias of a borrowed value stays legal, and a `move` parameter or `move`-mode generic identity owns the claim and still transfers.
- Lowering (`crates/ds-lower/src/func/ownership.rs`, `refuse_unowned_claim`): the safety net for shapes the checker model still marks owned — a match binder over a borrowed scrutinee, and every instance-specific copy the body walk cannot classify. `widen_into`, the return temp, tuple and struct elements, the box payload, and the hook-payload staging refuse when the source word is neither borrowed-free nor holding the claim.

Pins: `crates/ds-cli/tests/deinit_copy_refusal.rs` (both reproductions refuse DS3005 before any hook prints, the `move` twins fire once), `crates/ds-check/tests/linearity.rs` (`a_var_binding_copies_no_linear_borrow`, `a_constructor_element_copies_no_linear_borrow`, `a_generic_borrowed_answer_refuses_a_linear_argument`, and the legal `const` alias and `move` identity), and `crates/ds-lower/tests/deinit_e2e.rs` (`a_var_binding_over_a_match_alias_refuses_the_borrow_copy`, `a_var_binding_over_a_move_parameter_fires_the_hook_once`). Existing deinit pins stay green.

Residual: the checker's alias model still records a match or destructuring binder over a borrowed scrutinee as owned, so `var y = v` there refuses DS4009 at the lowering rather than DS3005 at the checker; closing it needs the arm-pattern binder facts to carry the scrutinee's ownership. The body-write shapes over a type variable (`var`/mut/destructuring inside the ONE Raw-word body, card 173) are untouched: their concrete-site instances still plan and their claim story is the open decision-173 contract. A generic body that moves a borrowed `t` into an owning container (`box[t](x)`, `[x]`) keeps its own lowering refusal ("a deinit-carrying box payload from a borrow", "a list literal element"), which is loud and never duplicates.
