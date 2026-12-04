---
id: chan-container-exemption-resolved-id
description: The ds-lower chan exemption keys the atom spelling; the stated contract is the resolved ambient declaration id. Reopen when a linked surface can carry chan
status: open
priority: 3
type: task
deps: [checkaudit-member-doors-stringly-table]
tags: [audit, design, ds-check]
assignee: lane-doors
created_at: 2026-12-04T05:49:17.880342987Z
updated_at: 2026-12-04T05:49:21.027849838Z
---

2026-12-04 (lane-doors): audited for the doors card. ds-lower shape.rs chan_payload reads heap_arg(ty, "chan", 0), which resolves the constructor's declared name through the shared heap-reference word table — the seam the lowerer's container facts own — while the stated contract (ds-check copyable.rs's ambient_handle comparison, indexed by the label's ambient declaration) is the resolved declaration id. A resolved-id re-key (universe.atom_by_name("chan") once per analysis, then TypeId equality) bottoms out at the same spelling and buys no drift protection: the shared table keeps chan local-only (no linked surface can declare it), and a later same-label struct declaration is the duplicate refusal rather than a second constructor. Reopen only when HEAP_REFS lets the chan word cross the linked surface.
