---
id: opt-fusion-upgrades
description: "Fusion upgrades: grow the peek-next pair family from refreshed census data and rule the BL-4 assembler-composed form"
status: open
priority: 3
type: task
tags: [M9, performance, optimization, parked]
created_at: 2026-12-14T22:37:59.527952661Z
updated_at: 2026-12-14T22:37:59.527952661Z
---
## Current state

Parked. The peek-next family landed in the tier-1 dispatch with a byte-identical uop stream: `fused_i64_arith`, `fused_f64_arith`, `fused_jmpif_not` (crates/ds-vm/src/vm/value.rs:811/:846/:873, called at crates/ds-vm/src/vm/execute.rs:783/:908/:1178) — one dispatch for two uops, census-measured pairs only. BL-4 ("the assembler composes fusions from measured opcode frequencies") is unlanded, and the load-op fusion's wall A/B stayed inside noise while the census read about 14% of the stream's dispatch instances fusing.

## Trigger

- A refreshed census (new kernels, or post-opt-borrow-inference adjacency) names a new pair or triple above 5% weighted coverage of a kernel's stream while that kernel's C-gap stays past the 3-10x band; the member-tier fused-loop route re-opens only per the recorded finding (4,504 Ir vs 1,003 Ir per element) after a dispatch-cost drop.

## Baseline

- Committed in pitfalls/testing-and-perf.md: about 14% of the stream's dispatch instances fuse (load-op), wall inside the noise band. Census tool crates/ds-pins/examples/opcode_census.rs (TOP_PAIRS weighted coverage). Wall 2026-12-09: loops-arith 10.6x C, float-loop 22.8x, closures 26.9x.

## Seam

- crates/ds-vm/src/vm/value.rs fused_* beside the dispatch arms in execute.rs; the census's TOP_PAIRS ranking. A stream-changing superinstruction moves the composition into the assembler (ds-mod assembly or ds-lower finalize) and re-keys dsmod.

## Risk and interactions

- The family's three invariants are the per-pair contract: trap attribution to the fused pc, the adjacency rule (an intervening RC word fails the match), the end-of-code peek.
- A stream-changing form breaks byte-identical dsmod and re-runs the corpus sweep (the v7 bump class); tier-2 stencils are per-uop (BL-5), so a fused opcode needs its own stencil or the page refuses.
- A census bounds dispatch elimination and never promises wall (the recorded lesson); BL-3's dispatch arm must not lose inlining to new arms (the Value-widening pitfall).

## Next slice

- Re-run the census after the kernel or placement changes that touch adjacency; rank, then one pair per A/B pin.
