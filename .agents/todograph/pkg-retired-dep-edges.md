---
id: pkg-retired-dep-edges
description: "Resolution demands a superseded version's dep edges: a version-selected pair refuses on a dep the settled graph never declares"
status: done
priority: 2
type: task
tags: [M7, M, package, resolution]
created_at: 2026-12-03T18:20:00.000000000Z
updated_at: 2026-12-03T10:41:00.000000Z
done_at: 2026-12-03T10:41:00.000000Z
---
Probed through the real binary: `@multi` exists at 1.0.0 (depending on an `@ghost` row) and 2.0.0 (dependency-free); the root demands `@multi` 1.0.0 and `@zz` 1.0.0, and `@zz` demands `@multi` 2.0.0. With both `@multi` versions and `@zz` installed but `@ghost`'s row removed, `ds run` refuses:

```
`@multi` demands `@ghost` at 0.9.0, which the provider does not serve
```

while the settled selection is `@multi` 2.0.0, which declares nothing. The resolved graph is right (both versions installed and `@ghost` present, the run prints 2.0.0's answer twice), so only the retired version's edges are the problem.

Cause: `Walk::record` enqueues each fetched version's dep bounds as it goes and a risen demand re-enqueues the name for a refetch, but nothing retracts the edges the superseded version recorded, so their names keep resolving (and may refuse). Those rows also stay in `resolved` when they cannot be pruned by reachability, over-keying the dep identities the cache folds and the lock records. Artifacts already read the settled graph (`fold_artifacts`, pinned by `a_lifted_dep_retires_its_superseded_artifact_pin`); deps need the same retirement, which is an MVS driver change (iterate the walk to a reachability fixpoint, or record edges per (name, version)) rather than a local patch, and it moves the fetch-order pins in crates/ds-pkg/tests/resolve.rs.

Fixed 2026-12-03 (lane/pkg-resolve): `resolve` settles by recomputing every demand from the current selection — the root plus each resolved package's own edges — so a version a later demand moves off contributes no edges and its names neither resolve nor refuse. A demand that fails at the selection it is still demanded at is carried aside and returned after the settled edges' own conflict pass (`Settled`, the old recorder minus its queue); a demand the settle tries to fetch twice keeps the version the max declared minimum picked and the final cycle check refuses the feedback graph. Pins in crates/ds-pkg/tests/resolve.rs: `a_superseded_version_demands_no_dep_edges` (the repro resolves, the lock carries 2.0.0 and no `@ghost`), `a_lifted_version_clears_its_replaced_dep_pins` (a 1.0 pin at a stale hash cannot refuse), and `a_served_gap_refuses_naming_its_settled_declarer`. Probed through the real binary over a private `DS_CACHE`: before `@multi demands @ghost at 0.9.0 ...` exit 1, after `direct 2` / `via zz 2` exit 0.
