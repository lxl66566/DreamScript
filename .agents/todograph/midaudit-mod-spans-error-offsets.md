---
id: midaudit-mod-spans-error-offsets
description: parse_debug_spans points several malformed() errors at the section's first byte instead of the offending row
status: done
priority: 3
type: task
tags: [ds-mod, diagnostics]
assignee: lane-midfix
created_at: 2026-12-04T04:39:21.287811672Z
updated_at: 2026-12-04T04:45:28.771509445Z
done_at: 2026-12-04T04:45:28.771509445Z
---
Fresh-eyes audit of the middle layer (lane/midaudit).

crates/ds-mod/src/read.rs:654, 658, 670 build `malformed(offset, ...)` for the per-row debug-spans validation classes (a span function index overflowing u32, function rows out of order, a row naming a function past the table) using the section's start `offset` rather than the byte the reader stands at — unlike the sibling per-region errors, which correctly use `at = p.abs()`. The structured diagnostic's primary span therefore lands on the section's first byte, not the corrupt row, so a user repairing a hand-damaged dsmod gets pointed at the wrong place.

Proposed slice: thread `at = p.abs()` through those three sites like the region loop does. Error-path only, no byte-format change, no artifact reseat beyond the build-id fold every source edit triggers anyway.