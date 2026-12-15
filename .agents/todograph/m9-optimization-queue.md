---
id: m9-optimization-queue
description: "Post-1.0 optimization queue: stand up borrow inference, reuse pairing, TRMC, fusion, niche packing, rope as triggered parked cards"
status: open
priority: 2
type: task
tags: [M9, performance]
created_at: 2026-12-14T22:07:40.106597912Z
updated_at: 2026-12-14T22:07:40.106597912Z
---
M9 names the post-1.0 optimization queue (borrow inference, full reuse pairing, TRMC, fusion upgrades, `T | none` niche packing, rope); today the queue is one prose sentence in the record with no trigger, baseline, or seam per item — a post-1.0 round would start from archaeology.

The slice: stand the queue up as parked cards, no implementation.

Accept:
- Each item carries its own parked card with three fields: the technical trigger (which measured pain opens it — the pin, kernel, or wall table that would move and by how much), the named baseline measurement it must beat (the pin-bake Ir tables, the tier-2 wall record in pitfalls/testing-and-perf.md, the dispatch census), and the entry seam (crate and pass it lands in).
- The parked cards tag [perf, parked] and deps-name the tier-2 faces whose closure would first make their trigger measurable where that holds (borrow inference and reuse pairing key on the lowering's dup/drop placement; rope keys on the string faces' measured concat/index_of costs).
- Nothing implements; a card that cannot name its trigger and baseline stays prose in the record instead of a hollow card.
