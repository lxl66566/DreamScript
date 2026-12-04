---
id: showaudit-container-show
description: No show impl for list/map/tuple/optionals; a derived part of such a type refuses at the attribute and every part renders single-line
status: open
priority: 2
type: task
tags: [audit, display, derive]
created_at: 2026-12-04T11:24:27.853254925Z
updated_at: 2026-12-04T17:24:20.358005042Z
---
Container and indentation coverage, measured on the lane's base (2026-12-04):

- No `show` impl exists for `list[t]`, `map[k, v]`, tuples, or optionals (`t?` and other unions); `bytes` and `box[t]` carry one. A `#[derive(show)]` field or case payload of such a type refuses at the attribute with "unimplemented trait" (the attribute span, not the part), so a struct holding a list cannot render.
- A derived show's parts sit on one line with no indentation and no multiline form (`pair { b: 2, a: x, f: 1.5 }`); nested `box` renders `box(box(7))` (the box fixture pins it). The string part is raw (card `showaudit-show-spelling`).
- Field order holds trivially: the synthesis walks `decl.members`/`decl.cases` in declaration order (struct body, enum arms), but no decision records it as a guarantee; `ord` documents its field-order walk while `show` does not.
- A recursive declaration's derived show refuses the same "unimplemented trait" way (the recursive part's own impl is invisible to the synthesis), and a hand-written recursive show refuses at the check ("unsatisfied bound"/"unimplemented trait"), so no show path reaches a cyclic or unbounded value today: `box` is a finite value and its show depth is the declared type depth. `==`'s content walk is iterative with a cycle memo, so a `cell`-made cycle is a compare question, never a show one (no show impl exists for `cell`).

Next slice: decide whether list/map/tuple show impls land (spelling and indentation), report a missing part at the field/case span instead of the attribute (`crates/ds-meta/src/derive/show.rs`, `crates/ds-check`), and record the field-order guarantee beside `ord`'s.

Ruled (2026-12-05, the author in person): land the show impls for list, map, tuple, and the optional/union tier in Rust-Debug style spellings (single-line compact). Fields and case payloads render in declaration order, recorded as a guarantee beside ord's. The missing-part diagnostic fires at the field's or case payload's own span, never at the attribute. The concrete spellings key on the showaudit-show-spelling ruling (string quoting, float form) and land after it.