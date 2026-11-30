---
id: rev-io-breadth
description: "IO breadth: http_get error-ization with status/headers/body in the answer, net binary send/recv, file write handles with seek"
status: in_progress
priority: 2
type: task
tags: [review, stdlib]
assignee: lane-c4
created_at: 2026-11-29T20:35:02.044410824Z
updated_at: 2026-11-29T22:01:33.194085016Z
---
Review 2026-11-29 order item 6. http_get is total and GET-only with a 1MiB cap and no status-line inspection; the error-union handle family from 2026-11-28 is the template. net send/recv are UTF-8-only while the file face already has bytes. open_file has no write mode and no seek, so incremental logging is inexpressible. Sequence after the correctness lanes; each face lands with e2e coverage and reference.md updates.
