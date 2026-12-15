---
id: diag_human_header_excerpt_drift
description: The human renderer's header-vs-first-excerpt invariant drifts when every primary label sits in an unregistered file but a secondary is registered
status: in_progress
priority: 3
type: task
tags: [diag, review-r15]
assignee: r16diag
created_at: 2026-12-12T20:20:53.012304532Z
updated_at: 2026-12-12T20:24:24.45378004Z
---
# The human renderer's header names a location the first excerpt does not show

## Current state

r15 fresh-eyes review (lane r15-rev3, base 1748237a) of crates/ds-diag found one degraded-shape drift in `crates/ds-diag/src/render.rs`. The module doc promises "the excerpt directly under the header is always the location the header names". `focus_index` answers the first primary label in a registered file, else the first label of any style in a registered file. When every primary label names an unregistered file but some secondary is registered, the header names that secondary, while the excerpt ordering (primaries first, secondaries second) renders the unregistered primaries' `<unknown file>` blocks first. Reached only on the documented producer-contract violation (a label in a file the registry never held); render_fuzz pins no-panic on the same shape, so this is a readability drift, not a crash.

## Next slice

Either qualify the module doc (the invariant holds over registered-file labels; a ghost primary degrades the first excerpt) or render the header-named label's excerpt first in the degraded shape. One test beside `unregistered_label_file_degrades_to_unknown_file` in render.rs pins whichever is chosen.

## Evidence

- `focus_index` + the `ordered` partition in `human()` at crates/ds-diag/src/render.rs
- probe: header names `a.ds` (a registered secondary) while the first excerpt block is `<unknown file>`
- everything else in ds-diag, ds-fmt, ds-query, ds-comptime, ds-ffi, ds-corpus-path, ds-dsi, ds-pins verified clean in r15: no reachable panic, no contract drift found (baseline suites + adversarial probes all pass)
