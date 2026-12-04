---
id: modaudit-dsi-def-resolve-scan
description: records decode resolves each callee def with a full def-table scan where the type tier answers O(1)
status: done
priority: 3
type: task
tags: [ds-dsi, performance]
assignee: lane-modaudit
created_at: 2026-12-04T07:31:30.721865753Z
updated_at: 2026-12-04T10:42:18.079861158Z
done_at: 2026-12-04T10:42:18.079861158Z
---
Fresh audit of the checked-prefix artifact (lane/modaudit).

`records/decode.rs::resolve_def` answers a bundle's callee name by scanning the whole package def table per row (name equality plus `value_namespaced`), refusing on a second match, while its sibling `resolve_type_def` answers through the package's own O(1) `lookup_type` / `lookup_case` / `foreign_type_def`. Every decoded place-store, res row, and call row pays the scan, and a body's rows all decode on the first replay of a generic template.

The scan is not obviously wrong — its ambiguity arm names a case a hash lookup hides (a `Case` kind counts as value-namespaced, so a case label and a fn of one name both match), and that arm is why the type tier needed a precedence rule instead. Proposed slice: measure the decode of the ambient bundle's largest template, then either build the name index once in `Ctx` (with the ambiguity decided up front, not per row) or retire the arm by proving the checker refuses the colliding declaration pair at DS2005.

Closed at d24a312b: `records/decode.rs::resolve_def` answers through the package's own value namespace (`lookup_value`) plus a walk of the link tier's minted rows, so the per-row def-table scan is gone and the ambiguity refusal stays.

Measured on the release profile (whole `decode_records` wall, 20k rounds x 3 batches per bundle, ambient composition): the `select_race` bundle 5.22us -> 4.48us (-14%), a 303-def package with a 100-call generic body 76.59us -> 46.24us (-40%). The ambient's largest template `scan` carries type-namespace def rows only, so it never reached the tier and stays flat (3.90us -> 3.93us).

Neither route as spelled: an up-front index over the def table costs 9.7-10.8us per decode against the 1.15us the scan costs the largest def-row bundle, a wash at these sizes; and the ambiguity arm is reachable — a linked member exporting a name the package declares itself mints a second value row that DS2005 never sees (`a_link_minted_row_beside_a_declaration_refuses_the_bundle`, `crates/ds-dsi/tests/checked_records.rs`).
