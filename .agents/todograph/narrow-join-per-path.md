---
id: narrow-join-per-path
description: The overlay widens to the declared face after any conditional reassignment; a per-path member-wise join would keep the narrow on untouched paths
status: done
priority: 2
type: task
tags: [check, diag]
assignee: r16join
created_at: 2026-12-12T20:50:14.737203274Z
updated_at: 2026-12-12T21:19:18.688916728Z
done_at: 2026-12-12T21:19:18.688916728Z
---
The assignment-reset fix (bdd43151, lane r16-chk) makes every read after a bracket re-drop the assigned binder's overlay, so the sound answer after a conditional reassignment is the declared union — but the honest join is per-path: on the path that never executed the store the narrow still holds, and the linearity pass already merges per-path deltas over entry states (merge_branch in linearity/state.rs) while the refinement overlay has no join step. `if flag { x = b() }` under `if x is A { ... }` refuses the A-read today where a path-merged overlay would keep the refusal honest only when both paths fail it. The natural design: snapshot the overlay at each branch's entry, merge the arms' exit overlays member-wise (union per binder) into the continuation, the same shape the affine pass's Delta join runs — assignment removals then merge as "the assigned face ∪ the untouched narrow" instead of the blanket declared-face widening, and the sticky re-drop survives only for binders every path reassigned. Scope: crates/ds-check/src/type_of (if_expr, match_expr, while_expr, the sticky set the fix added). Repro shape and the P0 it closed live in bdd43151's message and the refinement_reset_survives_enclosing_brackets pin.

## Ruling (machine-made, 2026-12-13, lane r16join)

1. Where the merge hooks: every branch merge point of the refinement walk — `if` (the else join), `match` (the arm joins), `while`/`for` (the loop exit) — snapshots the frame's sticky face map at the branch entry and at each arm's/body's exit, then merges member-wise per binder. The overlay itself gains no lattice type; the sticky map (binder -> face, `None` = declared/top) is the carrier, exactly the shape of the affine pass's Delta join over entry states.
2. Each arm walks from the branch's entry faces: the sticky map resets to its entry snapshot before every arm restore, so an arm's narrowed or stored faces never leak into the sibling arm's snapshot. The rich entry snapshot (sticky faces plus every live overlay narrow) is what the union reads, so a binder narrowed before the branch but stored only inside one arm still contributes its entry narrow.
3. Disjoint tags vs overlapping shapes: the join is set union over the non-diverging arms' exit faces, folded to absence only when the union equals the declared face. A diverging arm contributes nothing (its path never reaches the join); a fall-through-capable shape (implicit else, guarded/value-tested/non-exhaustive match arms, zero loop iterations) contributes the entry face. A loop body containing any `break`/`continue` widens its stored binders to the declared face at the exit — the jump path's mid-body face is not tracked.
4. Sticky invariant: the sticky map is authoritative over the undo log. Every restore replays first, then re-establishes the sticky face untracked for binders still in locals, and a straight-line re-test narrows the sticky face through `apply_narrow`'s hook, so the re-tested reading survives later brackets.

## Landed face and residual (machine-made, 2026-12-13, lane r16join)

The join landed with assignment removals ruled as the declared face: stores record absence in the sticky map, the arms' exit faces union over the entry snapshot, and the sticky re-drop carries the merged face past every enclosing bracket. Delivered faces: a diverging arm contributes nothing so the continuation keeps the entry narrow (a mid-branch `return` after a store no longer poisons the join), a straight-line re-test after a store re-narrows the sticky face and survives brackets, and sibling binders keep their narrows untouched. Residual, owed a human language ruling: the card's "the assigned face ∪ the untouched narrow" reading — the store carrying the stored value's own face — collides with conformance pattern_dispatch.ds item G's pinned contract ("the assignment widens over the old value" to the annotation; the match's bare case labels probe the annotation face). Ruling the store face as the RHS type makes G's io_err-case arms provably dead (they refuse as unknown-member against the narrowed face) and requires re-authoring that item plus its fuzz-corpus parity mirror — outside this card's slice. Until ruled, stores reset to the declared face and the if-store / match-overlap precision faces wait on that ruling.
