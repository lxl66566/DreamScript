---
id: midaudit-meta-mint-test-dup
description: "The Mint allocator's test module exists verbatim twice: derive.rs and derive/mint.rs both run the same two tests"
status: done
priority: 3
type: task
tags: [ds-meta, tests]
assignee: lane-midfix
created_at: 2026-12-04T04:39:17.223475813Z
updated_at: 2026-12-04T04:46:07.039616029Z
done_at: 2026-12-04T04:46:07.039616029Z
---
Fresh-eyes audit of the middle layer (lane/midaudit).

crates/ds-meta/src/derive.rs:415-460 and crates/ds-meta/src/derive/mint.rs:1110-1157 carry byte-identical `mod tests` blocks (`a_fully_covered_item_span_degrades_instead_of_looping`, `the_mint_spends_free_spans_in_order`) over the same hand-built `Mint` values. The tests exercise the mint allocator, so the mint.rs copy is the home; the derive.rs copy is dead duplication that must stay in lockstep with any Mint behavior change for no reason.

Proposed slice: delete the derive.rs test module (its imports `use super::{Mint, Span}` reach the mint only through the parent re-export). No behavior change; `cargo nextest run -p ds-meta` stays green.