---
id: bench-wallclock-gate
description: The wall-clock gate runs informational in CI; the runner noise band and the tightening to a failing verdict stay open
status: open
priority: 2
type: task
tags: [M9, performance]
created_at: 2026-12-04T09:57:28.326057003Z
updated_at: 2026-12-06T19:00:35.360236699Z
---
M9's instruction-count gate is live (the `pin-bake` CI job asserts the nine gungraun kernels against the committed Ir table on every pull request and main push), and the wall-clock gate landed 2026-12-05 informational: the `wallclock` CI job (`.github/workflows/ci.yml`:220-243) builds the release CLI, runs `benchmarks/wallclock.sh self-test` first, then one `flock -x` pass of `benchmarks/wallclock.sh` that times the four startup faces beside the mutation kernel wall, posts each number with its threshold to the job summary, appends a CSV row under `target/`, and annotates a breach as a warning without failing. The residual is the tightening: ten green CI runs fix the runner noise band, then the thresholds move to it and a breach starts failing.

What the gate needed before it could land:
- A threshold ruling: which cells gate and what band each carries. The committed kernel table spans 40-6000 ms and is host-relative; the startup medians are 4-12 ms and floor-dominated by fork/exec. The committed tables are single-sample snapshots from one 32-core host, so a host-relative band needs either a same-host interleaved A/B (the plan's kernel A/B runner) or a per-runner committed baseline like the pin table.
- A noise model: `docs/en/pitfalls/testing-and-perf.md` records that a starved or single-draw wall reading flips verdicts at ±0.3-2%, and that the suite's own rows are one run per cell. The gate wants interleaved medians (`benchmarks/ab.sh` alternates A/B, drops dead runs from the medians, and now fails the invocation on any failed run), not `run.sh bench`'s one sample.
- A runner: a shared GitHub runner gives no quiet machine, so the verdict needs either a dedicated runner or a band wide enough to survive the runner's spread.

Candidate shape: a `wall-clock` job building HEAD's release CLI plus a base-checkout binary, then `benchmarks/ab.sh <head> <base> 10 <kernels>` with a per-kernel band on the median pair and the invocation's exit status as the gate. `benchmarks/selftest.sh` covers the harnesses' failure paths, not the gate.

## Ruled (2026-12-05, machine, coordinator)

The gate times the startup stages the loader already measures (the benchmarks/startup.sh faces) beside the mutation kernel wall, in one CI job on the runner class, informational first: every run posts its numbers to the job summary, thresholds start at three times the dev-host recorded median, and a breach annotates without failing until ten green runs fix the runner noise band, at which point the thresholds tighten to the band and the gate starts failing.

## Trigger change (2026-12-07, author's ruling; machine note)

The test legs, `pin-bake` and `wallclock` among them, answer a tag push or a dispatch alone since 2026-12-07, so this card's "every pull request and main push" reading of `pin-bake` no longer holds and the ten green runs advance one per tag unless the job is dispatched on purpose. The calibration step gains a choice: dispatch the job to gather the ten runs, or count tags alone and accept the wait.