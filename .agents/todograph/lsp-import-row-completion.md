---
id: lsp-import-row-completion
description: "LSP completion inside an import row answers the value/type scope (300 names); no import-link tier exists"
status: done
priority: 3
type: task
tags: [lsp, completion, imports]
assignee: unassigned
created_at: 2026-12-03T10:59:10.000000000Z
updated_at: 2026-12-03T22:35:00.350469000Z
done_at: 2026-12-03T22:35:00.350469000Z
---
Probed over stdio: at `import @std (` and at `import @std (str`, completion answers the ~300-name value scope (ambient members first), and at `import (` the same, so an import row offers the file's value and type names where only a link name and a member selection are legal. `Session::completion` has no import site: it dispatches member position, type position, and scope, and `completion::site`'s probe parses cover the item/member/body skeleton sites alone. What an import row should offer is the graph's package names (the manifest's `[deps]`, `ds.pkg` beside the document) plus `@std`'s module table for the reserved stem, then the selected package's export names for a `@pkg (` selection — the LSP's surface provider answers neither names nor the module table today, so the tier needs a link-name provider seam beside it.

## Landed (2026-12-04, lane lspcomp)

`Session::completion` gained the import-row tier, dispatched ahead of the member/type/scope answers: the row's own bytes (one line, the `import` head leading, `pub import` included) are scanned to a slot — the link-name stem, the path's segment a `/` leaves pending, the selection list behind `(` — and one probe parse confirms the slot the way the skeleton sites are confirmed (an at-sigil parses only in an import path; `ident as ident)` parses only in a selection list; a paren no path precedes needs no probe, the grammar closing nothing there). The stem answers the reserved `@std` beside the graph's package names through the new `LinkNamesProvider` seam beside the surface provider (the ds-cli provider serves both tiers off one memoized resolution, so a repin moves both with one re-resolve); the reserved stem's segment answers `ds_stdlib`'s module table; a selection list answers the linked surface's served export names with their `.dsi` signature lines as the items' typing and the declaring facts' export tiers as their kinds — the same cached dep facts the hover and rename tiers read — and the reserved stem's selection answers the merged ambient's exported members (the namespace an `@std` selection validates against). No row slot answers the file's value/type scope any more. Pins: `tests/completion.rs` stem/segment/selection/unserved/comment answers and the shape-scan + probe unit tests (141 green). Boundaries recorded in the lib.rs honest-boundaries bullet: the scan reads one line's bytes (a selection list opening on a later line keeps the scope answer), and the alias/condition positions plus the position right after a completed path keep the scope answer — the vocabularies the card names are all served.
