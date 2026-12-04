---
id: metaudit-derive-eq-refusal-span
description: The derive == refusal labels the whole attribute where every sibling name refusal labels the argument
status: open
priority: 3
type: task
tags: [ds-meta, diagnostics]
created_at: 2026-12-04T07:40:49.097247427Z
updated_at: 2026-12-04T07:40:51.590859827Z
---
Fresh-eyes audit of the metaprogramming layer (lane/metaudit). `eq_refused` (`crates/ds-meta/src/derive.rs`) labels the whole `#[derive(...)]` attribute ("remove `==` from the derive list") while every sibling name refusal labels the name's own argument span (`unknown(arg.span, name)`), so `#[derive(show, ==)]` points an editor at the attribute where the offending arg sits inside it.

Proposed slice: pass `arg.span` at the `"=="` arm, then pin the primary label's span in `crates/ds-meta/tests/conformance_derives.rs` (the corpus gate pins code and message alone today, so no refusal span is under test). A wider pass, if worth it, could pin every derive refusal's primary span by the rejected item's header stage.
