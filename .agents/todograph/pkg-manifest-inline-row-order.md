---
id: pkg-manifest-inline-row-order
description: The manifest parser accepted inline [deps] and [artifacts] rows out of name order while the serializer emits them ascending
status: done
priority: 2
type: task
tags: [M7, pkg, manifest]
created_at: 2026-12-04T08:29:29.990766055Z
updated_at: 2026-12-04T08:29:31.448686936Z
done_at: 2026-12-04T08:29:31.448686936Z
---
Found by the pkg-audit round (lane pkgaudit2) probing the manifest grammar.

`Manifest::parse` enforced name order on the path-dep subsection headers, on the artifact blocks, and on the target rows, but not on the inline rows themselves: a `[deps]` table whose pins descend by name, or an `[artifacts]` table whose flat rows descend, parsed clean while `Manifest::to_text` emits both zones ascending by name — so the parser accepted bytes no serialization of the model reproduces, against the crate's own "every non-canonical spelling is drift" rule. The archived reference manifest recorded in `conformance/modules_hash_core.ds` lists its two pins `std` then `csv`, and ds-pkg's `reference_manifest_shape_is_valid` fixture copied that order.

## Landed
`State` gains `last_row`, reset at each section header beside `last_target`; `dep_entry` and `artifact_entry` refuse a row sorting before it ("the dep rows sort by name (`aa` after `zz`)" / the artifact twin). The check is strict, so an equal key still reaches the tables' duplicate detection and reports "duplicate dep `key`". Pins: `crates/ds-pkg/src/manifest.rs::inline_rows_keep_canonical_order` (both zones' descending rows refused, the duplicate row keeping its own class); the fixture helper `manifest_of` in tests/resolve.rs, tests/provider.rs and tests/registry.rs sorts its rows (its callers pass unsorted lists), and `reference_manifest_shape_is_valid` spells the canonical order. A repo-wide scan of every `*.rs`/`*.pkg`/`*.ds` file over the escaped-newline spelling finds no remaining unsorted inline table.
