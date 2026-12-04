---
id: toolaudit-lsp-hover-effects-split
description: LSP hover's effect row reads the package-free query values while its type reads the linked bundle (the publish path's healed split)
status: done
priority: 2
type: task
tags: [lsp, consistency]
assignee: lane-hoversplit
created_at: 2026-12-04T04:24:28.435761155Z
updated_at: 2026-12-04T04:28:46.45413835Z
done_at: 2026-12-04T04:28:46.45413835Z
---
Found by the toolaudit fresh-eyes lane (ds-lsp review).

Evidence: crates/ds-lsp/src/features.rs `hover` builds the checked-expression answer from `self.linking(file)?.analyzed` (the linked bundle, the one resolution a run of the document's graph takes), but the effect row it appends came from `self.db.get::<PackageEffects>(PackageId::new(0))` and the enclosing-definition fallback from `self.db.get::<EffectsOf>` - the query values' own package-free resolution. In a linked session (an import-surface graph the embedder serves), the two halves disagree: at an import-bound call the unlinked effects pass records no row for the span (a resolution-driven walk whose callee is unresolved there), so the hover answers a type with no row, or the enclosing definition's row off the unlinked analysis.

This is the same family card lsp-diagnostics-split-publish (done) fixed for the publish path: session::diagnostics reads linking.linear/platform/pooled, and Session::link computes the linked effects pass for platform/pooled alone.

2026-12-04 (lane-hoversplit, landed on lane/hoversplit): `Linking` now carries the linked effects pass (`Linking.effects: Arc<ds_check::Effects>`, the field the platform class already rode: `link` computes it once and both read it), the graphless branch fills it from the `PackageEffects` query value exactly as its other classes do, and hover's row (`row_at`) and enclosing-definition fallback (`Effects::of`) read it through `linking` - one request, one resolution. No query-surface change was needed.

The pin (tests/hover.rs `hover_answers_the_linked_bundles_effect_row`, the `member_import_session` fixture the affine publish test's `world_import_session` now delegates to) proves today's symptom was a wrong-row, not a miss: an import-bound call to a surface entry carrying a world row answered `~ pure` (the package-free pass records a pure row at the unresolved call's span), while the linked bundle's row is `~ world`. Post-fix the row answers `~ world` and the `~ pure` spelling never appears.