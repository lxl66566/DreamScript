---
id: pitfalls-map-key-row-stale
description: pitfalls/lowering.md still lists the map one-word key as a kept refusal though the key hook row landed 2026-12-03; only the banded key refuses
status: done
priority: 2
type: task
tags: [docs, lowering, pitfalls]
created_at: 2026-12-04T08:10:14.481384838Z
updated_at: 2026-12-04T08:27:08.986553545Z
done_at: 2026-12-04T08:27:07.5807532Z
---
## Current state

`docs/en/pitfalls/lowering.md`'s collection-element entry ("A collection-element entry that constructs its elements behind a generic native's hosted reentry") ends its element-door list with "cons and the map's one-word key keep their refusals". The map key row landed 2026-12-03 (design C5: `MapData.key_hooks`, armed at `map_set`'s fresh and replaced row, fired at `map_remove` and the map's death cascade), pinned by `a_deinit_key_stored_into_a_map_fires_at_the_maps_death`, `a_map_store_replaced_key_fires_the_displaced_hook_once`, and `a_map_remove_fires_the_removed_key_hook_and_keeps_the_survivors` in `crates/ds-lower/tests/deinit_e2e.rs`. The only key refusal left is the banded key (`a_banded_key_refuses_the_map_store`).

## Fix

Name the banded key refusal alone and drop the plain one-word map key from the keeps-refusals list. The pitfalls files are held by another lane this round, so docsaudit2 files it rather than editing.

Landed (2026-12-04, lane planfix, commit 9ee175e1): the element-door list counts the map's one-word key among the landed doors and keeps the banded key refusal alone. The plain key row is pinned by `a_deinit_key_stored_into_a_map_fires_at_the_maps_death`, `a_map_store_replaced_key_fires_the_displaced_hook_once`, and `a_map_remove_fires_the_removed_key_hook_and_keeps_the_survivors` in `crates/ds-lower/tests/deinit_e2e.rs`, and the remaining refusal by `a_banded_key_refuses_the_map_store` beside them.
