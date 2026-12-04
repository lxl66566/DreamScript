---
id: parse-lexscan-shadows-grammar
description: The bracket pre-scan's stray-closer refusal hides the grammar's own refusal at the same byte (missing return type, missing body)
status: open
priority: 2
type: decision
tags: [parse, diagnostics, span]
created_at: 2026-12-04T08:41:28.084148444Z
updated_at: 2026-12-04T08:41:28.084148444Z
---
## Question

Which pass owns the refusal when the bracket-only pre-scan and the grammar disagree about the same byte? `fn f() ->\n}\n` reports DS1008 "stray `}`" (the `{` the fn body would open never did, so the closing brace closes nothing) while the real offense is the `->` with no type; `impl int {\n  fn f(self) ->\n  }\n}` splits the same way one level up. The pre-scan runs first and returns its own diagnostics alone, so the grammar's refusal never surfaces: a missing return type, a missing body, and a missing call parenthesis all read as a stray closer.

## Facts

`crates/ds-parse/src/lexscan.rs` refuses a stray closer at its own byte, with no knowledge of the grammar's constructs; `crates/ds-parse/src/lib.rs` `dangling_tail` names the line-final `->`/`=>` only when the failure reaches `pest_error`, which a stray-closer refusal pre-empts. The reverse case exists too: a construct the grammar would refuse early (`while\n}`) reaches the grammar because the pre-scan sees nothing wrong.

## Options

(a) Keep the pre-scan authoritative (lexical errors first, the order the position sort already preserves) and let the stray-closer message name the likely missing construct — but which construct is a grammar fact the scan does not hold.
(b) Let the pre-scan's bracket findings travel *beside* the grammar's when the bracket stack ended unbalanced at EOF (both classes reported, position-sorted), so the line-final arrow and the stray closer both surface.
(c) Stop refusing a stray closer the pre-scan reaches at a line whose predecessor ends in a tail token, deferring to the grammar's own report.

The author's call, since it sets which diagnostic class owns a byte both passes can see.
