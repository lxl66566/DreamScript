---
id: assign-stored-face-ruling
description: "Whether a store keeps the stored value's narrower face or widens to the annotation; the join machinery can carry either reading; flipping re-authors item G"
priority: 2
type: decision
tags: [check, refinement, language]
created_at: 2026-12-13T03:55:00Z
updated_at: 2026-12-13T03:55:00Z
---

Forked from narrow-join-per-path (done, cf729457, 2026-12-13): the branch join landed with stores ruled as removals (declared face) because the precision reading — a store carries the stored value's own narrower face — collides with the pinned language contract in conformance/pattern_dispatch.ds item G ("the assignment widens over the old value" to the annotation), whose match probes the annotation face, plus its fuzz-corpus parity mirror. The join machinery (place/join.rs, the sticky face map) can carry either reading; the narrow reading is sound after the P0 reset fix (the value's runtime face is exactly what the store put there). Settling it flips item G and the mirror; it is a language-semantics ruling reserved for the author.
