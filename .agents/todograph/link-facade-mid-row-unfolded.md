---
id: link-facade-mid-row-unfolded
description: "A facade re-exporting the origin's trait and head folds no third-party row: a mid's impl over the origin head never folds through the re-exporter"
status: open
priority: 3
type: task
tags: [link, diag]
created_at: 2026-12-07T22:54:48.024761548Z
updated_at: 2026-12-07T22:54:48.024761548Z
---
Repro: @origin declares trait `paint` + head `bead` with no impl; @mid `pub import @origin (paint, bead)` and `impl paint for bead`; @facade `pub import @mid (paint, bead)`; the consumer imports @facade alone and dispatches `bead.paint()` -> DS2013 with the note "an impl row crosses only when the origin package's own compile serves it". Verified 2026-12-08 over the fixed tree (lane-tprows): the fold in `crates/ds-cli/src/package.rs` carries the ORIGIN's own rows beside the direct package's and its comment spells the exclusion — "the re-exporter's OWN impls over the origin's declarations stay out". The landed serving fix (link-third-party-trait-rows-unserved) made the row cross into any compile that imports @mid itself; only the facade-only chain stays unserved.
Expected: the mid's third-party row folds beside the origin's with the MID's own link position and `name@version` stamp (it is the mid's row, not the origin's), so the facade-only consumer dispatches it and the link layering adjudicates it unchanged. Fix shape: extend the fold loop to carry each re-exporter's own third-party rows under their own stamps; the election needs no change.
