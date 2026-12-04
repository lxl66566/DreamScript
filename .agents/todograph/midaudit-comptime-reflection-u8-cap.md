---
id: midaudit-comptime-reflection-u8-cap
description: The comptime reflection table caps at 256 u8 indices and an overflow mislabels the refusal as a missing entry
status: done
priority: 2
type: task
tags: [ds-comptime, diagnostics]
assignee: lane-midfix
created_at: 2026-12-04T04:39:13.0981547Z
updated_at: 2026-12-04T04:43:43.92117674Z
done_at: 2026-12-04T04:43:43.92117674Z
---
Fresh-eyes audit of the middle layer (lane/midaudit).

`ds_vm::comptime::ComptimeType` indices are u8, and the evaluator's `Reflection::push` (crates/ds-comptime/src/lib.rs:874-877) drops the entry silently when the table reaches 256 rows: `u8::try_from(self.table.len()).ok()` returns None, which surfaces as `"`{}` has no reflection entry"` (lib.rs:871) or the comptime-argument stage error — a wrong-cause diagnostic for a package whose distinct reflected atoms, enums, and rendered composites exceed 255.

Proposed slice: widen the reflection index across the comptime natives (`Value::Tag` already carries a full i64 word, so the value tier costs nothing), or, if the u8 stays a locked contract of the reflection natives, refuse with an honest named cap (a dedicated message naming the 256-row reflection limit) instead of the missing-entry text. A pin lives in crates/ds-comptime/tests/comptime_e2e.rs over a package with 257 distinct reflected types.