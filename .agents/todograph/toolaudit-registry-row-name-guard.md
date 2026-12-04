---
id: toolaudit-registry-row-name-guard
description: Registry::fetch joins an unvalidated demand name into the index row path; the name grammar stays the caller's contract
status: done
priority: 3
type: task
tags: [pkg]
assignee: lane-toolres
created_at: 2026-12-04T04:24:38.951680535Z
updated_at: 2026-12-04T11:12:38.860035451Z
done_at: 2026-12-04T04:33:36.618620241Z
---
Found by the toolaudit fresh-eyes lane (ds-pkg review).\n\nEvidence: crates/ds-pkg/src/registry.rs `Registry::row_path` joins `name` verbatim below INDEX_SEGMENT with the comment that the package name grammar admits no path traversal, and `Registry::fetch` runs the join without ever calling `valid_name`. Every in-tree demand arrives from a validated manifest (the manifest parser's dep_entry refuses names outside the grammar), so today the join is safe by caller discipline alone - the public API trusts it. A caller passing a traversal-shaped name (a `..` segment, a segment with separators the grammar refuses) reads outside the index segment; the doc's safety claim lives in a comment, not at the seam.\n\nProposed slice: validate the name at the fetch door (`valid_name(name)`, answering UnknownName or a hard refusal - a one-line taxonomy ruling) so the join's safety is checked where the join happens, or narrow `Registry::fetch` to take a validated name type.
## Extended (2026-12-04, lane pkgfetch, fetch/registry audit)
The git door cloned before the name ever reached `row_path`, so a demand outside the grammar paid the full 120s-budget clone (and a missing remote answered the clone failure instead of the grammar). The grammar refusal is now one shared check (`registry::checked_name`, called by `row_path`) that `GitRegistry::fetch` runs ahead of `ensure_snapshot`, so both doors answer it before any filesystem join or clone. Pinned by `crates/ds-pkg/tests/remote_registry.rs::a_malformed_name_refuses_before_the_clone` (the malformed demand answers the grammar and never names the clone; a valid name against the same absent remote still refuses in git's words) beside the existing local-door pins in `crates/ds-pkg/tests/registry.rs`.
