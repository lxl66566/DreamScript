---
id: rev-diag
description: "D3/D4/D6 diagnostics: concat misuse must cite B8 with a suggestion, the ? inclusion failure must name the operator, REPL continuation swallows colon commands"
status: done
priority: 2
type: task
tags: [review, diagnostics]
assignee: lane-b2
created_at: 2026-11-29T20:35:02.024179154Z
updated_at: 2026-11-29T21:58:02.649792012Z
done_at: 2026-11-29T21:58:02.641653195Z
---
Review 2026-11-29 section 4.2 D3/D4/D6. D3: ops.rs:307 fallback for "a" + 1 cites B7 arithmetic; it should cite B8 concat-unavailable and carry a Replace suggestion like the mixed int/float branch. D4: the ? propagation failure reports a lambda the user never wrote; name the ? operator and the returned union. D6: repl.rs:1013 read_submission treats an open bracket as continuation, so a following :quit is swallowed; colon-command lines must win over continuation.
Landed a8d46dbf + 9f10d8ee (lane/rev-diag, rebased): D3's string + misuse cites B8 with the non-string operand primary and a str() Replace suggestion while the genuinely non-string fallback keeps B7; D4's inverted split reports at the ? operator itself with the body containment label naming what the source spells (script main body, lambda body, function body) and one diagnostic instead of the cascade; D6 makes colon-led lines win over bracket continuation with the interrupt-discard semantics and the scanner reporting unterminated literals. ds-check 541/541, ds-cli 619/619.