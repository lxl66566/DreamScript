---
id: link-cascade-diagnostics
description: After a DS4019/DS4021 import refusal, selection and per-use DS2004+DS2002 cascades flood; diagnostics scale with use sites not root causes
status: in_progress
priority: 3
type: task
tags: [link, diag]
assignee: lane-cascade
created_at: 2026-12-07T22:03:00.697029904Z
updated_at: 2026-12-07T23:01:53.837164897Z
---
Minimal repro: probes/lane-linkprobe/e4-stdmod-adv (`import @std/nope (thing)` — the module segment is missing) and e3b-alias-whole (one unbindable alias selection).

Observed: after the DS4019 module refusal the selection check still runs and adds "`thing` names no definition the imported surface exports" — a second diagnostic about a surface that does not exist. After a DS4021 unbindable-type refusal, every subsequent use of the refused name adds its own DS2004+DS2002 pair (e3b: 5 diagnostics for one root cause; family a's tree refusal: 11 diagnostics, most downstream of the two DS4021s). The flood shape scales with use sites, not root causes.

Expected: once the import row itself refuses, its selections and the refused names' downstream uses are silenced (or summarized in one note) — the root-cause diagnostic already names the import; per-use echoes are the checker re-reporting a poisoned binding.
