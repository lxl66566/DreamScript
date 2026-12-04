---
id: diagquality-convert-labels
description: Every ds-parse conversion diagnostic hardcodes the primary label 'here', so the caret names no node kind
status: open
priority: 2
type: task
tags: [audit, diagnostics, ds-parse]
assignee: lane-msgquality
created_at: 2026-12-04T14:24:00.000000000Z
updated_at: 2026-12-04T14:24:00.000000000Z
---
`Ctx::err` (crates/ds-parse/src/convert/mod.rs:316) attaches the primary label `here` to every conversion refusal, so the caret sits on the right bytes but names no construct: crates/ds-parse/src/convert/mod.rs:230 (top-level statement), :343 (operator chain), :451 (script/main collision), :746 (platform name), :922 (named const lambda), :1000 (extern bind target), :1131 (default argument), :1412 (trait member), :1518 (impl member), :1670 (foreign type name), crates/ds-parse/src/convert/type.rs:273 (negative pattern sign), crates/ds-parse/src/convert/lit.rs:44, :63, :75, :83, :114 (literal shape and escape), and crates/ds-parse/src/convert/expr.rs:334, :628, :638 (comparison chain, duplicate argument, argument order) all read as `here`. `Ctx::invalid` (convert/mod.rs:331) adds a second generic face, `malformed expression`, for every `Expr::Invalid` insertion. Slice: give `Ctx::err` a label parameter (or one helper per node family) so each call site names the node it refuses, and either name the placeholder's missing shape or retire the fallback once the mandatory grammar children prove it unreachable. The parse suite keys label counts and text; grep `self.err(` under convert/ and the `"here"` literal before landing.
