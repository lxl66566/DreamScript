---
id: lsp-evict-busy-entry
description: A close whose eviction finds the document lock busy leaves the state entry in the table with nothing retrying the drop
status: open
priority: 3
type: task
assignee: "yes"
created_at: 2026-12-04T07:50:47.015233415Z
updated_at: 2026-12-04T07:50:47.015233415Z
---
`Backend::evict` refuses to drop a document whose change or publish lock is busy and nothing retries the drop, so a `didClose` racing a `didChange` leaves the entry in the table for the session lifetime. With the open/close republish walking that table, a closed document keeps riding every later fanout (its content is empty, so the publish is harmless) and the table stops being the open document set.

Direction: retry the eviction from a spawned task once the window passes, or track the open set beside the state table and let an evict only drop the state.

Cost: one retry task per busy eviction; the entry itself is small.
