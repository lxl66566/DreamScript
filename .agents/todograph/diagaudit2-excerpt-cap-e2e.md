---
id: diagaudit2-excerpt-cap-e2e
description: The excerpt cap renders head and tail lines around a skipped-count marker with no end-to-end golden through ds check
status: done
priority: 3
type: task
deps: [diagaudit2-render-residuals]
tags: [audit, diagnostics, render]
assignee: lane-excerpt
created_at: 2026-12-04T10:26:53.60556408Z
updated_at: 2026-12-04T13:59:23.768962728Z
done_at: 2026-12-04T13:59:23.768962728Z
---
The excerpt cap (head lines, skipped-count marker, tail lines) is pinned in ds-diag's unit suite alone. No `ds check` diagnostic in the negative goldens spans more than five lines, so the cap never renders through the CLI.

Landed: `ds2003_excerpt_cap_match` is a match over eight union members whose label spans lines 14 to 22, so the pinned `ds check` rendering carries the cap end to end: the first three lines under the label, the `... 3 lines skipped` marker, the last three lines, and the two-cell gutter a two-digit line column sets.
