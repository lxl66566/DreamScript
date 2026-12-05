---
id: arena-restore-branch-skip
description: "ARENA_RESTORE's load rule is a forward must-analysis: a rewind is refused unless an ARENA_MARK to its source slot dominates it on every path"
status: done
priority: 2
type: task
tags: [rt, vm, soundness]
created_at: 2026-12-05T18:00:00Z
updated_at: 2026-12-05T14:30:04Z
---
`validate_body`'s arena rule (`crates/ds-vm/src/module.rs`) now runs a forward must-analysis over the decoded body instead of one flag per slot over the linear op stream: `check_arena_restores` keeps one bit per frame slot per pc, the entry frame holds none, `ARENA_MARK` is the only write that sets a bit, every other write to the slot clears it, and a pc's in-state is the AND of its predecessors' outgoing states. The decoded stream contributes `Jmp`/`Jmpif`/`JmpifNot` edges, the loop back edges, and the fallthrough; a `Ret`, `RetSpan`, `Halt`, `Callt`, or `Calltg` leaves the body, and a jump target past the body is a dead edge. A rewind whose source bit is clear refuses with `ModuleBuildError::ArenaRestoreWithoutMark { func, pc, slot }`, so the jump-over-the-mark shape the old scan accepted is refused naming the rewind's pc and slot.

Shapes pinned in `crates/ds-vm/tests/strcat_arena.rs`: a branch that lands on the restore over the mark refuses (`a_branch_that_skips_the_mark_refuses_at_load`); a diamond whose both arms mark the same slot before the join still loads and runs (`a_diamond_whose_both_arms_mark_still_restores`) — sound because exactly one arm executes and the join's word is that arm's mark, so the meet accepting both-arms-mark is correct, not over-strict; the lowering's head-then-back-edge pair still loads and runs (`a_head_and_back_edge_pair_still_loads_and_runs`, beside the existing footprint pin). The reachable-code proof is the fixpoint itself: every reachable pc receives its predecessors' states, while an unreachable pc keeps the initial universe and can never execute, so accepting it is sound.

No over-strict refusal had to be accepted: the rule rejects exactly the bodies whose rewind can read a slot no mark wrote, and the checked face's three bounds (`crates/ds-rt/src/arena.rs`) stay the backstop for anything this static rule cannot see.
