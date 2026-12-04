---
id: parse-hole-line-break
description: An interpolation hole crossing a line break refuses as bare 'invalid syntax' two lines below the line break
status: done
priority: 2
type: task
tags: [parse, diagnostics, span]
assignee: lane-parse2
created_at: 2026-12-04T08:41:24.712847244Z
updated_at: 2026-12-04T13:20:00.000000000Z
done_at: 2026-12-04T13:20:00.000000000Z
---
## Current state

An interpolation hole that reaches a line break refuses on the closing token two lines below with the least actionable message the parser can print: `const s = "${1\n}"` reports DS1001 "invalid syntax" at 2:1 (`}`), `const s = "${ x // c\n}"` the same, and `const s = "${\n1}"` reports "expected one of: an expression" at the line break. The offending shape is the hole's line break, one line above the caret.

## Repro

- `printf 'const s = "${1\n}"\n' > h.ds && ds check h.ds` — DS1001 at 2:1, message "invalid syntax".
- `printf 'const s = "${ x // c\n}"\n' > h.ds && ds check h.ds` — same face: the line comment's newline ends the hole's line, the `}` on the next line is what pest's furthest failure names.

## Cause / owning site

The grammar's hole spacing is horizontal only (`interp_brace = "$" ~ "{" ~ h ~ expr ~ h ~ "}"`, `h` never crosses a newline) while the expression inside may cross one wherever `sp` applies (`"${ g(a,\n b) }"`, `"${ if c { 1 }\n else { 2 } }"`, a raw string or block comment inside the hole all parse). pest's furthest failure lands after the hole, and its positives list at that position holds only the comment rules the `h` wrapper leaks, which the expectation loop filters to nothing, so the message falls back to "invalid syntax".

## Next slice

The pre-scan already holds the hole frame, so the refusal can be minted there: a newline reaching the hole's own level (in dispatch, and after a line comment that the hole opened) names the line break with the `${` as a secondary span, the way an unterminated literal names its opener. The predicate is not "any newline in the hole": `sp`-crossed continuations, a nested bracket's interior, a block comment, and a dot continuation onto the next line all stay legal, so the scan needs the arrow budget's tail state (Op / continuation keyword) plus a lookahead for `.` before it can refuse without rejecting legal source; anything narrower should at least name the hole in the fallback message.

Landed 2026-12-04 (lane-parse2): the pre-scan mints DS1022 `InterpolationLineBreak` for a line break that reaches the hole's own level while the expression is finished, with the line break as the primary span and the `${` opener as the secondary, the shape an unterminated literal takes. The arrow budget's tail classifier decides continuation: an operator/`=>`, a keyword whose `sp` reaches the next line (`in`, `is`, `if`, `else`, `match`, `while`, `for`, `comptime`, and the block heads `nursery`/`spawn`/`defer`), and a pointer type's `*const`/`*mut` mode (a `*`-prefixed word, which the tail tracker now records); a `.` lookahead keeps method chains legal across the break, skipping comments and blank lines. Nested brackets, raw strings, and block comments carry their own breaks, and one hole names one break. Pinned in `crates/ds-parse/tests/parse_suite.rs` (the plain and line-comment repros by span, plus positive fixtures for operator, keyword, dot, bracket, pointer-mode, and block-comment continuations) and in the lexscan/arrowbudget unit tests; `docs/en/errors.md` regenerated from the registry. Residual: a break before the hole's first expression token (`"${\n1}"`) still reports the grammar's own line-break failure rather than DS1022, because the arrow tail reads `Op` there (the message names an expression, so the position is already the break).
