---
id: h4-zero-pause-guarantee
description: H4 still promises zero pauses while the synchronous cycle collector pass landed 2026-11-30; decide the guarantee wording and scope
status: done
priority: 2
type: decision
tags: [docs, memory, design]
created_at: 2026-12-04T08:10:11.675762785Z
updated_at: 2026-12-04T21:04:15.731978789Z
done_at: 2026-12-04T21:04:15.731978789Z
---
## Current state

`docs/en/design-decisions.md` H4 promises "zero pauses" and the tutorial's runtime paragraph inherited the claim, but the cycle collector landed 2026-11-30 (card `rev-b6-impl`, `crates/ds-vm/src/object/rc.rs` `collect_cycles_pass`, `docs/en/status.md` M4): a store buffers nonzero-dec candidates and runs a shadow-count trial deletion synchronously in the allocating fiber at the 8192-allocation cadence or the 1024-candidate pressure. That pass is a pause the mutator observes, so H4's promise and the landed pass disagree. This audit recorded the landed collector in H4 and removed the tutorial's absolute claim; the guarantee itself stays unruled.

## Options

1. Scope "zero pauses" to execution outside the collector pass, and restate the collector as a bounded pause.
2. Keep "zero pauses" as a steady-state claim and define the amortization bound the pass keeps.
3. Make the pass incremental or move it off the allocating fiber, as a memory design round.

## Pin

Whichever lands, H4 and the tutorial's runtime paragraph carry the same sentence, and the pin harnesses' `Vm::set_cycle_collection` opt-out stays the determinism witness.

Ruling direction (2026-12-05, the author in person): option 3 is the preferred endgame — an incremental or off-fiber collector pass — but not locked. The next step is a feasibility exploration, not a wording change: can the pass be sliced in-fiber at bounded per-tick work, and what does the walkable path buy (guarantee wording, tail latency for the games/simulation workload). Constraint to weigh in the exploration: moving the pass off the allocating fiber collides with C4's thread-confined non-atomic RC unless the counts funnel (the cross-thread ownership funnel 164-1 rejected), so the realistic shape is in-fiber incremental slicing with carried mark state. Decide the H4 sentence only after the exploration answers.## Investigated (2026-12-05, lane-r1-sweep)

**Ground truth.** The trigger is one loaded word in `alloc` (crates/ds-vm/src/object/rc.rs:286-296): `cycle_gate` counts allocations, and at `SCAN_ALLOCATIONS` = 8192 (crates/ds-vm/src/object/scratch.rs:119) or candidates > `MAX_CANDIDATES` = 1024 (scratch.rs:123) the pass runs inline in the allocating fiber when candidates are buffered. The pass (rc.rs:720 `collect_cycles_pass`) is four phases over reusable scratch (`CycleScratch`, scratch.rs:111; state taken and returned at rc.rs:722-723, 764, 807-809): closed-set build, one shadow subtraction per internal edge, alive-closure wave, free cascade (the same bounded-stack `run_cascade` an ordinary dec uses). Per-object candidate marks already persist across allocations (`is_candidate`/`clear_candidate`); the determinism witness is `Vm::set_cycle_collection` (crates/ds-vm/src/vm.rs:1138). This reading is the static half of the feasibility exploration the 2026-12-05 ruling direction asked for.

**Feasibility evidence.** The phases iterate explicit work lists, so in-fiber bounded per-tick slicing is mechanically reachable without touching the alloc fast path. The binding constraint is trial atomicity: the trial's validity rests on "real counts never moved" (rc.rs:707-719 doc, hence no restore phase), so a dec landing on an in-trial member between slices invalidates the shadow seeding. The two honest policies are a mark check in the dec fast path (a cost on every dec, the hot path) or restart-on-interference (a dec on a marked member re-seeds the trial; cost bounded by candidate pressure). Off-fiber movement collides with C4's thread-confined non-atomic counts, as the card already records.

**Recommendation.** Land the option-1 wording now — zero pauses outside the collector pass, the pass bounded by the 8192/1024 cadence — because that sentence is exactly what the code guarantees today, and run the design round on the in-fiber incremental shape with restart-on-interference as the first policy to measure, since it keeps the dec fast path at zero added words. Cost: one sentence each in docs/en/design-decisions.md (H4) and the tutorial's runtime paragraph; the slicing round itself touches crates/ds-vm/src/object/rc.rs plus scratch.rs only.

## Ruled (2026-12-05, machine, coordinator)

The guarantee wording lands: zero pauses outside the collector pass, the pass bounded by the 8192-allocation / 1024-pressure cadence, recorded in memory-arc.md beside the C1 neighbor text. The in-fiber incremental slicing design round opens as its own card; the first trial atomicity policy to measure is restart-on-interference against the dec-hot-path mark check. Off-fiber stays blocked by C4.