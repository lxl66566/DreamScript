---
id: osaudit-residuals
description: "Lane osaudit residuals: EINTR on the accept/data paths, the connect-probe errno sides, and the unexercised non-Linux legs"
status: done
priority: 2
type: task
assignee: lane-osaudit
created_at: 2026-12-04T08:34:40.568819594Z
updated_at: 2026-12-04T08:43:43.900945765Z
done_at: 2026-12-04T08:42:51.247256225Z
---
Lane `osaudit` (2026-12-04): the OS-facing native surfaces (`fsys`, `net`, `proc`, `tls`, the io natives) audited for resource and robustness defects beyond the already-clean world-op matrix (card `a7-netfs-audit-clean` covers that round; do not redo its readings).

Landed in this round:
- `net::parse_response` refused a body shorter than its announced `Content-Length` instead of truncating to what arrived, so every `http_get`/`https_get` (blocking and parked alike) now answers `net_other` for a short read rather than a silently cut payload. Pin: `net::tests::a_truncated_body_refuses_its_short_read`.
- `Procs` gained a `Drop` running the kill-and-reap `close` over every standing entry. std's `Child` drop waits nothing, so a VM torn down mid-run left its children running and their pids as zombies while the table's own doc claimed the opposite. Pin: `proc::tests::a_dropped_table_reaps_its_children` (reads the pid's `/proc` entry).
- `fs_list` refused an entry name that no string carries instead of listing a `to_string_lossy` spelling the caller can never address back. Pin: `native::io::tests::an_unrepresentable_entry_name_refuses_the_listing`.
- A host signal is no attempt's answer (2026-12-04, commit `e3b4bad7`): `EINTR` cuts a syscall with nothing moved, so the accept twins, `try_recv`/`try_send`, the blocking `recv` and exchange read, the threadpool bridge's accept/recv/send twins, and `pipe_read`'s platform shapes keep the wait standing (or retry the blocking call) instead of answering a spurious net/io failure span, and the parked connect's start and completion probe keep their row pending rather than closing a socket the kernel still completes. The errno sides are pure classifiers (`net::attempt_side`, `raw_sock::connect_state`), pinned over synthesized errnos through the test-only lever `net::inject_interrupts` (no live signal): `the_errno_sides_name_the_attempt`, `the_connect_errno_sides_name_the_attempt`, `an_interrupted_accept_keeps_the_queued_connection`, `an_interrupted_data_attempt_keeps_the_wait_standing`, `an_interrupted_exchange_read_retries`, `the_connect_row_stands_across_a_signal`, `an_interrupted_pipe_read_retries`.

Remaining leg (carded): the platform legs not exercised on this host — the `Procs` drop pin reads `/proc` (Linux only) and the refused-name pin is `#[cfg(unix)]`, so the Windows arms (where `into_string` refuses only lone surrogates, and `OpenProcess` would be the reap witness) stay unprobed, and the `pipe_read` retry arms off Linux (the unix poll twin and the Windows peek twin) ride the pinned classifier but no pin of their own runs here.
