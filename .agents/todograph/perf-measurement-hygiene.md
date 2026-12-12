---
id: perf-measurement-hygiene
description: "Measurement holes: no tier-2 baked pin, no Ir pin over any wallclock kernel, tierless bench tables, and no differential leg over a real merged module"
status: done
priority: 3
type: task
tags: [perf, benchmarks]
assignee: lane-meashyg
created_at: 2026-12-08T21:00:18.338566412Z
updated_at: 2026-12-08T21:50:21.755698225Z
done_at: 2026-12-08T21:50:21.755698225Z
---
## Closure (lane-meashyg, 2026-12-09, lane/meas-hygiene)

All four holes closed. Commits: 9d2062dd (d), 29866626 (b), 64dc8804 (a), 93688f85 (c).

(d) closed: a real-module differential leg over benchmarks/kernels/fib.ds through the real ds run chain, installed through the dsmod door in both tier states (crates/ds-pins/tests/real_module_diff.rs, on the new shared kernel_chain helper — the pins host already carries the front-end graph and ds-jit's test graph stays front-end-free). The leg asserts word-for-word answer equality over a fib matrix, identical main answers, identical captured bytes against the committed golden, and equal leftover liveness. Route taken: the degraded-identity version, by evidence — the tier-2 install answers no lowering today (main's println is a platform-face pool callee the SSA build refuses; one refused pool entry degrades the whole module), and both functions refuse the word-1 writer on their own merits (fib's plain-call cycle, main's uncovered row), so every assertion holds unchanged when the per-function fallback lands; no TODO required.

(b) closed: the three biggest-C-gap kernels carry bake-asserted Ir rows over their real sources — fib 16,152,472,466, combinators 6,504,824,218, records 4,881,735,883 (the 103x/46x/44x rows of the cross-language table, previously guarded only by the informational wallclock gate at 3x medians). Combinators and records ride the measured 2.2% string-heavy band class, fib the shared band.

(a) closed, with a design correction the survey's slice missed: the root frame a run drives always interprets (push_entry_frame never consults the compiled entry), so the surveyed "existing fixture through the tier door" row would have measured the interpreted shape twice and gated nothing. The row's fixture is the seam's own shape — scalar_loop's Lehmer loop in a called leaf, entered through an interpreted root's plain call site (kernel_vm::seam_fixture through the dsmod door behind PIN_BAKE_TIER=2) — pinning the compiled dispatch at 736,525,263 Ir against the interpreted tier's 4,778,952,397 (~6.5x fewer). The bake asserts the compiled page engages (a tier-2 child at or above the interpreted count fails), skips off the stencil target with a note, refuses there in the required leg, and a unit pin covers the leaf's flip and both tiers' answers.

(c) closed: wallclock.sh's header, the README flavor paragraph, and the standing table's dateline name tier 1 and the missing CLI exposure.

Measurement discipline: five valgrind passes on the dev host — three aborted early (two child panics the new drives' asserts caught: main answers a completion word rather than nothing, and the print's string stays live past the drive with the collector off, so the string kernels carry no clean-store assert; one record pass swallowed by libtest output capture, hence --nocapture), then the recorded pass and one assert pass. Residual: on this host (valgrind 3.27.1 against the table's recorded 3.26) the pre-existing loop_claims::reset_held_to_overwrite row answers -0.84% against its 0.8% shared band — a host-release spread on a band question that predates this card; nobody re-banded the row here, and the CI gate's own environment stays authoritative.