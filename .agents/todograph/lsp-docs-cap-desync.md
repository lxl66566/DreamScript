---
id: lsp-docs-cap-desync
description: A document the session evicts at DOCS_CAP keeps its backend entry, so a later ranged didChange syncs nothing and the divergence never surfaces
status: open
priority: 3
type: task
assignee: "yes"
created_at: 2026-12-04T07:50:51.873164355Z
updated_at: 2026-12-04T08:56:37.851716405Z
---
`Session::open` evicts the oldest document at `DOCS_CAP` (512) by removing its table rows and emptying its content, while the protocol layer still holds the URI as open. A later ranged `didChange` for it then lands in `Session::edit`, finds no document, and answers `Ok` — the client keeps splicing against a text the server has dropped, and the desync surfaces only as a later refused range or a `-32700`-clean but wrong answer.

Direction: answer the eviction to the protocol layer (the open path already has the reply channel) so the publish clears and the client learns the document retired, or make `edit` for a known-file-id document with no table row a loud refusal like an out-of-range change.

Cost: one reply field on `Request::Open`; the cap itself stays.

## Protocol-row note (2026-12-04, lane lspevict)

The close path's state row now retires unconditionally and the open row registers before its worker command, so the protocol layer's half of this desync has a concrete seam: `Session::open`'s eviction branch is the one door left that drops a document behind the protocol layer's back. Naming the evicted path in the `Request::Open` reply (the same reply channel the `FileId` already rides) lets the backend run its close path's eviction and republish for that URI, which is option one below without a second command.
