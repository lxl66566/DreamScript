---
id: checkaudit-subscript-read-moves-container
description: "A subscript value-read of an owning container moves the container while the equivalent get member borrows: one read, two opposite affine verdicts"
status: done
priority: 2
type: task
tags: [audit, linearity, correctness]
assignee: lane-subread
created_at: 2026-12-04T04:57:25.064606683Z
updated_at: 2026-12-04T05:26:20.923129133Z
done_at: 2026-12-04T05:26:20.923129133Z
---
A subscript value-read of an owning container borrowed the receiver at the lowering but moved it at the checker's linearity walk: `const h = xs[0]` recorded a consuming move of the whole `~Copyable` container (DS3001 at the next use) while the same program over `xs.get(0)` checked clean. Landed (2026-12-04, lane subread): the value-position subscript read borrows the receiver — the walk's Index arm walks it borrowed — following the recorded ruling that a value-position subscript routes by the receiver's collection type with the assignment place's resolution semantics through the generic `get` CALL seam while `get` keeps the checked `t | none` spelling; one read, two spellings, one borrowed receiver. The element word keeps its own hand-off discipline at the consuming call site, and the whole container still moves at a consuming hand-off (the true-positive pin). The lowering's read side gained the missing half of the store path's deinit refusal: a value-position read over a deinit-carrying element now answers DS4009 exactly like the checked `get` answer (the read hands a plain deinit element out with no boundary hand-off, so the read word's death and the container's own hook row would both fire the deinit), closing the silent double-fire the read path leaked before the fix; a claim-free `~Copyable` element reads and hands off with the container staying usable. Pins: ds-check linearity `a_value_position_subscript_read_borrows_the_container` (both spellings clean, the element hand-off clean, the consuming container hand-off still DS3001), ds-lower deinit_e2e `a_deinit_element_refuses_the_value_position_subscript_read` and `a_claim_free_linear_element_reads_with_the_container_staying_usable`. The walk's changed verdicts re-keyed the dsmods; both regenerated and re-seated in the landing commit. Nothing queued.