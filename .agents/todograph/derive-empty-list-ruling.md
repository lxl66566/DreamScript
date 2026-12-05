---
id: derive-empty-list-ruling
description: An empty derive list (`#[derive]`, `#[derive()]`) is accepted and silently dropped; decide legal no-op versus a refusal naming the ruled set
status: open
priority: 3
type: decision
tags: [derive, surface, decision]
created_at: 2026-12-05T23:10:00.000000000Z
updated_at: 2026-12-05T23:10:00.000000000Z
---
Found 2026-12-05 (lane r5-metaudit). `#[derive]` and `#[derive()]` both parse, expand to nothing, and report no diagnostic: `expand_item` keeps exactly the arguments that refused, so a derive attribute with no arguments leaves the tree at `crates/ds-meta/src/derive.rs:292` with nothing to push, and the attribute disappears silently. The crate's own boundary statement is "a derive attribute the admitted set has not implemented refuses at the CHECKER with a structured diagnostic naming it — never a silent drop" (`crates/ds-lower/tests/derive_refusal.rs:1`), so an empty list is the one spelling that reaches the expansion and drops without a word; `crates/ds-meta/tests/expansion_identity.rs:19` already carries `#[derive()]` as a fixed-point case but asserts nothing about its diagnostics.

Ruling needed: either an empty list is a legal no-op (Rust accepts `#[derive()]`; record it in the tutorial's derive paragraph and leave the code) or it refuses with the existing vocabulary diagnostic (`derive.rs`'s `unknown` note already prints `RULED_SET`; a dedicated message would say the list names nothing). The refusal is the smaller change but changes accepted source; a no-op keeps the silence. `has_expansion` still counts the attribute (`derive.rs` gate), so an empty list costs one expansion pass per tree and nothing else.
