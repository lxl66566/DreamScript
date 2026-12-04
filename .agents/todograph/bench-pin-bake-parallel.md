---
id: bench-pin-bake-parallel
description: The pin-bake harness spawns all nine Callgrind children at once and its 300s bound is unmeasured on the CI runner class
status: done
priority: 3
type: task
tags: [M9, performance]
assignee: lane-benchpar
created_at: 2026-12-04T10:02:49.629829346Z
updated_at: 2026-12-04T14:30:00.986741462Z
done_at: 2026-12-04T14:30:00.986741462Z
---
`crates/ds-pins/tests/pin_bake.rs` spawned one Callgrind child per kernel with all nine in flight ("wall time is bounded by the heaviest kernel"), which holds only on a host with nine free cores. On the CI pin-bake leg's two-core runner the children serialize on the simulator while contending, so the cell's wall is roughly the sum of the nine simulations plus a contention tax, and neither the test's nextest bound (300s, killed after two periods) nor the CI job's 60-minute timeout was measured.

## Landed 2026-12-04 (lane benchpar)

The harness now runs a bounded pool: one worker per core (`available_parallelism`, `PIN_BAKE_JOBS` overrides, clamped to the nine kernels), each worker taking the next unclaimed kernel, and the results are sorted back into kernel order, so the table is deterministic whatever order the children finish in. The `nextest.toml` pin-bake entry states the bound as a per-kernel budget: 5 waves x 120s for the two-core class, split out of the entry that had it sharing ds-rt's miri bound.

Measured on this host (32 cores, quiet under the exclusive lock, valgrind 3.27.1, `--cargo-profile bench`), per-kernel wall: scalar_dispatch 11.2s, serving_cats 18.9s, claiming_cats 38.5s, borrowing_loads 9.4s, claiming_loads 48.7s, reset_held 10.9s, reset_released 24.8s, rebuild_held 28.3s, rebuild_released 27.6s — worst 48.7s, serial sum 218.4s. Whole cell: 49.5s at nine in flight, 65.8s at four, 112.3s at two (the sum/2 shape the two-core class pays, no contention tax once the pool is bounded). The bound's arithmetic: worst kernel 48.7s with a 2.5x margin for the runner class's slower shared clock is 120s per kernel, and two jobs over nine kernels is five waves. The 49s cell this host answers matches the 2026-12-02 re-bake record (`ci-green-restoration`, "PASS, 49s").

## Residual

The per-kernel and whole-cell wall on the CI runner class itself is still unrecorded, and the 2.5x clock margin is a stated assumption, not a measurement. Only the `pin-bake` leg produces it: its own log times `cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake`, nextest prints `PASS [ N s]` per test and `NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 --message-format libtest-json` streams an `exec_time`, but the cell is one test, so the log gives the whole-cell wall alone; a per-kernel split needs `PIN_BAKE_RECORD=1` under a `PIN_BAKE_JOBS=1` run on that runner. Carried by `bench-pin-bake-runner-wall`.
