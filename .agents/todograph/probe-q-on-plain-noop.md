---
id: probe-q-on-plain-noop
description: The ? spelling over a plain non-union value checks clean and runs as a silent identity no-op instead of refusing
status: in_progress
priority: 3
type: task
tags: [check, diag]
assignee: lane-cancelpay
created_at: 2026-12-07T20:39:34.048856397Z
updated_at: 2026-12-07T21:11:32.41115395Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

`?` over a plain non-union value checks clean and runs as a silent identity no-op.

Repro (ds check and ds run): `const y = 5?` followed by `println("${y}")` — rc=0 both verbs, prints 5. `?`'s contract is propagation of union members outside the ok-type; on a non-union receiver there is nothing to propagate and the spelling is meaningless, while the extraction family's other members refuse the same receiver shape at check (unwrap_or/ok_or: "carries no `none` member") and a `?` with no enclosing return union refuses DS2008.

Expected: a receiver gate at check refusing `?` over a non-union type, symmetric with the extraction family's refusals.
