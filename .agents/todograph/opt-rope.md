---
id: opt-rope
description: "Rope: a deferred-concat representation behind the string face when the per-concat copy dominates measured string work"
status: open
priority: 3
type: task
tags: [M9, performance, optimization, parked]
created_at: 2026-12-14T22:37:59.573552022Z
updated_at: 2026-12-14T22:37:59.573552022Z
---
## Current state

Parked. Strings are immutable UTF-8 bytes behind one raw pointer plus byte length (the 2026-11-12 ruling); concat is crates/ds-vm/src/object/text.rs:132 `Object::concat` with the native row in crates/ds-vm/src/native/text.rs; the lowering chains interpolation holes with STRCAT (crates/ds-lower/src/lib.rs:32) and the arena serving rewrite (STRCAT to the arena form, mark/restore brackets at loop heads, crates/ds-lower/src/func/finalize.rs:51/:59) already deletes the per-iteration copies inside loops.

## Trigger

- The strcat pins' Ir attribution still names the per-concat copy after the arena serving face, and a corpus survey (benchmarks/kernels, examples, conformance) names ladder-shaped or repeated-append concat programs at a measured wall share, with strings still past the 3-10x band.

## Baseline

- PINS: strcat_temp::claiming_cats 14,396,651,538 Ir, serving_cats 7,521,610,265 Ir (the ±1.2% wide band); string_temp::claiming_loads 6,651,624,011 vs borrowing_loads 3,791,630,300. Wall 2026-12-09: strings 41 ms vs C 4 ms (10.2x); lists 17.2x carries the 32-step concat ladder (~10M word copies).

## Seam

- crates/ds-vm/src/object/text.rs::concat and the KSTR object layout, crates/ds-vm/src/native/text.rs rows, crates/ds-lower/src/func/text.rs (interpolation), func/finalize.rs arena bracket.

## Risk and interactions

- Every O(1) reader assumes pointer plus length: byte_len fast-reject, equality and hash, char_at/index_of become depth-aware; the FFI marshaling rides a (pointer, length) C pair, so a rope flattens at that boundary.
- The intern map's canonical KSTR copies and the arena serving face compose before the representation moves; opt-niche-packing assumes the string word stays Ref-classed — settle that ordering first.
- Tier-2 str rows (jit-tier2-real-body-faces) cover the flat rows; a rope node adds faces the writer must cover or the page refuses.

## Next slice

- The corpus survey and the concat-share attribution first; a rope decision without a named ladder-shaped program stays parked.
