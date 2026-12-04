---
id: deriveaudit-show-arm-written-spans
description: The show family's synthesized arms, patterns, and string parts reuse written declaration spans
status: open
priority: 3
type: task
tags: [ds-meta, tests]
created_at: 2026-12-04T13:24:54.147Z
updated_at: 2026-12-04T13:24:54.147Z
---
Fresh-eyes follow-up of the derive expansion's written-span pin (card `deriveaudit-expansion-residuals`, lane/derivepins). `crates/ds-meta/src/derive/show.rs` passes written declaration spans into synthesized nodes: `arm` stamps the enum case's own span on the `MatchArm`, on its `Pattern::Call`/`Pattern::Struct`, and on the `StrPart::Text` nodes the body spells, and `struct_body` stamps a field's span on the separators between its parts.

`written_spans` records only the case's and the field's name spans, so none of these collide with `written_use_spans`, and the pinned contract (member fn, receiver, target, trait reference: `crates/ds-meta/tests/expansion_spans.rs`) does not cover them. The expansion's stated invariant that every synthesized node mints from the shared per-item `Mint` therefore holds for those four nodes and not for these.

No table keys them today: the checker records binders by their own span, arm exhaustiveness reads atoms, a text part's span reaches no diagnostic, and the lowering reads `arm.span` for diagnostics and drop-scope bookkeeping alone. The honest close is either a minted discipline in `show`'s arm builders like `case_pattern`'s, or a pin that walks every synthesized pattern, arm, and string part — the walk ds-meta owns no generic item visitor for.
