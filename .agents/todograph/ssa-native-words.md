---
id: ssa-native-words
description: The SSA refuses a builtin row whose answer width only the call site knows, and a builtin row used as a callable word; the route to accepting either
status: open
priority: 2
type: task
tags: [M8, jit, ssa]
created_at: 2026-12-04T09:30:37.485033598Z
updated_at: 2026-12-04T09:30:37.485033598Z
---
# The SSA models no native-shaped answer width or callable word

A builtin row's answer lands on the caller's overlay words in a shape only the row's own table entry describes, and three of those shapes carry a call-site fact the table only floors (`NativeShape::result_words`): the tag-less total (`list_partition`'s two-list tuple), the borrowed total (`ref_deref`, `box_read` — the element's own span), and the keyed fallible span (`timeout`, the chan deadline sends, `http_get` — a discriminant plus a union member's words). `crates/ds-jit/src/lower.rs`'s `answer_width` refuses all three with `IndeterminateAnswerWidth`, for a plain and a generic CALLG site alike; describing one would be a width the lowering guessed, and the caller's own MOV of the answer's second word is where a guess used to surface (`UndefSlotRead`, an owner the row never named).

Accepting them needs the call-site width fact on the SSA's call instruction: `crates/ds-lower`'s `callee_result_words` answers it from the call's own result type (`shapes.words(ty)` for the tag-less and borrowed shapes, the union member's fields for the keyed span), so the fact exists in the plan but never reaches the dsmod record the SSA lowering reads. The route is either a dsmod field beside the callee's answer span or an SSA-side call instruction whose dst count the lowering derives from the pool entry plus the staged overlay words.

The same boundary's other side: a builtin row used as a value word (`KCONST` over a builtin pool entry) refuses with `CallableWordUnsupported`, because `Ins::LoadFunc` names a function table index and no SSA word carries a native row's identity. Accepting it needs a native callable word in the IR (`LoadNative`), whose CALLS resolution then answers `Callee::Native` — the word-1 writer's own call lane refuses a native callee anyway (card word1-calls' chained remainders).

Evidence: `crates/ds-jit/tests/coverage.rs` pins both refusals in the construct table, and the pin's row for `Kconst` states the callable-word case. Trigger: a dsmod answer-span field, or the first word-1 lane that needs a native callee from inside a page.
