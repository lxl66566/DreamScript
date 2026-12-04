---
id: tz-zone-process-global
description: The TZ override test mutated the process-global CRT zone, so the clamp pin's two edge reads straddled it and answered different zones in 3 of 20 plain `cargo test` runs
status: done
priority: 3
type: task
tags: [tests, tz, race]
assignee: lane-testhygiene
created_at: 2026-12-04T22:40:00Z
updated_at: 2026-12-04T22:40:00Z
done_at: 2026-12-04T22:40:00Z
---

`a_forced_posix_tz_answers_its_offset` set `TZ` and called `tzset` for the whole process, while `the_far_edges_clamp_into_the_window` reads `local_offset` twice to compare the clamped edges. A plain `cargo test` shares one process, so an override landing between those reads made the two edges answer different zones. Repro: `for i in $(seq 20); do cargo test -p ds-vm --lib; done` failed 3 of 20 with `left: 18000, right: 29143` and `left: -10800, right: 29143` at the floor-edge assert (the forced spells beside the host's own offset). The mutating test's comment claimed the runner gives each test its own process, which holds only under nextest.
The module's three zone-sensitive tests now serialize on a file-local `SERIAL` mutex, so the override window never overlaps a reader: 20 of 20 runs green after the fix. A per-test zone would need the op to take the zone as a parameter; the C library's table is process-global by contract.
