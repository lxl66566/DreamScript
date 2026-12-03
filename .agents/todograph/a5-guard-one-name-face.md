---
id: a5-guard-one-name-face
description: "One-name and paren-parameter guard tails (if odd =>) stay undiagnosed by design and refuse as DS1001 'expected one of: a comment' at the next arm, unactionable"
status: done
priority: 2
type: task
tags: [audit, parse, diagnostics]
created_at: 2026-12-02T22:37:33.323462295Z
updated_at: 2026-12-03T04:14:48Z
---
## Current state (tip e08fe19b)

The one-name guard tail and the paren-parameter guard tail — the shapes crates/ds-parse/src/guardtail.rs:11-16 explicitly documents as staying generic ("`if m => ...`", "`x if x > (m) => ...`") — refuse as DS1001 "unexpected token, expected one of: a comment" at the NEXT arm or the closing brace, the least actionable face the parser can print for a one-word typo. A guard spelling every match tutorial suggests (`1 if odd => 2`) cannot be diagnosed from the message: the caret sits two lines below the guard and the only expectation is "a comment". The multi-token guard form (`1 if x > m => 2`) gets the precise DS1016; these two remaining families get nothing.

## Repro

- `printf 'fn f() -> int {\n  match 1 {\n    1 if odd => 2\n  }\n}\n' > g.ds && ds check g.ds` — DS1001 at 4:3 (`}`), "expected one of: a comment".
- With a second arm, the caret lands on that arm instead: `1 if odd => 2\n    _ => 3` — DS1001 at the `_` line, "expected one of: a comment".
- `1 if x > (m) => 2\n_ => 3` — same face at the `_`; a two-collision file (`1 if odd` + `_ if even`) also collapses to one line-4 DS1001.

## Cause / owning site

crates/ds-parse/src/guardtail.rs `detect`: confirmation requires the parenthesized repair to re-parse clean; for a one-name guard the repair `(odd)` is itself a paren-parameter lambda, so the arrow is still stolen, the repair never parses, and the collision diagnostic never mints; the paren-parameter family stays unconfirmed for the same reason. The pest fallthrough in crates/ds-parse/src/lib.rs `pest_error` then prints the mis-nested arm list's furthest failure, whose expectation set at that position is only the comment rule.

## Next slice

Give `detect` a confirmation that does not ride the paren repair for these two families — e.g. re-parse with the guard's `=>` replaced by a non-arrow token (the repair the diagnostic names is then provable), or mint DS1016 at the token level when the guard shape and stolen arrow are confirmed by the arm list mis-nesting. At minimum, teach `pest_error` to name the guard-tail shape instead of the bare "a comment" list. Pin the one-name, paren-parameter, and two-collision repros in parse_suite.


## Landed (commit 3c4dabc5)

Fix site: crates/ds-parse/src/guardtail.rs rewrite — `Tail` (guardtail.rs:41), `detect` (guardtail.rs:85), `candidates` (guardtail.rs:234). Both documented-generic families now confirm by mis-nesting fingerprint instead of the paren repair: the pest positives at the furthest failure all inside the comment/operator families plus an `arrow < fail_at` candidate proves the stolen lambda, so DS1016 mints with the name in the primary label and the arrow in the secondary; one-name arms (comma and newline separators both pinned) get no suggestion (no fixable parenthesization) plus the "cannot be parenthesized" note, paren-parameter arms keep the verified whole-guard suggestion. Regular Ident tails still confirm through paren repair. Pins: parse_suite paren_lambda_guard_tail_names_the_collision, one_name_guard_tail_names_the_collision (both separator shapes), many_collisions_name_the_first_alongside_another_error; no-candidate files keep the generic DS1001. Landed with the dangling-tail commit (shared parse_suite/lib.rs hunks). ds-parse suite 284 green at the lane tip.
