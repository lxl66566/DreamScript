---
id: frame-cap-budget-diagnostic
description: The 256-slot frame ceiling rejects ordinary functions and derives with no span and no budget report; raise-or-split needs a ruling, the diagnostic does not
status: open
priority: 1
type: task
tags: [M6, lowering, dx]
created_at: 2026-12-10T20:33:06.307034879Z
updated_at: 2026-12-10T20:33:06.307034879Z
---
## Current state
Review finding #10 and P1-3 (docs/reviews/2026-12-11-language-and-dx-review.md): the 256-slot frame cap refuses ordinary data-heavy functions and a 7-field from_json derive at 258 slots, with no span and no budget information. Known boundary (the done corpus-real-programs record and pitfalls own the workaround seams); no open card carries this slice.

## Next slice
Two parts. (1) Land the unambiguous half: a spanned refusal that reports the site and the slot budget (used/ceiling, the largest contributors if cheap), replacing the spanless refusal. (2) Investigate raise-vs-split for the ceiling itself (frame cost model, VM slot economics, the elided-slots release profile's interaction) and record a machine-made recommendation on this card pending author review.
