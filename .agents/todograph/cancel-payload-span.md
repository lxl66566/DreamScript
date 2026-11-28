---
id: cancel-payload-span
description: "The payloaded cancel member's union-typed staging: any payload holding a Ref word traps with `slot N holds I64 where Ref is required`"
status: done
priority: 2
type: task
tags: [M5, S, lowering, pinned]
created_at: 2026-11-28T12:05:00.000000000Z
updated_at: 2026-11-28T13:06:04.000000000Z
done_at: 2026-11-28T13:06:04.000000000Z
---
Surfaced 2026-11-28 while landing item 80-2 (the select composition), pre-existing on the merged tip: a union-typed `cancel(e)` operand traps at the staging call with `slot N holds I64 where Ref is required`. The child's flat staging zero-fills every payload word past the tag with an inert I64 zero so a stale overlay word never rides the trap, while declaring each word's exact member kind from the dispatching arms — so any word a `Ref` field alone claims (a reference behind a scalar `int,string`, two references `string,string`/`string,int,string`, `int,string,int`, a tuple `(int, string)` payload) writes the I64 zero into a Ref-declared slot and traps before the boundary is ever reached. Scalar runs (`int`, `int,int`, `int,int,int`) and a bare tag throw only non-Ref words. Neither boundary door is the narrow one: the initial-frame delivery and the nested-frame delivery both hand `overlay_boundary` the delivered payload's whole word list, one overlay word each; the narrowing was the staging's own overlay-site declaration. Fixed 2026-11-28 by declaring the staged tail `Raw` (word 0 the tag): a member's own span still writes each tail word, the dead words past a narrower member's width keep the inert I64 zero, and the delivered span holds one claim per `Ref` word. Pinned beside the cancel fixtures by `crates/ds-lower/tests/nursery_e2e.rs`'s `a_union_typed_cancel_payload_crosses_every_word_shape` (every listed shape, reading the fields back and draining), `a_narrower_cancel_member_leaves_the_wider_words_inert` (the dead fill words), and `a_bare_cancel_payload_crosses_as_its_tag`; the register's pitfall entry is retired. The select's answer stays on the bounded answers channel by design, so nothing there changes. Separate quirk found in passing, out of scope: a `match` as `main`'s tail expression whose arm interpolates a printed string strands that string's count (a trailing `()` statement settles it) — the fixtures carry the statement for that reason.
