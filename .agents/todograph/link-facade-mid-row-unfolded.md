---
id: link-facade-mid-row-unfolded
description: "A facade re-exporting the origin's trait and head folds no third-party row: a mid's impl over the origin head never folds through the re-exporter"
status: done
priority: 3
type: task
tags: [link, diag]
assignee: lane2-facade
created_at: 2026-12-07T22:54:48.024761548Z
updated_at: 2026-12-08T04:01:16.792463579Z
done_at: 2026-12-08T04:01:16.792463579Z
---
Repro: @origin declares trait `paint` + head `bead` with no impl; @mid `pub import @origin (paint, bead)` and `impl paint for bead`; @facade `pub import @mid (paint, bead)`; the consumer imports @facade alone and dispatches `bead.paint()` -> DS2013 with the note "an impl row crosses only when the origin package's own compile serves it". Verified 2026-12-08 over the fixed tree (lane-tprows): the fold in `crates/ds-cli/src/package.rs` carries the ORIGIN's own rows beside the direct package's and its comment spells the exclusion — "the re-exporter's OWN impls over the origin's declarations stay out". The landed serving fix (link-third-party-trait-rows-unserved) made the row cross into any compile that imports @mid itself; only the facade-only chain stays unserved.
Expected: the mid's third-party row folds beside the origin's with the MID's own link position and `name@version` stamp (it is the mid's row, not the origin's), so the facade-only consumer dispatches it and the link layering adjudicates it unchanged. Fix shape: extend the fold loop to carry each re-exporter's own third-party rows under their own stamps; the election needs no change.
handoff to lane2-facade
Adjudication (machine-made, 2026-12-08): a selected re-export folds every chain re-exporter's own impl/inherent rows into the consumer surface under the re-exporter's own link position and `name@version` stamp, with each chain name added to positions/order so the dep list carries it; the origin fold and the election stay unchanged. A row over the origin's declarations is the re-exporter's row when the re-exporter declared it, so folding it through the chain does not re-serve another package's rows and does not reopen the 2026-11-30 no-re-serve adjudication.
Landed (machine-made, 2026-12-08, lane2-facade, commit `fix(cli): a selected re-export folds the re-exporter's own served rows`): `ForeignEntry`/`Export` carry the direct re-export source's link name (`via`), and the surface builder in `crates/ds-cli/src/package.rs` walks the selected export's chain hop by hop, folding each chain package's own rows beside the origin's. Pins: `a_facade_only_consumer_serves_a_chained_re_exporter_impl_row` (facade-only consumer answers the mid's row end to end) and `two_chained_re_exporter_impls_of_one_head_refuse_naming_both` (two chain re-exporters' conflicting rows over the same facade refuse DS2048 naming both `name@version`); the existing origin-fold pins pass byte-identical. Full `ds-mod`/`ds-check`/`ds-cli` suite green (1741 tests).
