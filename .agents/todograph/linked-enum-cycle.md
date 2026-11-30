---
id: linked-enum-cycle
description: The linked-import enum mint skips a self-referencing case payload silently; the toml doc type migrates to an enum once the mint learns the cycle
status: done
priority: 2
type: task
tags: [M7, M, correctness]
assignee: r2a
created_at: 2026-11-29T03:41:28.620903021Z
updated_at: 2026-11-29T12:25:17.852958605Z
---
Discovered 2026-11-29 building the toml driver (the toml-driver lane): the linked-import type mint in ds-check cannot carry an enum whose case payload references the enum itself, and the failure is silent.

Two gaps, one card:

1. The recursive linked enum. `install_foreign_enum` mints the enum's union-of-case-atoms only after its cases, and `foreign_field_type`'s `Named` branch forces a case's mint while the enum's own install is still in progress — `force_minted`'s re-entrancy guard answers none, so the case payload resolves to nothing and the whole enum's install returns early (a silently skipped def). Empirically: a non-recursive enum exports and binds at a consumer; a self-referencing enum (`enum tree { leaf, node { kids: list[tree] } }`) does not; a self-referencing STRUCT (`struct chain { v: int, rest: list[chain] }`) does — the struct's atom is declared before its fields are set, the enum's union atom is built from its cases. The local mint compiles recursive enums fine, so the gap is the foreign mint's ordering alone. The fix shape: mint the enum's own entity ahead of its cases the way the struct mint does, or lift the force_minted guard's cycle to a two-pass resolve.

2. The silent skip. The refusal emits no diagnostic — the selection just does not bind, so a consumer sees "annotation does not solve" at its own use sites, and a linked fn whose return type references the unbound enum still installs and traps at runtime (RetSpanTooWide: the unbound return degrades the caller's outgoing area to one slot). The charter's rule is that invalid states refuse at the check; an unbindable selection must say so at the import.

Landing condition for the toml package's migration: once (1) lands, the toml driver's tagged-struct document type folds back into a recursive enum mirroring the json face's shape, the codec face untouched (only the package internals change).

Landed 2026-11-29 (lane r2a, branch lane/r2a). (1) the mint ordering: `install_foreign_enum` now declares the enum's entity ahead of its cases the way the struct mint declares its atom — each case's atom, its name-index row, and the enum's own row (case names beside payload spellings from a pure syntax translation of the fact's words) install before any payload resolves, so a self-referencing case payload resolves to the union of the pre-minted case atoms while the install is in flight; mutual enum cycles resolve too. Pinned by `a_self_referencing_linked_enum_mints_its_own_union` (ds-check resolve suite). (2) the silent skip: `build_over` walks the bound import selections after the linked mint loop and refuses (DS4028, new code) at the selection's own import row when the selected type's mint never completed, and a selected linked fn whose signature names such a type refuses at its own row — the fn half closes the RetSpanTooWide trap the card named. Pinned by `an_unmintable_linked_selection_refuses_at_its_own_import`. The toml driver's document type migrated back to `pub enum toml` mirroring the json face (one case per grammar shape, the array/table cases carrying the document type itself), the codec face and both e2e goldens unchanged; the enum's docs stay in the head-comment form (per-case doc runs wait on the separate ds-fmt fix, another lane).

Residuals: a linked enum's payloaded cases remain neither constructible nor matchable at a consumer (the pre-existing gap the toml_use fixture's comment records — separate card); the enum completeness seal reads the mint's last-written rows, so a future install that gains a new failure point between the early row and the final insert must extend `mint_completed` (ds-check decls/foreign.rs) or the refusal goes silent again.
