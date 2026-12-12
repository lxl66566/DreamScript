---
id: net-source-socket-deadlines
description: "No source-level socket deadlines: timeout(nanos, () => recv(h)) refuses DS4009 on the borrowed deinit-carrying capture; reads inherit a fixed host bound"
status: open
priority: 1
type: task
tags: [net, vm]
created_at: 2026-12-10T20:31:55.63874502Z
updated_at: 2026-12-10T20:31:55.63874502Z
---
Review finding #8 (lane, /tmp/dsprobe-net/repro_capture.ds). `timeout(nanos, () => recv(...))` and the `accept` twin refuse DS4009 because a deinit-carrying value is captured from a borrow, so a user cannot set a per-read or per-accept deadline; sockets inherit the host's fixed bound. The borrowed-capture staging is the trigger, but the user-facing gap is a source-level deadline surface (deadline members or a deadline parameter on recv/accept); the select/timeout composition (card 80-2) composes once the capture lowers. P1 per the intake triage.
