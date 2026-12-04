---
id: fuzz-exec-gen-runs-wall
description: The fuzz_exec_gen repetition arm's wall scales with FUZZ_RUNS (cap 1500) while nextest's 120s bound for the binary is a guess
status: done
priority: 3
type: task
tags: [tests, nextest, measurement]
assignee: lane-fuzzgen
created_at: 2026-12-04T22:40:00Z
updated_at: 2026-12-04T15:03:51Z
---

`repeated_generated_programs_answer_their_oracle` runs `fuzz_runs()` programs (default 300), and each program pays a whole compile plus VM run. Measured on the 32-core dev host 2026-12-04 under `flock -x`: 300 programs answered `PASS [ 29.585s]` and 1500 answered `PASS [151.613s]`, so wall is linear at 101.7ms/program (98.6ms/program at the default arm, 101.1ms/program at the cap arm, intercept under 1s).
The two-core CI runner class takes the pin-bake budget's 2.5x slower shared clock: 0.255s/program. The binary's 120s nextest slow period leaves 100s for the arm after a 20s margin, so the cap is 100s / 0.255s = 392, landed as 390 programs (99.5s at the CI class, 20.5s under the slow line and ~140s under the 240s kill). The 1500 cap would have cost ~382s on the CI class against that 240s kill, so the cap moved rather than the bound.
Rule landed: `fuzz_runs_from` is the pure parser; invalid or unset values keep 300, a count up to 390 runs, and a larger `FUZZ_RUNS` refuses with the budget in the message instead of clamping silently. `the_campaign_knob_stays_inside_the_leg_budget` pins the parse, and `.config/nextest.toml`'s wide-bound entry carries the derivation.
