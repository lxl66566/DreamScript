---
id: pins-unpinned-benches
description: Four of the eight gungraun bench files carry no committed Ir row, so their measured costs have no drift gate
status: in_progress
priority: 3
type: task
tags: [M9, performance]
assignee: lane-benchpins
created_at: 2026-12-04T10:02:49.6436249Z
updated_at: 2026-12-06T21:27:16.552952329Z
---
`crates/ds-pins` carries eight gungraun bench files but the committed `PINS` table pins kernels from four of them (`scalar_loop`, `strcat_temp`, `string_temp`, `loop_claims`). `arena_bypass`, `ref_deref`, `mutation_kernel`, and `reentry_kernel` have measured costs recorded in prose only (the reference read's 3,532 against 9,425 Ir, the collection door's 1.136x mutation tax, the arena bypass's 3.47x), so a codegen change that moves them is caught by no gate — only by re-reading the prose.

Adding them is a measurement, not an edit: each new kernel needs a harness entry naming its gungraun bench, a `drive()`-shaped entry point (the four current kernels' benches expose one; the others drive through fixture builders), and a `PIN_BAKE_RECORD=1` bake on the CI-pinned runner to record the row. The `KERNELS`/`PINS` pairing check now fails loudly the moment a kernel is added without its row, so the edit cannot land half-done.

## Partial finding 2026-12-04 (lane cihygiene)

The rows cannot be produced from the dev host: the committed table is CI-runner-relative (all nine pinned kernels drift +0.45%..+4.51% here while pristine main drifts identically), so a `PIN_BAKE_RECORD=1` run here bakes counts the `pin-bake` leg then measures past its 0.1% band and fails. The edit and the record land together on the runner class, in this order:

1. `crates/ds-pins/benches/{arena_bypass,ref_deref,mutation_kernel,reentry_kernel}.rs` spell their `drive` and fixture builders `pub(crate)` (`arena_bypass::drive` already is): `tests/pin_bake.rs` reaches them through `#[path]` modules, where a private item is invisible.
2. `KERNELS` gains the seven rows the four files' bench ids name: `arena_bypass::arena_bypass::{arena,reference,bypass}` over `drive(arena_module())`, `drive(reference_module())`, `drive(slab_module())`; `ref_deref::ref_deref::{deref,guard}` over `ref_module()` and `slab_module()`; `mutation_kernel::mutation_kernel::mutation` and `reentry_kernel::reentry_kernel::reentry` over their `kernel_module()`.
3. `PIN_BAKE_RECORD=1 cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake` prints one `("<id>", <count>)` per kernel; paste them into `PINS` in the same commit, since `the_pin_table_names_every_kernel_exactly_once` now reds a kernel without a row on every host and every profile.

The prose counts in those four files are `cargo bench` medians, never rows: the bake measures whole-process Callgrind Ir of its own test binary, so a kernel's row has to come from the record mode above.
