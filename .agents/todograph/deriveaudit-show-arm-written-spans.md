---
id: deriveaudit-show-arm-written-spans
description: The show family's synthesized arms, patterns, and string parts reuse written declaration spans
status: done
priority: 3
type: task
tags: [ds-meta, tests]
assignee: lane-showarms
created_at: 2026-12-04T13:24:54.147Z
updated_at: 2026-12-04T13:45:38.000Z
done_at: 2026-12-04T13:45:38.000Z
---
Fresh-eyes follow-up of the derive expansion's written-span pin (card `deriveaudit-expansion-residuals`, lane/derivepins). `crates/ds-meta/src/derive/show.rs` passes written declaration spans into synthesized nodes: `arm` stamps the enum case's own span on the `MatchArm`, on its `Pattern::Call`/`Pattern::Struct`, and on the `StrPart::Text` nodes the body spells, and `struct_body` stamps a field's span on the separators between its parts.

`written_spans` records only the case's and the field's name spans, so none of these collide with `written_use_spans`, and the pinned contract (member fn, receiver, target, trait reference: `crates/ds-meta/tests/expansion_spans.rs`) does not cover them. The expansion's stated invariant that every synthesized node mints from the shared per-item `Mint` therefore holds for those four nodes and not for these.

No table keys them today: the checker records binders by their own span, arm exhaustiveness reads atoms, a text part's span reaches no diagnostic, and the lowering reads `arm.span` for diagnostics and drop-scope bookkeeping alone. The honest close is either a minted discipline in `show`'s arm builders like `case_pattern`'s, or a pin that walks every synthesized pattern, arm, and string part — the walk ds-meta owns no generic item visitor for.

Landed (lane-showarms): `arm` and `struct_body` mint every node they synthesize — the `MatchArm`, its `Pattern::Call`/`Pattern::Struct`, and every `StrPart::Text` the body spells, the separators included — beside the path and binder spans that already minted, so the family's synthesized tree carries no written declaration span and the minting invariant holds for it. The pin extends to those nodes: `crates/ds-meta/tests/expansion_spans.rs` folds `show`'s arms, their patterns, and their string parts into the inside/outside/distinctness contract, and the walk reds on the old behavior at the first duplicated text part. `ds-lsp`'s rename contract needed no edit — its docs state the invariant generically rather than naming the four pinned nodes.

Residual: `case_pattern`'s pattern nodes and the compare, hash, clone, and codec families' `MatchArm` spans still carry the written case span. Nothing keys them either, so this stays the same class of deviation with no observable effect; a follow-up lands the minted discipline across those families and widens the pin to their arms.
