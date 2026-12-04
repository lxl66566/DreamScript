---
id: lsp-docs-cap-desync
description: A document the session evicts at DOCS_CAP keeps its backend entry, so a later ranged didChange syncs nothing and the divergence never surfaces
status: done
priority: 3
type: task
assignee: "yes"
created_at: 2026-12-04T07:50:51.873164355Z
updated_at: 2026-12-04T10:47:31.244477651Z
done_at: 2026-12-04T10:47:31.244477651Z
---
`Session::open` evicts the oldest document at `DOCS_CAP` (512) by removing its table rows and emptying its content, while the protocol layer still holds the URI as open. A later ranged `didChange` for it then lands in `Session::edit`, finds no document, and answers `Ok` — the client keeps splicing against a text the server has dropped, and the desync surfaces only as a later refused range or a `-32700`-clean but wrong answer.

Direction: answer the eviction to the protocol layer (the open path already has the reply channel) so the publish clears and the client learns the document retired, or make `edit` for a known-file-id document with no table row a loud refusal like an out-of-range change.

Cost: one reply field on `Request::Open`; the cap itself stays.

## Protocol-row note (2026-12-04, lane lspevict)

The close path's state row now retires unconditionally and the open row registers before its worker command, so the protocol layer's half of this desync has a concrete seam: `Session::open`'s eviction branch is the one door left that drops a document behind the protocol layer's back. Naming the evicted path in the `Request::Open` reply (the same reply channel the `FileId` already rides) lets the backend run its close path's eviction and republish for that URI, which is option one below without a second command.

## Landed (2026-12-04, lane lspdocs, 20e3cd2b)

Option one, no second command: `Session::open`'s eviction branch answers the retired document's URI on the `Request::Open` reply (`session::Opened`), and `did_open` runs the close story for it — the entry's own gate publishes the empty set (clearing the client's markers and ending its scheduled timers), the entry leaves the open set, and the caller's republish fanout covers the documents still open. The retirement stays in `Backend::retired`, so the next change the client ships for that URI is refused by name through `window/showMessage` (one warning naming the document and the reopen) with the record then forgotten; a close or a reopen forgets it too. The cap stays 512.

The reply shape moved: `Reply<FileId>` became `Reply<Opened>`, the evicted URI alone, since no caller read the file id it carried. `Backend::retired` holds one `Url` per document evicted and untouched since.

Pins: `crates/ds-lsp/src/tests/sync.rs`'s `an_evicted_document_retires_its_declarations` asserts the cap-meeting open names the evicted URI; `crates/ds-lsp/src/server.rs`'s `an_open_past_the_cap_retires_the_oldest_document_on_the_client_face` fills the table to the cap, opens one more through the client path, and reads the retirement (entry gone, its gate at generation 1, the change refused once, a reopen seating the document again), with no sleep timing. Red-checked against a no-op retirement (the table never shrinks), a missing clear (the gate stays at 0), and an unrecorded retirement (the change folds into silence). The fill seats each registration through the worker's open command plus `Backend::register`: a notification-path fill measures 18s at the cap, since every open republishes the whole open set.
