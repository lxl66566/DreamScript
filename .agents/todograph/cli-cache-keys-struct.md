---
id: cli-cache-keys-struct
description: The (bool,bool,identities,pins,bool) five-positional cache-key shape is duplicated across run_cache and dsi_cache; one keys struct owns it
status: done
priority: 3
type: task
tags: [M7, refactor]
created_at: 2026-12-03T20:22:53.764604896Z
updated_at: 2026-12-03T20:22:53.764604896Z
---
Verified 2026-12-04 (lane tooling-review): crates/ds-cli/src/run_cache.rs:196 and the dsi_cache PrefixCache::discover_linked family share the identical 5-positional shape; call sites (lsp.rs:197, test.rs:168) are opaque-boolean soup. A small CacheKeys/SessionShape struct+enum shared by both folds.

## Landed (2026-12-04, lane cliref)
`crate::run_cache::CacheKeys<'a>` (identities, artifacts, ambient) is the one shape; the two trailing flags collapsed into the `AmbientMode` enum (`NoAmbient`/`Session`/`Package`, `of(no_ambient, script)` the single bool translation, `registered(identities)` the identity fold — named AmbientMode, not AmbientShape, because ds_stdlib::AmbientShape already owns that term for Merged/Core). Both `discover_linked`s and `PrefixCache::discover_at_linked` take `(enabled, keys)` (root beside enabled for the at_linked variant); all eleven production call sites construct the keys once, run.rs sharing one `keys` across its RunCache and PrefixCache lookups. `discover(enabled, no_ambient)` keeps its signature. The three `fn_params_excessive_bools` allows retired; test call sites spell the fields. The ds-cli run-path edit re-keyed DS_BUILD_ID: ambient.dsmod and std.dsmod regenerated in this commit (payload re-seat, the `.dsi`/blob family keys on member identity and stays untouched).
