---
id: str-explicit-show-carrier-ds4030
description: An explicit str(v) over a show carrier answers the internal DS4030 while the interpolation hole dispatches the same v's show impl
status: open
priority: 2
type: decision
tags: [builtin, ds-lower, docs]
created_at: 2026-12-04T13:43:14.637432Z
updated_at: 2026-12-04T13:43:14.637432Z
assignee: lane-docsaudit3
---
Lane `docsaudit3` (2026-12-04): an explicit `str(v)` call lowers through `ambient_str_place` (`crates/ds-lower/src/func/extraction.rs`), which stages the hole's printable-primitive conversion alone; a `#[derive(show)]` struct, a `bytes`, a list, or a tuple answers `DS4030` ("an interpolation hole's operand is no printable primitive and carries no solved `show` dispatch — a lowering invariant breach, not a source problem; report the construct as a bug"), while the same value inside `"${v}"` takes `hole_show_dispatch` and runs. The reference's `str` prose now names the printable set (`string`, `char`, `int`, `byte`, `float`, `bool`) so it matches the landing, but a source-level spelling that raises an internal-error class is either a missing dispatch (route the explicit call through the checker's hole record the way the interpolation does, so `str(v) == "${v}"`) or a checked refusal (a diagnostic naming the operand's type instead of DS4030). Ruling owed: route the explicit call through the same show dispatch, or answer a checked diagnostic naming the operand's type. Probed on `#[derive(show)] struct P { x: int }`: `p.show()` and `"${p}"` render, `str(p)` answers DS4030.
