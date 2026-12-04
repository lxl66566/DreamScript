---
id: modaudit-dsi-def-resolve-scan
description: records decode resolves each callee def with a full def-table scan where the type tier answers O(1)
status: open
priority: 3
type: task
tags: [ds-dsi, performance]
assignee: lane-modaudit
created_at: 2026-12-04T07:31:30.721865753Z
updated_at: 2026-12-04T07:31:30.721865753Z
---
Fresh audit of the checked-prefix artifact (lane/modaudit).

`records/decode.rs::resolve_def` answers a bundle's callee name by scanning the whole package def table per row (name equality plus `value_namespaced`), refusing on a second match, while its sibling `resolve_type_def` answers through the package's own O(1) `lookup_type` / `lookup_case` / `foreign_type_def`. Every decoded place-store, res row, and call row pays the scan, and a body's rows all decode on the first replay of a generic template.

The scan is not obviously wrong — its ambiguity arm names a case a hash lookup hides (a `Case` kind counts as value-namespaced, so a case label and a fn of one name both match), and that arm is why the type tier needed a precedence rule instead. Proposed slice: measure the decode of the ambient bundle's largest template, then either build the name index once in `Ctx` (with the ambiguity decided up front, not per row) or retire the arm by proving the checker refuses the colliding declaration pair at DS2005.
