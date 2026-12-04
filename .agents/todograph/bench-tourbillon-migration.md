---
id: bench-tourbillon-migration
description: The wall-clock bench suite rides tourbillon 0.4; the standing-suite caveats below carry the follow-ups a plain smoke run surfaced
status: done
priority: 2
type: task
tags: [M9, M, plumbing]
created_at: 2026-12-03T00:00:00.000000000Z
updated_at: 2026-12-03T00:00:00.000000000Z
done_at: 2026-12-03T00:00:00.000000000Z
---
Done 2026-12-03: every criterion wall-clock bench (ds-parse parse, ds-check check_perf, ds-mod read, ds-pkg probe, ds-lower lower, ds-vm vm/fork_join/ledger) migrated to tourbillon 0.4; ds-pins stays on gungraun by design (the instruction-count pin tier, not wall-clock). The tourbillon usage per case: parse/check_perf/lower compose `bench_with_setup` so corpus and bundle builds stay untimed (Vm and Analyzed fixtures), vm.rs builds and verifies each tier's Vm before `bench_fn` registration, and the two-arm benches (read, probe) plus fork_join's slice/heavy and ledger's row shapes ride `ab_pair`/`ab_pair_state` — the drift-cancelling interleaved ratio replaces the old pair-of-solo-rows reading, each pair setting the known-cheaper arm as candidate so the expected verdict reads improved.

The migration smoke run surfaced two pre-existing breakages, fixed in the same commit: the ds-mod read fixture wrote span-region pcs past the 10-uop function code (the reader's validation refuses, both harnesses panic identically — fixed to pc % CODE_WORDS), and the ds-lower lower bench still staged conformance/records_lists.ds against a pre-privacy ambient with retired free spellings (fixed by carrying the bench's own free-function mirror of the file; the conformance file itself rides the stdlib's linked member bodies, which no package-free bench fixture can compose, and the e2e span_channel suite pins the same surface).

Caveat, carried from the smoke runs on the standing 32-core host under the shared flock: every microsecond-band pair (ds-mod read, ds-pkg probe, fork_join slice_64, ledger delivered_row) reads `regressed` on single unconfirmed draws at ±0.3-2% effects — the cost-adaptive confirmation classifies them cheap-and-micro and skips the fresh-process redraw — and the ds-mod read pair flipped -0.63% → +6.94% between sessions on placement alone. All four pairs now carry `.confirm_draws(1)`; the fork_join slice pair additionally carries `.layout_copies(4)` because its effect sits near the noise band and even confirmed verdicts moved across rebuilds (a confirmed +0.21% on one build read -2.60% on the next; under the sweep it settles at -0.41% `unchanged`). Both traps are recorded in `docs/en/pitfalls/testing-and-perf.md`. Still unwritten: a CI-gate recipe (`--compare latest --json --quiet` exit-code discipline) and a decision on whether standing-suite runs should pass `--confirm-draws 1` globally instead.
