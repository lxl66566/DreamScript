---
id: bench-selftest-ci
description: Wire benchmarks/selftest.sh and a short harness=false bench smoke into CI
status: done
priority: 3
type: task
tags: [M9, performance, plumbing]
created_at: 2026-12-04T09:57:28.367135515Z
updated_at: 2026-12-04T10:17:53.19125291Z
done_at: 2026-12-04T10:17:52.069355681Z
---
`benchmarks/selftest.sh` is the harnesses' own cheap test: argument refusals, exit codes, and the interrupt reaping (a TERM-ignoring stand-in that names its own pid) over fabricated interpreter stand-ins, a few seconds, no machine lock, no real benchmark. No CI job runs it, and `.github/workflows/ci.yml` is outside the lane that wrote it.

Same leg, the second gap to fold in: the `harness = false` benches (the gungraun pin kernels included) are compiled by clippy but never executed in CI, which is the recorded rot mode of a bench fixture (a pre-flight assert that panics on the first real run months later). A short `cargo bench -- --max-time 4s` smoke on one leg closes it; the gungraun benches additionally need a `gungraun-runner` installed to a private prefix and passed through `GUNGRAUN_RUNNER` at the pinned lib version, which `docs/en/pitfalls/testing-and-perf.md` records.

## Closed 2026-12-04 (lane docsresidual)

A `bench-smoke` job in `.github/workflows/ci.yml` (ubuntu-latest, 20-minute bound) runs `sh benchmarks/selftest.sh` and one harness-free bench leg under a suite cap:

```
- run: sh benchmarks/selftest.sh
- run: cargo bench -p ds-mod --bench read -- --max-suite-time 30s --no-fail-on-regressed
```

The leg measures `ds-mod`'s reader: its fixture is one of the two recorded rot cases, it builds from a light crate, and tourbillon registers the fixture (building the module and running its pre-flight asserts) before any measurement, so a fixture staging a moved surface fails the leg even when the cap trims the rows. `--no-fail-on-regressed` because an A/B verdict on a shared runner is placement luck, not a regression; without it the noise band would fail the leg. The gungraun pin kernels stay out of this leg: they need the pinned runner at `GUNGRAUN_RUNNER`, and `pin-bake` already builds and runs their bake under `PIN_BAKE_REQUIRE=1`.

Local evidence on the dev host, cold bench-profile target: 13.9s wall, both rows and the pair measured, exit 0. `sh benchmarks/selftest.sh` green in 36s (its interrupt cases wait out each harness's TERM grace). The workflow parses (serde_yaml over all three files) with `bench-smoke` carrying its five steps.

Landed at 66a73c2d.
