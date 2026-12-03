---
id: pkg-resolve-transient-cycle-hole
description: "A cycle on a transient edge settles with a stale pin: the fetched-set guard skips a returned demand and resolve answers Ok with no edge demanding it"
status: open
priority: 2
type: task
tags: [pkg, resolve]
created_at: 2026-12-03T18:47:43.116672365Z
updated_at: 2026-12-03T18:47:43.116672365Z
---
Review of 3075efb3 (the pkg-retired-dep-edges landing): the fetched-set guard's invariant ("a demand picked twice is demand feedback only a cycle can drive") is false for cycles that live on a transient edge. Repro shape: root demands name@1 (P, pin p1); P demands X; X demands name@2 (P', pin p2); P' demands nothing. The settle resolves name@1=P, then X, then max lifts name to 2 and resolves P'; X is stale (its only declarer was the superseded P) and is removed; the demand returns to key {1,p1}, already in fetched, so the loop breaks with resolved[name]=P'@2. failures is empty, the Settled pass replays only root's {1,p1} pin (compared against nothing), and refuse_cycles sees only root->name@2 — resolve returns Ok with the name settled at a version no settled edge demands: the lock serializes root text demanding name@1/p1 beside a dep row at 2.0, and the root's own pin p1 is never validated (content stays pinned by X's p2, so the impact is contract/consistency, not security). All three new resolve tests keep the lifter in the settled graph, so the lift-then-lifter-drops-out shape is unpinned. Suggested fix: after the loop, refuse when a settled demand's selection disagrees with the resolved table's selection, or extend the cycle check over transient edges. Sibling (same seam, low): the final failure report reads failures.into_iter().next() keyed by name only, so a failure recorded at an obsolete demand key returns a refusal naming a declarer outside the settled graph.
