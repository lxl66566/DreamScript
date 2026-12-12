---
id: tuple-projection
description: "Tuples have no projection syntax: p.0 and p[0] refuse; nested tuple patterns refuse DS4009. entries/zip/enumerate need block lambdas or struct wrappers"
status: in_progress
priority: 1
type: task
tags: [dx, lowering]
assignee: lane-tuple
created_at: 2026-12-10T20:31:52.15169593Z
updated_at: 2026-12-10T20:44:44.659364167Z
---
Review 2026-12-11, sections 5.1 and 6.2 (no register number; the review's own priority list ranks tuple projections first among daily ergonomics and the intake triage grades it P1 as a workflow blocker). Evidence: `pair.0` and `pair[0]` refuse; a nested tuple pattern in a match arm refuses at lowering with DS4009; consuming `entries()`, `zip()` or `enumerate()` needs a block lambda with destructuring or a helper fn. Item 140 landed the wide tuple machinery (per-span element claims, var destructuring), so the representation seam exists; the missing piece is surface projection syntax plus the nested-pattern lowering path.

## Ruling (2026-12-11, machine-made by the manager lane)
Adopt `.N` numeric member projection for tuples (`p.0`, composable with UFCS; methods still win for named members); nested tuple patterns in match arms and let destructuring ride the landed item-140 machinery. Do NOT adopt `p[0]` indexing on tuples: bracket indexing stays collections-only, one syntax one meaning. Scope this slice: projection typing in ds-check, the field read in ds-lower, the parser's numeric member-name path, and the nested-pattern DS4009 lowering fix. Pins: entries/zip/enumerate consumption via `.0`/`.1`, a nested pattern arm, an out-of-range projection refusal with the tuple's arity named.
