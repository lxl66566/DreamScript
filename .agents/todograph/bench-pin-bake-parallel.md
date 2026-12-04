---
id: bench-pin-bake-parallel
description: The pin-bake harness spawns all nine Callgrind children at once and its 300s bound is unmeasured on the CI runner class
status: open
priority: 3
type: task
tags: [M9, performance]
created_at: 2026-12-04T10:02:49.629829346Z
updated_at: 2026-12-04T10:17:55.409246678Z
---
`crates/ds-pins/tests/pin_bake.rs` spawns one Callgrind child per kernel with all nine in flight at once ("wall time is bounded by the heaviest kernel"), which holds only on a host with nine free cores. On the CI pin-bake leg's two-core runner the children serialize on the simulator while contending, so the cell's wall is roughly the sum of the nine simulations plus a contention tax.

None of this is measured: the test's nextest bound is 300s (killed after two periods), and the CI job's own timeout is 60 minutes, both picked from reasoning rather than a recorded duration. The harness also has no cap knob (`PIN_BAKE_JOBS`-style) to trade the wall for a quiet machine.

What the round needs: one recorded per-kernel and whole-cell duration on the CI class of runner (the leg's own log times the test), then a bound derived from it and, if the contention tax dominates, a job cap.

## Partial finding 2026-12-04 (lane docsresidual)

The missing ingredient is one recorded duration, and only the `pin-bake` CI leg can produce it on the runner class that matters: its own log times `cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake` (nextest prints `PASS [ N s]` per test, and `NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 --message-format libtest-json` streams an `exec_time`). Neither the harness (a `crates/ds-pins/tests/` edit) nor the runner measurement is in this lane's scope, so both stay open. The bound this lane did land, the new `bench-smoke` leg, deliberately leaves the gungraun kernels out: `pin-bake` is already the leg that executes them, and this card is about the cost of that execution.
