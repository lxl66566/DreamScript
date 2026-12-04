---
id: a5-dangling-tail-span
description: A dangling control keyword or line-final operator refuses at the NEXT line's first token off the typo, with a generic expectation list that names no tail
status: done
priority: 2
type: task
tags: [audit, parse, diagnostics, span]
created_at: 2026-12-02T22:37:30.109290554Z
updated_at: 2026-12-04T08:41:36.864270731Z
---
## Current state (tip e08fe19b)

A control keyword or binary operator left dangling at end of line refuses at the NEXT line's first token, one line past the typo, with a generic expectation list. `fn f() {\n  while\n}\n` reports DS1001 at 3:1 (`}`) "unexpected token, expected one of: a comment, an expression" — the offending token `while` sits at 2:3. Same face for a bare `for` head (`const y = for` refuses at the following `}`), for a dangling `+` (`1 +\n}` refuses at `}`), and inside `for comptime` bodies. The diagnostic count stays one (no cascade), but the span is off-by-a-line and the expectation list never names the keyword's missing head/body.

## Repro

- `printf 'fn f() {\n  while\n}\n' > w.ds && ds check w.ds` — DS1001 at 3:1 `}`, expectations "a comment, an expression".
- `printf 'fn f() -> int {\n  const y = for\n}\n' > f.ds && ds check f.ds` — DS1001 at 3:1, expectations "a comment, `comptime`, a pattern, `for`".
- `printf 'fn g() -> int {\n  1 +\n}\n' > o.ds && ds check o.ds` — DS1001 at 3:1.

## Cause / owning site

crates/ds-parse/src/lib.rs `pest_error` (furthest-failure mapping) renders the position pest settled at; a tail keyword/operator lets the grammar's other alternatives advance past the newline, so the furthest failure lands on the next line's token. The file already re-diagnoses two such collisions at their true token: `reserved_at` and `let_binding_before` (same file), and crates/ds-parse/src/guardtail.rs (confirmed-by-repair).

## Next slice

Detect a control keyword (`while`/`for`/`if`) or same-line binary operator immediately preceding the failure position across the newline (a token walk like guardtail's `tokens`) and re-mint the diagnostic at that token with a same-line-continuation message ("`while` expects its loop head on the same line"); keep the generic DS1001 when no tail is found. Pin the three repro shapes in parse_suite.


## Landed (commit 3c4dabc5)

Fix site: crates/ds-parse/src/lib.rs `dangling_tail` (lib.rs:257), called first in `pest_error`'s ParsingError branch (lib.rs:359). A control keyword (while/for/if/match/in/is) or binary operator ending its line, with only whitespace to the failure, re-mints DS1001 on the tail's own bytes with what the line never supplied; `-`/`-%`/`!` word the message as "its operand". `=>`/`->` never match, comment-internal candidates and candidates with a token between them and the failure stay generic. Pins: parse_suite dangling_control_keyword_names_itself, dangling_binary_operator_names_itself, dangling_word_operators_name_themselves, trailing_operator_continuation_still_parses, dangling_tail_inside_a_line_comment_stays_generic, dangling_tail_with_a_token_between_stays_generic. Landed inside the shared guard-tail commit (the parse_suite/lib.rs hunks interleave and the vocabulary fixture `const a = 1 + =` reseat at parse_suite.rs:1204 rides the same behavior change). ds-parse suite 284 green at the lane tip.

## Landed extension (lane/parseaudit2)

The two remaining families are closed and the class now covers both ends:

- The arrows: a line-final `=>` (match arm or lambda) or `->` (fn, fn type, lambda return) with only whitespace to the failure names itself — "`=>` expects its body after the line break", "`->` expects its type after the line break" — with the per-arrow continuation note. `sp` is why the tail is the arrow: the body or type may open the next line, so a failure there is the arrow's missing half.
- The input's own end: `const a = 1 +`, `const a =`, `const a = true &&`, `const f = x =>`, `fn f() -> ` and `const a = for` name the tail with "before the input ends" and the label "`X` ends the input" instead of a zero-width end-of-input span. A trailing newline no longer decides which code the shape reports: the line-break and end-of-input branches share the tail table, and the `Continuation` enum makes a new tail class arm both.
- The field guard: `x.in` / `x.else` after a dot are field reads, never tails (`fn f() -> int {\n  x.in\n  @\n}` stays generic at the `@`).

Pins: parse_suite `dangling_arrows_name_themselves`, `an_end_of_input_tail_names_itself`, `a_field_named_like_a_tail_stays_generic`; the six existing trailing pins still hold and the conformance corpus stays clean.
