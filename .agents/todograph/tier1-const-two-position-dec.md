---
id: tier1-const-two-position-dec
description: "A loop-body const read into one call in two argument positions trips a dec/claim imbalance: the field store spends the count unmarked"
status: done
priority: 1
type: task
tags: [vm, lowering, memory]
assignee: r18constbug
created_at: 2026-12-13T21:13:16.856349991Z
updated_at: 2026-12-13T21:56:25.148409961Z
done_at: 2026-12-13T21:34:50.664299609Z
---
# tier1-const-two-position-dec

## Current state

A loop-body binding flowing into ONE call in TWO argument positions — one a plain string parameter, the other a struct-literal element built at the call site — trips a dec/claim imbalance: the observed faces are `trap: reference N names no heap object` at the callee, a heap.rs subtract-overflow, or the rc collector's `a stored element reference is live` panic, varying by shape. Found by lane r18corpus2 during the map update migration (recorded on corpus-map-entry-update, 2026-12-14); reproduces on stashed main b8806264, so it predates the round.

Minimized (no map, no ambient, no lambda):

```
struct stat { service: string
  requests: int }
fn take(msg: string, st: stat) -> int { 0 }
fn main() -> () {
  var i = 0
  while i < 2 {
    const s = "api"
    const r = take(s, stat { service: s, requests: i })
    i += 1
  }
}
```

Clean contrasts: either position alone; the const bound outside the loop; the same call outside the loop; two plain string parameters sharing it; the lambda capture.

## Diagnosis (machine ruling, 2026-12-14, lane r18constbug)

The call's walk builds the struct literal BEFORE staging the overlay arguments. The field store (`store_field_span` -> `copied`) hits `copied`'s death-test branch (`dies_at(src)` true — the checker puts the loop-body const's value end at the statement end), which TRANSFERS the count src->field word and removes src from `owned` WITHOUT marking it forwarded. The later plain-parameter staging of the same source (`staged_local`) then finds neither owned nor forwarded and falls through every arm, emitting a bare alias with zero counts. One count, two handed words aliasing the object; the callee's own placed epilogue decs both parameters — first dec frees, second dec traps (or the other observed faces by shape). The VM's CALL arms place no implicit argument decs; the imbalance is entirely placed ops, tier-agnostic at the placement layer.

Fix at the placement contract: `copied`'s transfer branch registers `forwarded` symmetric with `staged_move`/`staged_tail_local`/`staged_claim_spend` (any owned removal that leaves the memory readable marks the word), and `copied` gains the forwarded-source read arm (inc + fresh owned entry), mirroring `staged_local`'s `f(s, s)` forwarded arm. A dup per extra read, decs only at the value's true death.

SECOND ROOT (same walk, adjacent arm, machine ruling extended 2026-12-14): `copied`'s DUP branch inserted the source's `Owned` entry wholesale, so a loop-body copy from an outer-scope source inherited the source's loop depth and read as loop-carried — `dies_at` false in the body, no death past it — leaking the dup'd count every pass (the honest two-position shape with the const bound outside the loop kept one object live at exit; verified on stashed main). The dup is a fresh life: the branch now stamps the copy's own loop depth on a fresh destination only (a re-stored slot's kept entry stays the carrier). Tier 2 shares both roots by inheritance: the page path compiles the same placed stream — pre-fix `--tier2` traps identically, post-fix it runs green; no ds-jit change needed.

## Accept

The minimized repro runs green at tier 1 and drains the heap; pins cover the honest double-read spelling both passes, a struct-literal-two-position leg, a loop-carried second-pass leg, a three-position leg, and the reverse order (plain param first, struct element after); the corpus migration's dodging spelling stays green. ds-lower + ds-vm + ds-cli nextest -j 4 green; clippy -D warnings on touched crates; fmt clean.

## Landed (2026-12-14, lane r18constbug, 431dcfa48, base c28e5a041)

Both roots ride the placement contract in `copied`: the transfer arms (the main move and the capture-slot arm) mark the spent source forwarded — the later staging in the same statement (the plain parameter after the field store) hands its own count through `staged_local`'s existing forwarded arm — and the dup branch stamps a fresh destination's entry with the copy's own loop depth (a loop-body copy from an outer-scope source is not itself loop-carried; a re-stored slot's kept entry stays the carrier). The forwarded-source read arm at the copy front was tried and withdrawn: a claim-carrying forwarded word reaching it double-booked the capture/tuple claim accounting (three deinit_e2e/self_assign drain leaks); no honest shape reaches it — a copy after a forward is a use past the checker's death, and every observed two-position face stages through the staged fronts. The honest double-read spelling answers every pass at tier 1 and tier 2 (the page path inherits the same placed stream, no ds-jit change); the checked-in ambient/std artifacts regenerate in the landing (the freshness pins compare a fresh generation by contract). Pins: the honest spelling across three passes, the reverse order, three positions, the loop-carried const, the deinit-claim face, each draining the heap (crates/ds-lower/tests/two_position_call_placement.rs). Gates: ds-lower + ds-vm + ds-cli nextest -j 4 3039/3040 green (the pre-existing doc pin the_reference_is_the_dumpers_own_bytes red until the hygiene lane's regen — the same known red the corpus card reported); clippy -p ds-lower --all-targets -D warnings and -p ds-cli clean; fmt clean.

Audit 2026-12-14 (lane r18audit2, machine, against tip 2728cd2ea): the walk holds and the five pins pass on tip. Both transfer arms of copied (the capture-slot arm and the main move) mark the spent source forwarded, and no third honest arm misses the mark: the remaining owned-removals are drops (store_over, drop_word), no-position-after tail arms (stage_native's tail branch, native_tail_transfer), the claim fold at claims.rs:98, and spend_claim at claims.rs:170 — the fold is covered because claim_base_of still answers for folded words, so staged_local and copied hand extra reads their own inc, and spend_claim is safe because claim carriers are ~Copyable, making any post-spend read a DS3001 use-after-move (probe-verified on tip: `var h = g` then `take(g)` refuses DS3001). The dup-depth guard's kept-entry case is sound: a dup-arm source can never carry hook or band (claim anchors are always pinned, so they route to the transfer arm), which makes the entry replace a plain-count swap, and the guard preserves the carrier depth for re-stored slots and capture slots. The withdrawn forwarded-source-read arm's reason (claim-carrying forwarded words double-booking the capture/tuple claim accounting, three deinit_e2e/self_assign drain leaks) is recorded in the Landed paragraph above. One contract nit: this card's fix sentence says any owned removal that leaves the memory readable marks the word, but the fold and spend arms rely on the claim-base fallback and linearity instead of the forwarded set — a future arm copying the forwarded-only reasoning would miss them, so the wider contract is worth a sentence here if this card reopens.
