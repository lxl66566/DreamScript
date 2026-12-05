---
id: parse-interpolation-vocabulary-mismatch
description: The scanner accepts a `$keyword` simple hole and a `#` inside a hole, so the grammar's generic refusal names the wrong missing piece
status: done
priority: 3
type: task
tags: [parse, diagnostics, span]
created_at: 2026-12-05T14:51:39Z
updated_at: 2026-12-05T14:54:50Z
---
Found in the r5 parse audit (2026-12-05, machine). Two interpolation-corner vocabulary mismatches between the pre-scan and the grammar leave a user-facing refusal that names the wrong construct.

**Simple hole names.** The `$` arm of `crates/ds-parse/src/lexscan.rs` accepts any `ident_ish` run after `$` as a simple hole, but the grammar's `interp_simple` is `"$" ~ ident` and `ident` excludes every keyword. So `const s = "a $if b"` scanned clean and the grammar failed at the `$` with DS1001 "unexpected token, expected one of: an escape sequence, string text, an interpolation" — the token is an interpolation, just not one the grammar knows.

**`#` inside a hole.** The hole arm had no invalid-character arm, so a `#` in a hole reaches `_`, then the grammar refuses at the hash with the generic expression-continuation list, while the code context mints DS1006 at the same byte.

**Landed (2026-12-05, machine).** The `$` arm now reads the identifier run after the `$` and, when that run spells a grammar keyword (the `keyword` rule is the one authority, shared with the parse-side reserved-word refusal through `keyword_word`), refuses with DS1007 before the grammar runs: message "`if` is a reserved word", primary span over the whole `$if` labelled "reserved word", note naming the fix (`$name` takes an ordinary identifier; `${expr}` interpolates an expression). A keyword-prefixed name (`$ifx`) stays a simple hole. The hole arm's `$`/backtick/backslash arm already answered DS1006 at the byte when this card was written — the audit's line numbers were stale — so that half landed as pins only: two contexts, one code, one message, one span rule. Pins sit beside `invalid_interpolation_start`: `a_keyword_after_the_dollar_names_the_reserved_word` and `invalid_characters_in_a_hole_keep_their_own_byte`; no legal source's AST or span moved (the suite's interpolation pins stay byte-identical).

**Residual.** A `#` inside a hole still rides the grammar's generic DS1001 at the hash: the code context's `#` arm names the attribute and separator spellings, and a hole has neither, so the hash wants its own message before that arm can be shared. The card's own slice scoped the arm to `$`, backtick, and backslash, so the hash stays open here for a later slice rather than closing under a widened one.
