---
id: r2-lower-shape-budget
description: B11 the shape cache is not keyed by the current instantiation and the field-graph recursion budget restarts on two paths, letting SPAN_DEPTH_LIMIT be bypassed
status: open
priority: 2
type: task
tags: [review-2026-12-01, lower]
created_at: 2026-11-30T21:41:35.089595301Z
updated_at: 2026-11-30T21:41:35.089595301Z
---
Review 2026-12-01 item B11. crates/ds-lower/src/shape.rs:804-806 caches shapes without keying the current instantiation, so a ONE generic body's walk leaks $t into later instantiations and the atom_shape_uncached refusal never fires; :1298/:1345/:1427 restart the field-graph recursion budget at 0 on the tuple and enum-application paths, so SPAN_DEPTH_LIMIT can be bypassed. Key the cache by the walked body/instantiation identity (the re-key pattern 18b53f0f used) and thread the budget through both paths.
