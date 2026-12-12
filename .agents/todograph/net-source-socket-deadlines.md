---
id: net-source-socket-deadlines
description: "No source-level socket deadlines: timeout(nanos, () => recv(h)) refuses DS4009 on the borrowed deinit-carrying capture; reads inherit a fixed host bound"
status: done
priority: 1
type: task
tags: [net, vm]
assignee: lane-sock
created_at: 2026-12-10T20:31:55.63874502Z
updated_at: 2026-12-10T22:07:52.586472828Z
done_at: 2026-12-10T22:07:52.586472828Z
---
Review finding #8 (lane, /tmp/dsprobe-net/repro_capture.ds). `timeout(nanos, () => recv(...))` and the `accept` twin refuse DS4009 because a deinit-carrying value is captured from a borrow, so a user cannot set a per-read or per-accept deadline; sockets inherit the host's fixed bound. P1 per the intake triage.

Route decision (machine, 2026-12-11): Route A lands — deadline members on the net face, mirroring the chan deadline twins' argument order (receiver, nanos, payload). The deadline/park machinery (WorldWait wheel rows, wait_error_span's timeout answers, net natives' NativeResult::Park flow) already existed end to end; Route B (owned move-capture in timeout thunks) brushes the capture/claim seam card copyable-claim-spend-early-deinit reworked and would still move the linear handle out of the caller.

Landing (machine, 2026-12-11, lane-sock, branch lane/r12-sock): five raw ops `net_recv_deadline`/`net_send_deadline`/`net_recv_raw_deadline`/`net_send_raw_deadline`/`net_accept_deadline` join the platform table; the parking tier arms the wheel at the source bound (the timeout span renders the caller's bound, not the host's), the bridge twins honor it, the blocking tier clamps to the configured ceiling (tighten only); stdlib handlers `recv_deadline`/`send_deadline`/`recv_bytes_deadline`/`send_bytes_deadline`/`accept_deadline`; artifacts and reference.md regenerated. Pins: ds-cli/tests/net_deadline_run.rs — recv_deadline cuts a silent peer then a plain recv lands the late write, send_deadline cuts on a saturated receiver, accept_deadline cuts a quiet listener; all through `ds run` under the reactor. Suites: ds-abi/ds-vm/ds-stdlib/ds-dsi 987 green; ds-lower/ds-check/ds-cli 2797+2 green (the 2 were this lane's own e2e cache races, fixed and green).

Residuals (machine, 2026-12-11): (1) the review's spelling `timeout(nanos, () => recv(h))` still refuses DS4009 — that is the thunk capture seam (Route B), composable with these members once it lowers; (2) the DS4009 pointer note to the deadline members was skipped as not-cheap: refuse_unowned_claim's refusal carries no receiver-type context, keying on the type name would thread stdlib names into the generic ownership path; (3) blocking-tier bounds tighten only (clamped to the configured ceiling), the parking/bridge tiers honor the full bound.

Lesson (machine, 2026-12-11): a new row inserted mid-array in ds-abi rows.rs scrambles the platform table's positional zip (rows yield in array order, indices must be ascending); the rows.rs test pins the contract and names the exact failure — append op rows after the last row of their module, never beside a same-module sibling.