---
id: diag-tab-stop-cells
description: The human renderer expands a tab to the next 4-cell stop; the excerpt's tab stop width needs the author's ruling
status: open
priority: 3
type: decision
tags: [audit, diagnostics, render]
created_at: 2026-12-04T08:48:54.134681969Z
updated_at: 2026-12-04T08:48:54.134681969Z
---
The human renderer expands a tab to the next stop and measures the drawn cells, so a tab-indented source's caret sits under the byte it names. A raw tab in the excerpt cannot align: the terminal advances to its own stop while the renderer counted one cell.

The stop width is a rendering policy with no repo-wide precedent. `TAB_CELLS = 4` is the interim choice (the rustfmt and most-editor default); POSIX and Python use 8. Ruling 8 moves the one constant and the two tab pins (`tab_indentation_draws_and_measures_to_the_tab_stop`, `caret_length_spans_the_tab_stop`); no other site reads it.

Expansion itself stays: rendering a tab as one blank cell keeps the caret aligned while misreporting the indentation depth, and leaving tabs raw is what misaligns every caret in a tab-indented file.
