---
id: capture-store-displaced-hook
description: Re-storing a captured claim-carrying var replaces the block content and the displaced value's hook never fires; the CaptureStore contract owns the seam
status: open
priority: 2
type: task
deps: [vc-catchall-capture-double-fire]
tags: [M7, lowering, correctness]
created_at: 2026-12-02T21:42:03.645281376Z
updated_at: 2026-12-02T21:42:03.645281376Z
---
Adjacent gap recorded beside the catchall fix (2026-12-03, lane cf, commit eae8036d): a lambda captures a claim-carrying `var` and the body re-stores it — the block content is replaced and the displaced value's hook never fires (the CaptureStore contract has no displaced-hook door). The copy path's spend (Placement::copied's capture-slot branch, place/staging.rs) spends the transferred claim instead of parking it over the slot's own count entry, which closed the triple-fire; the displaced value's own death is the remaining half.

Next slice: decide the contract — a capture slot's re-store spends the displaced value's claim at the store (the owning-copy overwrite rule of the 173 ruling, applied to capture slots), or refuses the re-store over a claim-carrying capture copy like the move-out does; pin whichever answers with a twice-stored lambda body over a ~Copyable capture (exactly one hook per value, heap draining).