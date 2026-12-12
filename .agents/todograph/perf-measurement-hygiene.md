---
id: perf-measurement-hygiene
description: "Measurement holes: no tier-2 baked pin, no Ir pin over any wallclock kernel, tierless bench tables, and no differential leg over a real merged module"
status: open
priority: 3
type: task
tags: [perf, benchmarks]
created_at: 2026-12-08T21:00:18.338566412Z
updated_at: 2026-12-08T21:00:18.338566412Z
---
## Evidence (lane/perf-survey, 2026-12-09, beside the committed gates)

Three measurement holes found while surveying. (a) The gungraun bake asserts tier 1 only: `pin_bake.rs` PINS carries nine synthetic-fixture rows and the tier seam (`crates/ds-pins/src/kernel_vm.rs`, `PIN_BAKE_TIER=2`) is never exercised by a baked row, so a word-1 codegen regression moves no gate; the tier-pair differential pins answers, not speed. (b) No Ir pin covers any wallclock kernel: fib, records, combinators, closures and the rest have no gungraun kernel, so the suite's biggest C-gap kernels are guarded only by the informational wallclock gate whose thresholds sit at 3x the recorded medians. (c) The wallclock README table states the relaxed-slots flavor but no tier flavor, and the CLI cannot arm tier 2 today, so the standing table silently means tier 1 — once the CLI exposure lands, un-tiered tables become wrong by default. (d) The differential harness never exercises a real merged module: every tier-pair fixture is hand-minted, which is exactly why the whole-module std-face refusal (`decoder#json#dec_object` refusing all 179 functions) stayed invisible through word1-calls' five landed remainders — one differential leg over a real kernel module would have caught it.

## Suggested slices

One tier-2 baked pin row (the cheapest covered fixture through `kernel_vm`'s tier door, recorded with `PIN_BAKE_RECORD=1` in its own commit), one real-module tier-pair differential leg over a benchmark kernel's merged module, and a tier-flavor line in the benchmarks README.

## Acceptance

The pin-bake job asserts the tier-2 row; the differential suite carries the real-module leg; the README names the tier each table measures.
