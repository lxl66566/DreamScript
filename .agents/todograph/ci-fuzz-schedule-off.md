---
id: ci-fuzz-schedule-off
description: "fuzz.yml runs on workflow_dispatch alone; scheduled runs stay off"
status: done
priority: 2
type: decision
tags: [ci, fuzz]
created_at: 2026-12-04T07:38:13.793553667Z
updated_at: 2026-12-06T19:11:36.689712003Z
done_at: 2026-12-06T19:11:36.689712003Z
---
`fuzz.yml` triggers on `workflow_dispatch` alone: the weekly `schedule` block is commented out, while the workflow `env` comment still describes "the scheduled run" and `FUZZ_RUNS: "50000"` applies to every manual dispatch. The project's fuzzing discipline (`docs/en/pitfalls/testing-and-perf.md`, the fuzz campaign notes) assumes a recurring run; whether the repository spends the weekly CI minutes on it is the author's call, so re-enabling the cron is carded rather than flipped.
Ruled and landed (machine, 2026-12-07): the weekly cron is re-enabled (Mondays 03:00 UTC). The yml's per-leg budgets are already measured against the runner class with per-leg timeouts reasoned, so the campaign's cost is bounded and known; dispatch-only meant the campaign never actually ran while the workflow text described a scheduled run. FUZZ_RUNS and the leg knobs keep their measured values.
Ruled and landed (human, 2026-12-15): the scheduled trigger is removed; fuzz.yml runs on workflow_dispatch alone, with FUZZ_RUNS and the per-leg knobs unchanged.
