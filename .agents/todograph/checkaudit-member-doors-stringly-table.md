---
id: checkaudit-member-doors-stringly-table
description: The affine pass's consuming door table keys @std container members by bare name pairs, a second stringly copy of the routing seam
status: open
priority: 3
type: task
tags: [audit, design, ds-check]
created_at: 2026-12-04T04:57:54.099177746Z
updated_at: 2026-12-04T04:57:54.099177746Z
---
crates/ds-check/src/linearity/walk.rs:1851 member_doors hardcodes ('list','push'), ('arena','insert'), ('list','set'/'insert'), ('map','set') as the members whose borrow-mode parameters consume a deinit-carrying claim at staging. The authoritative member routing lives in the call ABI (the ds-abi native table) and its lowering mirror (ds-lower func/calls/evidence AMBIENT_MEMBER_SEAMS, pinned against ds-lower native.rs MEMBER_SEAMS), so a new storing door on the ambient surface must be edited in a stringly table inside ds-check too, and a miss silently borrows a consuming staging (a claim spent twice). ds-check does not depend on ds-abi today, so the slice needs a ruling first: either key the door table by the ambient member's resolved identity (method id) and derive the door set from the ambient declaration surface the checker already reads, or move the consuming-door facts beside the native routing rows in ds-abi and give ds-check the dep. The door set is exactly the members whose native stores a deinit-carrying element; the current coverage over the surface is complete (no missing door today).