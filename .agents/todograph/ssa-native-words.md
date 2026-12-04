---
id: ssa-native-words
description: The SSA refuses a builtin row whose answer width only the call site knows, and a builtin row used as a callable word; the route to accepting either
status: done
priority: 2
type: task
tags: [M8, jit, ssa]
assignee: lane-ssanative2
created_at: 2026-12-04T09:30:37.485033598Z
updated_at: 2026-12-04T13:32:30.375378Z
done_at: 2026-12-04T13:32:30.375378Z
---
# The SSA models no native-shaped answer width or callable word

A builtin row's answer lands on the caller's overlay words in a shape only the row's own table entry describes, and three of those shapes carry a call-site fact the table only floors (`NativeShape::result_words`): the tag-less total (`list_partition`'s two-list tuple), the borrowed total (`ref_deref`, `box_read` — the element's own span), and the keyed fallible span (`timeout`, the chan deadline sends, `http_get` — a discriminant plus a union member's words). `crates/ds-jit/src/lower.rs`'s `answer_width` refuses all three with `IndeterminateAnswerWidth`, for a plain and a generic CALLG site alike; describing one would be a width the lowering guessed, and the caller's own MOV of the answer's second word is where a guess used to surface (`UndefSlotRead`, an owner the row never named).

The same boundary's other side: a builtin row used as a value word (`KCONST` over a builtin pool entry) refuses with `CallableWordUnsupported`, because `Ins::LoadFunc` names a function table index and no SSA word carries a native row's identity.

## Landed 2026-12-04 (the answer-width half)

The call-site width now reaches the SSA through the pool constant: `Constant::NativeCall` (constants tag 6) carries the callee's `FuncRefKey` and row index beside the answer's solved word span, and `ds-lower`'s `call_const` emits it at the three call-site-sized shapes alone (`TaglessTotal`, `Borrowed`, `FallibleByResultType` on a native, `TaglessTotal` on a generic). `ds-jit`'s `PoolConst::NativeCall` feeds `answer_width`, which lowers those three shapes from the carried span and keeps `IndeterminateAnswerWidth` for a pool entry that carries none. Tag 6 is additive inside the locked constants payload, the same precedent as the slot-type bytes past 5: a reader predating it rejects the tag as unknown rather than misreading it, so the format version, the blocks payload, and the checked-in `ambient.dsmod`/`std.dsmod` bytes stay unchanged (proven by reading both artifacts and reserializing them byte-identically). The `emit_call` overlay guard now sizes the area by the wider of the staged span and the answer span, so an inconsistent hand-assembled record refuses `StagingOverflow` instead of an incidental `UndefSlotRead`.

Pins: `crates/ds-mod/tests/roundtrip.rs` carries the tag through the wire round trip, `crates/ds-lower/tests/native_answer_span.rs` pins one emission per shape (plus a table-sized row carrying none), and `crates/ds-jit/tests/coverage.rs` pins the acceptance per shape and the still-refused variant without a carried span.

## Residual: the callable word

A builtin row as a callable word stays refused, and no producer mints the shape: `ds-lower`'s value path mints `KCONST` over same-module FuncRefs alone (a native runs inside its CALL, never through a frame push), so the shape reaches a raw or hand-assembled record only. Accepting it would need a native callable word in the IR (`LoadNative`) whose CALLS resolution answers `Callee::Native`; a CALLS word also names no pool entry, so the call site would still need its own answer-span fact. The word-1 writer refuses a native callee in this slice anyway (`crates/ds-jit/tests/word1.rs`), so `Ins::LoadNative` waits on the first lane that needs a native callee from inside a page.
