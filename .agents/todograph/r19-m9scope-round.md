---
id: r19-m9scope-round
description: "M9 hardening scoping: turn the milestone into concrete slices"
status: done
priority: 1
type: task
tags: [M9, planning]
assignee: r19m9scope
created_at: 2026-12-14T22:06:54.799241732Z
updated_at: 2026-12-14T22:07:59.291759889Z
done_at: 2026-12-14T22:07:59.291759889Z
---
Scoping round r19-m9scope, 2026-12-15, machine-made, against main 73a7db7e1. Turns the M9 milestone row ("not started; early legs landed") into the slice graph above. No src or docs/en body touched; the slices are for later lanes.

## Landed early legs (the M9 hardening faces that already have output)

- Instruction-count gate: live — the pin-bake CI job asserts the committed gungraun Ir table (Linux-recorded under the pinned 1.100.1 toolchain after pin-bake-table-host-drift; nine kernels, bands per pin-strcat-run-jitter; all eight bench files carry rows after pins-unpinned-benches; skip semantics from bench-pin-gate-skip; bounded harness and slow-timeout from bench-pin-bake-parallel). The forced-tier selector PIN_BAKE_TIER landed (pin-bake-tier-switch); the tier-2 published table waits on the M8 word-1/entry-seam faces.
- Wall-clock gate: landed informational (the wallclock CI job, ci.yml 237-259); the tightening chain is fully recorded on bench-wallclock-gate (bench-pin-bake-runner-wall's CI-runner-class wall record, then ten green runs fix the noise band, then thresholds tighten and breaches fail). No new card; the chain stands.
- Fuzz standing net: fifteen targets build with per-target 120s classes (fuzz-target-health), the mirror matrix cranks FUZZ_RUNS in fuzz.yml, shared legs keep targets and mirrors from drifting, corpus generators carry balance census asserts (gen_dsmod_seeds, gen_lower_seeds), dictionaries maintained, the unreachable surfaces landed their legs (fuzz-unreached-surfaces, rtaudit-dsi-fuzz-gap, rtaudit-chunked-fuzz-seam, dsiaudit-dsi-serve-fuzz-leg, lsp-frame-garbage-buffer, rev-fuzz-legs).
- Docs machinery: reference/errors regenerate from the registry with the reviewed diff step (131), the tutorial fence gate runs the sampled faces (tutorial-fence-gate), errors entries link tutorial sections (meta-tag-sweep-errors-links), the conformance-coverage matrix audits the corpus's face coverage (r18conf), docs-status-split keeps status readable.
- Release/publish: crates.io ruled out with the installer-crate escape hatch (crates-publish-policy), release.yml ships eight triples behind the cross-triple dry-run gate (release-dry-run), the musl/zigcc stencil failure fixed (release-zigcc-stencil), v0.4.0 tagged; the shipped build's relaxed-slots split decided.
- Platform degradation: cross-build faces covered by the release cards; the ds-jit build.rs polarity fix (verified host fails, cross-build degrades loudly) is carded and in progress (stencil-extract-assert-polarity) — no separate M9 card.
- CI/test infra: ci-macos, ci-main-green, clippy-stable-roll, gate-lsp-repl-parity, nextest-override-name-rot, corpus-real-programs, bench-selftest-ci, the miri lane.

## New slices this round filed

- m9-semver-10-policy (p1): the policy A3's "semver from 1.0 on" switch needs, plus the 1.0 bump checklist; author ruling on the proposal.
- m9-fuzz-campaign-shrink (p1, deps stencil-extract-assert-polarity): the campaigns themselves and the shrink-to-seed discipline; campaign flags follow the polarity ruling.
- m9-fuzz-corpus-balance (p2): the fifteen-target census and the byte-corpus minimums for the eight bare targets.
- m9-library-panic-audit (p2): the panic-site census over the library crates, three-class disposition.
- m9-docs-pass (p2): tutorial read-through as the explainability-budget proof, reference coverage census, errors sanity.
- m9-deferred-additive-triage (p2): corpus-demand measurement and a ratifiable ruling per backlog item.
- m9-optimization-queue (p2): the post-1.0 optimization items as triggered parked cards with baselines and seams.

## Suggested execution order and why

1. m9-semver-10-policy first: it is the milestone's defining artifact and its proposal needs author lead time; everything post-1.0 keys off it.
2. m9-fuzz-corpus-balance next: static and cheap, and its seeds are what the campaigns start from.
3. m9-library-panic-audit in parallel with 2: independent surface; its input-reachable conversions want to land before the campaigns burn wall on known classes.
4. m9-fuzz-campaign-shrink after stencil-extract-assert-polarity resolves: its build flags and tier-2 reach follow that ruling.
5. m9-deferred-additive-triage: evidence gathering can start any time, but its admissions would re-open tutorial sections, so it should rule before the docs pass reads the tutorial.
6. m9-docs-pass after 5's rulings: the pass proves the budget against the surface that will actually ship.
7. m9-optimization-queue last: its trigger fields read the same measurements the campaigns and audits produce, and admissions from 5 may add queue items.

The wall-clock tightening stays on its recorded chain (bench-pin-bake-runner-wall, then the ten green runs on bench-wallclock-gate); nextest-miri-runner-wall is the same measurement family, no M9 card.

## Not M9 (boundary against scope creep; triggers, never schedule dates)

- Tier 3 (Cranelift) and the wasm runner: owned by the M8 compiled-tier chain first — word1-calls, jit-tier2-real-body-faces, tier2-entry-osr-plan close before any tier-3 measurement is meaningful; card 29 holds the web provider's wait. This round files no tier-3 card.
- Web playground and the cross-language example suite: trigger is the wasm runner's existence; same chain, no near-term card.
- Debugger and profiler front-ends: 99-debugger-half (parked tooling side chain) and 165 (frozen until the main workload stands) own them.
- Major non-micro performance rounds: the M8 named faces own the next wall movements; M9's contribution is the gates that will measure them, already live or chained.
- IO scheduler residuals (kqueue/IOCP, card 79): the release gate is satisfied by v0.3.0; stays parked.
- crates.io publishing: ruled out by crates-publish-policy; only a measured distribution demand opens the installer-crate escape hatch.
- Completing M8's tier-2 flips (the remaining unflipped mains and named faces): M8 scope; the M9 gates measure it, they do not implement it.
