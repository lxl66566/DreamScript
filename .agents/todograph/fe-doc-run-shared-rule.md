---
id: fe-doc-run-shared-rule
description: "The /// doc-run attachment rule lives twice (ds-parse convert and ds-fmt recovery); one shared spelling in ds-parse so the two cannot drift"
status: open
priority: 2
type: task
tags: [review, fmt, parse]
assignee: lane/feaudit
created_at: 2026-12-04T04:25:00.000000000Z
updated_at: 2026-12-04T04:25:00.000000000Z
---
Fresh-eyes review of the front-end trio (2026-12-04). The maximal-contiguous-own-line-`///`-run rule is implemented independently on both sides of the parse/fmt seam: ds-parse attach_docs walks it at crates/ds-parse/src/convert/mod.rs:100 (`walk_run`), :124 (`is_doc_line`), :195 (`starts_own_line`); ds-fmt recovers it at crates/ds-fmt/src/decl.rs:434 (`doc_run_after`), :456 (`is_doc_line`), :464 (`starts_own_line`), and its own comment states the drift contract verbatim ("the parse layer's spelling, so the recovery claims exactly the runs the parse layer's slots would"). A one-sided edit to either copy silently breaks the other: a comment run the formatter's recovery claims but the parse layer's slots do not (or vice versa) drops or duplicates doc lines in fmt output, and the corpus round-trip gate only catches it if a fixture happens to sit on the changed shape. Both crates already share the line-index source (ds_diag::line_starts_of), so the remaining shared seam is small.
Proposed slice: expose one doc-run query from ds-parse (e.g. `ds_parse::doc::run_above(src, line_starts, pool, anchor, floor)` plus the `is_doc_line`/`starts_own_line` predicates) built on the convert spelling, have convert/mod.rs and ds-fmt decl.rs both delegate to it, and add a differential corpus test: for every struct field and trait/impl member the fmt recovery must reproduce exactly the parse layer's attached `doc` slots.
