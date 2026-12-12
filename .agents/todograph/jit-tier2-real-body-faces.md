---
id: jit-tier2-real-body-faces
description: "Per-face refusals that keep real kernel bodies off tier 2: callable rows, arena brackets, the closure pair, map rows, str rows, and the UndefSlotRead diagnosis"
status: open
priority: 2
type: task
tags: [perf, jit, tier2]
created_at: 2026-12-08T21:00:15.553233231Z
updated_at: 2026-12-08T21:00:15.553233231Z
---
## Measured evidence (lane/perf-survey, 2026-12-09, harness over the `ds run` chain in /tmp/tier-ab; wall ratios from benchmarks/README.md 2026-12-09)

The faces that keep each wallclock kernel out of the tier-2 door, measured per kernel on the stripped (script-functions-only) module after the whole-module std refusal is set aside. Ordered by the kernel's C-baseline gap: combinators 46.1x of C (369 vs 8 ms) — its main refuses `SlotKind` (the callable rows and lambdas; the hosted-drive reentry face word1-calls holds open; 6/7 functions compile beside it). records 43.5x (261 vs 6 ms) — main refuses `UndefSlotRead { pc: 93, slot: 116 }`. closures 26.9x (752 vs 28 ms) and nursery — `Unsupported(CLOSURE_NEW)`. lists 17.2x and strings 10.2x — `Unsupported(ARENA_MARK)` (the loop-bracket pair `ds-lower/src/func.rs` inserts at loop heads over ref-carrying bodies; strings and maps mains refuse at pc 5-6), and strings additionally needs the uncovered str rows (split, index_of, replace, parse_int, char_at, substring — none are in `native_call::ROWS`' 15 or `generic_call::ROWS`' 12 covered rows) and the `.ok/.err` lambdas. maps 7.0x (63 vs 9 ms) — the arena pair again plus the map make/set rows, which no covered row names. fib 103x is its own card.

The `UndefSlotRead` face needs a diagnosis before any coverage work rides it: the gate (`crates/ds-jit/src/lower.rs` def tracking) fires on honest ds-lower output at containers pc 40 slot 56 and records pc 93 slot 116, so either the def tracker misses a writer class (placement or staged-answer words) or tier 1 genuinely reads a never-written slot; the answer decides whether this is a ds-jit modeling fix or a ds-lower bug.

## Suggested slices

In C-gap order: the callable-row hosted-drive reentry (word1-calls' named remainder; combinators), the arena bracket pair as a page-implementable mark/restore over the fiber arena's context face (strings, lists, maps — every real ref-carrying loop), the closure pair (closures, nursery, and every `.ok/.err` lambda), the map make/set rows beside the existing generic-row machinery (maps), and the str row set (strings). The `UndefSlotRead` diagnosis is its own small lane and gates records and containers.

## Acceptance

Per face: tier-pair legs over the named kernel's body shape, the stripped module either lowering or refusing with that face named, and the switch-off drive byte-identical; each covered face names the kernel it unlocks in the landing.
