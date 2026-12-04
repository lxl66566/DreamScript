---
id: parse-lexscan-edge-residuals
description: Numeric, float, char and non-ASCII identifier edge refusals land on a neighbouring byte with a generic expectation list
status: open
priority: 3
type: task
tags: [parse, diagnostics, span]
created_at: 2026-12-04T08:41:32.4241847Z
updated_at: 2026-12-04T08:41:32.4241847Z
---
## Current state

The lexer's remaining edge refusals land on a neighbouring token or a bare expectation list rather than the byte that broke the literal. None is wrong enough to be a bug on its own; each is one probe away from a named refusal:

- `const a = 0x` reports at the `x` (1:12) "expected one of: end of input, `in`, `is`, an operator, a call, index, field access, or `?`" — the missing piece is a hex digit after the prefix, and the list names nothing of the kind (`0b102` does land on the offending `2`, `0x_` behaves like `0x`).
- `const a = 1f` reports at the `f` (1:12) with the same generic list; `1i64u32` reports at the second suffix's first byte.
- `const a = 1.` reports at the newline with a span covering the `\n` byte (1:13..2:1) and the expectation "a name, an index": a field read after the dot, but the message names a postfix the user did not write.
- `const c = ''` reports at the opening quote with "expected one of: an escape sequence, a character", and `'ab'` reports at the `a` with "an escape sequence" alone: a char literal takes exactly one char, which neither list says.
- `const 変数 = 1` reports at the first byte of the identifier with "expected one of: a pattern": a non-ASCII identifier is the offense, and the ASCII-only `ident_start` rule never says so (the same shape reaches `const s = "日本" #` through the `#` refusal, which is precise).

## Cause / owning site

All of these are pest furthest-failure reports at the first byte that cannot continue the token: `crates/ds-parse/src/lib.rs` `pest_error` phrases the grammar's positives, so the missing piece is either a `radix_int`/`float_lit`-specific phrasing (a digit, a suffix, a fraction) or a rule-specific note. The `1.` span comes from pest's own newline-spanning failure location; the scanner's `byte_class` table skips non-ASCII bytes as plain code, so no lexer rule sees them.

## Next slice

Extend the furthest-failure repair alongside `reserved_at`/`let_binding_before`/`dangling_tail`: when the failure sits inside `0x`/`0o`/`0b` digits or a float's fraction, name the digits the radix requires; when a non-ASCII byte is the failure position inside an identifier, name the ASCII-only identifier rule. Pins as `parse_suite` cases over the repros above.
