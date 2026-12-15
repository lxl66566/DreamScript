---
id: narrow-join-per-path
description: The overlay widens to the declared face after any conditional reassignment; a per-path member-wise join would keep the narrow on untouched paths
status: open
priority: 2
type: task
tags: [check, diag]
assignee: r16chk
created_at: 2026-12-12T20:50:14.737203274Z
updated_at: 2026-12-12T20:50:14.737203274Z
---
The assignment-reset fix (bdd43151, lane r16-chk) makes every read after a bracket re-drop the assigned binder's overlay, so the sound answer after a conditional reassignment is the declared union — but the honest join is per-path: on the path that never executed the store the narrow still holds, and the linearity pass already merges per-path deltas over entry states (merge_branch in linearity/state.rs) while the refinement overlay has no join step. `if flag { x = b() }` under `if x is A { ... }` refuses the A-read today where a path-merged overlay would keep the refusal honest only when both paths fail it. The natural design: snapshot the overlay at each branch's entry, merge the arms' exit overlays member-wise (union per binder) into the continuation, the same shape the affine pass's Delta join runs — assignment removals then merge as "the assigned face ∪ the untouched narrow" instead of the blanket declared-face widening, and the sticky re-drop survives only for binders every path reassigned. Scope: crates/ds-check/src/type_of (if_expr, match_expr, while_expr, the sticky set the fix added). Repro shape and the P0 it closed live in bdd43151's message and the refinement_reset_survives_enclosing_brackets pin.