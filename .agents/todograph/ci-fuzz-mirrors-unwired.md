---
id: ci-fuzz-mirrors-unwired
description: Six FUZZ_RUNS nextest mirrors run only at their default caps; cranking them is a CI-cost ruling
status: done
priority: 2
type: task
tags: [ci, fuzz]
created_at: 2026-12-04T07:38:13.781790572Z
updated_at: 2026-12-05T22:06:58.337599866Z
done_at: 2026-12-05T22:06:58.337599866Z
---
The fuzz workflow's matrix runs six seeded mirrors at the raised `FUZZ_RUNS`. Six further nextest mirrors read the same knob but run only inside the workspace test job at their own default caps: `crates/ds-parse/tests/fuzz_parse.rs` (240), `crates/ds-vm/tests/fuzz_vm.rs` (2000), `crates/ds-vm/tests/fuzz_vm_fibers.rs` (2000), `crates/ds-lower/tests/fuzz_exec_gen.rs` (300), `crates/ds-diag/tests/render_fuzz.rs` (240), and `crates/ds-query/tests/invariants.rs` (100).

Each one's own doc says a CI fuzz job can crank it, so the gap is cost, not intent: the workflow's shared `FUZZ_RUNS` on the two 2000-default legs (VM execution and fibers) is a CI-minutes decision no lane can make. Options: per-leg `env` overrides at a bounded count, or a separate workflow for the heavy legs. The matrix already accepts one entry per leg, so wiring is one line each once the counts are ruled.

Ruling (machine, 2026-12-06): the workflow is dispatch-only, so CI-minutes pressure is low; wire all six mirrors into the matrix with per-leg overrides. `fuzz_parse` and `render_fuzz` ride the campaign count 50000 as ruled; `fuzz_vm` and `fuzz_vm_fibers` take the ruled 20000, a 10x raise over their 2000 default, pinned per leg so a future shared-knob raise keeps them bounded. Two ruled numbers were infeasible on the leg's own landed bounds and moved to the count each leg admits: `invariants` runs 1000 (the knob is iterations per seed over four seeds, 50000 answers 72 class minutes against the default 120s kill, 1000 answers 86.5s), and `fuzz_exec_gen` runs 390 (its parser refuses a count above the landed 390-program budget, so the campaign count would red the leg at its own refusal).
Landed facts the ruling's text predates: the shared knob is 20000, not this card's 50000 (7c5b1a51 lowered it to name the ceiling several mirrors pin with `.min(20_000)`), so riding the shared knob is what the existing legs do and the two byte-noise legs exceed it through their per-leg values.
Walls measured 2026-12-06 under `flock -x` on the 32-core host, class wall = 2.5x: parse 32.1us/case (50000 = 1.6s here, 4.0s class), render 4.2us/case (50000 = 0.2s), vm and vm_fibers 185us/case (20000 = 3.7s here, 9.3s class), invariants 34.6s at its landed 1000, exec_gen's 390 priced by its wide bound (99.5s class). The step turns each leg's `fuzz_runs` into its per-leg `FUZZ_RUNS` through `${{ matrix.fuzz_runs || env.FUZZ_RUNS }}`, so the nine shared legs keep riding the workflow env unchanged.
