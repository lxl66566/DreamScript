---
id: probe-cancel-outside-nursery
description: cancel at a script's top level checks clean and traps at run instead of refusing at check the way spawn's nursery placement gate does
status: open
priority: 3
type: task
tags: [check, diag]
assignee: lane-probe
created_at: 2026-12-07T20:39:34.0861906Z
updated_at: 2026-12-07T20:39:34.0861906Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

`cancel(...)` at a script's top level — no enclosing nursery — checks clean and traps at run: "trap: a fiber cancelled its nursery and never resumed", exit 1. Cancellation is nursery-scoped by contract, and spawn outside a nursery refuses at check; cancel has no such gate.

Repro (ds check rc=0, ds run trap): `cancel(net_err::timeout)` alone as a top-level statement.

Expected: the check verb refuses cancel with no enclosing nursery block, the way spawn's placement gate works, so the trap never surfaces for a check-clean file. Related: `cancel(5)` with a non-union enclosing return checks clean and refuses DS4009 at run (carded with the parity family).
