---
id: pins-unpinned-benches
description: Four of the eight gungraun bench files carry no committed Ir row, so their measured costs have no drift gate
status: open
priority: 3
type: task
tags: [M9, performance]
created_at: 2026-12-04T10:02:49.6436249Z
updated_at: 2026-12-04T10:02:49.6436249Z
---
`crates/ds-pins` carries eight gungraun bench files but the committed `PINS` table pins kernels from four of them (`scalar_loop`, `strcat_temp`, `string_temp`, `loop_claims`). `arena_bypass`, `ref_deref`, `mutation_kernel`, and `reentry_kernel` have measured costs recorded in prose only (the reference read's 3,532 against 9,425 Ir, the collection door's 1.136x mutation tax, the arena bypass's 3.47x), so a codegen change that moves them is caught by no gate — only by re-reading the prose.

Adding them is a measurement, not an edit: each new kernel needs a harness entry naming its gungraun bench, a `drive()`-shaped entry point (the four current kernels' benches expose one; the others drive through fixture builders), and a `PIN_BAKE_RECORD=1` bake on the CI-pinned runner to record the row. The `KERNELS`/`PINS` pairing check now fails loudly the moment a kernel is added without its row, so the edit cannot land half-done.
