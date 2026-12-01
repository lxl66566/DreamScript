---
id: r3-sigterm-observation
description: B14 SIGTERM never reaches a pure compute loop - timeout 60 still burns CPU for minutes; the shutdown event needs an observation point the drive loop checks
status: done
priority: 3
type: task
tags: [review-2026-12-01, vm, signal]
assignee: lane-x
created_at: 2026-11-30T21:41:46.21950623Z
updated_at: 2026-12-01T00:15:18.653974067Z
done_at: 2026-12-01T00:15:18.653974067Z
---
Review 2026-12-01 item B14 (evidence: timeout 60 on a pure `for i in 0..=i64::MAX` loop burned CPU 4m06s until kill -9). The CLI turns SIGTERM into a shutdown event but no tier-1 observation point exists in pure compute. Design the minimal door: either the drive loop checks the stop flag per N iterations, or the signal handler parks a native seam. Needs a design-decisions ruling (C10 family from the prior round); do not grab the exclusive lock without a measurement need.
Landed aa3321f4 on lane/r3-term. The gap was producer-side: cancel_requested already read self.shutdown at every back edge, but only the parked pump (or a blocking twin's poll round) ever raised it. fix: observe_shutdown_door beside the deadline poll at every FUEL_QUANTA reset (16384; existing cadence, cited), at back edge + CALLT transfer — blocking flag load every quanta, reactor drain every 8th quanta (DOOR_DRAIN_QUANTA; Epoll::poll's Some(wait) mapped millis+1, so Some(ZERO) needed its own arm to mean zero). Cut rides cancel_current: sentinel + deinit hooks + CLI exit code unchanged, no run.rs change. Pins: preset flag x (spin back edge, tail transfer), standing wake x drain; budget bounds a broken pin at OutOfFuel. Ir: fib CLI one-off 18292903641 -> 18292903635; pin bake A/B vs pristine on this host flat (+7.9k Ir quanta cost ~0.0002 pct; rebuild kernels -0.048 pct in band). pin_bake gate fails on this host for PRISTINE too (committed table drifts +0.49..+2.33 pct — pre-existing toolchain-roll drift, PINS deliberately not re-baselined here; separate round's call). Tests: ds-vm shutdown/timeout/io_sched/step_budget/fibers/nursery + ds-cli shutdown_run/timeout 76/76; clippy ds-vm clean. Note: a raced git stash pop inside a backgrounded chain applied a stale item170 WIP from this worktree's stash stack mid-run; rescued and re-stashed as stash@{0} 'item170-wip-rescued-from-raced-pop' (tree copy also at /tmp/item170-tree-rescue.patch); the two named item170 stashes untouched. Lesson: never put git stash pop in a backgrounded command chain.