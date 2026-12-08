---
id: probe-union-elem-get-trap
description: Indexed get on a union-element container traps at runtime while for-iteration reads the same elements fine
status: done
priority: 2
type: task
tags: [check, lower]
assignee: lane-unionread
created_at: 2026-12-07T21:04:26.84068491Z
updated_at: 2026-12-07T21:31:54.972086499Z
done_at: 2026-12-07T21:31:54.972086499Z
---
Found while landing probe-container-union-ctor-refusal (lane-ctor, 2026-12-08). Pre-existing on main (00f35f1a): the Dec 7 prebuilt main binary traps identically, so it is not the ctor-bracket widening.

Repro (ds run, traps):

- `var v: list[int?] = [1]\nconst g = v.get(0)\nprintln("g=${g}")` -> trap "slot 7 holds a tag word where an i64 word is required" at the get.
- Same trap with `var v = list[int?]()` + `v.push(1)` (the ctor spelling), and with `map[string, int?]()` + `m.set("k", 7)` + `m.get("k")` ("slot 14").

What works: `len`, `push`/`set` of both spellings, for-iteration with `is none` narrow (pinned green in optional_word_union_e2e). So the trap is specific to the indexed read: `list_get`/`map_get` return `t | none` — a union whose member is itself a union — and the read hands the element's tag-plus-region span to a slot expecting one scalar i64 word. The element span and the getter's return union layout disagree somewhere in the lowering/vm seam; `element_slot_ty` reads `list_element`/`map_value` off the receiver, but the getter's answer site re-spans the member union (`t | none` where `t` is `int?`) differently than the annotated-literal element staging.

Expected: an indexed get on a union-element container answers the member or none with the same layout discipline the for-iteration read already uses; pin one ds-lower e2e over `get` once fixed.

## Current state
Landed: dd7486db (lane/r1-unionread, lane-unionread, 2026-12-08). The indexed read is served; the remaining uncovered face is the whole-union interpolation dispatch, honest DS4009 at lowering.

## Landed (machine ruling, machine-made 2026-12-08)
The read door serves union-element words when the element's solved layout carries the tag word: reading a union-typed element answers the whole span (tag + payload) exactly like a local union binding, and the member narrow re-bases at the element's own offsets — the covered-union runtime dispatch pattern (2026-12-05).
- Served door: the call-answer checked read (`checked_native_result`, one seam over `list_get`/`map_get`/`list_first`). The hit side reads the element off the receiver's own element type (`element_read_ty`, stage.rs) — a union element hands its whole span back verbatim (its own tag word first), admitted when every element member is one the result union mints and the spans agree; the miss side is identity `none` first (a bare enum case beside it belongs to the hit side), else the union's unique fieldless member, re-tagged with its own id over the platform none tag; zero or two fieldless members refuse naming the miss side.
- This serves BOTH of the card's repro faces (annotated-literal and ctor spellings, list and map) and the sibling-exposed arena face (extern returning `t | opt`, the renamed sentinel — `u.member(TypeId::NONE)` no longer the gate).
- Converted/refusal face pinned: a checked read whose result union has two fieldless members and no `none` refuses at lowering ("a checked read's none member"), arena_e2e pin.
- Pins: `the_indexed_get_serves_a_union_element_whole` (optional_word_union_e2e — list[int?]/map[string,int?] hit, stored-none element, miss, is and match spellings), the arena walk end to end, the two-fieldless refusal.
- Remaining door (uncovered, honest): `${g}` interpolation of the whole union value still refuses DS4009 member-keyed union dispatch (the one generic body lowers the variable to one Raw word; per-instantiation frames stay the JIT tier's) — compile-time, user span, by architecture, not this card's get face.
- Residual overlap: 43 ds-lower pins still red on main HEAD from the DS2022 `tag none` reserved-name fixture sweep — tracked on fix-lower-probes-tag-none-reserved, untouched here (base run measured: 44 pre-existing failures, mine removed exactly the_at_answer, zero new).
- Tests: nextest -p ds-lower -p ds-check -p ds-cli: 2685 run, 2642 passed, 43 failed (all the pre-existing DS2022 set), 1 skipped; arena_e2e 6/6; clippy -D warnings clean on ds-lower.