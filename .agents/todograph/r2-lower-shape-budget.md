---
id: r2-lower-shape-budget
description: B11 the shape cache is not keyed by the current instantiation and the field-graph recursion budget restarts on two paths, letting SPAN_DEPTH_LIMIT be bypassed
status: done
priority: 2
type: task
tags: [review-2026-12-01, lower]
assignee: lane-i
created_at: 2026-11-30T21:41:35.089595301Z
updated_at: 2026-11-30T22:57:30.146062826Z
done_at: 2026-11-30T22:57:30.146062826Z
---
Review 2026-12-01 item B11. crates/ds-lower/src/shape.rs:804-806 caches shapes without keying the current instantiation, so a ONE generic body's walk leaks $t into later instantiations and the atom_shape_uncached refusal never fires; :1298/:1345/:1427 restart the field-graph recursion budget at 0 on the tuple and enum-application paths, so SPAN_DEPTH_LIMIT can be bypassed. Key the cache by the walked body/instantiation identity (the re-key pattern 18b53f0f used) and thread the budget through both paths.
Done at 6efde038 (lane/r2-lower). Both defects fixed in crates/ds-lower/src/shape.rs: the shape/word/atom/member-word caches now key by the active substitution's id beside the type (the mint-table keying), so a generic body's cached Raw word can no longer serve an instance body and the atom walk's variable-arm refusal is reachable again; the atom walk carries the field-graph depth (one level per nested tuple element and per enum-application case walk), so SPAN_DEPTH_LIMIT is monotone across shape kinds — a 36-deep tuple chain that lowered clean before now refuses typed, shallow chains still lower. Pins: shape.rs unit test an_instance_scope_never_serves_the_generic_variable_word (verified failing with the keying reverted) and width_limits a_span_nesting_past_the_budget_refuses_tuples_and_enum_applications. Cross-territory mechanical note: crates/ds-stdlib/src/ambient.dsmod regenerated via gen-ambient-dsmod (header pins the build identity; payload unchanged) — any ds-lower change needs this regen or every ds-cli ambient test fails. ds-lower 826/826 green; ds-cli 671/671 green excluding doc::the_reference_is_the_dumpers_own_bytes which is red at HEAD too (docs lane).