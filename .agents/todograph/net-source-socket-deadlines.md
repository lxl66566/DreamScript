---
id: net-source-socket-deadlines
description: "No source-level socket deadlines: timeout(nanos, () => recv(h)) refuses DS4009 on the borrowed deinit-carrying capture; reads inherit a fixed host bound"
status: in_progress
priority: 1
type: task
tags: [net, vm]
assignee: lane-sock
created_at: 2026-12-10T20:31:55.63874502Z
updated_at: 2026-12-10T21:08:42.899922274Z
---
Review finding #8 (lane, /tmp/dsprobe-net/repro_capture.ds). `timeout(nanos, () => recv(...))` and the `accept` twin refuse DS4009 because a deinit-carrying value is captured from a borrow, so a user cannot set a per-read or per-accept deadline; sockets inherit the host's fixed bound. The borrowed-capture staging is the trigger, but the user-facing gap is a source-level deadline surface (deadline members or a deadline parameter on recv/accept); the select/timeout composition (card 80-2) composes once the capture lowers. P1 per the intake triage.

Route decision (machine, 2026-12-11): Route A lands — deadline members on the net face. The deadline/park machinery (WorldWait wheel rows, wait_error_span's timeout answers, net natives' NativeResult::Park flow) already exists end to end, so members are additive; Route B (owned move-capture in timeout thunks) brushes the capture/claim seam card copyable-claim-spend-early-deinit just reworked and would still move the linear handle out of the caller. Members mirror the chan deadline twins' argument order (receiver, nanos, payload).