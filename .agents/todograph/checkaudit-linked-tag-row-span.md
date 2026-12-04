---
id: checkaudit-linked-tag-row-span
description: The linked tag-row refusal renders one line with no span and no code, so a cross-module id disagreement names neither the import nor the linked module
status: done
priority: 3
type: task
tags: [audit, diagnostics, ds-lower]
assignee: lane-diagfix
created_at: 2026-12-04T04:57:46.066241477Z
updated_at: 2026-12-04T05:24:14.049722197Z
done_at: 2026-12-04T05:24:14.049722197Z
---
LowerError::LinkedTagRow (crates/ds-lower/src/error.rs:117) carries no span and no error code, and ds-cli's lower_diagnostic (source.rs:1342) renders (None, None) as a bare one-line anyhow. A user hitting 'the linked tag row `x` (id 5) cannot join this module's tag table: ...' gets no file, line, or import to look at — the same seam the replay refusals had before the replay-refusal-span round anchored them at the import declaration. The rows arrive unspanned: Package::linked_tag_rows (resolve/query.rs:28) returns the aggregated rows with no per-row provenance, so the fix needs either a per-row import span collected beside each row at the link pass (crates/ds-check resolve/package/link.rs) or the refusing seed site (shape/tag.rs:160) receiving the importing module ids. Proposed slice: thread the importing import declaration's span (or module ref) onto each linked row, add it to the variant, and render the refusal as a spanned diagnostic naming the import.