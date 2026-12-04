---
id: h4-zero-pause-guarantee
description: H4 still promises zero pauses while the synchronous cycle collector pass landed 2026-11-30; decide the guarantee wording and scope
status: open
priority: 2
type: decision
tags: [docs, memory, design]
created_at: 2026-12-04T08:10:11.675762785Z
updated_at: 2026-12-04T17:24:14.222778958Z
---
## Current state

`docs/en/design-decisions.md` H4 promises "zero pauses" and the tutorial's runtime paragraph inherited the claim, but the cycle collector landed 2026-11-30 (card `rev-b6-impl`, `crates/ds-vm/src/object/rc.rs` `collect_cycles_pass`, `docs/en/status.md` M4): a store buffers nonzero-dec candidates and runs a shadow-count trial deletion synchronously in the allocating fiber at the 8192-allocation cadence or the 1024-candidate pressure. That pass is a pause the mutator observes, so H4's promise and the landed pass disagree. This audit recorded the landed collector in H4 and removed the tutorial's absolute claim; the guarantee itself stays unruled.

## Options

1. Scope "zero pauses" to execution outside the collector pass, and restate the collector as a bounded pause.
2. Keep "zero pauses" as a steady-state claim and define the amortization bound the pass keeps.
3. Make the pass incremental or move it off the allocating fiber, as a memory design round.

## Pin

Whichever lands, H4 and the tutorial's runtime paragraph carry the same sentence, and the pin harnesses' `Vm::set_cycle_collection` opt-out stays the determinism witness.

Ruling direction (2026-12-05, the author in person): option 3 is the preferred endgame — an incremental or off-fiber collector pass — but not locked. The next step is a feasibility exploration, not a wording change: can the pass be sliced in-fiber at bounded per-tick work, and what does the walkable path buy (guarantee wording, tail latency for the games/simulation workload). Constraint to weigh in the exploration: moving the pass off the allocating fiber collides with C4's thread-confined non-atomic RC unless the counts funnel (the cross-thread ownership funnel 164-1 rejected), so the realistic shape is in-fiber incremental slicing with carried mark state. Decide the H4 sentence only after the exploration answers.