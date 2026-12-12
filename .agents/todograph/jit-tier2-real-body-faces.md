---
id: jit-tier2-real-body-faces
description: "Per-face refusals that keep real kernel bodies off tier 2: callable rows, arena brackets, the closure pair, map rows, str rows, and the UndefSlotRead diagnosis"
status: open
priority: 2
type: task
tags: [perf, jit, tier2]
created_at: 2026-12-08T21:00:15.553233231Z
updated_at: 2026-12-08T21:59:35.501406615Z
---
## Measured evidence (lane/perf-survey, 2026-12-09, harness over the `ds run` chain in /tmp/tier-ab; wall ratios from benchmarks/README.md 2026-12-09)

The faces that keep each wallclock kernel out of the tier-2 door, measured per kernel on the stripped (script-functions-only) module after the whole-module std refusal is set aside. Ordered by the kernel's C-baseline gap: combinators 46.1x of C (369 vs 8 ms), records 43.5x (261 vs 6 ms), closures 26.9x (752 vs 28 ms) and nursery, lists 17.2x and strings 10.2x (the loop-bracket pair `ds-lower/src/func/finalize.rs` inserts at loop heads over ref-carrying bodies; strings additionally needs the uncovered str rows — split, index_of, replace, parse_int, char_at, substring — and the `.ok/.err` lambdas), maps 7.0x (63 vs 9 ms; the arena pair again plus the map make/set rows), fib 103x is its own card.

## Diagnosis: the UndefSlotRead face (lane-t2faces, 2026-12-09, machine-made, landed in 1a9c82cb)

The gate was a ds-jit modeling gap, not a ds-lower bug. The def tracker versioned the outgoing-argument area per block only: block parameters covered the body slots, every edge dropped the overlay versions, and a block rejoined after a branch read its call's answer span as undefined. Tier 1 reads a defined frame word there — records' `Callg` at pc 83 dominates the join whose block 92 reads the answer payload at pc 93 slot 116 (overlay, body_len 115), containers' call at pc 33 dominates block 39's read of slot 56 — so tier 1 never read garbage and the lowerer's output was honest. The fix: block parameters now cover every frame slot (body and overlay alike), and the overlay ones bind into the walk only where a new must-def dataflow (crates/ds-jit/src/defs.rs, forward intersection over the body's own blocks, call widths resolved through the same pool and tables the walk uses) vouches a write on every path; elsewhere the read refuses at its own pc and edges transfer the anchor word no admitted read observes. Landing facts: the records, containers, and combinators kernels now lower whole; the full ds-jit + ds-vm + ds-lower suite runs 2050 green; the differential pins the checked payload re-spanned across a branch (hit arm, miss arm, the join refolding the payload both arms leave) with the compiled page flipping and answering identically; coverage pins the admitted shape beside the one-sided refusal at its own pc.

## What rides the face next (lane-t2faces, 2026-12-09, machine-made, measured on the stripped modules after the fix)

The lowering face is closed; each main's door now names its word1 face: records 0/1 — `Refused::Instruction` (an uncovered row or form; the str/checked rows ride behind this), containers 1/2 — `Refused::Callee` (main names a callee whose own page refused), combinators 6/7 — `Refused::SlotKind` (the callable rows, word1-calls' named remainder). Tier-pair drives over the real records, containers, and combinators bodies answer equal digests (both sides run interpreted where main's page refuses). Note for the records page: main's frame is 120 slots, so once its rows are covered the scratch budget (the trap record plus 64 words) surfaces as `Refused::ScratchOverflow` — the budget growth is its own slice beside the rows.

## Suggested slices

In C-gap order: the callable-row hosted-drive reentry (word1-calls' named remainder; combinators), the arena bracket pair as a page-implementable mark/restore over the fiber arena's context face (strings, lists, maps — every real ref-carrying loop; the trio to cover is ARENA_MARK/ARENA_RESTORE/STRCAT_ARENA, since the pair only exists where a designated arena word does: ctx face appends mark/restore/arena-concat shims beside rc_inc/str_cat — one arena face word stamped at the seam — two stencils with the trap arm, and the interp models the arena so the differential can pin a mark/concat/restore leg), the closure pair (closures, nursery, and every `.ok/.err` lambda), the map make/set rows beside the existing generic-row machinery (maps), and the str row set (strings).

## Acceptance

Per face: tier-pair legs over the named kernel's body shape, the stripped module either lowering or refusing with that face named, and the switch-off drive byte-identical; each covered face names the kernel it unlocks in the landing.
lane-t2faces 2026-12-09: the UndefSlotRead face diagnosed (ds-jit modeling gap, tier 1 reads defined words) and fixed in 1a9c82cb - records, containers, and combinators lower whole, 2050 suite green, differential and coverage legs pinned, the real-body tier pairs answer equal. The arena bracket slice stays open with its ctx-face scope written into the card; the closure pair, map rows, and str rows untouched.