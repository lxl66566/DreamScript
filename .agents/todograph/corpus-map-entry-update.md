---
id: corpus-map-entry-update
description: "Move real_log_analysis.ds's hand-rolled get-match-set increments onto @std map update: the entry transform never runs under the corpus gate"
status: open
priority: 2
type: task
tags: [conformance, corpus, std]
created_at: 2026-12-13T19:55:05.608399626Z
updated_at: 2026-12-13T19:55:05.608399626Z
---
# corpus-map-entry-update

## Current state

The @std map entry transform `update(key, default, f)` (97179f22) is fixture-only: fixtures/map_entry.ds pins the one-call increment, the put-if-absent spelling, the match-get-then-set fallback and the COW alias face. The corpus never calls it — maps_surface.ds pins set/get/len and the overwrite but never `update`, and real_log_analysis.ds:165-173 and :206-212 hand-roll exactly the get-match-set increment the member composes.

## Next slice

Move real_log_analysis.ds's two hand-rolled get-match-set walks onto `update`, keeping the program's five-number record and byte-identical goldens. The member's default-over-absent-key and alias-invisible faces then answer inside a real workload instead of only inside the fixture.

## Accept

The corpus gate runs `update` under `ds run` with pinned goldens; fixtures/map_entry.ds unchanged; the docs/en/conformance-coverage.md matrix row re-classified CORPUS in the same landing.
