---
id: match-nearmiss-binder-warning
description: A misspelled unit case in a match parses as a catch-all binder; as the final arm it silently swallows every value. Warn that the bare identifier is a binder
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-polish
created_at: 2026-12-10T20:31:55.564357878Z
updated_at: 2026-12-10T20:33:27.51917296Z
---
Review finding #16. A bare identifier that is not a declared unit case parses as a catch-all binder: `/tmp/dsprobe-me/typo2.ds` matches a misspelled `green` and prints `blue`; an arm after the binder rejects DS2045 naming `never`. The form is coherent with the 2026-11-15 match rulings (card 14), so this is a checker warning only - a bare lowercase identifier that near-misses a known case label is reported as a binder, not a case - never a semantic change. P2.
