---
id: ci-fuzz-mirrors-unwired
description: Six FUZZ_RUNS nextest mirrors run only at their default caps; cranking them is a CI-cost ruling
status: done
priority: 2
type: task
tags: [ci, fuzz]
assignee: lane-gate-wiring
created_at: 2026-12-04T07:38:13.781790572Z
updated_at: 2026-12-05T22:07:02.765540623Z
done_at: 2026-12-05T22:07:02.765540623Z
---
The fuzz workflow's matrix runs six seeded mirrors at the raised `FUZZ_RUNS`. Six further nextest mirrors read the same knob but run only inside the workspace test job at their own default caps: `crates/ds-parse/tests/fuzz_parse.rs` (240), `crates/ds-vm/tests/fuzz_vm.rs` (2000), `crates/ds-vm/tests/fuzz_vm_fibers.rs` (2000), `crates/ds-lower/tests/fuzz_exec_gen.rs` (300), `crates/ds-diag/tests/render_fuzz.rs` (240), and `crates/ds-query/tests/invariants.rs` (100).

Each one's own doc says a CI fuzz job can crank it, so the gap is cost, not intent: the workflow's shared `FUZZ_RUNS=50000` on the two 2000-default legs (VM execution and fibers) is a CI-minutes decision no lane can make. Options: per-leg `env` overrides at a bounded count, or a separate workflow for the heavy legs. The matrix already accepts one entry per leg, so wiring is one line each once the counts are ruled.
