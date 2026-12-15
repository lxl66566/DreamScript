---
id: m9-optimization-queue
description: "Post-1.0 optimization queue: stand up borrow inference, reuse pairing, TRMC, fusion, niche packing, rope as triggered parked cards"
status: done
priority: 2
type: task
tags: [M9, performance]
assignee: r19optq
created_at: 2026-12-14T22:07:40.106597912Z
updated_at: 2026-12-14T22:38:03.046916746Z
done_at: 2026-12-14T22:38:03.046916746Z
---
M9 names the post-1.0 optimization queue (borrow inference, full reuse pairing, TRMC, fusion upgrades, `T | none` niche packing, rope); today the queue is one prose sentence in the record with no trigger, baseline, or seam per item — a post-1.0 round would start from archaeology.

The slice: stand the queue up as parked cards, no implementation.

Accept:
- Each item carries its own parked card with three fields: the technical trigger (which measured pain opens it — the pin, kernel, or wall table that would move and by how much), the named baseline measurement it must beat (the pin-bake Ir tables, the tier-2 wall record in pitfalls/testing-and-perf.md, the dispatch census), and the entry seam (crate and pass it lands in).
- The parked cards tag [perf, parked] and deps-name the tier-2 faces whose closure would first make their trigger measurable where that holds (borrow inference and reuse pairing key on the lowering's dup/drop placement; rope keys on the string faces' measured concat/index_of costs).
- Nothing implements; a card that cannot name its trigger and baseline stays prose in the record instead of a hollow card.

## Queue decision (2026-12-15, machine, lane r19optq)

Seven parked cards stood up, each with trigger, baseline, seam and risk: opt-borrow-inference, opt-reuse-pairing, opt-trmc, opt-fusion-upgrades, opt-niche-packing, opt-rope, opt-call-dispatch-ic. The last one is added beyond the prose list: the charter's inline-cache promise has no card, and the call-shaped C-gap (combinators 46.1x, closures 26.9x, fib 103x) is the largest uncarded tier-1 family. No card deps an open card: every trigger is already measurable with the committed pin tables, the opcode census and the wall records; the face each card keys on is named in its Seam section.

Considered and not carded:

- Arena temporaries generalization (the charter's arena promise beyond strings): the value face serves string data ops only (Value::Arena, "the string data ops are its only readers"), the collection-side pain is unmeasured (containers 1.0x C; the builder span pooling landed), and the tier-2 arena bracket pair is the named slice on jit-tier2-real-body-faces. Re-opens when the census's Rc-word share on collection-shaped kernels survives the borrow-inference and reuse-pairing cards.
- Member-tier combinator fusion into interpreted loops: settled reject recorded in pitfalls (4,504 Ir vs 1,003 Ir per element); folded into opt-fusion-upgrades' trigger as the gated route, not a separate card.
- Tier-2 real-body faces (the closures 2.6x tier-2 regression, the callable rows, the arena pair, the str rows): already jit-tier2-real-body-faces, open.
- Tier-1 checked-read elision: the lever exists as the relaxed-slots profile (landed, relaxed-slots-flip) and the ref_deref pin prices the check; no new parked card.
- fib's tier-2 recursion compile: jit-tier2-recursion, done.
