---
id: ds4009-cancel-payload
description: cancel over a non-union enclosing return checks clean and traps DS4009 at run; gate the payload at the call
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-cancelpay
created_at: 2026-12-07T21:03:39.388401923Z
updated_at: 2026-12-07T21:11:32.410872324Z
---
Machine ruling (machine-made, lane-ds4009, 2026-12-08): `cancel(payload)` lowers only when the enclosing function's return is a union the nursery boundary can carry the payload out through (the lower's own refusal spells the demand: the enclosing return is not a union, so the boundary has no tag word to union the payload out through; spell the return with a success member). The checker-side gate belongs at the cancel call's own span: the payload must be a member of the enclosing fn's return union, mirroring spawn's placement gate. Valid cancel over a union return runs today — the pinned shape is a nursery spawn whose body cancels `my_err::timeout` inside a fn returning `my_err | none`.

Repro (fresh main 0f853ca6 plus commit dfc42683; ds check clean, ds run DS4009 at the payload span): `fn go() -> int { nursery { spawn { cancel(5) 0 } }.len() }` refuses at run with "a `cancel` payload is outside the M3 runtime contract (the enclosing function's return is not a union...)" while the checker accepts it.

Related but separate: `cancel(net_err::timeout)` at a script's top level checks clean and traps at run with the never-resumed nursery trap — that gate is the cancel-outside-nursery card's slice (cancel with no enclosing nursery refusing the way spawn's placement gate does), not the payload-union demand.
