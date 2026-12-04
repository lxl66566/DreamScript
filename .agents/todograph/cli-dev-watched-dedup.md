---
id: cli-dev-watched-dedup
description: read_watched and poll_watched duplicate the watched-set traversal; one collect_watched helper defines changed vs compiles once
status: done
priority: 3
type: task
tags: [M7, refactor]
created_at: 2026-12-03T20:22:53.796875936Z
updated_at: 2026-12-03T20:22:53.796875936Z
---
Verified 2026-12-04 (lane tooling-review): crates/ds-cli/src/dev.rs:699-790 walk the same set (root members, manifest, per-path-dep members+manifest) with poll_watched repeating a near-identical eprintln-and-bail block six times. The two must never diverge: they define what 'changed' means versus what compiles.

## Landed (2026-12-04, lane cliref)
`collect_watched(path, manifest, dirs)` owns the set and the traversal order (script file; root members, manifest, then per dep directory its members then its manifest) and answers the composed gate string or a `WatchedMiss` (Walk over the root / Read at the named path, raw error carried). `read_watched` frames the miss as its context chain (a walk keeps its own report), `poll_watched` prints the one still-watching note — the six eprintln-and-bail blocks collapsed to one. Behavior held exactly: the dep-manifest read failure keeps naming its directory, the join order is unchanged, `read_watched` still passes no dep dirs (the first read predates the first resolution).
