---
id: opt-borrow-inference
description: Infer borrows and moves to delete the count-mandatory dup/dec residual the lowering's dup/drop placement still pays
status: open
priority: 3
type: task
tags: [M9, performance, optimization, parked]
created_at: 2026-12-14T22:37:55.531160835Z
updated_at: 2026-12-14T22:37:55.531160835Z
---
## Current state

Parked. The lowering's dup/drop placement already proves borrow windows for native staged words, interned literals and fn-typed defaulting; the terminal-RCDEC placement audit closed 2026-11-12 with the count-mandatory residual named in memory-arc: native-answer copy-outs, callee-object answers, checked-read hand-outs, loop-carried rollovers, capture copy-ins. Borrow inference deletes the dup/dec pairs inside that residual where a last-use/move proof covers them; a deletion that removes the callee's answer construction and the caller's terminal dec together re-opens only by author ruling over a hot population. Facts: the placement is the func walk's forward pass (crates/ds-lower/src/lib.rs:37), `AffineFacts::last_use`/`is_move` at crates/ds-lower/src/place.rs:290/:301, the owning copy at crates/ds-lower/src/place/staging.rs:23 (`Placement::copied`), frame-exit drops at crates/ds-lower/src/place/flow.rs:289.

## Trigger

- The opcode census (`cargo run -p ds-pins --example opcode_census`, extended with an Rc-word share column) reads above 10% Rc words of the weighted stream on a call- or collection-shaped kernel, or a kernel A/B attributes its C-gap to count ops through callgrind arcs, while the claiming-vs-borrowing pin premium stays past 1.3x.

## Baseline

- PINS (crates/ds-pins/tests/pin_bake.rs): string_temp::claiming_loads 6,651,624,011 Ir vs borrowing_loads 3,791,630,300 Ir (1.75x premium); loop_claims::rebuild_held_to_overwrite 10,426,650,741 vs reset_held_to_overwrite 3,906,724,777 (2.7x).
- Wall 2026-12-09 (benchmarks/README.md): strings 10.2x C, lists 17.2x, records 43.5x.

## Seam

- crates/ds-lower/src/place.rs (`AffineFacts`, `Placement`), place/staging.rs::copied, place/flow.rs exits; the residual populations are memory-arc's audit row. A pure placement change adds no uop, so dsmod bytes and the tier-2 stencils are untouched.

## Risk and interactions

- memory-arc count contract: every count mutation stays in the funnels; the fuzz mirror's structured-stop property trips on adoption-style changes (seed 626 precedent).
- Deleting Rc words widens peek-next fusion adjacency (an intervening RC word fails the pair match) — opt-fusion-upgrades reads the same census; land borrow inference first, then re-run the census.
- The inlining-flip risk applies: kernel A/B with whole-process callgrind before and after, never a local attribution alone.

## Next slice

- The census's Rc-word share column first; then one population's A/B pin — the callee-object answer copy-out is the likeliest first cut.
