---
id: lsp-diagnostics-split-publish
description: "Diagnostics publish resolve+check from the linked package's linking value but linearity/platform/pooled from the query values: two resolutions in one publish"
status: done
priority: 3
type: task
tags: [lsp]
assignee: unassigned
created_at: 2026-12-03T18:47:47.366371196Z
updated_at: 2026-12-03T18:47:47.366371196Z
---
Review of 59b1f21d: Session::diagnostics publishes the resolve and check classes from the linked package's linking value but reads linearity, platform, and pooled classes from the package-free query values. If the link pass changes what those passes see over the same trees (an imported impl, a platform row), the classes can disagree inside one publish. Likely benign while those passes hold only per-held-document findings; the seam split is the record. Related residual already on lsp-linked-import-diagnostics's body: definition, completion, signature_help, and semantic tokens still read the package-free query package and answer nothing over a linked name, so hover resolves an import while go-to-definition answers empty and the two def-id spaces diverge per feature.

## Landed (2026-12-04, lane lspfix)

`Linking` now carries all six classes: the graphless session fills the affine/platform/pooled trio from the query values (its one resolution, unchanged behavior), and the linked session computes them over the linked bundle in `Session::link` — `linearity_check`/`linearity_check_served` over the bundle's own tables (the merged-ambient served prefix decided exactly as the query value decides it), `effects_of_resolved` + `check_platform` over the linked resolve (the surfaces' carried rows color callers), and `check_pooled_bodies` over the linked analyzed. `diagnostics` chains from the one `Linking` value; the query values' second resolution is gone. Pin: `tests/sync.rs` `the_linked_publish_answers_the_affine_class_over_one_resolution` — an import-tier session whose surface serves `fn take(v: file_handle) -> int` (the ambient's own non-copyable struct, so the sig's parameter type resolves and the affine layer tracks it); the second `take(s)` refuses "no longer usable" in the publish, absent when the affine class routes to the query values (red-checked). Investigation record: under the merged ambient (its platform provides every capability) the platform class cannot currently disagree, and the pooled hunt is ambient-name-keyed by name — the linearity seam is the one observable split today; the card's imported-impl and platform-row scenarios stay latent for embedder sessions over the core ambient. The related residual (definition/completion/answer nothing over linked names) stays on lsp-linked-import-diagnostics, untouched here.
