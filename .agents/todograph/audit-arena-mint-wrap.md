---
id: audit-arena-mint-wrap
description: The arena identity mint wraps at 2^32 per store, reusing mints its own doc says it never reuses; a stale reference can then pass the deref mint check
status: done
priority: 3
type: task
tags: [vm, audit]
assignee: lane-r1-auditfix
created_at: 2026-12-04T22:22:06.988117253Z
updated_at: 2026-12-04T22:34:42.950566796Z
done_at: 2026-12-04T22:34:42.950566796Z
---
Found by the 2026-12-05 fresh audit lane (r1-audit).

`Objects::arena_mint` (crates/ds-vm/src/object.rs) is "monotone and wrapping at 2^32: the object id space reuses ids, the mint does not reuse its identity" — the sentence contradicts its own mechanics: `alloc_arena` does `self.arena_mint.wrapping_add(1)`, so a store that allocates 2^32 arenas wraps and mints an identity a live arena already carries. The id table recycles ids freely, so `arena_deref`'s staleness proof leans on the mint distinguishing a dead arena from the live one that took its id (crates/ds-vm/src/object/arena.rs, the `data.mint == reference.mint()` gate). After a wrap, a reference minted against the dead arena passes the new arena's mint check, and if the new arena's slot index and generation also coincide, the stale reference answers the new arena's element — a silent cross-element read (memory-safe, semantically wrong) instead of `StaleReference`.

Reaching the wrap needs 2^32 arena allocations on one fiber — no realistic corpus gets there today, and the comptime fence's heap budget caps the fenced drives — so the cheap answers rank first: widen the mint word (the `Reference` packing takes a mint field whose width is the seam), or saturate the mint and refuse further arena allocation past the last identity, or drop the "does not reuse" clause and document the wrap as the accepted bound. Decide by whichever keeps `Reference`'s word layout fixed; the seam is `arena_mint` beside `Reference::pack`.

## Ruled (2026-12-05, machine, coordinator)

The wrap path must become unreachable so the never-reuses claim is true in code. Widen the mint counter where the identity storage admits it without a payload reshape; if the 32-bit slot word is load-bearing in the layout, saturate and refuse at mint time naming the exhaustion. Landing lane reads the layout, applies the sound branch, pins the refusal or the widened width, and re-keys the doc sentence.

## Landed (2026-12-05, lane-r1-auditfix, machine landing of the coordinator's 2026-12-05 ruling)

The saturate branch landed; the widen branch was read out and refused. The mint rides `Reference`'s stamp word low half (`mint: u32 | generation: u32` packed in one i64 slot) and `ArenaData.mint: u32`, and the two-i64-slot reference layout is load-bearing (no ABI slot class added — the reference word's recorded cost), so widening past 2^32 needs a payload reshape the ruling forbids. `alloc_arena` now saturates: the counter's last word (`u32::MAX`) names the exhaustion, a further arena construction refuses with the new `Trap::ArenaMintExhausted` (run.rs's report names it), and no arena ever carries a minted-twice identity, so the deref's mint check can never alias a reused id. The `arena_mint` field doc re-keyed (monotone and saturating, refuses instead of wrapping into a live identity); the ten existing test callers moved to the Result signature. Pin: `the_arena_mint_saturates_into_a_refusal_never_a_wrap` (ds-vm object tests — the last identity below the ceiling mints, the refusal fires, the counter stays saturated). Gates green: ds-vm arena_reference 5, ds-vm `test(arena)` 6 (the pin included), ds-cli arena_face/ref_face 5.
