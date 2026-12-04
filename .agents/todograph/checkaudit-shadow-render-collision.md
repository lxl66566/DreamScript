---
id: checkaudit-shadow-render-collision
description: Mismatch diagnostics render both sides by bare name, so a local type shadowing an ambient type reads 'type bool, expected bool' and cannot be acted on
status: done
priority: 2
type: task
tags: [audit, diagnostics]
assignee: lane-diagfix
created_at: 2026-12-04T04:57:27.971385035Z
updated_at: 2026-12-04T05:24:14.029333843Z
done_at: 2026-12-04T05:24:14.029333843Z
---
Repro (ds check, clean main): a file declaring 'tag bool' (legal — it shadows the ambient's bool, no duplicate-declaration error) then 'if c { ... }' over a c of that local type reports: error[DS2001] 'condition has type `bool`, expected `bool`' with the caret at the condition; the same collision over a call reports '`argument` has type `bool`, not contained in `bool`'. Both atoms render identically because render_type names atoms by label with no origin, so the user sees a self-contradictory message naming no difference. Proposed slice: at the mismatch diagnostic builders (the DS2001 condition check and the containment/argument sites in type_of), when the two rendered strings are equal but the underlying type handles differ, append an origin qualifier or a note pointing at both declarations' spans (the local tag's and the ambient's), e.g. 'expected the @std bool; the file declares its own bool at file:1' — the render layer or the diag site needs the atom's declaring def, which the package tables already hold (defs_of_atoms).