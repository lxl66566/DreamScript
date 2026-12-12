---
id: cancel-fairness-starvation
description: "No scheduler fairness: a CPU-bound child starved the single-thread executor and delayed a 1 ms cancel by 21.9 s; latency rides spawn order and park structure"
status: done
priority: 2
type: task
tags: [vm, executor]
assignee: lane-fair
created_at: 2026-12-10T20:32:00.587496591Z
updated_at: 2026-12-11T03:16:52.863000395Z
done_at: 2026-12-11T03:16:52.863000395Z
---
Review finding #17 (lane, /tmp/dsprobe-conc/p7_spin*.ds): a CPU-bound child starved the single-thread executor and delayed a 1 ms cancel by 21.9 s; only a pre-entry cancel flag cut the spinner, so cancellation latency depends on spawn order and park structure rather than the cancel call. The multi-thread executor (card 164, done) is opt-in and does not change the default drive; when slicing, judge the single-thread cadence against 170-jit-elision's page-resident back-edge door analysis. P2.

## Mechanism (2026-12-11, lane-fair)

The sequential/join drive and the executor's owned-child drive run one fiber's turn to its park or death (drive_step -> execute, boundary usize::MAX); the deadline wheel is consulted only between turns (wait_world under executor_continue / the sweep bottom). A CPU-bound child with no park point therefore holds the thread for its whole life. The existing back-edge doors bound only flags on the RUNNING fiber's own owner chain (poll_race_deadline) and the pre-entry/sweep cut discipline (the runtime-memory pitfall: a sibling-raised cancel mid-spin never stands; the flag must stand before the drive starts) — so a sibling race's 1 ms deadline fires only after the spinner dies. Reproduced: nursery { spawn { timeout(1ms, sleeper).err } spawn { 20M-iteration spin } } answers "race answered" after "spin done" (1 ms cancel surfacing ~300 ms late), 3 runs byte-identical.

## Candidate choice (2026-12-11, MACHINE-MADE, lane-fair)

Candidate (a): a cooperative turn ceiling at the existing quanta cadence (FUEL_QUANTA taken back edges and tail transfers, tier-1 interpreted dispatch). At the cadence, after the existing doors and only when no cancel/shutdown stands, the drive is a contained one (join sweep, executor owned-child/racer step — a fair_drive flag armed in drive_step, never under a host resume, the REPL pump, worker rides, or a teardown walk), no hosted reentry frame is live, and a wait or timer stands (sched can_wake), the fiber parks Preempted at the branch (park_preempted, the cargo stop door's own mechanic) and the drive owner re-enters the scheduler with one bounded pass (expired deadlines fire), requeueing the fiber FIFO behind woken siblings. Deterministic: fixed budget = same yields; a pure fork-join program (no parks) never satisfies the gate, so spawn-order outputs stay byte-identical; mixed programs already sit in the documented regime where a sibling's park makes sibling-observable order unspecified. Candidate (b) is already done in substance (the cancel check rides every taken back edge and tail transfer); the gap is that the wheel can never RAISE the flag mid-turn for a sibling's race. Tier-2 compiled pages keep their existing stop-door family (no fairness door in the stencil this slice); --multithread-executor sweeps keep today's cadence (opt-in, card 164's territory). Repro pin: the race answer lands within the deadline plus a bounded number of turn ceilings, before the spinner ends; repeated runs byte-identical; --par parity pins stay green.

## Landed (2026-12-11, lane-fair)

Lane branch `lane/r12-fair` (from d65baa9c): b6de31fd fix(ds-vm) the turn ceiling (fair_drive arm, the cadence door, the requeue in drive_step's Yielded arm, the sweep's resume_preempted bounce, enter_woken's delivery-less Preempted resume); cb53fe7e test(ds-cli) the starvation pins (the_deadline_answers_while_a_sibling_spins, the_deadline_answers_while_the_executor_spins_a_child); fd917c39 docs the ruling + requeue invariants (design-decisions E5, runtime-memory pitfall). Suites green after the final shape: ds-vm 96 + 107, ds-cli 85 + 108 (conformance's timeout golden restored — the first cut had the executor path drop the requeue and looped() got clipped by its own far deadline). repro_spin.ds before: "race answered" after "spin done", md5 x3 identical; after: race answer precedes the spin, 0.277 s, seq == --par == rerun byte-identical (0e5bb326). Two invariants the landing rests on (also in the pitfall): a park_preempted fiber must requeue into the run queue, and the sweep's bounce must take_ready the entry — losing either half loops the drive.
