---
id: gate-lsp-repl-parity
description: DS2064 cancel placement rides only the CLI check verb's pipeline today; the LSP diagnostics and the REPL query surfaces must answer the same gates
status: done
priority: 2
type: task
tags: [M9, check, lsp, parity]
assignee: lane-lspgates
created_at: 2026-12-08T20:46:26.664170299Z
updated_at: 2026-12-08T21:09:27.191024041Z
done_at: 2026-12-08T21:09:27.191024041Z
---
Verification (2026-12-09, machine, lane-lspgates): the ds4009 family (wide dispatch, free-call wide argument, `.ok`/`.err` tagless receiver) are type_of-walk diagnostics, so they were already live on both query surfaces — LSP publishDiagnostics rides `check_diags` (linked) / `CheckedPackage` (graphless), the REPL gate rides the per-block `TypeOf`. DS2064 cancel placement was CLI-only (check verb, compile seam, dev reload): missing on the LSP and the REPL.

Landed: ds-query gains the package-grain `CancelCheck` query over the analyzed bundle, the `PooledCheck` shape (64728025). The LSP publish carries a cancel placement class on both branches — graphless reads the query, the linked pass computes over its own bundle — and the REPL `check_clean` reads the query filtered to session-file labels, with the compute-count pin keeping it one re-derivation per submission (ffc96851). Pins: ds-lsp cross-file entry-chain refusal (publishes on both the declaring and the entry document), the nursery-spawned clean pair, the linked-pass refusal, and the REPL refuse round (never commits, session survives) beside the clean round whose nursery-owning fn returns the payload union.

Boundary: the REPL does trigger the package-level pass (the session `main` is a walk root), so no REPL-only limitation stands. The DS4009 cancel payload contract stays a lower gate — the LSP never lowers, and the REPL meets it only at the post-check lowering, unchanged here.