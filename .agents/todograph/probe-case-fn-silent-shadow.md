---
id: probe-case-fn-silent-shadow
description: A user fn and a user enum case sharing one name declare clean and call form silently resolves to the case with no DS2014, leaving the fn unreachable
status: in_progress
priority: 3
type: task
tags: [check, diag]
assignee: lane-shadow
created_at: 2026-12-07T20:39:30.496178369Z
updated_at: 2026-12-07T21:29:59.470331106Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

A user fn and a user enum case sharing one name in one file declare clean, and call form silently resolves to the case: the fn becomes unreachable in call form with no diagnostic, while the SAME shape against ambient names refuses DS2014.

Repro (ds check):

```
enum t { b(int) }
fn b(x: int) -> int { x }
const v: int = b(1)
const w: t = b(2)
```

`const v: int = b(1)` refuses DS2001 "annotated binding has type int, not contained in `b`" — b(1) constructed the case, the fn never takes the call, and no ambiguity diagnostic fires. Against the ambient the same call-form collision refuses DS2014 (probes: fn list, fn box, fn show, fn io_err). Expected: DS2014 for the user-owned pair too, or a documented case-wins priority with a refusal when the loser is referenced.
