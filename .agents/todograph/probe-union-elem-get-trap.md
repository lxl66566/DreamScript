---
id: probe-union-elem-get-trap
description: Indexed get on a union-element container traps at runtime while for-iteration reads the same elements fine
status: in_progress
priority: 2
type: task
tags: [check, lower]
assignee: lane-unionread
created_at: 2026-12-07T21:04:26.84068491Z
updated_at: 2026-12-07T21:07:01.283381929Z
---
Found while landing probe-container-union-ctor-refusal (lane-ctor, 2026-12-08). Pre-existing on main (00f35f1a): the Dec 7 prebuilt main binary traps identically, so it is not the ctor-bracket widening.

Repro (ds run, traps):

- `var v: list[int?] = [1]\nconst g = v.get(0)\nprintln("g=${g}")` -> trap "slot 7 holds a tag word where an i64 word is required" at the get.
- Same trap with `var v = list[int?]()` + `v.push(1)` (the ctor spelling), and with `map[string, int?]()` + `m.set("k", 7)` + `m.get("k")` ("slot 14").

What works: `len`, `push`/`set` of both spellings, for-iteration with `is none` narrow (pinned green in optional_word_union_e2e). So the trap is specific to the indexed read: `list_get`/`map_get` return `t | none` — a union whose member is itself a union — and the read hands the element's tag-plus-region span to a slot expecting one scalar i64 word. The element span and the getter's return union layout disagree somewhere in the lowering/vm seam; `element_slot_ty` reads `list_element`/`map_value` off the receiver, but the getter's answer site re-spans the member union (`t | none` where `t` is `int?`) differently than the annotated-literal element staging.

Expected: an indexed get on a union-element container answers the member or none with the same layout discipline the for-iteration read already uses; pin one ds-lower e2e over `get` once fixed.
