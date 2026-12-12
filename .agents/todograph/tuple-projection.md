---
id: tuple-projection
description: "Tuples have no projection syntax: p.0 and p[0] refuse; nested tuple patterns refuse DS4009. entries/zip/enumerate need block lambdas or struct wrappers"
status: open
priority: 1
type: task
tags: [dx, lowering]
created_at: 2026-12-10T20:31:52.15169593Z
updated_at: 2026-12-10T20:31:52.15169593Z
---
Review 2026-12-11, sections 5.1 and 6.2 (no register number; the review's own priority list ranks tuple projections first among daily ergonomics and the intake triage grades it P1 as a workflow blocker). Evidence: `pair.0` and `pair[0]` refuse; a nested tuple pattern in a match arm refuses at lowering with DS4009; consuming `entries()`, `zip()` or `enumerate()` needs a block lambda with destructuring or a helper fn. Item 140 landed the wide tuple machinery (per-span element claims, var destructuring), so the representation seam exists; the missing piece is surface projection syntax plus the nested-pattern lowering path.
