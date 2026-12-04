---
id: mt-completion-fire-doors
description: A host drive ending a fiber outside a join sweep left its exit-drop hook fact undrained; the resume, pump, sentinel completion and REPL doors now drain it
status: done
priority: 1
type: task
tags: [M5, M7, vm, correctness, deinit]
created_at: 2026-12-04T08:38:51.15079868Z
updated_at: 2026-12-04T08:38:51.163386744Z
done_at: 2026-12-04T08:38:51.163386744Z
---
## Verdict

The exit-drop fire drain (a container death queued in a fiber's final scope after the last dispatch boundary, `Vm::drain_completed_fires`) ran only at the root drive's death arm, the nursery drive step, and the interlock's owned drive. Four host-facing drives ended a fiber without it, so the hook never fired and its held payload word never released: `Vm::resume_fiber`'s death arm, `io_pump`'s death and `HostAnswer` arms, `executor_continue`'s sentinel-delivery completion, and both REPL drives' death and `HostAnswer` arms.

Each of those ends on the just-died fiber with its store still the live context, so each drains before its release, the root drive's own order. The door widened to `pub(crate)`; a child keeps its death-walk drain (`teardown_fiber`'s pending pass), so the nursery sweep needed no change.

## Pins

- `crates/ds-vm/tests/completion_fires.rs`: the root twin (the death the other doors must match), the host resume, the bounded pump, and the entry frame's own tail park (the sentinel delivery completes the fiber in place; the CALL-transfer arm runs no pending drain, so the queued fact survives into the executor's completion). Three of the four fail on the pre-fix tree.
- `crates/ds-vm/tests/repl_entries.rs::a_landing_submission_fires_its_exit_drop` pins the REPL drive's arm.

Each fixture mints one claimed box over a fresh string payload with its hook stamp and drops it after the mint: the lost fire shows twice (no hook line, and the held payload word still live on the fiber's heap), so the assertion needs no clock.

## Residuals

- A hook fact queued in the exit drops of a fiber whose drive ends in a *trap* rides the interrupt/release doors' teardown pass (`release_pooled_fiber`), unchanged by this round.
- The `Woken::Completed` host arm and the orphan arm share the one drain line; only the host arm's shape is pinned (the orphan arm needs an orphan woken to its sentinel, i.e. a world wait).
