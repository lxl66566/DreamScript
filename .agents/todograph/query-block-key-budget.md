---
id: query-block-key-budget
description: "A legal 257-block file gates `ds check` at the DefId block-key budget while the package passes answer every block's facts"
status: done
priority: 3
type: task
tags: [M7, query, ds-cli]
created_at: 2026-12-05T14:42:00.000000000Z
updated_at: 2026-12-05T14:47:13.000000000Z
---
The per-definition keys packed `(file << 8) | block`, so a file's 257th block had no key: `DefId::from_block` answered `QueryError::DefIdOverflow` rather than aliasing the next file's block 0, and `ds check` turned that refusal into a fatal report, so a syntactically legal 257-section file exited FAILURE. The block-key grain was the only thing in the way: `CheckedPackage`, `PackageLinearity`, and `PackageEffects` walk `ast.blocks` with no key at all, so every one of those blocks already holds its typed and affine facts.

Supervisor ruling (machine, 2026-12-05): widen the pair. `DefId` is now a `u64` packing `(file << 32) | block` with a 32-bit file field and a 32-bit block field; `as_u64` is the raw accessor. `DefId` is an internal placeholder with no wire format and no serialized artifact, so the width is free. Keys are not re-derived from primary spans.

`DefId::from_block` keeps a typed refusal only for a pair needing bits above the 32nd. `BlockId`'s own counters are both `u32`, so no parsed source reaches that bound; the refusal states the representation's limit instead of narrowing silently. The widest pair `(u32::MAX, u32::MAX)` packs to `u64::MAX`.

Consequences: `crates/ds-query/src/queries.rs` unpacks the 32-bit halves; the unit pins moved to the new bound (`crates/ds-query/tests/resolve_type_of.rs` answers block 256's own facts and pins the widest accepted pair). `crates/ds-cli/src/check.rs`'s skip report no longer gates a legal source, while the REPL and dev block loops keep their non-gating report. The CLI pin checks a 257-block and a 300-block file clean and runs both (`crates/ds-cli/tests/check.rs`). `DS4023` stays pinned by the direct helper test in `crates/ds-cli/src/repl.rs`; no parsed source reaches it.
