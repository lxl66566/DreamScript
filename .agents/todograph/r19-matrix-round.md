---
id: r19-matrix-round
description: "conformance-coverage re-audit against 23a777ca0: rows 26-29 land, row 3 re-staged through lists_refusal, counts 25 to 29, keyed README row flipped to render"
status: done
priority: 2
type: task
tags: [audit, conformance]
created_at: 2026-12-15T03:17:28.985652127Z
updated_at: 2026-12-15T03:17:29.008606813Z
done_at: 2026-12-15T03:17:29.008606813Z
---
# r19-matrix round

Machine re-audit of docs/en/conformance-coverage.md against main 23a777ca0 (window delta 52626a16..23a777ca0), lane r19-matrix, 2026-12-15.

Rows 26-29 landed (keyed serving tier + wide-element container render CORPUS, float unary negation NEGF64 CORPUS, comptime NaN embed refusal GAP, fail-side dispatch mark GAP); row 3 reworded for the lists_surface/lists_refusal split; rows 16-22 re-verified — none names the keyed floor as a refusal face (row 17's root door is the tier-2 root boundary's span answer, verified in crates/ds-cli/tests/tier2_run.rs and the ds-jit differential, unrelated to the keyed union). Counts 25→29 (CORPUS 21, FIXTURE-ONLY 3, GAP 5). The conformance/README.md beltimpl_keyed_union_floor.ds row flipped to the render face (run answers `1` exit 0, check exit 0, re-verified through the binary and `--tier2`).

The coordinator-supplied hash e47e277ea is not locatable in 52626a16..23a777ca0; the keyed render landing verified as 7df71b179 (keyed copies, the floor flip) plus 6cf645956 (the unionlift corpus file).

Spot checks (all green): DS2001 union-hole show (conformance.rs `the_wide_element_container_seat_renders_re_seated` + binary stderr), DS2001 mixed literal and DS2017 range-only in (binary `ds check conformance/lists_refusal.ds` + ds-check conformance_gate), DS4009 for-in record (binary: run exit 1, check exit 0), DS3005 blanket (binary + conformance_gate `trait_default_refusal_stages_the_blanket_rejection`), DS2001 narrow-kill (binary + conformance_gate), comptime NaN embed diagnostic (ds-comptime `a_nan_answer_refuses_at_the_embed`). Targeted nextest 16/16: beltimpl_reseat_e2e and unionlift_faces_e2e whole, the ds-check refusal gates, the float negation golden, the wide-seat gate test, the ds-lower keyed faces.

status.md cross-check (M8/M3, read-only): no contradiction. M8's tier-pair claim holds for the conformance.rs goldens; the beltimpl_*/unionlift_* corpus goldens ride the ds-cli e2e suites with no tier twin (a manual `--tier2` drive answers the keyed golden identically) — a scope nuance, recorded in row 26's gap column, no status.md edit needed. M3's arithmetic row is int-scoped and does not carry the float unary minus face (07ab11153) — an absence, not a contradiction.

Residuals outside this lane's redline, for whoever owns them next:

- conformance/README.md's unionlift_container_show_wide.ds row still says "the wide-union negative leg keeps the keyed floor"; the keyed floor file now renders, and the negative leg is suite-pinned (crates/ds-lower/tests/derive_show_cover_e2e.rs's wide two-application-head belt refusal) plus the conformance gate's inline union-hole program.
- crates/ds-cli/tests/beltimpl_reseat_e2e.rs's file-header doc comment still says "the keyed tier's floor stays the payloaded union's honest refusal", stale against the file's own `the_keyed_union_element_renders_through_the_serving_copies` test.
- The tier-pair twin rides only the conformance.rs run-golden set; whether the beltimpl/unionlift e2e goldens should join the leg is a follow-up question for the tier-2 lane.
