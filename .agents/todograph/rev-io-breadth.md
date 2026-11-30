---
id: rev-io-breadth
description: "IO breadth: http_get error-ization with status/headers/body in the answer, net binary send/recv, file write handles with seek"
status: done
priority: 2
type: task
tags: [review, stdlib]
created_at: 2026-11-29T20:35:02.044410824Z
updated_at: 2026-11-30T12:01:28.322867529Z
done_at: 2026-11-30T12:01:28.322867529Z
---
Review 2026-11-29 order item 6. http_get is total and GET-only with a 1MiB cap and no status-line inspection; the error-union handle family from 2026-11-28 is the template. net send/recv are UTF-8-only while the file face already has bytes. open_file has no write mode and no seek, so incremental logging is inexpressible. Sequence after the correctness lanes; each face lands with e2e coverage and reference.md updates.
Parked 2026-11-30 at the stop order. Branch lane/rev-io, worktree wt/rev-io, HEAD b76d39ea (tmp); read wt/rev-io/HANDOFF.md before resuming. On the branch: 565c9c76 the http_get response record, a59887d3 the net bytes face with utf8 classification (it missed the platform_seam_tls.ds fixture, which rides the tmp commit). Unfinished: the file write handle face is written but unverified; the last full test run is untrustworthy because two nextest runs overlapped on one log, rerun clean first.