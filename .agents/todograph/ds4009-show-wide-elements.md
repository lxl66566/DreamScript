---
id: ds4009-show-wide-elements
description: Container show and interpolation holes over multi-word elements check clean and trap DS4009 at run
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-showwide
created_at: 2026-12-07T21:03:35.300383428Z
updated_at: 2026-12-07T21:13:21.760966431Z
---
Machine ruling (machine-made, lane-ds4009, 2026-12-08): the checker accepts a show/interpolation dispatch whose substituted type spans more than one word, while the one generic impl body lowers the variable's value to a single Raw word — the honest gate is checker-side at the `${...}` hole's own span, but ds-check has no word-width model today (the shape layer lives in ds-lower), so this slice needs either a check-side width face over the shared primitive/shape tables or the lowering's per-instantiation seam. Refuse only the genuinely wide substitutions; scalar renders keep working.

Repros (fresh main 0f853ca6 plus the handler-gate commit dfc42683; ds check clean, ds run DS4009 with the checker-accepted-it voice):

- `var m = map[string, (int, string)]()` then `println("${m}")`: container show into a generic impl body over a multi-word tuple element.
- `const xs: list[int | none] = [1, none, 3]` then `println("${xs}")`: the same trait-method-into-generic-impl face over a union element; `xs.len()` runs, only the show dispatch refuses.
- `println("${byte_of(65)}")` and a `const b = byte_of(66)` binding: the `byte | none` union hole ("a member-keyed union dispatch"). Pure byte holes (`${b'a'}`) run.

Wider than probed: any `${v}` over a multi-word union traps the same way (`string | none` and `int | none` renders both refuse; the scalar container renders — `list[int]`, the narrowed byte binding — run). The visible surface is the interpolation hole's show dispatch; the match-over-tuple-scrutinee refusal shares the seam family.
