---
id: bench-pin-bake-runner-wall
description: The pin-bake cell's per-kernel and whole-cell wall on the CI runner class is still unrecorded, and the job's 60-minute timeout stays reasoned
status: open
priority: 3
type: task
tags: [M9, performance]
assignee: lane-benchpar
created_at: 2026-12-04T14:30:00.986741462Z
updated_at: 2026-12-04T14:30:00.986741462Z
---
`bench-pin-bake-parallel` landed the bounded harness and a per-kernel-budget `slow-timeout`: nine kernels, one child per core, so the two-core runner pays five waves of a 120s per-kernel budget (600s period). Both numbers rest on the dev host's measurement (worst kernel 48.7s, serial sum 218.4s, cell 49.5s at nine in flight / 112.3s at two) scaled by a 2.5x margin for the runner class's slower shared clock.

The margin and the job's 60-minute timeout are the remaining unmeasured terms. What closes it: one `pin-bake` leg log that records the cell's `exec_time`, which nextest prints (`PASS [ N s]`) or streams as `exec_time` under `NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 --message-format libtest-json`; the cell is one test, so that alone is the whole-cell wall, and a per-kernel split needs the same leg run with `PIN_BAKE_JOBS=1` under `PIN_BAKE_RECORD=1`. With the per-kernel numbers on the class, restate the budget as measured x recorded margin and derive the job timeout as cold bench-profile build plus the cell's kill bound.

Only a workflow edit that runs the measurement can close this: a local run answers this host, which is already recorded.
