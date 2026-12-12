---
id: tls-server-config-seam
description: "accept_tls cannot be used from ds run: TLS server config is embedder-only and ds run answers \"the host installed no server config\""
status: done
priority: 2
type: task
tags: [net, vm]
assignee: lane-tls
created_at: 2026-12-10T20:31:58.030802798Z
updated_at: 2026-12-11T03:33:49.482176397Z
done_at: 2026-12-11T03:33:49.482176397Z
---
Review finding #9 (lane, /tmp/dsprobe-net/tls_accept.ds). `accept_tls` exists but from `ds run` it answers `tls refused: the host installed no server config`; the only configuration seam is an embedder `Vm` call, so a CLI-run server cannot serve TLS. The slice is a source-level server-config surface (cert and key loading, gated through the capability habit per the E1 ruling). Same workflow family as net-source-socket-deadlines and http-server-surface; the intake triage kept it P2 while grading those two P1.
Shape decision (machine-made, 2026-12-11, lane-tls): install-style constructor, not a linear handle. `tls_server_config(cert_path: string, key_path: string) -> () | io_err` (raw extern `net_tls_server_config`) loads the PEM pair, builds the rustls ServerConfig under the client's own explicit-ring provider discipline, and installs it on the VM's net state as the source-supplied identity; `accept_tls(listener)` keeps its signature. Precedence: the embedder pin (`Vm::set_tls_server_config`) wins, the source install fills the gap, none answers the existing refusal — the getter becomes `embedder.or(source)`. Load errors ride the io taxonomy (`not_found`/`permission_denied` carry the path, malformed or mismatched pairs the `io_other` floor), not `net_err`: the failure is a file/PEM failure and the path classes give it the span-carrying path.

Why not the linear-handle shape (`accept_tls(l, cfg)` consuming a `tls_server_config` value): (1) smallest coherent surface — one ABI row appended at the tail, no row mutation, no new linear struct, no config table, no deinit extern; (2) server identity is install-once/serve-many, the embedder seam's own semantics, not single-use — a handle would borrow for the whole serve loop while the embedder override would silently ignore it; (3) the handle faces' linearity exists because their table keys own OS resources a deinit must close; a loaded cert/key pair owns no OS resource, so the handle would be linearity bookkeeping with nothing to close.
Verification note (machine-made, 2026-12-11, lane-tls final loop): before the seam a CLI-run server answered "tls refused: the host installed no server config"; after it, `ds run serve3.ds` (tls_server_config + net_listen + accept_tls + recv/send/close_conn) answers `curl -sk https://127.0.0.1:18445/` with HTTP 200, body "hello from ds tls", and the server echoes `REQ:GET / HTTP/1.1`. Precedence holds end to end: the embedder pin wins, the source install backs it, both absent keeps the original refusal.