---
id: cliaudit3-info-served-kind-drift
description: "ds info answers two documents for one file: a warm serve drops the const initializer and the alias target the .dsi format cannot carry"
status: done
priority: 2
type: task
tags: [cli, audit-2026-12]
assignee: lane-dsidoc
created_at: 2026-12-04T07:57:28.669723709Z
updated_at: 2026-12-04T13:13:25.708254Z
---
`ds info` on one file target answers two different documents depending on cache warmth, and the module doc only hedges ("over the kinds the artifact carries"): a manifest-free package whose member declares `pub const answer: int = 42` and `pub type ident[t] = t` beside fns, a struct, an enum, a tag and a trait renders seven lines cold and five warm (probed live on the dev host, `DS_CACHE` fresh vs after one `ds run` of the same entry).

Cause: `cached_surface` answers `ds_dsi::surface::member_surface` over the checked prefix, and the `.dsi` payload carries no binding initializer and no alias target, so `line_of` refuses those defs; the source rendering (`ds_fmt::signature::member`) spells them. The boundary is documented in `crates/ds-dsi/src/surface.rs`, so the fix is the artifact format's: a const's initializer and an alias's target either ride the payload (preferred: one rendering, no fork) or the served path must not answer a document the format cannot complete.

Pins wanted either way: one fixture carrying every kind the surface vocabulary spells, `ds info` cold and warm, both compared byte-for-byte (the existing `ds_info_serves_the_cached_prefix_and_the_source_alike` fixture carries a fn alone, which is why the drift never surfaced).

Ruling (2026-12-04, lane-dsidoc): the preferred fix landed. `PrefixDsi::lines` carries the signature renderer's own line for the kinds whose spelling reads source text — a top-level binding's initializer and an alias's target — rendered at the extraction where the source is at hand and keyed by def (a destructuring binding answers once, at its first binder); `surface::line_of` consults those rows before the tables, so the source path, the warm serve, and the LSP's artifact-only tier print one rendering. Carrying the AST subtrees instead is ruled out: `ds-fmt` slices a literal's and a foreign name's spelling out of the source bytes, and no LSP serve holds a dep's source. Pin: `ds_info_serves_the_cached_prefix_and_the_source_alike` now carries every kind the surface vocabulary spells and compares cold against warm byte-for-byte.

Residual: the reshape bumped `PAYLOAD_VERSION` to 3 and regenerated `ambient.dsi`, `std.dsi`, `ambient.dsmod`, `std.dsmod` in the load-bearing order; ds-dsi sits outside `DS_BUILD_ID`, so a build whose only movement is ds-dsi keys a stale artifact (card `dsi-payload-version-owed`), and the coordinator reseats the artifacts over the merged tree.
