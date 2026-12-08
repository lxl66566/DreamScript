---
id: diag-tab-stop-cells
description: The human renderer expands a tab to the next 4-cell stop; the excerpt's tab stop width needs the author's ruling
status: done
priority: 3
type: decision
tags: [audit, diagnostics, render]
assignee: lane-tab-stops
created_at: 2026-12-04T08:48:54.134681969Z
updated_at: 2026-12-05T22:30:34.936919705Z
done_at: 2026-12-05T22:30:34.936919705Z
---
The human renderer expands a tab to the next stop and measures the drawn cells, so a tab-indented source's caret sits under the byte it names. A raw tab in the excerpt cannot align: the terminal advances to its own stop while the renderer counted one cell.

The stop width is a rendering policy with no repo-wide precedent. `TAB_CELLS = 4` is the interim choice (the rustfmt and most-editor default); POSIX and Python use 8. Ruling 8 moves the one constant and the two tab pins (`tab_indentation_draws_and_measures_to_the_tab_stop`, `caret_length_spans_the_tab_stop`); no other site reads it.

Expansion itself stays: rendering a tab as one blank cell keeps the caret aligned while misreporting the indentation depth, and leaving tabs raw is what misaligns every caret in a tab-indented file.
Ruled (machine-made, 2026-12-06): 4-cell stops are the human renderer's canonical expansion. A fixed small tab width keeps caret and underline columns aligned for the common indentation grain with no settings surface, and 4 matches the excerpt's own shipped arithmetic. A tab in a diagnostic excerpt is display-only: the renderer never re-prints the source line itself with expanded tabs. Landed: the width stays the one constant (`TAB_CELLS`) in `crates/ds-diag/src/render.rs`, the renderer pins beside the two col-0 tab pins now cover the next-stop arithmetic (`a_mid_line_tab_advances_to_the_next_stop`), and the README human-format bullet states the width.