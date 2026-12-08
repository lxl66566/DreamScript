---
id: none-head-family-flood
description: Declaration heads spelling none (struct, enum head, alias, fn, trait) claim the reserved label and flood the ambient like the tag did
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-none-head
created_at: 2026-12-07T20:37:04.553237315Z
updated_at: 2026-12-07T20:38:17.360019378Z
---
Found 2026-12-08 by lane/nonecase's sibling probe after the tag gate landed (e4086443).

Declaration heads spelling the reserved `none` label claim it in the type or value namespace and poison the ambient exactly like the tag faces did, measured with `ds check` under the std ambient:

- `struct none { x: int }` — 105 errors, all pointing into std/ambient.ds
- `enum none { a }` — 105
- `type none = int` — 107
- `fn none() -> int { 7 }` — 124
- `trait none { }` — 182 (one of them at the user's own line)

`const none = 1` stays clean (0 diagnostics): the value-namespace claim does not flip the sentinel.

The DS2022 gate (crates/ds-check/src/resolve/package.rs) covers payloaded enum cases and tags only. A head claim is the same seam one family up: every predeclared `none` sentinel and `t | none` union in the ambient flips on the claim. Direction: extend the reserved-label reading to declaration heads that mint a nominal def — the per-family transparency exceptions need their own ruling (an fn head is a value-namespace claim, unlike a tag's type-namespace one).
