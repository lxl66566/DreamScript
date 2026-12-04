---
id: toolaudit-comment-refs-gate-red
description: "check_comment_refs.py is red at clean main: 10 tier-1 hits and four tier-2 budgets over their frozen counts"
status: done
priority: 3
type: task
tags: [tools]
assignee: lane-crefs
created_at: 2026-12-04T04:24:38.966631844Z
updated_at: 2026-12-04T05:32:32.301871998Z
done_at: 2026-12-04T05:32:32.301871998Z
---
Found by the toolaudit fresh-eyes lane while running its gates.\n\nEvidence: `python3 tools/check_comment_refs.py` fails identically at clean main (e0f131ac, verified) and in this lane's worktree: tier 1 (deny, must be zero) reports 10 hits in crates/ds-jit/src/lib.rs, crates/ds-lower/tests/bound_extern_refusals.rs, crates/ds-lower/tests/deinit_e2e.rs, crates/ds-vm/src/vm.rs, crates/ds-vm/tests/fork_pool.rs; tier 2 budgets over: landed 69/68, retired 166/162, per-the 56/52, the-record 50/47. Every lane whose gate list includes this script (any comment-touching change) inherits the red, so the gate cannot go green without a baseline decision.\n\nProposed slice: re-baseline the frozen counts after sweeping the named phase words (they live in crates owned by other lanes - coordinate before editing), or re-pin the script's tier-1 hit list to zero first and land the re-baseline with the next docs round.Lane lane-crefs, worktree /root/programs/DreamScript-wt/crefs, commits e2edf5c3 (tier-1 sweep: 10 hits fixed, all genuine rule violations, no false positives; round budget fell 262 to 259 with the sweep) and the re-baseline commit (landed 69, retired 168, per-the 56, the-record 50, the-contract 25, round 259). Gate exit 0 at tip; self-test green; ds-cli identity/ambient/std gates 19/19.