---
id: r2-parse-diag
description: B3 the bare-return message sends users hunting a syntax error; B10 format_rule misses five rules so failures degrade to the  placeholder
status: in_progress
priority: 1
type: task
tags: [review-2026-12-01, parse, diag]
assignee: lane-f
created_at: 2026-11-30T21:41:35.070193389Z
updated_at: 2026-11-30T22:07:32.991198663Z
---
Review 2026-12-01 items B3/B10. B3: `fn greet(name: string) { ...; return; }` reports "`return` outside a function body" - the real cause is the missing `-> ()` (DS2008 semantics); the diagnostic must name the real fix. Same batch: `let x = 1` lands on the generic syntax error with the placeholder `more syntax` in the expectation list. B10: crates/ds-parse/src/lib.rs:246 format_rule misses call_select/keyed_field/fn_stmt/arm_pat/impl_name; Expr::Invalid claims every insertion point records a diagnostic but nine sites skip self.err; guardtail re-parses the file up to 64 times on one failure; dsmod's mmap path copies wholesale; the writer's two-pass contract is only debug-checked by length. Scope this card to B3 + format_rule + the Invalid sites; the guardtail/dsmod items ride along only if cheap.
