---
id: comptime-demand-one-body
description: A member whose only bodies are per-shape instances could skip declaration-side ONE-body planning when no evidence dispatch materializes
status: in_progress
priority: 3
type: task
tags: [M6, comptime, lowering]
assignee: lane-demand
created_at: 2026-12-06T20:00:50.908627338Z
updated_at: 2026-12-07T21:41:36.18441994Z
---
Residual of audit-comptime-near-misses (lane comptime, 2026-12-07, machine experiment recorded there): the variable-receiver transit door refuses through the already-ruled ONE-entry door, because a wrapper body is a runtime-evidence demand source and member_is_demanded plans the member ONE Raw-word body at declaration before any entering site exists. A demand-side composition — planning the ONE body only when an evidence-form dispatch materializes — would let per-instance-only members compile, but the demand runs at declaration and cannot know future entering sites, so it is a design change, not a fix. See the comptime card's experiment note before touching it.