---
id: probe-none-claim-decl-kinds
description: User declarations claiming the none atom's name across fn, struct, and enum-head positions flood the ambient like the carded tag/enum-case faces
status: cancelled
priority: 2
type: task
tags: [check, diag]
assignee: lane-probe
created_at: 2026-12-07T20:39:16.637891032Z
updated_at: 2026-12-07T20:40:21.054645687Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

The reserved-label question the landed enum-case gate and the in-flight tag gate answer is reachable through three more declaration kinds: the none atom's name is claimable by a fn, a struct, and an enum HEAD, and each claim floods the ambient check with the same unsolvable-`t | none` class the carded tag/enum-case faces produce.

Repros (ds check, one small script each, under probes/lane-probe/):

- `fn none(x: int) -> int { x }` plus a call: 125 errors, 1 primary span in the user file, 124 into std/ambient.ds (DS2001 unsolvable `string | none` / `char | none` return types and unwrap_or receivers at ambient.ds:322/328, DS4017/DS2002 cascade). A value-namespace declaration poisoning type-level union solving is the widest variant: no duplicate gate exists for it at all (`fn none` declares clean in its own file).
- `struct none { x: int }` plus a brace construction: 105 errors, 0 primary spans in the user file, all into the ambient (DS4017 `none` is private to its defining file, DS2001 cascade).
- `enum none { a, b }` (the HEAD, not a case) plus `none::a` / `is none`: 105 errors, 0 primary user spans, same class. The landed case-name gate does not see head positions.

Expected: the reserved-label reading refuses all three at the declaration's own span (DS2022 or a sibling), the same ruling the tag gate needs. `const none = 5` already checks clean and floods nothing, so bindings are fine and only the fn spelling needs the gate on the value side.
