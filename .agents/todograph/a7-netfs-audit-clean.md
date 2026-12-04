---
id: a7-netfs-audit-clean
description: "Lane a7 audit: the world-op runtime face and the @std net/fs faces read and probe-verified clean; records the probe names and the residual unprobed surface"
status: done
priority: 2
type: task
tags: [audit, net, fs, executor]
assignee: lane-a7
created_at: 2026-12-03T04:25:30.033995034Z
updated_at: 2026-12-04T08:34:45.210738036Z
done_at: 2026-12-03T04:25:30.033995034Z
---
Read-audit of the world-op runtime face at main 53c32a7d (lane a7, 2026-12-03), full matrix clean; no defect card is owed from this round. Reading verdicts: `crates/ds-vm/src/reactor.rs` (packed 12-byte epoll_event spelling, EEXIST same-token re-aim tolerance, ENOENT/EBADF-tolerant deregister, EINTR empty answer, multi-event batch token precision), `crates/ds-vm/src/sched.rs` (re-armed staleness judged by the row's recorded deadline, tokens never reused), `crates/ds-vm/src/vm/wait.rs` (a poll failure fails standing IO waits with the refusal span while timer-only waits stay paid, the close seam's wake gate, the bridge twin completion gate), `crates/ds-vm/src/net.rs` + `net/conn.rs` + `net/raw.rs` (NetClass mapping, try_recv/try_send partial drain, staged connect key migration, Listeners table), `crates/ds-vm/src/fsys.rs` + `native/io.rs` (monotonic idempotent-close Files table, six-class io mapping with the io_other fold, refusal-style 1 MiB read cap, negative offset/length guards), `crates/ds-vm/src/vm/race.rs` (deadline door raising the nursery cancel, cut at the park, resolve per the outcome), and the reference class tables match the implementation.

Probe verdicts, sequential executor, each run against a live python listener set (ports 41790-41798): probe_fs1 (odd paths, EOF edges, double-handle cursors, write+seek read-back, unlink-while-open, mkdir/remove rounds) clean; probe_net1/1b/1c/1d (refused, recv(0)/recv(-5) refusal, partial reads, invalid UTF-8, post-RST recv/send, mid-message close, echo string+bytes, addr_in_use, 3s connect timeout) clean; probe_fanout — 8 fibers each holding one connection parked in net_recv, the server sending "fan-i" per connection 50ms staggered, every fiber woke on its own token with its own intact payload, arrival order followed the send stagger, no cross-token confusion, all 8 connections closed — pass twice; probe_cutrace — a timeout(500ms, thunk) racer parked in net_recv on a never-sending server was cut at the park when the deadline fired, the owner received the io timed_out member at the parked call, the racer's kept-frame net_handle deinit fired at the cut (the server observed the peer's clean close about 1ms after the deadline), a within-deadline racer delivered its answer span whole, and a post-cut echo roundtrip stayed clean — pass twice. The `--multithread-executor` face is outside this round: the parallel MC lane's shadow-bounce finding owns that side, and the sequential race machine probed here is unaffected by it.

Residual unprobed surface for a future round: multi-accept concurrency (several fibers parked in net_accept at once), a nursery-boundary cancel cutting a child holding an open file or connection (the deadline cut covers cut_race_racer alone), pooled context (fork-join) snapshot-strip refusal diagnostics, an `--multithread-executor` parity rerun over this round's probes, permission_denied on a 0600 file (needs a non-root run), and the partial-write re-wait path against a slow send buffer. This card is the record of the clean surface; do not redo this round's readings or probes without a change in the audited sites.


## 2026-12-04: the argument-guard class mapping corrected (lane nativeaudit)

The net face's caller-side argument guards answered `net_err::refused`, which the taxonomy reserves for a peer's connection refusal: `net_connect`/`net_listen` with a port outside the `u16` vocabulary and `net_recv`/`net_recv_raw` with `max_bytes < 1`. All three now answer the family floor (`net_other`), matching the process face's own `max_bytes` guard (`io_other`, pinned in `crates/ds-vm/src/proc.rs`) and `http_get`'s URL guards, and matching the refusal path the parked-completion floor states in `vm/wait.rs`.

The class rule, so the next lane does not re-derive it: a class names the failure the caller's operation met, never the layer that raised it — `refused` is the peer's connection refusal alone, a deadline is `timeout`, a bound address `addr_in_use`, a mid-flight teardown `reset`, and every failure no class discriminates (a caller-side argument the vocabulary cannot spell included) folds into the `*_other` floor carrying the message.

The flipped pin: `net::tests::the_listener_table_names_its_classes` asserted `listen_tag(65536) == PLATFORM_NET_REFUSED` ("a port out of range names the refused class"); it now asserts `PLATFORM_NET_OTHER`. The guard mapping is pinned twice more: `argument_guards_floor_on_net_other` (the three net guards) and `the_non_positive_read_bound_floors_on_both_faces` (the io/net twins of one guard shape, so the pair cannot drift apart again). Nothing else in this card's round is re-opened: the probes and readings above stand.

## 2026-12-04 (lane osaudit): the response body and the listed name refuse their short forms

Two defects on this card's clean surface, both landed with pins (the readings and probes above stand):

- `net::parse_response` truncated a body to `body.len().min(content_length)`, so a response the peer cut short answered the partial bytes as the whole payload in every `http_get`/`https_get` (blocking and parked share the finish). It now refuses with `UnexpectedEof` ("response body truncated: announced N bytes, saw M"), floored on `net_other` by the class mapping; bytes past the count stay the connection's next message (`net::tests::a_truncated_body_refuses_its_short_read`).
- `fs_list` spelled each entry as `to_string_lossy`, listing a name the caller can never address back (Linux). A name no string carries now refuses the listing on `io_other`, the process face's "never silently mangled text" rule read over paths (`native::io::tests::an_unrepresentable_entry_name_refuses_the_listing`, `#[cfg(unix)]`).

Residual EINTR sides of this face (blocking accept, the connect probe, the plain try_recv/try_send) and the unprobed non-Linux legs are recorded on card `osaudit-residuals`.
