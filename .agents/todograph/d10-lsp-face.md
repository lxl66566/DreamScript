---
id: d10-lsp-face
description: D10 no signatureHelp; the member-face selection is duplicated LSP-side; positionEncoding unnegotiated; didChange clamps out-of-range
status: done
priority: 2
type: task
tags: [review-2026-12-01, lsp]
assignee: lane-z
created_at: 2026-12-01T00:02:31.354406158Z
updated_at: 2026-12-01T00:33:16.032594963Z
done_at: 2026-12-01T00:33:16.032594963Z
---
Review 2026-12-01 item D10: (1) the LSP lacks signatureHelp entirely. (2) the member-face policy is re-implemented in the LSP (matching only the head name by the first parameter's spelling, no argument unification) while the checker owns the real selection - two implementations, no compile-time guard. (3) initialize does not negotiate positionEncoding. (4) an out-of-range didChange range is clamped silently, so the server's copy can desync permanently.
RULINGS: for (2), unify - the LSP asks the checker/query layer for the selected member instead of re-implementing selection; signatureHelp serves the selected member's signature from that same answer, so there is one selection policy with a compile-checked seam. For (3), negotiate per the LSP spec (prefer the encoding the house spans are natively; adapt otherwise) and pin the handshake. For (4), reject out-of-range ranges with an error response instead of clamping - a silently desynced server copy is worse than a loud client bug; pin it.
Done on lane/r3-d10 (commit e4a4b305): signatureHelp landed over the checker's own answers — the dot-call member comes from the recorded type-directed selection through a shared member_selection seam (rename reads the same one), an unsettled call answers the whole candidate union as its failure face, one parameter entry per written parameter, triggers ( and ,. Member-face unification: the perf lane's receiver-chain walk is now the shared branch_exprs traversal; the UFCS completion tier stays as documented candidate generation + ranking, never selection. positionEncoding negotiates (utf-8 native, utf-16 default, utf-32 last) with the folds named per unit; didChange ranges past the document refuse via window/showMessage instead of clamping (requests keep clamping). Pinned in ds-lsp tests/handshake.rs (3 new wire tests) + unit tests in signature.rs and convert.rs; nextest -p ds-lsp -p ds-query 198/198 green, ds-lsp clippy clean. Note: didChange is a notification, so the JSON-RPC error channel does not exist — window/showMessage ERROR is the loud face; caret: client line/column claims past the held text now surface instead of silently splicing.