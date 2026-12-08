---
id: probe-checkrun-ds4009-parity
description: Seven checker-clean constructs refuse at run with DS4009 whose text says the checker accepted it (handlers, container show, cancel, native shadows)
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-ds4009
created_at: 2026-12-07T20:39:26.324509602Z
updated_at: 2026-12-07T20:40:55.701224303Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

Seven checker-clean constructs refuse at RUN with DS4009 whose own text says "the checker accepted it". The check verb answers rc=0 on every one; only the run refuses. The class: the checker types a construct the interpreter's uop set cannot lower, and the report surfaces at run with an internal-contract voice.

Repros (ds check clean / ds run refuses DS4009, spans in the user file):

- `const v = 5.err((e: int) => 0)` and `const v = 5.ok((x: int) => x)`: the extraction handlers over a non-union receiver type clean and refuse at run ("a tag word read is outside the M3 runtime contract"). The extraction family's other members gate this at check (unwrap_or/ok_or refuse `int` carries no `none` member) — `.ok`/`.err` need the same receiver gate.
- `const v = 5?`: a different seam (see probe-q-on-plain-noop) — this one runs, the two above refuse.
- `println("${m}")` over `var m = map[string, (int, string)]()`: container show into a generic impl body over a multi-word element ("a trait-method call into a generic impl body ... the substituted type spans more than one word").
- `const xs: list[int | none] = [1, none, 3]` then `${xs}`: same generic-impl-body voice over a union element. The list itself runs (`xs.len()` answers 3); only the show dispatch refuses.
- `println("${byte_of(65)}")`: the `byte | none` union hole. Pure byte holes (`${b'a'}`, narrowed bindings) run fine.
- `nursery { spawn { cancel(5) 0 } }` inside a fn returning `int`: "a cancel payload is outside the M3 runtime contract (the enclosing function's return is not a union...); the checker accepted it".
- `fn first(xs: list[int]) -> int { 99 }` + `[7, 8].first().ok(...)` in the same file: the user fn shadows the generic native and the chain lowers into a tag word read.

Expected: the check verb carries the gate these share (receiver-union demand for .ok/.err/?/cancel payload, show-dispatch demand for container renders over wide elements), or the lowering grows the uops; either way check and run must agree, and a checker-clean file must run.
