---
id: toolaudit-session-evict-stale-member
description: Session eviction drops the doc tables' rows but leaves the evicted file's content a live package member
status: done
priority: 3
type: task
tags: [lsp]
assignee: lane-toolres
created_at: 2026-12-04T04:24:33.358734426Z
updated_at: 2026-12-04T04:31:56.786593707Z
done_at: 2026-12-04T04:31:56.786593707Z
---
Found by the toolaudit fresh-eyes lane (ds-lsp review).\n\nEvidence: crates/ds-lsp/src/session.rs `Session::open` - when the document table meets DOCS_CAP (512), the oldest registration leaves, but the eviction only removes the docs/by_file/token_cache rows; the evicted file's content stays registered in the query database and stays a package member (ctx.members walks every registered file, ids are never reused). A closed document's did_close path empties the content in place (Request::Set with the empty text) so a closed file stops contributing declarations; an evicted one never does. A session past the cap that opens a new document duplicating an evicted document's top-level name keeps the duplicate-definition diagnostic alive against bytes no open document carries, and the evicted file's declarations keep resolving.\n\nProposed slice: the eviction branch empties the evicted file's content through the same `db.set_file_content(file, "")` the close path runs, keeping the two retirement doors one behavior.