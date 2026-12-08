---
id: pins-unpinned-benches
description: Four of the eight gungraun bench files carry no committed Ir row, so their measured costs have no drift gate
status: open
priority: 3
type: task
tags: [M9, performance]
created_at: 2026-12-04T10:02:49.6436249Z
updated_at: 2026-12-07T03:43:50.671386443Z
---
`crates/ds-pins` carries eight gungraun bench files but the committed `PINS` table pins kernels from four of them (`scalar_loop`, `strcat_temp`, `string_temp`, `loop_claims`). `arena_bypass`, `ref_deref`, `mutation_kernel`, and `reentry_kernel` have measured costs recorded in prose only (the reference read's 3,532 against 9,425 Ir, the collection door's 1.136x mutation tax, the arena bypass's 3.47x), so a codegen change that moves them is caught by no gate — only by re-reading the prose.

Adding them is a measurement, not an edit: each new kernel needs a harness entry naming its gungraun bench, a `drive()`-shaped entry point (the four current kernels' benches expose one; the others drive through fixture builders), and a `PIN_BAKE_RECORD=1` bake on the CI-pinned runner to record the row. The `KERNELS`/`PINS` pairing check now fails loudly the moment a kernel is added without its row, so the edit cannot land half-done.

## Partial finding 2026-12-04 (lane cihygiene)

The rows cannot be produced from the dev host: the committed table is CI-runner-relative (all nine pinned kernels drift +0.45%..+4.51% here while pristine main drifts identically), so a `PIN_BAKE_RECORD=1` run here bakes counts the `pin-bake` leg then measures past its 0.1% band and fails. The edit and the record land together on the runner class, in this order:

1. `crates/ds-pins/benches/{arena_bypass,ref_deref,mutation_kernel,reentry_kernel}.rs` spell their `drive` and fixture builders `pub(crate)` (`arena_bypass::drive` already is): `tests/pin_bake.rs` reaches them through `#[path]` modules, where a private item is invisible.
2. `KERNELS` gains the seven rows the four files' bench ids name: `arena_bypass::arena_bypass::{arena,reference,bypass}` over `drive(arena_module())`, `drive(reference_module())`, `drive(slab_module())`; `ref_deref::ref_deref::{deref,guard}` over `ref_module()` and `slab_module()`; `mutation_kernel::mutation_kernel::mutation` and `reentry_kernel::reentry_kernel::reentry` over their `kernel_module()`.
3. `PIN_BAKE_RECORD=1 cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake` prints one `("<id>", <count>)` per kernel; paste them into `PINS` in the same commit, since `the_pin_table_names_every_kernel_exactly_once` now reds a kernel without a row on every host and every profile.

The prose counts in those four files are `cargo bench` medians, never rows: the bake measures whole-process Callgrind Ir of its own test binary, so a kernel's row has to come from the record mode above.

## Parked 2026-12-07 (lane benchpins, two-environment measurement, author ruling pending)

The lane's harness edits are complete on branch `lane/benchpins` (tmp commit 92628962, unmerged): the four bench files expose `pub(crate)` drive/builders and `tests/pin_bake.rs` names all 16 KERNELS rows. The branch cannot merge: the 7 new kernels have no PINS row, and no reachable environment qualifies to record one — the committed nine-row table was measured under a runner environment that no longer exists (the CI leg floats on `ubuntu-latest`), and both reachable environments sit outside the band against it: the NixOS host -0.8%..-3.9%, the ubuntu:26.04 + rustc 1.100.1 + valgrind 3.26 + nextest 0.9.146 container likewise (scalar_dispatch 4,778,443,575 container / 4,779,045,760 host against the committed 4,971,277,130, -3.87%). The two environments agree with each other to ~0.01-0.5%, so the baseline drifted, not the measurement. Recording locally would fake-green the pairing gate; the merge verdict waits on the author's ruling: re-baseline all 16 rows on a runner-class environment and pin the CI leg to the same fixed image (the floating `ubuntu-latest` guarantees recurrence), or record the 7 rows wherever the nine-row oracle still reproduces. Measured Ir, two rounds each, committed table for cross-check:

| kernel | container | host | vs committed |
|---|---|---|---|
| scalar_loop::scalar_dispatch | 4,778,443,575 | 4,779,045,760 | -3.87% |
| strcat_temp::serving_cats | 7,375,894,113 | 7,376,546,750 | -2.5% |
| strcat_temp::claiming_cats | 14,615,938,376 | 14,701,535,741 | -2.1% |
| string_temp::borrowing_loads | 3,800,930,928 | 3,801,515,684 | -3.1% |
| string_temp::claiming_loads | 17,520,936,481 | 17,861,534,190 | -2.7% |
| loop_claims::reset_held_to_overwrite | 4,180,775,961 | 4,181,434,377 | -3.4% |
| loop_claims::reset_released_at_use | 9,110,926,293 | 9,281,522,982 | -3.3% |
| loop_claims::rebuild_held_to_overwrite | 10,495,932,159 | 10,581,547,189 | -2.6% |
| loop_claims::rebuild_released_at_use | 10,495,932,333 | 10,581,547,590 | -2.6% |
| arena_bypass::arena | 5,190,328,189 | 5,212,853,761 | new |
| arena_bypass::reference | 6,021,915,278 | 6,059,391,140 | new |
| arena_bypass::bypass | 11,022,628,116 | 11,185,074,650 | new |
| ref_deref::deref | 864,838,548 | 877,291,538 | new |
| ref_deref::guard | 1,892,127,482 | 1,917,674,833 | new |
| mutation_kernel::mutation | 616,079,035 | 620,977,027 | new |
| reentry_kernel::reentry | 428,728,326 | 430,850,416 | new |
Parked on the author ruling: both reachable environments sit outside the nine-row oracle's band (the recording environment is gone; CI floats ubuntu-latest), so the 7 new rows can record nowhere honest locally; branch lane/benchpins holds the complete harness edits, unmerged.