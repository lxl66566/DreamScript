---
id: ci-fuzz-schedule-off
description: fuzz.yml runs on dispatch only while its env comment and FUZZ_RUNS describe the disabled weekly run
status: open
priority: 2
type: decision
tags: [ci, fuzz]
created_at: 2026-12-04T07:38:13.793553667Z
updated_at: 2026-12-04T07:38:13.793553667Z
---
`fuzz.yml` triggers on `workflow_dispatch` alone: the weekly `schedule` block is commented out, while the workflow `env` comment still describes "the scheduled run" and `FUZZ_RUNS: "50000"` applies to every manual dispatch. The project's fuzzing discipline (`docs/en/pitfalls/testing-and-perf.md`, the fuzz campaign notes) assumes a recurring run; whether the repository spends the weekly CI minutes on it is the author's call, so re-enabling the cron is carded rather than flipped.
