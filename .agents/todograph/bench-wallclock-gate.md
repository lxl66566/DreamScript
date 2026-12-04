---
id: bench-wallclock-gate
description: "The M9 wall-clock regression gate is still absent: no CI job times a kernel or a startup stage, and the threshold ruling for one is unmade"
status: open
priority: 2
type: task
tags: [M9, performance]
created_at: 2026-12-04T09:57:28.326057003Z
updated_at: 2026-12-04T09:57:28.326057003Z
---
M9's instruction-count gate is live (the `pin-bake` CI job asserts the nine gungraun kernels against the committed Ir table on every pull request and main push), while the wall-clock regression gate stays open, as the `docs/en/status.md` M9 row states. No CI job runs `benchmarks/run.sh bench`, `benchmarks/startup.sh bench`, or `benchmarks/ab.sh`.

What the gate needs before it can land:
- A threshold ruling: which cells gate and what band each carries. The committed kernel table spans 40-6000 ms and is host-relative; the startup medians are 4-12 ms and floor-dominated by fork/exec. The committed tables are single-sample snapshots from one 32-core host, so a host-relative band needs either a same-host interleaved A/B (the plan's kernel A/B runner) or a per-runner committed baseline like the pin table.
- A noise model: `docs/en/pitfalls/testing-and-perf.md` records that a starved or single-draw wall reading flips verdicts at ±0.3-2%, and that the suite's own rows are one run per cell. The gate wants interleaved medians (`benchmarks/ab.sh` alternates A/B, drops dead runs from the medians, and now fails the invocation on any failed run), not `run.sh bench`'s one sample.
- A runner: a shared GitHub runner gives no quiet machine, so the verdict needs either a dedicated runner or a band wide enough to survive the runner's spread.

Candidate shape: a `wall-clock` job building HEAD's release CLI plus a base-checkout binary, then `benchmarks/ab.sh <head> <base> 10 <kernels>` with a per-kernel band on the median pair and the invocation's exit status as the gate. `benchmarks/selftest.sh` covers the harnesses' failure paths, not the gate.
