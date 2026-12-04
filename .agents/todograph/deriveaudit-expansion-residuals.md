---
id: deriveaudit-expansion-residuals
description: The derive expansion's written-span contract and show's attribute-span receiver carry no pins
status: open
priority: 3
type: task
tags: [ds-meta, tests]
assignee: lane-deriveaudit
created_at: 2026-12-04T09:37:43.327343713Z
updated_at: 2026-12-04T09:37:43.327343713Z
---
Fresh-eyes audit of the derive engine and its reflection surface (lane/deriveaudit). The round landed the expansion's identity contract (a spent derive argument leaves its attribute, so expanding an expanded tree synthesizes nothing; pinned in `crates/ds-meta/tests/expansion_identity.rs`) and the `==` refusal's argument span (`metaudit-derive-eq-refusal-span`, closed here). The residuals below stay open.

`written_use_spans` (`crates/ds-meta/src/derive/mint.rs`) is the contract `ds-lsp`'s rename reads to tell a written occurrence from a minted one, and nothing pins it end to end: the allocator's two tests hand-build `Mint` values, so no test states that a real derive's synthesized nodes avoid the declaration's written spans, nor that two families expanding one item mint distinct member-fn spans — the reason one `Mint` per attributed item exists rather than one per family. A pin walks one expanded tree of every family and asserts each synthesized member fn, target, and trait reference carries a span outside `written_use_spans` and distinct from its siblings'; the walk itself is the cost, since ds-parse carries no generic item visitor and ds-meta depends on no walker.

`show`'s receiver is the one synthesized node that keeps a written span: `show_member` passes `attr.span` into `self_param` where `ord`/`hash`/`clone` mint theirs. No table keys an attribute span today (the resolver records no name use for an attribute, and the synthesized impl item's own span is that attribute's), so the shape is harmless as it stands; it is however the one written span `Mint::new`'s skip list does not cover, so a minted node could land on it once an allocation pass grows that far. Either mint the receiver like every sibling family or add the item's attribute spans to the skip list — the second keeps the documented "the receiver keeps the attribute's span" shape and closes the gap.
