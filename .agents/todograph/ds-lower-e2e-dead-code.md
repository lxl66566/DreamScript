---
id: ds-lower-e2e-dead-code
description: ds-lower test union_head_conditions_e2e keeps an unused refuse_lowering helper; clippy -D warnings fails on it, fix or drop the helper
status: open
priority: 3
type: task
tags: [hygiene, clippy]
created_at: 2026-12-09T08:15:31.73710502Z
updated_at: 2026-12-09T08:15:31.73710502Z
---
Machine-noted 2026-12-09 by lane t2-arena-resume: the warning pre-dates the arena bracket landing and is visible on plain `cargo clippy -p ds-lower --all-targets` (crates/ds-lower/tests/union_head_conditions_e2e.rs:92, function refuse_lowering never used). Any lane touching ds-lower tests or CI clippy legs should fold the fix in.