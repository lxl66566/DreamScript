---
id: race-deadline-nested-nursery
description: "A timeout over a thunk that opens a nursery and spawns a spinning child never observes the deadline: the poll reads the running fiber's nursery"
status: open
priority: 1
type: decision
tags: [M5, timer, race, decision]
created_at: 2026-12-04T08:39:01.223806143Z
updated_at: 2026-12-04T17:24:14.249975038Z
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