---
id: vm-hook-fire-staging-duplication
description: The death cascade hand-builds ChanFire staging three more times beside queue_element_fire; four near-copies must stay in lockstep
status: open
priority: 3
type: task
tags: [vm, deinit, refactor]
created_at: 2026-12-03T18:47:43.1228906Z
updated_at: 2026-12-03T18:47:43.1228906Z
---
Review of the collection-element row round (cb73e2b2, 347b9a2b, b75aabb8): the rc.rs death cascade hand-builds the fire staging for the map key row, the map value row, and the arena slot beside Objects::queue_element_fire — four near-copies of held filtering plus the collected flag that must stay in lockstep. A collected-aware helper would collapse them. Related small items from the same review: malformed staged stamps decode to Trap::UnknownObject { obj: 0 } (an internal invariant break misattributed to a user object id, vm/map.rs and vm/cell.rs take_key_stamp, following the pre-existing strip_hook_stamp pattern); the execute.rs debug_assert "a worker-owned drive queues no hook fire" is further from reality since map_remove (a plain native) can queue a fire on a worker-owned drive's own store (list_pop already has the same exposure, benign in release); and NativeFunction grows one Option<Native> field per hooked seam with the CALL/CALLT arms duplicating the module_id resolution four times, a pattern that scales poorly as more seams land.
