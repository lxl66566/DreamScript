---
id: consuming-door-facts-into-ds-abi
description: Moving the consuming-door facts beside the native rows in ds-abi needs the ds-check-to-ds-abi dep ruling; the stage.rs/ctor.rs element doors stay a second view
status: open
priority: 3
type: task
deps: [chan-container-exemption-resolved-id]
tags: [audit, design, ds-check]
assignee: lane-doors
created_at: 2026-12-04T05:49:17.880342987Z
updated_at: 2026-12-04T05:49:23.773881992Z
---

2026-12-04 (lane-doors): the doors card's terminal state. The checker's consuming door rows (ds-check linearity.rs AMBIENT_CONSUMING_DOORS, keyed by resolved member identity since 388628b0) and the lowerer's element-door spellings (func/calls/stage.rs and func/calls/ctor.rs keying element-slot positions and element types by native name: list_push→1, list_set→2, map_set→2, chan_send→1, arena_insert→1, box_set→1) are two views of one fact set — the members whose native stores a deinit-carrying element. Unifying them beside the ds-abi native rows was ruled out this round (no new ds-check dependency). The pin the_doors_route_through_the_member_seam (ds-lower native.rs tests) holds the checker-side view to the routing seam; a ds-abi round that lands store-side marks beside the rows should fold all three views and give ds-check the dep.
