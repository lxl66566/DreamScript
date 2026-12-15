---
id: r19-docs-round
description: "Authority docs audit: design-decisions consistency, memory-arc contract, reference/tutorial structure"
status: done
priority: 2
type: task
tags: [audit, docs]
assignee: r19docs
created_at: 2026-12-14T20:58:12.849582902Z
updated_at: 2026-12-14T20:58:12.849582902Z
done_at: 2026-12-15T05:10:00.000000000Z
---
Audit complete 2026-12-15, lane r19docs (worktree lane/r19-docs, fixes committed 8e5a87d01; split card dd-e2-io-split filed in the worktree todograph, awaiting the author).

## Fixed (commit 8e5a87d01, worktree lane/r19-docs)

- design-decisions header "amended through 2026-12-04" stale -> 2026-12-14.
- B7 spelled the wrapping negation `-%a`; the grammar's only form is `-%` (prefix `neg_op`, UnaryOp::WrapNeg) — fixed in B7.
- C4's C4b round still read "waits on `box[t]`..." with the pricing "unmeasured"; landed (cards 174-178) with the item-178 three-face pricing — fixed.
- D2 "still owes the count read's static elision and the JIT's elision" — stale against cards 170/170-jit-elision (both done; the shim-body machine ruling dropped the cached prediction) — fixed.
- 6.1 heading "to be locked at M2" — M2 done 2026-11-09 and no lock record anywhere — stale clause dropped.
- H5.5's neighbor paragraph "Demo residue retention (2026-12-01)" stated the demo face as still declared, contradicting H5.5's 2026-12-02 retirement — marked discharged.
- memory-arc: added the ds-rt block-reuse-pool count tombstone clause (a stray dec through a pooled block reads the tombstone; the diag underflow tripwire's reachable class), the teardown drain's release order (claims walk -> intern pins -> intern-row reclaim -> arena rewind to base, `drain_claims_except`), and the ChanClosed send-refusal fire door (verified `refuse_chan_seam` queues the staged fact count-free) to the fire-post door list.

## Verified clean

- Decision numbering: all 45 points (A1-A3, B1-B9, C1-C5, D1-D3, E1-E5, F1-F9, G1-G4, H1-H7) present, none missing or reused; "45 points" count in the header correct.
- Reviewer labels: every machine ruling is labeled machine-made/delegated; the one "pending author review" (B2 store-face, card assign-stored-face-ruling) is correctly labeled and the card confirms it still awaits the author.
- No duplicate decision records across parallel lanes (cross-domain mentions are cross-references by design); E5's historical "queued" sentences are each followed by their landing records (the file's additive convention).
- reference.md: dumper-generated, all 12 families sorted with no duplicate entries, zero markdown links, no tables, consistent format, chan close face current (recv -> t | none); no structural action needed (2944 lines is tool output governed by card 131's regen cadence, not an authored-doc split candidate).
- tutorial.md: 13 authored sections in a sound pedagogical order (values -> types -> functions -> control -> errors -> linearity -> collections -> traits/generics -> modules -> concurrency -> runtime -> absences); 820 lines stays the charter's own explainability metric, so no split is recommended — further growth is a language-explainability signal, not a docs-structure problem.

## For the coordinator to reconcile (not fixed per lane brief)

- tutorial.md Values section spells the wrapping negation `-%x` (same B7 fact, same parser ground truth `-%`). Left for the tutorial-execution lane's reconcile pass; one-word fix in the prose, no example affected.
- The E2 scheduler/io block is ~30 KB of the file's 66 KB (E5's fairness paragraph alone 11 KB): split boundary + migration map filed as dd-e2-io-split (decision card, worktree todograph), no action taken.
- memory-arc's r19-audit4-round card does not exist in any todograph I can see; the named invariants (tombstone, drain order, arena hook once-fire, chan drain-then-closed) were verified against the code directly. Arena hook once-fire and chan drain-then-closed already have authority clauses (C5 item 76-4, E5 close ruling); only the tombstone and the release order were missing and are now added.
- The audit card r19-docs-round was created in the main repo's todograph (beside its r19-audit* siblings), not the worktree; the dd-e2-io-split card rides the worktree commit.
