---
id: cell-shared-mutable
description: "The cell[t] round: one heap object, the get/set member tier, the checker shared-domain walk, the cross-fiber escape refusals; ruled 2026-12-02"
status: in_progress
priority: 2
type: task
tags: [M6, language, sequenced]
assignee: lane-cell
created_at: 2026-12-01T21:06:11.381252589Z
updated_at: 2026-12-01T21:31:14.74602673Z
---
Ruled 2026-12-02 in design-decisions.md E2 (the 2026-12-01 review's D3): cell[t] is a one-word Ref constructed by cell[t](init), get() the borrowed copy-out, set(move x) the in-place replace answering the receiver, assignment and every place spelling that writes without a named call refused, Copyable t in v1 (take/update and linear payloads wait on a measured pain), fiber-confined permanently (a transitive mention refuses every cross-fiber seam as ref[t] does; no sendable variant ever). Implementation: the object kind or the shared flag beside CellData whose store writes in place at every alias count, the member-tier rows, the checker's shared-domain walk (the ref[t] domain discipline reused), the C4/F2/D1/D2 amendments in the same landing, the ambient rows, the tests (two closures sharing one counter over get/set, the DS3001 retirement for the cell-captured var shape, the cross-fiber refusals).