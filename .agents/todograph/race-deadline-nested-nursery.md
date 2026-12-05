---
id: race-deadline-nested-nursery
description: "A timeout over a thunk that opens a nursery and spawns a spinning child never observes the deadline: the poll reads the running fiber's nursery"
status: done
priority: 1
type: decision
tags: [M5, timer, race, decision]
assignee: lane-r1-deadline
created_at: 2026-12-04T08:39:01.223806143Z
updated_at: 2026-12-04T21:09:36.880908057Z
done_at: 2026-12-04T21:09:36.880908057Z
---
## Current state (audited 2026-12-04, lane/fiberaudit)

The deadline door has two observers, and both read the running fiber's own nursery alone:

- `poll_race_deadline` (`crates/ds-vm/src/vm/execute/doors.rs`) compares `self.pool[self.current].nursery`'s race deadline at the quanta cadence.
- the cancel adjudication reads `cancel_armed`, derived from that same nursery (`refresh_cancel_armed`).

A racer runs with `fiber.nursery` = the race nursery, so the plain and tail-looping shapes observe the deadline. A racer whose body enters a nursery block parks at the join's interlock, and its children then run with `fiber.nursery` = the block's nursery, which carries no race: a child that neither parks nor transfers (`Jmp` back edge only) is never cut by the deadline, the join sweep waits on nothing (`wait_world` is entered only when some child parks or is delivery-staged), and the wheel fires only between drives. `timeout(nanos, () => { nursery { spawn { loop } } })` therefore runs forever, where the same thunk without the block answers `timed_out`.

`timeout_switch` needs no change: `expire_race` / `cut_race_racer` already raise the flag of every nursery the racer owns. What is missing is a door that *reaches* the wheel's marks from a descendant fiber.

## Options

(a) Inherit over the owner chain. `poll_race_deadline` walks `nursery -> owner -> pool[owner].nursery` up to the root, and a race found on the way applies the wheel's own marks (the race nursery's cancel flag, `race.expired`, plus every open nursery the racer owns) so the running descendant's own `cancel_armed` reads true at that same edge and the existing cut adjudication takes it. Cost: an owner-chain walk at the quanta cadence (one or two hops on every ordinary fiber, since `nursery.owner` is the spawning fiber and a top-level block's owner has no nursery); the per-edge decrement stays untouched. Evidence: a hand-assembled fixture — a racer that opens a nursery, spawns a `Jmp`-only child and joins — driven under a preset deadline, asserting the `timed_out` span within a bounded pump instead of a hang. Cheapest deterministic witness: run it under `run_with_budget`, where the unfixed tree answers `OutOfFuel` and the fixed one the failure span (the budget, not the clock, is the stop).
(b) Record the limit instead: documented as "the deadline bounds a racer's own parks and transfers, never a nested block's child", in the pitfalls' timer clause and the timer-race ruling.
(c) Fold the race deadline into the nursery's *own* record at `open_fresh_nursery` (a `deadline: Option<Instant>` inherited from the owner's chain), so the poll stays one nursery read. Cost: a second inherited field every nursery carries and every open door must stamp.

(a) is the smallest correct change and keeps the poll's shape; (b) is cheap but leaves a hang reachable from the language surface, which the engine has treated as a bug class since the back-edge poll landed. The author's call.

2026-12-05 (lane/timeaudit), scope evidence, not a ruling: a racer parked on a *race of its own* is cut correctly — `timeout(20ms, () => timeout(2s, thunk))` answers the outer `timed_out` in 20ms and both fibers die, because the inner race parks the outer racer itself (a WorldParked fiber with a resume point), which `expire_race`/`cut_race_racer` reach through the wheel's own door. So this card's hang is the *block-nursery child* shape alone: the descendant a racer's `nursery { spawn { .. } }` body introduces is what the owner-chain walk of option (a) must reach. Pinned as `crates/ds-vm/tests/timeout.rs::the_deadline_cuts_a_racer_parked_on_its_own_race`.

Ruled (2026-12-05, the author in person): option (a) — poll_race_deadline inherits over the owner chain (nursery -> owner -> pool[owner].nursery up to the root), and a race found on the way applies the wheel's own marks so the running descendant's cancel_armed reads true at that same edge and the existing cut adjudication takes it. Implementation next: the owner-chain walk at the quanta cadence plus the run_with_budget fixture (the unfixed tree answering OutOfFuel, the fixed one the timed_out span), pinning the block-nursery child shape beside the parked-on-own-race pin.


## Landed (2026-12-05, lane/r1-deadline)

Option (a) implemented. `poll_race_deadline` (crates/ds-vm/src/vm/execute/doors.rs) now walks the running fiber's owner chain (its own nursery, then each opener fiber's own nursery, up to the root; the helper `expired_race_over_owner_chain` answers the first open race on the chain past its deadline) and applies the wheel's own marks on a hit: the race nursery's cancel flag and `race.expired`, the flag on every open nursery the walk stands under (the running descendant's own cached byte reads the raise at that same edge), and the flag on every open nursery the racer owns (`cut_race_racer`'s scan, side blocks included). The per-edge decrement, the quanta cadence, and the poll's cost profile (an Option check per hop, the clock read only where a race stands, one or two hops for ordinary fibers; every hop moves to a strictly older fiber or nursery, so the walk terminates) are untouched. An unexpired race on the chain does not stop the walk, so an outer deadline cuts a block's child an inner race has not reached.

Because the descendant's cut can unwind the racer through its block boundary's answer into an ordinary completion, `resolve_race` (crates/ds-vm/src/vm/race.rs) now resolves a post-expiry `Completed` outcome as the failure span exactly a cut racer's, the answer's `Ref` words dying through the boundary's own discard door; `Cancelled`+expired, `Trapped`, and the unexpired paths are unchanged. `refresh_cancel_armed` needed no change: the poll already re-derives the byte after the marks, and the same edge's cancel adjudication cuts the running descendant.

Fixtures: `crates/ds-vm/tests/timeout.rs::the_deadline_cuts_a_block_nursery_child_the_racer_spawned` — a racer that opens a nursery, spawns a `Jmp`-only child (`spinner`, back edges only, no park, no transfer), and joins, raced under a 20ms preset deadline and driven by `run_with_budget` (budget 20M steps, `BLOCK_BUDGET`): the fixed tree answers the `timed_out` span in ~24ms, an unfixed tree meets a bound instead (measured: the budget's own `OutOfFuel` needs a faster host than this one's debug profile, otherwise the CI kill — never the failure span either way), and the race and block nurseries both consume. The same landing fixed the fixture table's positions: the nested-inner, nested-racer and tail-looper defs had drifted off the constants naming them, so `the_deadline_cuts_a_racer_parked_on_its_own_race` and the tail-loop pin were passing on adjacent shapes; the order now matches the constants and both pins witness their named shapes, green.

Evidence: `cargo nextest run -p ds-vm -j 4` — 776/776 passed (whole crate); the `--test timeout` target 10/10; `cargo clippy -p ds-vm --all-targets -- -D warnings` clean; `cargo fmt --check` clean.
