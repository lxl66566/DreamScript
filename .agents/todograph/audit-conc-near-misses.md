---
id: audit-conc-near-misses
description: "The concurrency audit's near-misses: the count seam's interrupted-drive answer and the deadline loser's stale lease row, with the audit's clean verdicts"
status: done
priority: 3
type: task
tags: [audit, vm, nursery]
assignee: lane-conc-misses
created_at: 2026-12-05T23:55:30.04078706Z
updated_at: 2026-12-06T00:13:20.938937889Z
done_at: 2026-12-06T00:13:20.938937889Z
---
The 2026-12-06 fresh-eyes audit of the concurrency surface (lane audit-conc, branch lane/audit-conc, main 12191043): the nursery join/teardown drive and its seams, the fork pool and its staging box, par_map/par_reduce, the timer race and the back-edge deadline poll, the bounded thunk race (`thunks.select`), the channel buffer/park/unpark discipline and its deadline twins, the deadline wheels and parked senders, `cancel(e)` payload re-spanning (the one-word mask, `prove_cancel_contained`, the plain-path callee walk), and the threadpool bridge.

Fixed in this round's landing (no separate card): an interrupted drive's boundary join delivered the clean join answer over Cancelled-only outcomes. The stall guard's honest degenerate (a chan deadlock inside a nursery block: the drive swallows `SchedulerDeadlock`, raises the flag, cuts the parked child) left the parked joiner reading the answer's single `I64(0)` word as its reference-classified block value (`trap: slot 5 holds an i64 word where a reference word is required` at the join; probe deadlock_block.ds, reproducible on main 12191043). The boundary now raises the cut sentinel, deferring to an expired race over the joiner's owner chain — that resolution needs the joiner's own resume to answer the failure span, pinned by `the_deadline_cuts_a_block_nursery_child_the_racer_spawned` (crates/ds-vm/tests/timeout.rs). New pin `a_deadlock_inside_a_nursery_joins_as_the_interrupted_drive` (crates/ds-cli/tests/chan.rs).

## Near-misses worth tracking (not landed)

1. The Count seam (`nursery_join`, reachable only through hand-assembled code and the pooled checker's control-natives list) answers 0 failures over the same Cancelled-only outcomes — the interrupted-drive degenerate under-reports where the boundary seam now raises. No type confusion (the answer is the plain count word); if a source surface ever routes the count seam, the sentinel arm owes the same narrowing.
2. A chan-deadline loser's lease row stays in `chan_leases` after the loss door queues its fire (`complete_wait`'s ChanDeadline arm never drops the (chan, fiber) lease); the row is benign — the fiber's next death sweep takes it against an empty sender queue — but a fiber that re-parks on the same channel accumulates duplicate rows until death.

## Landed (lane-conc-misses, branch lane/conc-misses off main 12191043, 2026-12-06, machine)

1. Count seam — commit be4596cd `fix(vm): the count seam answers the interrupted drive` (crates/ds-vm/src/vm/nursery.rs). Over a Cancelled-only consumption (no trapped one in the outcomes) the `DriveSeam::Count` arm answers `Delivery::Raise(Trap::NurseryCancelled)` with the plain `PLATFORM_CANCELLED` tag — the signal rides the failure channel the delivery carries, the count word's `I64` discipline untouched — and defers to an expired race over the joiner's owner chain exactly as the fixed boundary shapes it. Interaction note: the branch carries its own `expired_race_over` helper, text identical to lane/audit-conc's, inserted at the same spot before `joiner_parked`, so the two branches merge clean; the boundary seam itself is untouched here. Pin `the_debug_join_answers_the_cut_sentinel_over_an_interrupted_drive` (crates/ds-vm/tests/nursery.rs): hand-assembled `nursery_join` (builtin 26) over a child deadlocked on an empty rendezvous channel — the stall guard's degenerate at the harness level — answers the cut sentinel; with the fix reverted it answers the clean count (`Ok(... I64(0) ...)`), the discriminating run recorded.
2. Loss door's lease — commit 0ba4ae77 `fix(vm): the chan deadline's loss door lifts its own lease` (crates/ds-vm/src/vm/wait.rs, vm/chan.rs, vm/fiber.rs). `complete_wait`'s ChanDeadline arm now calls `drop_chan_lease` beside its entry take — the win doors' mechanism, the fn widened to `pub(super)` — so a parked send stands under exactly one (chan, fiber) row for its whole wait and a re-parking loser never stacks rows. New introspector `chan_lease_rows` beside `fiber_state` reads the row count. Pin `a_deadline_loser_reparking_leaves_exactly_one_live_lease_row` (crates/ds-vm/tests/chan.rs): a rendezvous deadline loser re-parks and holds exactly one live row at the re-park (reverted fix: 2 rows), none after the second loss completes it. Fixture lessons: a buffered send deposits without parking, so the bound must be 0 for both sends to park; the fire door passes the payload words as the hook's parameters (width 1, one-param hook).

Evidence: 256 tests across the chan/nursery/deadline/race/teardown/fork/par/io filters (ds-vm + ds-cli) and 34 pooled_bodies tests pass; fmt and clippy clean; both pins pass with the fixes and fail with them reverted.

## Clean verdicts (do not re-derive without a change in the audited sites)

- Deadline arithmetic: every park clamps `nanos <= 0` to the at-once failure and caps the duration at `i64::MAX` ns (~292y), under every platform `Instant + Duration` overflow line; a deadline already past fires at the next wheel pop.
- Park/unpark windows are atomic: the VM is single-threaded, the channel waiter entry (or the race state) commits before the park event returns, and the wheel arms before the waits row inserts with no pop in between; a plain chan park registers no row by design (the peer is the resumer, the stall guard the honest deadlock).
- The select race's deposit: the sequential drive makes the first depositor the first canceller; the boundary picks the first Trapped in spawn order; the answers channel is bounded at the candidate count, so no send parks and a losing deposit dies with the channel; a candidate's own `timed_out` member rides the channel value and never reads as `race_err` (pinned in crates/ds-cli/tests/select.rs).
- The fork pool's identity key routes by native identity (`is_fork_join` over the engine indices); `par_map`/`fork_map` are one seam, the differential pins cover pooled-vs-sequential identity, and the admission re-checks nursery membership before extraction.
- `cancel` containment: the mask is the return union's bare members plus the walked payloaded members; a site the walk cannot see (behind an impl method or a generic callee) hits the runtime containment check and answers `NurseryUncontained` — sound, a diagnostic-quality gap only, and the name-keyed walk over-collects safely.
- The bridge: posts under the wake mutex, drop-joined twins, panic-to-refusal; `drain_bridge` gates on both the wait row and the WorldParked state; the batch pump's lock-paired notify cannot slip the done-check gap.