---
id: startup-fixed-cost-attribution
description: "Startup is fixed cost, not program cost: cold front end 9.8 ms for a four-statement script and a 4 ms floor of 11.5M instructions; attribute the two faces"
status: open
priority: 2
type: task
tags: [perf, startup]
created_at: 2026-12-08T21:00:18.301285715Z
updated_at: 2026-12-08T21:00:18.301285715Z
---
## Measured evidence (committed: benchmarks/results/2026-12-08-startup.jsonl, README table refreshed 2026-12-09)

Startup medians over 30 runs: floor 4.043, trivial 13.838, small-real 14.021, warm 4.874 ms. The diagnostic deltas: trivial minus floor is 9.8 ms of cold front end (parse, check, lower, entry synthesis) for a four-statement script; warm minus trivial is 9.0 ms the dsmod cache deletes; warm minus floor is 0.83 ms for cache-hit load, install, and run together (the loader's own stage measured 0.18-0.21 ms in the mmap A/B, pitfalls); small-real minus trivial is 0.2 ms, so real work is nearly free beside the fixed pipeline — the whole cold-start story is fixed cost, not program cost. Two levers, unattributed so far: the 4.0 ms floor (process start, link, and CLI init of the fat release binary) and the 9.8 ms cold pipeline (which face owns it — ambient tree decode, checker, or lowering — is unmeasured).

## Suggested slices

One profiling lane, no behavior change expected at first: `perf stat` and strace over `ds --version` (faults, relocations, syscalls) to split the floor's process cost, and a stage-timed or callgrind pass over `ds run --no-cache trivial` splitting the 9.8 ms across parse/check/lower/entry; then rank the two levers by what the attribution answers (a lighter floor helps every invocation including the warm path; a cheaper cold pipeline helps first runs and cache misses only).

## Acceptance

The attribution numbers recorded on this card; one lever landed with `startup.sh bench -n 30` medians under flock moving floor or trivial past the run spread the pitfalls require; no golden or diagnostic changes.
