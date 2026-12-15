---
id: spawn-copyable-narrow
description: A copyable binder's narrow dies at the spawn entry (the child keeps the overlay for owned non-copyable captures only); a lambda entry inherits everything
status: done
priority: 3
type: task
tags: [check, diag]
assignee: r15narrow
created_at: 2026-12-11T03:48:00.741471628Z
updated_at: 2026-12-12T19:58:04.664359412Z
done_at: 2026-12-12T19:58:04.664359412Z
---
Residual of narrowing-loop-spawn-bodies (lane-flow, 2026-12-11): the spawned-frame entry keeps the refined overlay only for the owned non-copyable binders whose face the narrow pins (the card's conservative design), so a copyable binder narrowed before a spawn reads its declared face inside the child body and refuses DS2001 where a lambda over the same binder inherits the narrow. The lambda entry already inherits everything (the precedent the spawn entry trimmed). Revisit whether a copyable capture's copy keeps the narrow face soundly (it does at capture time), landing the unfiltered snapshot and retiring the copyable-stays-wide pin in crates/ds-check/tests/type_of.rs (flow_spawned_bodies_carry_the_narrow_for_owned_captures).
