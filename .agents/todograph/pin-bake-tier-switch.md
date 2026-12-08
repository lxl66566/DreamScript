---
id: pin-bake-tier-switch
description: The pin-bake kernels run tier 1 only — no forced-tier selector exists, so a compiled tier publishes instruction counts the CI gate never measures
status: in_progress
priority: 2
type: task
tags: [M8, pin-bake, jit, ci]
assignee: lane-pin-tier
created_at: 2026-12-05T23:20:00Z
updated_at: 2026-12-05T21:58:10.664758985Z
---
H1.5 requires "promotion keeps the CI pin table and the differential harness deterministic, the tier-off switch the pin-bake job's and the forced-tier selector's shared mechanism" (`docs/en/design-decisions.md`:301), and the M8 status row restated it as a landed property until this audit corrected that sentence. Neither half holds: no forced-tier selector exists anywhere (no `DS_TIER` or equivalent reaches `ds-cli` or the pin harness), and every pinned kernel builds its own registry and calls `Vm::new` without `Vm::enable_tier2` (`crates/ds-pins/benches/scalar_loop.rs`:196, `crates/ds-pins/benches/string_temp.rs`:131, `crates/ds-pins/benches/strcat_temp.rs`:163, `crates/ds-pins/benches/loop_claims.rs`:244), so the nine committed Ir pins (`crates/ds-pins/tests/pin_bake.rs`:109-180) measure the interpreted dispatch alone. The differential harness is the switch's only reader (`crates/ds-jit/tests/differential.rs`:2242, 3013, 3621). Consequence: the instruction-count gate cannot see a tier-2 regression, and the ruled determinism contract covers a tier the pins never enter; either the kernels gain the switch or the H1.5 clause records the tier-1-only pin table.

The H1.5 clause recorded it 2026-12-05 (`docs/en/design-decisions.md`:301, the invariants sentence): the differential harness's tier-pair legs are named the tier-off switch's only reader, and the pin table is recorded as measuring the interpreted dispatch alone with no forced-tier selector anywhere. The kernels still run tier 1: wiring the switch into them re-baselines the nine committed Ir pins, so it waits on its own measurement round, not on a docs fix.
