---
id: fe-worker-panic-payload
description: The parse worker's catch_unwind drops the panic payload; the DS1021 diagnostic should carry the panic message so a parser bug is diagnosable
status: done
priority: 3
type: task
tags: [review, parse, diagnostics]
assignee: lane-fefix
created_at: 2026-12-04T04:25:00Z
updated_at: 2026-12-04T04:29:13.153507711Z
done_at: 2026-12-04T04:27:28.982746189Z
---
Fresh-eyes review of the front-end trio (2026-12-04). crates/ds-parse/src/worker.rs:134-137 maps a grammar panic to `internal_error("the grammar panicked")` and discards the panic object entirely (`unwrap_or_else(|_| ...)`), so the only evidence of a parser bug is the source file the user happened to feed in; the panic's message, location, and backtrace are gone by the time the DS1021 diagnostic renders. The panic payload is reachable in-process (`payload.downcast_ref::<&str>()` / `<String>()`, plus `std::panic::Location` via a `PanicHookInfo`-free `catch_unwind` chain or a thread-local hook if a location is wanted), and the diagnostic already has a `detail` slot (`internal_error(detail)` at worker.rs:84) the payload fits without a shape change.
Proposed slice: extract the payload's string form in `serve` and fold it into the internal error's detail ("the grammar panicked: <msg>"), with a worker test that forces a panic (like the existing REFUSE_SPAWNS pin) and asserts the message text reaches the diagnostic; keep the degrade path (non-string payloads) on the current bare spelling.
Landed 2026-12-04 (lane/fefix, f0a53b2d): `serve` now extracts the payload's string form (`&'static str` then `String`) into `panic_detail` and folds it into the detail ("the grammar panicked: <msg>"); non-string payloads keep the bare spelling. The worker test `a_grammar_panic_carries_the_panic_message` forces a panic through a `#[cfg(test)]` static `FORCE_GRAMMAR_PANIC` (a thread local cannot reach the worker thread) and pins the message text. No panic location is carried: the payload alone keeps the diagnostic shape change-free.