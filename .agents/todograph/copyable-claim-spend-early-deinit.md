---
id: copyable-claim-spend-early-deinit
description: "An owned ~Copyable local deinits before later uses the checker still accepts: member-call staging, field reads and spawn captures spend the claim early"
status: in_progress
priority: 0
type: task
tags: [M6, correctness, lowering]
assignee: lane-claim
created_at: 2026-12-10T19:51:37.384703364Z
updated_at: 2026-12-10T19:53:20.524402188Z
---
## Current state
Verified P0 findings #1/#2 in docs/reviews/2026-12-11-language-and-dx-review.md.

Repros (probe trees still on disk):
- /tmp/dsprobe-conc/d12.ds: member-call receiver staging spends the claim; output `before / between 9 / DEINIT 9 / after 9`. fr.ds: plain field read variant. d14.ds: same calls through a borrowed parameter deinit at function end (asymmetry clue).
- /tmp/dsprobe-conc/p9_move_capture2.ds, p9_capture_str.ds, caporder2.ds: spawn capture of an owned linear value deinits at the capture point; the child sees a closed handle (io_err on write).

Contract: deinit fires at the value's true last use; any later use must either keep the owner alive or refuse with a spanned check error.

Fix surface: ds-check claim walking, ds-lower staging (incl. CaptureStore), ds-vm fire order. Same class as the fixed box-borrowed-read-early-fire and capture-store-displaced-hook cards.

## Next slice
Landing needs e2e pins (file handle + string-carrying custom resource) asserting deinit order against output markers.
