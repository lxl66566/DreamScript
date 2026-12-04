---
id: bench-selftest-ci
description: Wire benchmarks/selftest.sh and a short harness=false bench smoke into CI
status: open
priority: 3
type: task
tags: [M9, performance, plumbing]
created_at: 2026-12-04T09:57:28.367135515Z
updated_at: 2026-12-04T09:57:28.367135515Z
---
`benchmarks/selftest.sh` is the harnesses' own cheap test: argument refusals, exit codes, and the interrupt reaping (a TERM-ignoring stand-in that names its own pid) over fabricated interpreter stand-ins, a few seconds, no machine lock, no real benchmark. No CI job runs it, and `.github/workflows/ci.yml` is outside the lane that wrote it.

Same leg, the second gap to fold in: the `harness = false` benches (the gungraun pin kernels included) are compiled by clippy but never executed in CI, which is the recorded rot mode of a bench fixture (a pre-flight assert that panics on the first real run months later). A short `cargo bench -- --max-time 4s` smoke on one leg closes it; the gungraun benches additionally need a `gungraun-runner` installed to a private prefix and passed through `GUNGRAUN_RUNNER` at the pinned lib version, which `docs/en/pitfalls/testing-and-perf.md` records.
