---
id: tls-server-config-seam
description: "accept_tls cannot be used from ds run: TLS server config is embedder-only and ds run answers \"the host installed no server config\""
status: open
priority: 2
type: task
tags: [net, vm]
created_at: 2026-12-10T20:31:58.030802798Z
updated_at: 2026-12-10T20:31:58.030802798Z
---
Review finding #9 (lane, /tmp/dsprobe-net/tls_accept.ds). `accept_tls` exists but from `ds run` it answers `tls refused: the host installed no server config`; the only configuration seam is an embedder `Vm` call, so a CLI-run server cannot serve TLS. The slice is a source-level server-config surface (cert and key loading, gated through the capability habit per the E1 ruling). Same workflow family as net-source-socket-deadlines and http-server-surface; the intake triage kept it P2 while grading those two P1.
