---
id: deinit-e2e-door-gaps
description: "deinit_e2e gaps: no pins for the banded map_set key refusal, map_get over a value row, the dup_map copy door, and a both-sides map_remove"
status: done
priority: 3
type: task
tags: [lower, test, deinit]
created_at: 2026-12-03T18:47:45.704276222Z
updated_at: 2026-12-03T21:25:00.000000000Z
---
Review of the collection-element row round: deinit_e2e.rs pins every door per container but four shapes are unpinned: the banded deinit-carrying map_set key refusal (stage.rs, the stage-side arm); map_get over a deinit-carrying VALUE row (the borrowed-answer refusal is pinned for lists and box only); the dup_map copy-before-write ClaimCopy door (entries and keys copies are pinned, dup_map is not); and a both-sides row removal (key row and value row firing in one map_remove).


## Landed (2026-12-04, lane linfix, over main d66788f3)

The four shapes pinned in crates/ds-lower/tests/deinit_e2e.rs beside the map value-row pins: `a_banded_key_refuses_the_map_store` (a union-typed key binding's banded claim refuses the store — the key type spells through a `type keyed = res | oops` alias, since a bare union does not spell in the bracket position, and the one-word key stages no widen, so the binding's own claim must carry the band: `map_set(m, k, 7)` over `const k: keyed = res { id: 1 }` answers `a banded deinit-carrying map_set key` at lowering), `a_map_get_over_a_deinit_value_row_refuses_the_answer` (the checked-read answer re-spans the plain deinit element into the `v | none` union with no boundary hand-off, so the door refuses at lowering — `a deinit-carrying union member` — before any borrow question reaches the belt; the probe first tried the arena's runtime `ClaimCopy` golden and the lower refusal fired first, which is the pin that landed), `a_claimed_map_refuses_the_copy_before_write` (a caller whose binding survives the call stages the callee a shared count — two `write(m)` calls, since a single last-use call forwards and never reaches the door — and the shared receiver's fresh copy answers `ClaimCopy` at the ni door), and `a_map_remove_fires_a_both_sides_row_once` (`map[res, res]`, the removed row's key `dying 1` then value `dying 2` at the removal, the survivor's two facts at the map's death, heap drained). Suites: ds-lower plus ds-corpus-path 990 passed/1 skipped, ds-check 601 passed, clippy `-p ds-check -p ds-lower --all-targets -D warnings` clean, fmt + tombi fmt clean.
