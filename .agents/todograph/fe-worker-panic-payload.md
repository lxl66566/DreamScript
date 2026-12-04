---
id: fe-worker-panic-payload
description: "The parse worker's catch_unwind drops the panic payload; the DS1021 diagnostic should carry the panic message so a parser bug is diagnosable"
status: open
priority: 3
type: task
tags: [review, parse, diagnostics]
assignee: lane/feaudit
created_at: 2026-12-04T04:25:00.000000000Z
updated_at: 2026-12-04T04:25:00.000000000Z
---
Fresh-eyes review of the front-end trio (2026-12-04). crates/ds-parse/src/worker.rs:134-137 maps a grammar panic to `internal_error("the grammar panicked")` and discards the panic object entirely (`unwrap_or_else(|_| ...)`), so the only evidence of a parser bug is the source file the user happened to feed in; the panic's message, location, and backtrace are gone by the time the DS1021 diagnostic renders. The panic payload is reachable in-process (`payload.downcast_ref::<&str>()` / `<String>()`, plus `std::panic::Location` via a `PanicHookInfo`-free `catch_unwind` chain or a thread-local hook if a location is wanted), and the diagnostic already has a `detail` slot (`internal_error(detail)` at worker.rs:84) the payload fits without a shape change.
Proposed slice: extract the payload's string form in `serve` and fold it into the internal error's detail ("the grammar panicked: <msg>"), with a worker test that forces a panic (like the existing REFUSE_SPAWNS pin) and asserts the message text reaches the diagnostic; keep the degrade path (non-string payloads) on the current bare spelling.
