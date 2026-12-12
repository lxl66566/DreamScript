---
id: probe-checkrun-ds4009-parity
description: Seven checker-clean constructs refuse at run with DS4009 whose text says the checker accepted it (handlers, container show, cancel, native shadows)
status: done
priority: 2
type: task
tags: [check, diag]
created_at: 2026-12-07T20:39:26.324509602Z
updated_at: 2026-12-08T20:08:51.986666699Z
done_at: 2026-12-08T20:08:51.986666699Z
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

--- Landed 2026-12-08, lane-ds4009, commit dfc42683 on lane/r1-ds4009 (machine ruling, recorded machine-made): the handler family's face closes. All seven constructs re-verified on fresh main 0f853ca6 before fixing; all seven still open there. Group A landed: `.ok`/`.err`/`map_err` over a receiver whose checked type spells no tag word now refuse at the call's own span (DS2001 ".err`/`.ok` dispatch a union receiver; `int` carries no tag word", label "receiver is not a union"); both verbs report the one diagnostic and the run never reaches the DS4009 door (pinned end to end in ds-cli conformance). Verdicts per construct: `.err` over int refused-at-check; `.ok` over int refused-at-check; the shadowing-`first` construct refused-at-check at its downstream `.ok` (the dispatch itself is deterministic — the user fn claims the site, the plain call answers 99, pinned running); `map_err` over int refused-at-check (a sibling construct outside the reported seven, found while bounding the gate, closed by the same gate). The gate's honest predicate mirrors lowering's tag_addr: unions over several members, declared enums, enum applications (a sole bare case keeps its Tag word, a sole payloaded case refuses), lone unit tags; primitives, bytes, structs, tuples, fn values, containers, and type variables refuse. Valid forms pinned running: error-union `.err`, `t | none` `.ok`, unwrap_or over `t | none`. Remainders carded separately: ds4009-show-wide-elements (container show and `${}` holes over multi-word elements — the three reported repros plus the any-union render face) and ds4009-cancel-payload (cancel over a non-union enclosing return). Suite note: ds-lower's arena_e2e (4 tests) fails on clean main with DS2022 `tag none` — pre-existing, not this group's seam, needs a fixture reseat or a ruling. Ops note for every lane on this host: git stash is repo-global across the shared worktrees — a parallel lane's `stash pop` consumed this lane's stash mid-run (recovered from the dangling commit); use `git diff > /tmp/...` instead of stash in lanes.
Group A landed at dfc42683: handlers (.ok/.err/map_err) over tagless receivers refuse at the check, run never reaches DS4009, valid unions/enums/case atoms pinned running. Next slice: ds4009-show-wide-elements (largest remaind: 3 repros + any-union render face, needs a check-side word-width face or the per-instantiation seam), then ds4009-cancel-payload; ds-lower arena_e2e fails pre-existing on clean main (DS2022 tag none).