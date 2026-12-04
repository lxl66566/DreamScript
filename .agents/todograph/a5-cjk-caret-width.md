---
id: a5-cjk-caret-width
description: Human renderer pads caret lines by scalar count not display width; carets misalign under CJK/wide text in excerpts (JSON stays correct)
status: done
priority: 3
type: task
tags: [audit, diagnostics, render]
created_at: 2026-12-02T22:37:33.349393037Z
updated_at: 2026-12-04T08:48:58.8844723Z
---
## Current state (tip e08fe19b)

The human renderer pads caret lines by Unicode scalar count, not terminal display width, so under CJK/wide text the caret points left of the offending byte in any wide-aware terminal. A diagnostic whose span sits after six CJK chars (`const s = "日本語テキスト" # コメント`, the `#` refused at 1:21) pads 21 cells of space, but the six CJK chars occupy 12 terminal cells, so the `^` renders five cells into the text. Line/col numbers and the JSON renderer stay correct (columns are documented as scalar counts); only the caret alignment is cosmetic-drifted.

## Repro

```
printf 'const s = "日本語テキスト" # コメント\n' > u.ds && ds check u.ds
```
The excerpt shows the caret at padding 21 while the `#` sits at display column 27 (assuming width-2 CJK).

## Cause / owning site

crates/ds-diag/src/render.rs `emit_line`: `pad = char_distance(source, range.start, clip_start)` (crates/ds-diag/src/files.rs, scalar count) and `carets = char_distance(clip_start, clip_end)`; no display-width notion exists in ds-diag (no unicode-width dep).

## Next slice

Either take the small unicode-width dependency and pad/size carets by display width (keeping JSON line/col scalar-based, documented), or record the scalar-alignment contract in the renderer docs as a known monospace-single-width assumption. A CJK golden pins whichever is chosen.


## Landed (commit 488f189e)

Fix site: crates/ds-diag/src/render.rs pad/carets now call `display_width` (render.rs:129-130, fn at render.rs:199) — wide scalars count 2 cells, combining marks 0 — with unicode-width 0.2 registered in the workspace and ds-diag manifests (already present in Cargo.lock through the rustyline dependency graph, no new external). The card's repro now aligns the caret at display column 27. JSON line/col stay scalar-count, unchanged. Pins: render.rs caret_padding_counts_display_width_not_scalars, combining_marks_occupy_no_caret_cells. ds-diag suite 25 green at the lane tip.

## Tab and control-scalar cells (diagaudit2)

The tab half of the same class landed: `render::display_text` expands a tab to the next `TAB_CELLS` (4) stop, draws a control scalar (a lone CR, a NUL) as one blank cell, and the caret line measures the drawn cells from the line start (`display_width`), so a tab-indented excerpt's caret sits under its byte. Pins: `tab_indentation_draws_and_measures_to_the_tab_stop`, `caret_length_spans_the_tab_stop` in `render.rs`, `control_scalars_draw_one_blank_cell` in `tests/cr_excerpt.rs`. The stop width is a rendering policy, filed as `diag-tab-stop-cells`.
