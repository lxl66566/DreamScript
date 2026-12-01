---
id: d5-import-split
description: "D5 slice 1: split crates/ds-check/src/import.rs (3387 lines, six word tables, four export walks) into an import/ module by concern"
status: in_progress
priority: 2
type: task
tags: [review-2026-12-01, refactor]
assignee: lane-aa
created_at: 2026-12-01T00:12:43.528994573Z
updated_at: 2026-12-01T00:12:43.59138572Z
---
Review 2026-12-01 item D5, slice 1 of the structure-splits card: crates/ds-check/src/import.rs is 3387 lines carrying six independent word tables and four export walks. Manager ruling: split by concern into an import/ module directory (one file per concern - the word tables as siblings, the export walks grouped, the shared seams stable), no behavior change, the crate's pub surface unchanged, diagnostics byte-identical (a lane just swept them - do not reword), and the existing tests green untouched. This slice covers import.rs only; place.rs/bind.rs/call_impl slices follow after the active perf lane lands (they conflict with it). Follow AGENTS.md: split only on clear boundaries, keep module docs honest about what moved where, and do not fix anything you notice in passing - note it on the card instead.
