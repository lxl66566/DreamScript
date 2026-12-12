---
id: jit-tier2-module-granularity
description: "Tier-2 never fires on real modules: the lowering refusal is module-granular over the merged 179-function std face; make the door per-function"
status: open
priority: 1
type: task
tags: [perf, jit, tier2]
created_at: 2026-12-08T21:00:09.323948564Z
updated_at: 2026-12-08T21:00:09.323948564Z
---
## Measured evidence (lane/perf-survey, 2026-12-09, harness over the `ds run` chain in /tmp/tier-ab, exclusive flock, release checked profile, 7-rep medians)

The merged script module `ds run` builds carries the whole @std face beside the script's own functions: 179-185 functions per wallclock kernel. `ds_jit::lower::lower` answers one module-level `Result`, so one refusing function refuses the module: every kernel module refuses on the std face's `decoder#json#dec_object` (`NoAnswerPath`). With the tier switch armed, a real `ds run` program therefore compiles zero functions today; the realized tier-2 speedup across all 11 wallclock kernels measured 0 within noise (for example loops-arith 853.9 ms tier 1 against 855.4 ms tier 2).

Stripping each module down to the kernel's own reachable functions still refuses 8 of 11 at module level, each naming its face: strings, lists, maps refuse `Unsupported(ARENA_MARK)` (the loop-bracket pair ds-lower inserts at loop heads of ref-carrying bodies), containers and records refuse `UndefSlotRead` (pc 40 slot 56 and pc 93 slot 116), closures and nursery refuse `Unsupported(CLOSURE_NEW)`, combinators main refuses `SlotKind`, fib refuses on its recursion. Only loops-arith and float-loop (pure scalar mains) lower and compile.

## Root cause

The lowering refusal is module-granular while the writer is already per-function: `word1::compile_module` answers a per-function `Option` and each function's refusal is its own `Refused`, and the documented degradation contract is exactly "a refused function stays interpreted, the refusal invisible except as speed". The loader's tier-2 door (`crates/ds-vm/src/loader.rs`, the tier2 branch) calls the module-level lower first, so the coarsest gate owns the outcome.

## Suggested slices

Lower per function: a per-function door beside or replacing the module `Result` (the SSA functions that lower ride the version's lowering, the refusals record their face), then `compile_module` compiles what lowered as it already does. The word1-fiber-route context-word design already keeps pages free of VM state, so no new coupling is needed. The std face then stays interpreted wholesale until its own faces are covered, while kernel and user bodies flip.

## Acceptance

With the switch armed, a loops-arith-shaped script module flips its scalar functions while the std face stays interpreted; the tier-pair differential legs stay green; the switch-off drive stays byte-identical; no committed Ir pin moves (tier 1 untouched); a differential leg over one real kernel module (not a hand-minted fixture) pins the partial-flip behavior.
