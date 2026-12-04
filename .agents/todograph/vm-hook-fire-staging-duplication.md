---
id: vm-hook-fire-staging-duplication
description: The death cascade hand-builds ChanFire staging three more times beside queue_element_fire; four near-copies must stay in lockstep
status: done
priority: 3
type: task
tags: [vm, deinit, refactor]
assignee: lane-execsplit
created_at: 2026-12-03T18:47:43.1228906Z
updated_at: 2026-12-04T00:00:00Z
done_at: 2026-12-04T00:00:00Z
---
Review of the collection-element row round (cb73e2b2, 347b9a2b, b75aabb8): the rc.rs death cascade hand-builds the fire staging for the map key row, the map value row, and the arena slot beside Objects::queue_element_fire — four near-copies of held filtering plus the collected flag that must stay in lockstep. A collected-aware helper would collapse them. Related small items from the same review: malformed staged stamps decode to Trap::UnknownObject { obj: 0 } (an internal invariant break misattributed to a user object id, vm/map.rs and vm/cell.rs take_key_stamp, following the pre-existing strip_hook_stamp pattern); the execute.rs debug_assert "a worker-owned drive queues no hook fire" is further from reality since map_remove (a plain native) can queue a fire on a worker-owned drive's own store (list_pop already has the same exposure, benign in release); and NativeFunction grows one Option<Native> field per hooked seam with the CALL/CALLT arms duplicating the module_id resolution four times, a pattern that scales poorly as more seams land.
## Landed (2026-12-04, lane execsplit)

One staging body `stage_fire(&mut Vec<ChanFire>, ChanHook, words: Vec<Value>, collected: Option<&HashSet<u32>>)` now lives in object/hooks.rs (the hook family's file after the object split; the free fn takes the queue field so the cascade's live payload borrows stay field-disjoint). Every filter-shaped site stages through it: the list element row, the cell, the map key row, the map value row, the chan element row, the arena slot, and `Objects::queue_element_fire` (slice front, plain walk passes `None`). `held_ref_words` is the held half, reused by the closure arm whose last-fire-releases loop keeps its own shape; the parked-sender pushes keep their held-empty shape. `retain_surviving_held` moved to hooks.rs beside them. The map key row's held span normalized from an all-words clone to the shared Ref filter — verified inert: every held release loop skips non-Ref words, and the doors' stale gate (`held.is_empty() && !fire_words_live`) cannot flip for a non-Ref-only span because `fire_words_live` answers true for non-Ref words.

## Residual (2026-12-04, lane execsplit)

The stamp-decode misattribution is not landed: it is bigger than a ds-vm-only seam. A new Trap variant (the honest naming) breaks the workspace build, because crates/ds-cli/src/run.rs `describe_trap` matches Trap exhaustively with no catch-all, and ds-cli is outside this lane's file boundary. Recipe for the next pass: add `Trap::MalformedHookStamp` (no payload — the malformed stamp names hand-assembled code, no object id exists), reroute the Err sites inside vm/cell.rs `strip_hook_stamp`/`take_hook_stamp`/`take_key_stamp`/`take_hook_stamps` and vm/chan.rs `chan_hook_stamp` (the receiver-is-not-a-Ref checks at vm/list.rs:51, vm/arena.rs:49, vm/map.rs:54, vm/cell.rs:78 stay UnknownObject — those are genuine bogus-reference refusals), add the one `describe_trap` arm, then extend the trap_report tests. No ds-vm test pins a stamp trap today — the seven `UnknownObject { obj: 0 }` assertions (load_op_fusion, rc_diag, par_reduce, tag_branch_fusion, strings, cmp_branch_fusion, par_map) all pin genuine dead-id/foreign-ref/typed-slot refusals and stay untouched. The debug_assert drift and the NativeFunction hook-field growth from the review remain open.
