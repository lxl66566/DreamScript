---
id: osaudit-residuals
description: "Lane osaudit residuals: EINTR on the accept/data paths, the connect-probe errno sides, and the unexercised non-Linux legs"
status: open
priority: 2
type: task
assignee: lane-osaudit
created_at: 2026-12-04T08:34:40.568819594Z
updated_at: 2026-12-04T08:34:40.568819594Z
---
Lane `osaudit` (2026-12-04): the OS-facing native surfaces (`fsys`, `net`, `proc`, `tls`, the io natives) audited for resource and robustness defects beyond the already-clean world-op matrix (card `a7-netfs-audit-clean` covers that round; do not redo its readings).

Landed in this round:
- `net::parse_response` refused a body shorter than its announced `Content-Length` instead of truncating to what arrived, so every `http_get`/`https_get` (blocking and parked alike) now answers `net_other` for a short read rather than a silently cut payload. Pin: `net::tests::a_truncated_body_refuses_its_short_read`.
- `Procs` gained a `Drop` running the kill-and-reap `close` over every standing entry. std's `Child` drop waits nothing, so a VM torn down mid-run left its children running and their pids as zombies while the table's own doc claimed the opposite. Pin: `proc::tests::a_dropped_table_reaps_its_children` (reads the pid's `/proc` entry).
- `fs_list` refused an entry name that no string carries instead of listing a `to_string_lossy` spelling the caller can never address back. Pin: `native::io::tests::an_unrepresentable_entry_name_refuses_the_listing`.

Residuals, none of them pinnable on this host as a live probe:
- `EINTR` is a failure span on the accept and data paths: `Listeners::accept` answers it as the failure (a host signal during a blocking accept turns a clean accept into a `net_other` span), `Listeners::try_accept` answers `Done(Err(..))` where the wait discipline would rather retry, and `Connections::try_recv`/`try_send` fold `Interrupted` into the class span (the blocking `send`/`Files::read_exact` are fine — std's `write_all`/`read_exact` retry). `net::exchange`'s read loop folds it the same way. No portable way to deliver a signal into one syscall deterministically: the fix should lift the errno mapping into a pure classifier (`start_connect`/`connect_done` shape) so the EINTR arm is pinned over synthesized errnos, not over a live signal.
- `raw_sock::start_connect`/`connect_done` treat `EINTR` as the attempt's failure; a non-blocking connect stays in flight across `EINTR`, so that errno belongs on the pending side with `EINPROGRESS`/`EALREADY`.
- The off-Linux `pipe_read` polling twin folds `EINTR` into the read error (`WouldBlock` and the stop flag it does handle).
- Platform legs not exercised on this host: the `Procs` drop pin reads `/proc` (Linux only) and the refused-name pin is `#[cfg(unix)]` — the Windows arms (where `into_string` refuses only lone surrogates, and `OpenProcess` would be the reap witness) stay unprobed.
