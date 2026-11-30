---
id: rev-fuzz-legs
description: "Fuzz coverage legs: ds-fmt idempotence target, a parse-to-run differential oracle leg, and a ds.pkg manifest/registry line-file parser target"
status: in_progress
priority: 2
type: task
tags: [review, fuzz]
assignee: lane-e3
created_at: 2026-11-29T20:35:02.034254887Z
updated_at: 2026-11-29T22:39:37.365401293Z
---
Review 2026-11-29 section 4.3. fuzz/ has six targets but none for ds-fmt idempotence plus AST preservation, none for the check-plus-lower-plus-run pipeline against an interpreter oracle (the DS4009 class of checker-lowerer gaps currently hides), none for the hand-written ds.pkg line-file parsers even though malformed-input regression cases exist. Add the cheapest legs first; keep in-fuzz memory sane.
