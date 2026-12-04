---
id: deriveaudit-expansion-residuals
description: The derive expansion's written-span contract and show's attribute-span receiver carry no pins
status: done
priority: 3
type: task
tags: [ds-meta, tests]
assignee: lane-derivepins
created_at: 2026-12-04T09:37:43.327343713Z
updated_at: 2026-12-04T13:24:54.147Z
done_at: 2026-12-04T13:24:54.147Z
---
Fresh-eyes audit of the derive engine and its reflection surface (lane/deriveaudit). The round landed the expansion's identity contract (a spent derive argument leaves its attribute, so expanding an expanded tree synthesizes nothing; pinned in `crates/ds-meta/tests/expansion_identity.rs`) and the `==` refusal's argument span (`metaudit-derive-eq-refusal-span`, closed here). Both residual pins landed on lane/derivepins.

`written_use_spans` (`crates/ds-meta/src/derive/mint.rs`) is the contract `ds-lsp`'s rename reads to tell a written occurrence from a minted one, and nothing pinned it end to end. `crates/ds-meta/tests/expansion_spans.rs` walks one expanded tree carrying every family over a struct, an enum, and a tag (the driver pair beside them) and asserts each synthesized member fn, target, trait reference, and receiver sits inside the attributed declaration's byte range, outside `written_use_spans`, and distinct from every sibling node's — the reason one `Mint` per attributed item exists rather than one per family. A companion test pins the set the walk reads back against the declaration it covers (its name, its fields' names, and their types), and a family test pins that every name of the derive vocabulary expands, so the walk never narrows to a surviving subset. Handing the target `attr.span` instead of a minted one fails the walk, so the assertions bind.

`show`'s receiver is the one synthesized node that keeps a written span: `show_member` passes `attr.span` into `self_param` where `ord`/`hash`/`clone`/the codec delegations mint theirs. Ruled 2026-12-04: keep that documented shape — the receiver carries the same anchor the synthesized impl item carries — and close the allocator gap instead. `Mint::new` now inserts every attribute span of the item beside the item's own span and its written uses, so no minted node can land on the anchor; `the_skip_list_covers_the_items_attributes` (mint's test module) pins the skip list, and `the_show_receiver_keeps_its_attributes_span` pins the receiver and that no other node repeats the anchor. Minting the receiver instead would have left the attribute anchor itself allocatable, the reason the skip list is the complete fix.

Split off rather than left as prose: `show`'s synthesized match arms, patterns, and string parts reuse the written case and field spans, which the pinned four nodes do not cover (`deriveaudit-show-arm-written-spans`).
