---
id: opt-reuse-pairing
description: "Full reuse pairing: hand a dying block straight to the allocation that overwrites it, past the size-class pool round trip"
status: open
priority: 3
type: task
tags: [M9, performance, optimization, parked]
created_at: 2026-12-14T22:37:55.553746152Z
updated_at: 2026-12-14T22:37:55.553746152Z
---
## Current state

Parked. The per-fiber heap already threads unique deaths into size-class reuse pools (crates/ds-rt/src/heap.rs: `thread_block` :432, `alloc_store` :206, `rc_dec_count` :320, `rc_dispose` :359, `HeapStats` :118 with its `pooled_blocks` row) and the container builders pool their spans one LIFO bucket per power-of-two class (the containers bimodality fix recorded in pitfalls). Full reuse pairing closes the remaining gap: the overwrite and rebuild shapes where a dec-to-zero and a same-shape fresh allocation are adjacent in the op stream and meet only through the generic freelist, with its depth cap and the glibc mmap-threshold regime.

## Trigger

- A heap-stats probe over a kernel run (`Heap::stats`, crates/ds-rt/src/heap.rs:398) or a pin A/B shows the overwrite/rebuild pair paying alloc plus dispose while a same-shape block dies in the same dispatch window, and the rebuild-vs-reset pin premium stays past 1.5x.

## Baseline

- PINS: loop_claims::rebuild_held_to_overwrite 10,426,650,741 Ir vs reset_held_to_overwrite 3,906,724,777 (2.7x); rebuild_released_at_use 10,426,754,544 vs reset_released_at_use 3,906,743,273.
- Wall 2026-12-13 tier-2 record (pitfalls/testing-and-perf.md): containers 211 ms tier-1 at 1.0x C — the native cons face is near parity; the pairing targets the rebuild-class user code, not the natives.

## Seam

- crates/ds-rt/src/heap.rs::thread_block/alloc_store (the pool row probe and depth cap) plus the lowering's overwrite dec position owned by the dup/drop placement (crates/ds-lower/src/place/flow.rs, the store_over decs). Pairing inside alloc's fast path adds no uop; a paired uop re-keys dsmod.

## Risk and interactions

- memory-arc tombstone contract: a pooled block's count word reads zero; a direct hand-off keeps the tombstone and the diag underflow tripwire honest.
- The uniqueness witness at the destructive doors and the copy-before-write doors must see the same dispose path.
- The pitfalls' minor-faults lesson: read perf-stat beside any wall A/B before attributing to codegen; allocator regime flips both directions.

## Next slice

- Instrument per-kernel HeapStats churn (measurement-only), then an A/B pin on loop_claims::rebuild_*.
