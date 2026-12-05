---
id: h4-pass-scratch-pooling
description: "Pool the cycle pass's unpooled per-pass scratch: the fresh work Vec, the three per-member kids Vecs, and the fresh alive HashSet"
status: done
priority: 3
type: task
tags: [M4, collector]
assignee: lane-r1-pool
created_at: 2026-12-04T22:30:59.717415791Z
updated_at: 2026-12-04T22:44:23.810869786Z
done_at: 2026-12-04T22:44:23.810869786Z
---
Opened by the h4-slicing-round measurement (2026-12-05, machine, lane-r1-slicing): the trial's per-member mass is about 3.3k Ir, dominated by hash ops over `sim` plus scratch the pass allocates fresh every pass — the `work` Vec, one `kids` Vec per member in each of the three owned-words walks, and the `alive` HashSet — while `scan`/`sim`/`alive` already pool through `CycleScratch`. Pooling the rest would cut the pass's pause roughly in half without any slicing; the 512-member pressure face `a_512_member_cycle_set_collects_whole` (1.70M Ir per pass) is the regression driver. Verdict's basis and reproduction command live on h4-slicing-round.

## Landed (2026-12-05, machine, lane-r1-pool)

`CycleScratch` gains three buffers and the pass pools its whole per-pass scratch through them, `crates/ds-vm/src/object/rc.rs` + `crates/ds-vm/src/object/scratch.rs`: `work` is the scan's depth-first stack whose drained buffer then carries the garbage set out, `kids` is one owned-words buffer cleared per member and shared by all three walks (the code shape consumes each member's kids before the next member is touched, so a single reused buffer beats a freelist or a ranged arena — no allocation per member per pass), and `alive_set` is the alive closure's membership whose spent set becomes the garbage cascade's skip set. The candidate buffer also returns cleared with its capacity retained (take, use, restore-cleared): nothing registers inside the pass, so the restore is guarded by a `debug_assert` naming that invariant. Every buffer returns cleared with capacity retained; no cross-pass state leaks. No slicing change; the pass stays atomic per the h4-slicing-round verdict.

Measured (one deterministic Callgrind pass, Ir only, under `flock -x /tmp/myflock.lock`, same procedure both sides, driver `object::cycle_tests::a_512_member_cycle_set_collects_whole`): the face lands at 7,295,063 Ir before and 7,119,570 Ir after, a drop of 175,493 Ir — about 343 Ir per member, moving the pass's own mass from about 1.70M to about 1.53M Ir. The card's opening estimate (roughly half the pause) does not hold: the per-member mass is the `sim` hash ops and the three owned-words walks themselves, and the fresh-scratch allocation traffic the pooling removes was only about 10 percent of the pass. The pause still shrinks measurably and a steady-state pass now allocates nothing at all; the residual term is hash-traffic, recorded as the follow-up improvement item below. Existing cycle tests all stay green (13/13, and ds-vm's full lib face 259/259); no observable behavior changed, and one pin was added anyway for the new reuse invariant: `back_to_back_passes_keep_their_buffers_clean` runs two passes on one store so a stale id from the first set cannot surface in the second's scan, alive closure, or cascade.

Improvement item opened for the residual: the pass's dominant per-member cost is hash ops over `sim` (about 3.3k Ir per member at 512 members) — candidates are a sorted-merge over a scan-set-sorted shadow vector (S is built in deterministic order, so the merge needs no hash at all) or a flat id-indexed shadow array; worth a card when the collector's cadence meets a real churn-heavy workload.
