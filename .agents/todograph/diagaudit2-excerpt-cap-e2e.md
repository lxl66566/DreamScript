---
id: diagaudit2-excerpt-cap-e2e
description: The excerpt cap renders head and tail lines around a skipped-count marker with no end-to-end golden through ds check
status: open
priority: 3
type: task
deps: [diagaudit2-render-residuals]
tags: [audit, diagnostics, render]
created_at: 2026-12-04T10:26:53.60556408Z
updated_at: 2026-12-04T10:26:57.168994792Z
---
The excerpt cap (head lines, skipped-count marker, tail lines) is pinned in ds-diag's unit suite alone. No `ds check` diagnostic in the negative goldens spans more than five lines, so the cap never renders through the CLI.

One multi-line fixture whose primary label covers a whole construct longer than the cap (a match with eight arms, say) carries the marker into a real golden and pins its gutter width against a two-digit line column.
