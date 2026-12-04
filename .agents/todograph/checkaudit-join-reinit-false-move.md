---
id: checkaudit-join-reinit-false-move
description: "A var re-initialized in every branch arm still reads moved after the join: merge_branch folds the entry state in as a third join side"
status: done
priority: 1
type: task
tags: [audit, linearity, correctness]
assignee: lane-joinreinit
created_at: 2026-12-04T04:57:22.128246688Z
updated_at: 2026-12-04T05:10:53.703008346Z
done_at: 2026-12-04T05:10:53.703008346Z
---
Repro (ds check, clean main): a ~Copyable var moved before an if, then re-assigned in BOTH arms, is refused DS3001 at the first use after the join. /tmp probe: var h = open_handle(p); close_handle(h); if c > 0 { h = open_handle(p) } else { h = open_handle(p) }; close_handle(h) -> DS3001 'value h is no longer usable' citing the pre-if close. The same shape over match arms refuses identically. Root cause: crates/ds-check/src/linearity/state.rs merge_branch (lines 81-107) pre-merges the accumulator against the ENTRY state in the retain pass (an acc-side Live over a non-Live entry is dropped, guard 'matches!(state, Live) && !matches!(entry_state, Live) => false') BEFORE the branch loop joins the two sides, so the entry state participates as a third side of the join. The documented model (state.rs module doc) says live after the join iff live on every non-diverging path; both arms re-initialize, so the honest join is Live. The one-arm re-init (else keeps the moved state) must stay refused. Proposed slice: in the retain pass keep every place the branch delta also wrote (branch.contains_key), so the branch loop joins acc.get(place).or(entry) against branch_state for exactly the branch-written places; pin both-arms re-init clean (if and match) and one-arm re-init refused in conformance. The ds-lower placement join (place/flow.rs keep_all) intersects arm states without the entry, so the lowering side needs no change, but the re-init'd value's death derivation should be spot-checked (its Move facts replace the pre-if one).