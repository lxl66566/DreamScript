---
id: fe-expectation-trivia-leak
description: "Parse-error expectation lists leak trivia phrases (`a comment`) into user messages; filter the comment rules from positives before phrasing"
status: open
priority: 3
type: task
tags: [review, diagnostics, parse]
assignee: lane/feaudit
created_at: 2026-12-04T04:25:00.000000000Z
updated_at: 2026-12-04T04:25:00.000000000Z
---
Fresh-eyes review of the front-end trio (2026-12-04). pest's furthest-failure positives include the comment rules because the grammar's spacing wrappers (`h`, `sp`, `top_gap` at crates/ds-parse/src/grammar.pest:20-28) list them, and the expectation phrasing loop at crates/ds-parse/src/lib.rs:385 keeps every positive, so ordinary errors spell e.g. `x.\nbar()` as "unexpected token, expected one of: a comment, a name, an index" and a `while` missing its block as "expected one of: a comment, a block" (probe run 2026-12-04). A comment is never a way for the user to continue the program (it is consumed as trivia and the real token is still owed), so listing it is noise the silent-rule entries in `format_rule` (crates/ds-parse/src/lib.rs:463) already acknowledge as never-useful; the comment-rule phrases exist only for match totality. The shape is pinned at crates/ds-parse/tests/parse_suite.rs:2236 ("expected one of: a comment, an expression") and the dedup-only assertion at :2294, so the slice is contained inside ds-parse.
Proposed slice: in `pest_error`'s positives loop, skip `Rule::comment | Rule::line_comment | Rule::block_comment` (and the `h/sp/nl/nlreq/top_gap` phrases if any ever surface), update the two pinned expectations in parse_suite, and add a probe test asserting no user-facing expectation list contains a trivia phrase.
