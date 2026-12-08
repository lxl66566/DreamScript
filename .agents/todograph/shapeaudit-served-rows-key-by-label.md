---
id: shapeaudit-served-rows-key-by-label
description: The served tag seeding resolves every row by label (atom_by_name), so two declarations sharing a label seed one atom twice while the module's rows key by atom
status: in_progress
priority: 3
type: task
tags: [lowering, tags, serve]
assignee: lane-shape
created_at: 2026-12-05T00:00:00Z
updated_at: 2026-12-06T19:11:00.530525516Z
---
`Shapes::seed_served` keys each served row through `Universe::atom_by_name` (`crates/ds-lower/src/shape/tag.rs:85`), one atom per label, while `Shapes::tag_rows` (`crates/ds-lower/src/shape/tag.rs:109`) documents and implements the atom-keyed rule: two files of one package may declare one label (distinct atoms, distinct ids), and a label-keyed fold drops one row at random. A served table carrying both rows answers `ServedDrift` ("the row names an atom twice") on the second row, so the compile falls back to the fresh lowering — the cache silently disables itself for every module with a shadowed tag label (the fallback stays correct, so no word mis-places today).

Reachability: the served splice carries the ambient member alone (`lower_with_served`, `crates/ds-lower/src/lib.rs:842`), and the ambient is one file whose labels are unique, so no source program reaches the refusal. The drift opens when the serve grows past the ambient member (a package-level module artifact) or the ambient text is composed from several files.

Fix direction: a served row cannot disambiguate two same-label atoms today — `ds_mod::MemberTag` carries `decl` and `name` (both labels) plus the id, no declaration identity. Either the row format gains the atom's declaring file/span (a dsmod byte change), or the seeding re-derives the atom from the fresh walk's own first-use order (dense ids over the atoms this compile actually mints under the served prefix) instead of resolving labels. The latter needs a ruling on whether a served row for an atom the fresh walk never visits may be treated as unkeyed.

Second face of the same seam. A per-application case atom (the case an enum application's payload mints) reaches the module tag table through `Shapes::tag_id` while an instance body lowers, and `Shapes::tag_rows` labels it from the analyzed package's universe alone (`self.analyzed.decls.universe.atom_decl(*atom)`, `crates/ds-lower/src/shape/tag.rs:121`) — the lens keeps those atoms in its own registry (`crates/ds-lower/src/types.rs`, `Uni::Owned`), so the row carries an empty `decl` and `name` beside its id. A consumer's `seed_linked` drops a row whose name resolves to no atom (correct there: the producer's per-application atoms never cross), but the same row under a package-level serve would ride the served table unkeyed while the spliced bodies' code immediates already name its id. Fixing both faces wants the row to carry the atom's declaration identity, or the seeding to key by id order rather than label.
