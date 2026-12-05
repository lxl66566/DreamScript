---
id: r7-cache-unbounded-growth
description: "No tier of $DS_CACHE ever evicts: every key, build id, and host adds files that stay forever"
status: done
priority: 3
type: task
tags: [cli, cache, storage]
created_at: 2026-12-05T23:30:00Z
updated_at: 2026-12-09T00:00:00Z
---

Found by lane r7-cacheaudit: the audited write paths add entries and nothing removes them.

The disk tiers write one artifact per key and never reclaim: the run cache lands `$DS_CACHE/ir/bytecode/<key>.dsmod` plus its `.verdict` sidecar (`crates/ds-cli/src/run_cache.rs:827`'s `write_atomic` over `ds_mod::cache_path`, `crates/ds-mod/src/cache.rs:15`), the dep tiers land their member modules and the same members' `.dsi` prefixes in that directory, and the prefix tier lands `$DS_CACHE/dsi/<key>.dsi` (`crates/ds-cli/src/dsi_cache.rs`). Every key folds `BUILD_ID` and the host words, so each compiler landing and each host on a shared cache root multiplies the files for identical sources, and the growth is permanent — `rg -i 'prune|evict|retention|trim'` over `crates/ds-cli/src`, `crates/ds-mod/src`, and `crates/ds-pkg/src` answers no cache-reclaiming path (the package store states the same policy at `crates/ds-pkg/src/provider.rs:165`: "the store never evicts"). `--no-cache` only skips reads and writes.

Needs a ruling rather than an edit: an age- or size-bounded sweep has to name what a live entry is (a rebuild that re-keys cannot tell a stale entry from another host's live one on a shared root), whether the sweep rides a CLI verb or a background pass, and whether the checked-in `pkg` store shares the policy. Evidence to gather first: the on-disk size of a conformance run's cache root per build id, which no doc records.

Ruling (machine, 2026-12-09): the store is bounded at write time by LRU-by-mtime eviction over the tiers' entry files, on a 512 MiB default total overridable through `$DS_CACHE_LIMIT` (bytes, or `<n>M`/`<n>G`). The sweep evicts whole entries only (a dsmod, its verdict sidecar, and the `.dsi` beside it stay or leave together), oldest first, skips the entry being written and any entry with a file younger than a two-second grace window, and touches only the cache's own `ir`/`dsi` segments — the package store under `pkg` keeps its never-evicts policy. It rides the tiers' own write path opportunistically: a per-root byte tally seeds with one walk, and a crossing sweeps and reseeds; no sweep rides a read, a CLI verb, or a background pass. Landing: `crates/ds-cli/src/run_cache.rs`'s `note_store_write`/`sweep_store` (the shared helper) called by the run, dep, shared-dep, and prefix stores (`crates/ds-cli/src/dsi_cache.rs` included), docs in `docs/en/tutorial.md` and `docs/en/status.md`. Pins: oldest-first eviction down to the budget with sidecars and foreign directories untouched, the env spelling parser (bytes/M/G, malformed falls back), the grace window beside the skip of the entry being written, a fresh prefix hit after an eviction pass, and the off switch owning no root.
