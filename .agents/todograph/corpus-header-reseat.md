---
id: corpus-header-reseat
description: Main is red on seven ds-check corpus tests - the ambient re-seat edited corpus files but the staged member headers were not re-staged
status: done
priority: 0
type: task
tags: [review-2026-12-01, conformance]
assignee: lane-m
created_at: 2026-11-30T22:41:58.238194866Z
updated_at: 2026-11-30T22:54:18.159228064Z
done_at: 2026-11-30T22:54:18.159228064Z
---
Found during the 2026-12-01 round integration: main is red on the ds-check corpus family since the ambient lane's corpus re-seat (commit 3557e9e4) - seven failures: conformance_gate (types_hybrid, pattern_dispatch, extraction_family), resolve::conformance_types_hybrid_resolves_fully, effects::effects_nursery_rows_match_the_record, and the siblings parse lane reported. Root cause: the corpus .ds files were edited to ride the merged ambient's declarations (row/config/response/urls and item_stages positional headers), but the staged member headers beside the entries (the item 114 pin layout) were not re-staged over the new files. Re-stage the headers the way the staging harness dictates (find the generator - the corpus headers are checked-in pins, regenerate them through the house flow, never hand-edit), get all seven green, and confirm the ambient lane's conformance edits themselves stay intact (they are load-bearing for the C1 unification).
Done on lane/r2-fixc (33f5af23, 2026-12-01): all seven ds-check corpus tests green, full -p ds-check 558/558. The drift was a mirror set, not the corpus content: types_hybrid.ds's header still listed the removed config declaration, the ds-check gate tests' ambient stubs and the resolve fixture declared the old file-owned config, and the effects row record still counted the urls const/response struct. Re-staged the mirrors (header line per the README grammar, config declared in the four stubs, nursery counts 7/9); the ambient lane's corpus content is byte-identical. Integration note: ds-cli's package family + one conformance test (55 tests) still red at clean HEAD with 'the checked-in ambient artifact does not verify' - the checked-in ambient.dsmod needs the end-of-round regeneration chain (gen-ambient-dsi then gen-ambient-dsmod last) on the merged tree; pre-existing, untouched by this lane.