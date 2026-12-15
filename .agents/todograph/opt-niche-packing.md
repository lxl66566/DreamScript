---
id: opt-niche-packing
description: T | none niche packing over the reserved Ref null niche, Ref-classed payloads only (BL-2 bars NaN-boxing)
status: open
priority: 3
type: task
tags: [M9, performance, optimization, parked]
created_at: 2026-12-14T22:37:59.550498623Z
updated_at: 2026-12-14T22:37:59.550498623Z
---
## Current state

Parked. The representation reserves the seam explicitly: SlotType::Ref is never null, "which leaves the null niche free for `T | none` packing, a legal later pass" (crates/ds-abi/src/layout.rs:93), and Value::Ref carries the same reservation (crates/ds-vm/src/value.rs:61). The tagged layout is the committed baseline shape (crates/ds-vm/tests/types_hybrid.rs:191, "[Tag, I64] (the tagged int baseline; niche packing is later)"). Today every `t | none` is a Tag slot plus a payload span (crates/ds-lower/src/shape.rs::union_shape :1033, member_words :993).

## Trigger

- An optional-traffic census (tag-word op share of the weighted stream on the checked-read kernels — strings' char_at scan, maps' missing probes, the recv miss faces) shows the Tag-plus-payload spelling paying a measurable share, and a wall A/B prices it past the noise band. No committed share today; the census column is the first slice.

## Baseline

- No direct baseline; measure first when triggered. Neighbors: maps 7.0x C, strings 10.2x C (the 2026-12-09 wall table) — both answer `t | none` on hot paths; the tag-branch fusion already fuses the TAGTEST+JMPIF guard pair.

## Seam

- crates/ds-lower/src/shape.rs::union_shape/member_words (span layout), crates/ds-abi/src/layout.rs::SlotType, the WordEq/hash word paths in ds-vm, the keyed fallible span's none pseudo-class (PLATFORM_NONE) in the lowering.

## Risk and interactions

- BL-2 bars NaN-boxing and per-slot tags: the packing is the Ref null niche only, so the scope is Ref-classed payloads (list, string, map, closure words); `int | none` gains nothing without boxing and stays two words.
- Every count op and the word-equality class test must read the packed word honestly (the count_words classification, `Ref | Raw`); the checked reads' miss arms and the claim guards read the same word.
- Tier-2 stencil word classes and FFI marshaling are untouched only because the packed word is a Ref word; a new slot class would re-key dsmod.

## Next slice

- The census column; a one-kernel A/B (the maps missing-probe pass is the smallest face).
