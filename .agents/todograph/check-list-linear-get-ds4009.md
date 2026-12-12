---
id: check-list-linear-get-ds4009
description: A ~Copyable element read out of a list checks clean and refuses DS4009 at run; the check verb should gate the unlowerable read
status: open
priority: 2
type: task
tags: [audit, ds-check]
created_at: 2026-12-09T20:15:45.960339201Z
updated_at: 2026-12-09T20:16:06.430440056Z
---
Fresh-eyes probe (lane-checkprobe2, worktree r1-checkprobe2 @ main 5c4ed129): `var xs = list[res]()` with `struct res: ~Copyable` carrying a deinit, `xs.push(res { id: 1 })`, then `xs.get(0)` and `.ok((r: res) => r.id)` — `ds check` answers clean (probes/lane-checkprobe2/a10_list_get_linear_element.ds, a10b_list_get_linear_run.ds for the run shape), `ds run` refuses DS4009 "a deinit-carrying union member is outside the M3 runtime contract (the checked-read answer re-spans a plain deinit element with no boundary hand-off) ... the checker accepted it" at the `xs.get(0)` span. No legal copy-out or move-out API exists for a linear element, so the read is unrepresentable and belongs at the check verb — the class precedent probe-checkrun-ds4009-parity (landed dfc42683) moved the handler family's equivalents on the same charter sentence: a checker-clean file must run. Expected: the check refuses the deinit-carrying element read at its own span, or lowering grows the hand-off; observed: clean check, run-time DS4009. Machine-made, 2026-12-10.
