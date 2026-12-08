---
id: probe-case-fn-silent-shadow
description: A user fn and a user enum case sharing one name declare clean and call form silently resolves to the case with no DS2014, leaving the fn unreachable
status: done
priority: 3
type: task
tags: [check, diag]
assignee: lane-shadow
created_at: 2026-12-07T20:39:30.496178369Z
updated_at: 2026-12-07T21:40:35.392700751Z
done_at: 2026-12-07T21:40:35.392700751Z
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

Machine ruling (2026-12-08, machine-made, lane-shadow): the seam already holds one precedence rule, and it is human-binding. F9.5 (2026-11-25, item 125) retired DS2014's fn-versus-tag arm: tag names left the value namespace, the call form always means the fn, and enum cases ride the same tag family (declaration-keyed atoms). Re-verified on main 2f7f891c: user `fn b` + case `b` declares clean and `b(1)` calls the fn (the probe's case-wins direction is stale, flipped by abca0f12), the case stays reachable through `t::b(2)` construction and bare type-directed match arms, and the constructor families keep DS2014 (fn list/box/show/io_err all refuse, naming both declarations). Forcing DS2014 here would reverse a binding human ruling, so the card closes satisfied. Pins: `a_case_label_beside_a_value_follows_the_fn_at_call_form` now carries the qualified-construction leg (e64d5c9d), beside `call_form_of_a_tag_label_means_the_value` and `call_form_collision_with_a_constructor_is_an_ambiguity_error`.
