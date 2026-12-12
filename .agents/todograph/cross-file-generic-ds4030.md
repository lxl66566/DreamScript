---
id: cross-file-generic-ds4030
description: A generic free fn called from another file in one package answers the internal DS4030 lowering error with no span; the same call in one file works
status: in_progress
priority: 1
type: task
tags: [M6, correctness, lowering]
assignee: lane-ds4030
created_at: 2026-12-10T19:51:44.861687762Z
updated_at: 2026-12-10T19:53:16.360217644Z
---
## Current state
Verified P1 finding #4 in docs/reviews/2026-12-11-language-and-dx-review.md.

Repro (review section 10): package with shapes.ds `pub fn total[t](xs: list[t]) -> int { xs.len() }` and main.ds calling it; `ds run main.ds` answers `error[DS4030] internal lowering error: the plan's discovery planned no body for this call into a free generic fn; the walk and the discovery disagree`.

This is an invariant breach surfaced to users, a check/lower disagreement between the discovery walk and the per-file body walk.

## Next slice
Prefer fixing the discovery disagreement. If the fix is too deep for one round, land a clean spanned refusal that names the actual boundary instead of the internal sentence, and record the residual here.
