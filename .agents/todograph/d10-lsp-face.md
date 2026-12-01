---
id: d10-lsp-face
description: D10 no signatureHelp; the member-face selection is duplicated LSP-side; positionEncoding unnegotiated; didChange clamps out-of-range
status: in_progress
priority: 2
type: task
tags: [review-2026-12-01, lsp]
assignee: lane-z
created_at: 2026-12-01T00:02:31.354406158Z
updated_at: 2026-12-01T00:02:31.413997785Z
---
Review 2026-12-01 item D10: (1) the LSP lacks signatureHelp entirely. (2) the member-face policy is re-implemented in the LSP (matching only the head name by the first parameter's spelling, no argument unification) while the checker owns the real selection - two implementations, no compile-time guard. (3) initialize does not negotiate positionEncoding. (4) an out-of-range didChange range is clamped silently, so the server's copy can desync permanently.
RULINGS: for (2), unify - the LSP asks the checker/query layer for the selected member instead of re-implementing selection; signatureHelp serves the selected member's signature from that same answer, so there is one selection policy with a compile-checked seam. For (3), negotiate per the LSP spec (prefer the encoding the house spans are natively; adapt otherwise) and pin the handshake. For (4), reject out-of-range ranges with an error response instead of clamping - a silently desynced server copy is worse than a loud client bug; pin it.
