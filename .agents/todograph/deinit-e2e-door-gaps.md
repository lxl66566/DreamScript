---
id: deinit-e2e-door-gaps
description: "deinit_e2e gaps: no pins for the banded map_set key refusal, map_get over a value row, the dup_map copy door, and a both-sides map_remove"
status: open
priority: 3
type: task
tags: [lower, test, deinit]
created_at: 2026-12-03T18:47:45.704276222Z
updated_at: 2026-12-03T18:47:45.704276222Z
---
Review of the collection-element row round: deinit_e2e.rs pins every door per container but four shapes are unpinned: the banded deinit-carrying map_set key refusal (stage.rs, the stage-side arm); map_get over a deinit-carrying VALUE row (the borrowed-answer refusal is pinned for lists and box only); the dup_map copy-before-write ClaimCopy door (entries and keys copies are pinned, dup_map is not); and a both-sides row removal (key row and value row firing in one map_remove).
