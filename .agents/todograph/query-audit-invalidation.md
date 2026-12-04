---
id: query-audit-invalidation
description: "Query-engine invalidation residuals: the effects renewal identity's name/expression rows, same_diags' text-free compare, the display-file empty answer"
status: open
priority: 3
type: task
tags: [M7, query, ds-query]
assignee: lane-queryrefusal
created_at: 2026-12-04T07:54:51.795661212Z
updated_at: 2026-12-04T21:44:51+08:00
---
Lane queryaudit2 residuals (the memoized query library's invalidation audit). Landed this round: a package-grain key naming a package id the engine does not hold refuses (`QueryError::UnknownPackage`, pinned in `crates/ds-query/tests/package_grain.rs`), `ScopeIndex` refuses an unregistered file instead of answering empty frames, and two prose contracts gained pins (`engine.rs`: a compute swap re-derives a four-deep chain once; a registration elsewhere renews, never re-derives, an unrelated parse).

The two definition grains are a distinct key type each (lane defgrain): `DefId` stays the packed block key `TypeOf`/`LinearityCheck` read, `DefIndex` the definition's package index `EffectsOf` reads, so the block loop's key handed to the row query does not compile. A `compile_fail` doctest on the `EffectsOf` marker pins the type split, `a_blocks_packing_is_not_a_package_index` (`crates/ds-query/tests/effects.rs`) pins the numbers that used to alias (a second block packing to 1, the second file's definition index, whose row the old spelling served), and `ds-cli`'s `check.rs` and `repl.rs` spell the index grain at their call sites.

Open items, none blocking:

2. `PackageEffectsOutput::eq` compares `Effects::defs()` alone. The memoized value also exposes `of_name` and `expr_row`, so a recompute that moved only a name or expression row renews and a dependent query would read the old rows; no consumer reads them off the query value today, so the widening (and its walk cost) waits for one.
3. `same_diags` (`value.rs`) compares codes and label signatures, never messages or notes: "the texts are derived" is prose. A message that moved while its code and labels held would renew the memo with the stale text. A full-message compare costs the whole diagnostic walk on every renewal. Left open 2026-12-04 (lane queryrefusal): the compare widening is plain — message and note texts join the signature — but no measurement isolates its walk: the renewal fixture's compared lists are empty and a diagnostics-heavy fixture would have to be added and timed before the widening can claim a cost, so the recorded stale-text class stays until that number exists.
5. `PackageLinearity` records a `FileContent` dependency through its ambient-shape probe, so it re-derives on every edit even when everything renews — recorded as residual (b) on r2-perf-run-layer; reopen through that card if the keystroke path needs it.

Landed 2026-12-04 (lane queryrefusal), item 4: a registered non-member file (a display file, the editor's span-carrier band) now refuses `QueryError::NonMember { file, grain }` from `ScopeIndex` (file grain) and `TypeOf`/`LinearityCheck` (definition grain) instead of answering empty facts; the member door is one helper over `Ctx::is_member`, a registered member file's answers are unchanged, and no current caller (ds-cli's block loops, the LSP's open-document paths) asks a display file — the display band is published by the link pass, which the query docs now state. Pinned by `crates/ds-query/tests/non_member.rs` and the front-end pitfall on file-grain refusals.
