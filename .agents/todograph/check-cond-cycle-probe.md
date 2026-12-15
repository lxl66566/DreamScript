---
id: check-cond-cycle-probe
description: Decl-time probe for cross-trait conditional impl cycles; solve-time MAX_DEPTH is the only guard today
status: done
priority: 2
type: task
tags: [checker, M2]
assignee: r19check
created_at: 2026-12-14T21:20:25.598708896Z
updated_at: 2026-12-14T21:39:32.229717644Z
done_at: 2026-12-14T21:39:32.229717644Z
---

## Current state

Implemented (machine-made, pending author review). The audit observation is verified: `impl[t: b] a for t` + `impl[t: a] b for t` (and the three-variable chain) declared clean and only surfaced as DS2013 at a call site, after MAX_DEPTH capped the regress; no soundness hole, but detection was one layer late and the module doc over-claimed.

Ruling: the decl-time probe extension is contained, so it landed rather than a doc-only fix.
- Edge relation extended to the solve-time serve predicate's head half: an instance `j` satisfies condition `(T, Q)` when `j` implements `T` and `j`'s head contains `Q` or is a single-atom pattern unifying with every member of `Q` (`head_serves_shape` in instance_solve.rs, read-only, reuses `unify_atom`; no solve machinery, no universe writes). Variable heads bind any receiver, so cross-variable cycles close exactly as concrete-head ones.
- No over-rejection: the only escape shape (a concrete or conditional impl breaking the cycle for a grounding) is coherence-refused anyway — verified by CLI probe (`impl pb for int` beside the two-var cycle refuses with DS2006 witness `int`, in any declaration order, via the check_all closed-set re-probe). So a package that settles clean today never grounds through a cross-variable cycle; the newly refused programs are exactly the dead-weight class DS2009 already refuses for concrete heads (declaration error, no demand needed).
- Diagnostic: reuses `Error::ConditionCycle` / DS2009 at the cycle-completing declaration; no errors.md registry change.

## Next slice

Author review of the ruling; then nothing pending — suite green, pins landed.

## Log

- 2026-12-15 (machine): verified audit via CLI probes (2-var, 3-var, legal non-cycle, escape); implemented `head_serves_shape` + `CondEdges::dfs` edge test, corrected module docs in instance.rs / instance_solve.rs / lib.rs; pins in ds-check/tests/instances.rs (cross_variable_two_impl_cycle_rejected, cross_variable_three_impl_cycle_rejected, variable_head_conditionals_without_cycle_declare, variable_head_condition_chain_does_not_cycle).
