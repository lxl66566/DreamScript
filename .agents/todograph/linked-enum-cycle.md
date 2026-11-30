---
id: linked-enum-cycle
description: The linked-import enum mint skips a self-referencing case payload silently; the toml doc type migrates to an enum once the mint learns the cycle
status: open
priority: 2
type: task
tags: [M7, M, correctness]
created_at: 2026-11-29T03:41:28.620903021Z
updated_at: 2026-11-29T03:41:28.620903021Z
---
Discovered 2026-11-29 building the toml driver (the toml-driver lane): the linked-import type mint in ds-check cannot carry an enum whose case payload references the enum itself, and the failure is silent.

Two gaps, one card:

1. The recursive linked enum. `install_foreign_enum` mints the enum's union-of-case-atoms only after its cases, and `foreign_field_type`'s `Named` branch forces a case's mint while the enum's own install is still in progress — `force_minted`'s re-entrancy guard answers none, so the case payload resolves to nothing and the whole enum's install returns early (a silently skipped def). Empirically: a non-recursive enum exports and binds at a consumer; a self-referencing enum (`enum tree { leaf, node { kids: list[tree] } }`) does not; a self-referencing STRUCT (`struct chain { v: int, rest: list[chain] }`) does — the struct's atom is declared before its fields are set, the enum's union atom is built from its cases. The local mint compiles recursive enums fine, so the gap is the foreign mint's ordering alone. The fix shape: mint the enum's own entity ahead of its cases the way the struct mint does, or lift the force_minted guard's cycle to a two-pass resolve.

2. The silent skip. The refusal emits no diagnostic — the selection just does not bind, so a consumer sees "annotation does not solve" at its own use sites, and a linked fn whose return type references the unbound enum still installs and traps at runtime (RetSpanTooWide: the unbound return degrades the caller's outgoing area to one slot). The charter's rule is that invalid states refuse at the check; an unbindable selection must say so at the import.

Landing condition for the toml package's migration: once (1) lands, the toml driver's tagged-struct document type folds back into a recursive enum mirroring the json face's shape, the codec face untouched (only the package internals change).
