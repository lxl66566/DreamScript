---
id: repl-container-render
description: REPL answers render lists, maps, and bytes as <object N> and tuples across several lines; strings render correctly. Give containers a real answer render
status: done
priority: 3
type: task
tags: [repl, dx]
assignee: lane-cli
created_at: 2026-12-10T20:32:03.704626973Z
updated_at: 2026-12-10T22:20:29.626681777Z
done_at: 2026-12-10T22:20:29.626681777Z
---
Review finding #20 (verified with piped REPL input): REPL answers render lists, maps, and bytes as `<object N>` and tuples across several lines, while strings render correctly. Partly accepted boundary: a7-cli-print-result-string landed the string render in the shared print seam and deliberately kept `<object N>` for every other heap kind, and cli-print-tag-atom-index owns the tag face; this card is the container render for the REPL answer face and the seam it shares, tuples included. showaudit-container-show's show-impl surface is the deeper substrate this can ride or defer past. Cosmetic, P3.

Landed (lane/r12-cli 9397f8b7, machine): the shared print seam (crate::render, riding repl answers, ds run --print-result, and the dev echo) renders heap containers through the show machinery's own faces - bytes the byte list (`bytes[97, 98]`), a list `[e0, e1, ...]`, a map `{k0: v0, ...}` in entry order (string keys the quoted part face), every part through the part face (a string part the quoted `{text:?}` spelling str_show answers, so the construction form reads back). Bounded by construction: 20 parts then one `... +N more` elision part, 8 container levels then `...`. Tuples render one line over the type's own layout: the checker's atom table (Tuple elements, one atom each) splits the frame's word span into the parts' spans - a char part its code point, a unit-tag part its case label, nested tuples/containers composing; checked BEFORE the platform head-word arms, because a none-headed tuple's head word reads as the halted-read discriminant (found live: `(none, 1)` printed `none` off the PLATFORM_NONE arm before the re-order). A union, a record, and every shape the atom table cannot bound keep the per-word face; the type lines unchanged. The map probe reads map_entries (keys one word, the payload's own contract; ClaimCopy falls back to the object face). Pins in crates/ds-cli/tests/repl.rs: the container session (list, map, bytes, nested list, tuple with nested parts, 30-element elision) and the typed-parts session; a_multi_word_answer_prints_its_whole_span re-spelled to the construction face it always meant. Suites green: repl 35, run/bytes_face/dev_hot/verdict_face/cli_package_root/frame_budget 92.