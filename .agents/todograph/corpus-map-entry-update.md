---
id: corpus-map-entry-update
description: "Move real_log_analysis.ds's hand-rolled get-match-set increments onto @std map update: the entry transform never runs under the corpus gate"
status: done
priority: 2
type: task
tags: [conformance, corpus, std]
assignee: r18corpus2
created_at: 2026-12-13T19:55:05.608399626Z
updated_at: 2026-12-13T21:03:55.851691494Z
done_at: 2026-12-13T21:03:55.851691494Z
---
# corpus-map-entry-update

## Current state

The @std map entry transform `update(key, default, f)` (97179f22) is fixture-only: fixtures/map_entry.ds pins the one-call increment, the put-if-absent spelling, the match-get-then-set fallback and the COW alias face. The corpus never calls it — maps_surface.ds pins set/get/len and the overwrite but never `update`, and real_log_analysis.ds:165-173 and :206-212 hand-roll exactly the get-match-set increment the member composes.

## Next slice

Move real_log_analysis.ds's two hand-rolled get-match-set walks onto `update`, keeping the program's five-number record and byte-identical goldens. The member's default-over-absent-key and alias-invisible faces then answer inside a real workload instead of only inside the fixture.

## Accept

The corpus gate runs `update` under `ds run` with pinned goldens; fixtures/map_entry.ds unchanged; the docs/en/conformance-coverage.md matrix row re-classified CORPUS in the same landing.

## Landed (2026-12-14, lane r18corpus2, 50525f5a, base b8806264)

Both hand-rolled get-match-set walks ride the entry transform: by_minute's per-minute increment (the key read once, the transform's bump capturing the entry's own error flag) and service_stats's per-service error/latency fold (the service name and the latency pair bound once per entry, the transform carrying the name into the answer's field, the seed row's name field empty and inert). The log-analysis golden stayed byte-identical (the live run's bytes equal the pinned golden, no golden edit); fixtures/map_entry.ds untouched; the coverage matrix row 2 re-classified CORPUS in the same landing. Gates: clippy -p ds-cli -D warnings clean, nextest -p ds-cli -j 4 1072/1072 green (the pre-existing main doc-drift pin the_reference_is_the_dumpers_own_bytes excluded: ambient.ds 89388a27 landed after the reference's e1fd4b9a regen — the regen belongs to a std lane, reported).

FINDING (tier-1, pre-existing on main b8806264, reproduces with the lane's changes stashed; open, owes its own VM/lower card): a loop-body binding flowing into one call in two argument positions — one landing as a plain string parameter, the other inside a struct literal built at the call site — trips a dec/claim imbalance on the second pass: `trap: reference 1 names no heap object` at the call, a heap.rs subtract-overflow, or the rc collector's `a stored element reference is live` panic, size-dependent. Minimized, no map, no ambient, no lambda needed: a while loop whose body re-declares `const s = "api"` and calls `take(s, stat { service: s, requests: i })` — the first pass answers, the second traps inside the callee. Clean spellings: the same call outside the loop or with the const bound outside it; either position alone; the same word captured by a lambda instead; two plain string parameters sharing it; the direct `set` member with the shared word. The migration's first service_stats spelling read the entry's name twice into one update call and hit exactly this (by_minute's single-key-read walk never met it); the landed spelling dodges, and the honest double-read spelling is what the fixing lane's corpus regression item should pin.
