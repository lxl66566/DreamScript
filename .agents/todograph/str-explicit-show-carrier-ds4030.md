---
id: str-explicit-show-carrier-ds4030
description: An explicit str(v) over a show carrier answers the internal DS4030 while the interpolation hole dispatches the same v's show impl
status: done
priority: 2
type: decision
tags: [builtin, ds-lower, docs]
created_at: 2026-12-04T13:43:14.637432Z
updated_at: 2026-12-04T14:38:49.468Z
assignee: lane-strshow
---
Lane `docsaudit3` (2026-12-04): an explicit `str(v)` call lowers through `ambient_str_place` (`crates/ds-lower/src/func/extraction.rs`), which stages the hole's printable-primitive conversion alone; a `#[derive(show)]` struct, a `bytes`, a list, or a tuple answers `DS4030` ("an interpolation hole's operand is no printable primitive and carries no solved `show` dispatch — a lowering invariant breach, not a source problem; report the construct as a bug"), while the same value inside `"${v}"` takes `hole_show_dispatch` and runs. The reference's `str` prose now names the printable set (`string`, `char`, `int`, `byte`, `float`, `bool`) so it matches the landing, but a source-level spelling that raises an internal-error class is either a missing dispatch (route the explicit call through the checker's hole record the way the interpolation does, so `str(v) == "${v}"`) or a checked refusal (a diagnostic naming the operand's type instead of DS4030). Ruling owed: route the explicit call through the same show dispatch, or answer a checked diagnostic naming the operand's type. Probed on `#[derive(show)] struct P { x: int }`: `p.show()` and `"${p}"` render, `str(p)` answers DS4030.

Lane `lane-strshow` (2026-12-04): the explicit call routes through the same dispatch. The checker's generic-clause solver now runs the hole's `show` proof on the `str` conversion's first slot (`call/select/str_call.rs`), recording the solved instance at the call's own span; the lowerer's `ambient_str_place` stages `show_dispatch_word` when that record answers and the direct primitive conversion otherwise, so `str(v) == "${v}"` for a derive-show struct and a `bytes`. A list and a tuple carry no `show` instance today: both spellings refuse at the checker with a diagnostic naming the operand's type, and DS4030 stays the internal invariant for a dispatch that genuinely does not solve. The `str` doc run in `ambient.ds` was corrected and `docs/en/reference.md` regenerated; the checked-in ambient/std artifacts are left to the coordinator's final reseat. Pinned by `crates/ds-lower/tests/str_show_e2e.rs` and `ds-check/tests/type_of.rs`.
