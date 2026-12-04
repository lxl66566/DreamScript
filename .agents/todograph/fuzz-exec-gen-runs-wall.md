---
id: fuzz-exec-gen-runs-wall
description: The fuzz_exec_gen repetition arm's wall scales with FUZZ_RUNS (cap 1500) while nextest's 120s bound for the binary is a guess
status: open
priority: 3
type: task
tags: [tests, nextest, measurement]
assignee: lane-testhygiene
created_at: 2026-12-04T22:40:00Z
updated_at: 2026-12-04T22:40:00Z
---

`repeated_generated_programs_answer_their_oracle` runs `fuzz_runs()` programs (default 300, capped 1500 through `FUZZ_RUNS`), and each program pays a whole compile plus VM run. Measured on the dev host 2026-12-04: the default arm is 29.8s (`cargo test -p ds-lower --test fuzz_exec_gen -- repeated_generated_programs_answer_their_oracle`), so the 1500 cap is roughly 150s against `.config/nextest.toml`'s `binary(fuzz_exec_gen)` bound (slow at 120s, killed after two periods, 240s). On the two-core CI runner class the capped leg sits over the slow line with a small kill margin.
The round needs one recorded duration at the 1500 cap on the CI runner class (the leg's own `PASS [ N s]` line), then either a cap derived from the bound or a bound derived from the cap: `FUZZ_RUNS` is a campaign knob and should not silently outrun the harness bound.
