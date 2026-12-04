---
id: checkaudit-subscript-read-moves-container
description: "A subscript value-read of an owning container moves the container while the equivalent get member borrows: one read, two opposite affine verdicts"
status: open
priority: 2
type: task
tags: [audit, linearity, correctness]
created_at: 2026-12-04T04:57:25.064606683Z
updated_at: 2026-12-04T04:57:25.064606683Z
---
Repro (ds check, clean main): const xs = [open_handle(p), open_handle(p)]; const h = xs[0]; xs.len() -> DS3001 'value xs is no longer usable' with the move anchored at xs[0]; the same program with xs.get(0) checks clean. Root cause: crates/ds-check/src/linearity/walk.rs Expr::Index arm walks the receiver with the position's consuming flag (self.expr(recv, consuming)), so a value-position subscript records a consuming move of the whole container. The member-tier read is walked per the member's own signature (list.get's plain self borrows), and the whole container design is shared-word: a read never transfers the container's ownership (the list_get native is a transient borrow window in place/staging.rs). The walk's Index arm contradicts every other read path. Proposed slice: walk the subscript receiver borrowed (self.expr(recv, false)) — the element's own move/claim discipline stays on the element read — then pin: a ~Copyable list read in value position followed by more uses checks clean, and the element hand-off discipline (close_handle(xs[0]) over a deinit element) matches the get spelling's. Verify no existing negative pin encodes the current moving behavior (none found: the corpus only uses subscripts in assignment sugar).