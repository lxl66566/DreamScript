---
id: rev-diag
description: "D3/D4/D6 diagnostics: concat misuse must cite B8 with a suggestion, the ? inclusion failure must name the operator, REPL continuation swallows colon commands"
status: open
priority: 2
type: task
tags: [review, diagnostics]
created_at: 2026-11-29T20:35:02.024179154Z
updated_at: 2026-11-29T20:35:02.024179154Z
---
Review 2026-11-29 section 4.2 D3/D4/D6. D3: ops.rs:307 fallback for "a" + 1 cites B7 arithmetic; it should cite B8 concat-unavailable and carry a Replace suggestion like the mixed int/float branch. D4: the ? propagation failure reports a lambda the user never wrote; name the ? operator and the returned union. D6: repl.rs:1013 read_submission treats an open bracket as continuation, so a following :quit is swallowed; colon-command lines must win over continuation.
