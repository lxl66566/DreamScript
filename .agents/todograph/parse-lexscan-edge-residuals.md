---
id: parse-lexscan-edge-residuals
description: Numeric, float, char and non-ASCII identifier edge refusals land on a neighbouring byte with a generic expectation list
status: done
priority: 3
type: task
tags: [parse, diagnostics, span]
created_at: 2026-12-04T08:41:32.4241847Z
updated_at: 2026-12-04T10:32:48.822707669Z
done_at: 2026-12-04T10:32:48.822707669Z
---
## Landed (commit a32d7b67)

`crates/ds-parse/src/lib.rs` `token_refusal` runs beside `reserved_at`/`let_binding_before`/`dangling_tail` and re-mints the failure on the literal's or identifier's own bytes:

- `0x`/`0x_`/`0o8`/`0b2` say "`0x` expects at least one hex digit" (the digit class follows the prefix) over the two prefix bytes, with the note that a radix literal's digits sit between the prefix and its suffix. The zero must open the literal, so `10x` keeps the generic list.
- `1f`/`1f6` say "a float suffix spells `f32` or `f64`, not `f`"; `1i6` names the `i`/`u` width set; `1i64u32`, `1i64i32`, `1f32f64` and `0xFFi64i32` say "`1i64` already carries a suffix: a number takes exactly one" over the second spelling. The word after the literal must itself be a suffix or a radix letter plus digits, so `1foo` stays generic.
- `1.` says "`1.` expects a fraction digit after its dot" with the primary span over `1.` (never pest's newline byte) and a note naming the field read the dot could also open; the refusal needs the line to end after the dot.
- `''`/`'ab'` — char and byte literals alike — say "a character literal holds exactly one character", the label naming the count (`` `''` holds none ``, `` `'ab'` holds 2 ``) and the span covering the literal.
- `const 変数 = 1`, `fn f(変: int)`, `type 変`, `struct s { 変: int }`, `const a変 = 1`, `const a = 1 + 変` all say "identifiers spell ASCII letters, digits, and `_`; `変` is none of them" over the scalar's own bytes (the glued shape `a変` used to read bare "invalid syntax").

Pins: parse_suite `numeric_literal_refusals_name_the_missing_piece`, `character_literal_holds_exactly_one_character`, `non_ascii_identifier_names_the_ascii_alphabet`; `bad_number_forms_rejected` and the byte-literal refusals keep their codes, and `ds doc` output is unchanged.

## Remainder

Same class, one probe each, all still on the expression-continuation list at the stray byte:

- `const a = 10x` — a letter no suffix spells, at the letter's byte.
- `const a = 1e` / `const a = 1.0e` — an exponent with no digits after it.
- `const a = 1_000_` — a digit separator with no digit after it.
- `const a = 0b102` — the position is already right (the `2`), the message still lists postfixes; naming the digit outside the radix is the same repair class.
