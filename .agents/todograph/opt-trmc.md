---
id: opt-trmc
description: "TRMC: hoist the ctor mint that blocks CALLT and pass the accumulator, so constructor-building recursion tails"
status: open
priority: 3
type: task
tags: [M9, performance, optimization, parked]
created_at: 2026-12-14T22:37:55.57595455Z
updated_at: 2026-12-14T22:37:55.57595455Z
---
## Current state

Parked. Tail positions lower to CALLT (crates/ds-lower/src/lib.rs:32) through crates/ds-lower/src/func/tail.rs::is_tail_callee (:34) and `tail` (:118); a minted case ctor in tail position is a plain value today (the is_tail_callee doc: a minted case constructor "never transfers control, so tail position lowers it as a plain value"), so `return case_cons(h, f(t))` pays CALLS plus frame growth per level. A deinit-carrying union value at a tail-call position stays refused (the 76-x residual).

## Trigger

- A lowering census over benchmarks/kernels, examples and conformance (the opcode_census pattern, a new ds-pins example) names tail positions blocked by a ctor mint at a rate worth a pass, and a recursive-build kernel or real corpus program pays the per-level frame cost. No committed count today; the census is the first slice and no pass starts without it.

## Baseline

- No direct baseline; measure first when triggered. Anchors: PINS wallclock_kernels::fib 16,909,506,947 Ir (103x C, pure call overhead, no cons) and containers 211 ms tier-1 at 1.0x C (native cons ladder, not user recursion). A recursive-build kernel enters benchmarks/kernels before the pass prices against it.

## Seam

- crates/ds-lower/src/func/tail.rs::tail and emit_return (:272) beside the ctor refusal arm of is_tail_callee; the CALLT staged-word contract (crates/ds-lower/src/place/staging.rs:417, staged words ride the CALLT with their counts); the frame-reuse slide (crates/ds-lower/src/func.rs:307).

## Risk and interactions

- The accumulator rewrite reorders the dup/drop placement the affine walk reads — sequence with opt-borrow-inference deliberately, one after the other, not interleaved.
- The guarded-union CALLT refusal (a deinit-carrying member at a tail position) must survive the rewrite unchanged.
- Tier-2 writer contract: the transformed body stays inside the stencil vocabulary or its page refuses (the Refused::Callee class); BL-6's "TCO is a pointer shuffle" holds only if the accumulator rides the existing slide.

## Next slice

- The census example in ds-pins; only a named kernel or corpus program at a measured cost starts the pass.
