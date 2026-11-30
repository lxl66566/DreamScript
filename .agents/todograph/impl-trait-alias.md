---
id: impl-trait-alias
description: "An impl spelling its trait through a type alias is a silent no-op: no obligations, no instance, clean check"
<<<<<<< Updated upstream
status: done
||||||| Stash base
status: open
=======
status: in_progress
>>>>>>> Stashed changes
priority: 2
type: task
tags: [M2, S, correctness]
assignee: r2w
created_at: 2026-11-29T14:11:15.861996049Z
<<<<<<< Updated upstream
updated_at: 2026-11-29T14:36:55.731685731Z
||||||| Stash base
updated_at: 2026-11-29T14:11:15.861996049Z
=======
updated_at: 2026-11-29T14:18:32.140233965Z
>>>>>>> Stashed changes
done_at: 2026-11-29T14:36:55.731685731Z
---
Found 2026-11-29 by the static review round (lane r2q; reproducible on pristine main): an impl spelling its trait through a type ALIAS is a silent no-op — local and linked alike. Checks clean, runs no member obligations (a bogus member passes), declares no instance (the call site refuses DS2013). Site: crates/ds-check/src/type_of/item.rs:144-153 — the single-segment resolution hands `lookup_type` the alias's def, which carries no `trait_members` rows. Probed live on both spellings.

Same seam family as the consumer-impl obligations fix (d906f616): the fix shape follows that route — resolve an impl head through aliases to the underlying trait def before the obligations walk and instance declaration. Pin: an alias-spelled impl over a linked trait checks its obligations (bogus member refusing), declares its instance, and dispatches; the local twin beside it.Fixed 2026-11-29 (lane r2w): the obligations walk (type_of/item.rs) and the instance declaration (decls/instance.rs) both resolve the impl's trait reference through the shared `decls::resolve_trait_def` — the name answers the type namespace, then the link table, and a type alias def follows the def its body names, hop by hop, a visited guard answering none on a cycle. An alias-spelled impl checks its obligations (bogus member, divergent signature, bodiless omission refusing), declares its instance, and dispatches — local twin and linked trait alike; the linked default body answers the omitted member's call.

Rulings, probed live:
- Alias chain: `type b = a; type a = marks` resolves to the final target; an impl spelled through the chain dispatches the same instance. A cyclic chain (`type one = two; type two = one`) names no trait and declares no instance, the call sites refusing DS2013 loudly.
- Same-named alias shadowing never reaches the impl: a local alias over an ambient trait label refuses its declaration (DS2005, the one-label rule), and a local alias named like the linked trait it imports refuses at the import row (DS4021, this package already declares it) — so the reference never faces two candidate defs.
- A package-declared alias over a trait stays unbindable across packages this round (DS4021 at the consumer's import row).
- A non-trait alias target (e.g. `type i2 = int; impl i2 for float`) keeps the direct non-trait spelling's silent skip (`impl int for float` is a no-op today too) — a pre-existing, separate gap, out of this card's scope; the producer-side member_facts resolution (import.rs) also still reads the raw name, so a producer package's own alias-spelled impl crosses no member fact — residual, queued to the coordinator.

Pins: crates/ds-check/tests/impl_trait_alias.rs (local obligations, instance + dispatch, chain, cycle, ambient-shadow DS2005), ds-cli tests/check.rs (the ambient same-named alias), ds-cli tests/package.rs (the linked spelling's obligation rows, dispatch, chain, shadow, lib-declared alias). Pitfall recorded in docs/en/pitfalls/lowering.md (a def-answering resolution seam must follow the alias to its target before any declaration-row walk reads it). The ambient dsmod re-seated (header re-key, payload unchanged).
