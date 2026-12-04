---
id: arena-shared-landing
description: "Land the arena shared-object ruling: plain-self mutating members, in-place writes at every alias count, D2/D1 amendments, the aliasing pin"
status: open
priority: 2
type: task
tags: [M3, semantics]
created_at: 2026-12-04T17:44:32.756736786Z
updated_at: 2026-12-04T17:44:32.756736786Z
---

Lands the author's 2026-12-05 ruling (card arena-mutation-alias). The mutating arena members take plain `self` and write in place at every alias count (the cell pattern — the const-receiver gate retires for them), D2's roster gains `arena[t]` and D1's cell-shaped amendment lands in design-decisions, the ambient comment and the tutorial sentence name the aliasing, and the alias-observability pin (`var b = a; a.insert(x); b.len()` sees the write) replaces the value-semantics audit's "one non-exempt alias" wording. The cross-fiber refusals stand unchanged.
