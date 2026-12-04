---
id: diagaudit2-render-residuals
description: "Renderer residuals: unregistered label file panics, help lines name no span, gutterless truncation marker, no focus hint in JSON"
status: open
priority: 3
type: task
tags: [audit, diagnostics, render]
created_at: 2026-12-04T08:48:55.131620194Z
updated_at: 2026-12-04T08:48:55.131620194Z
---
Fresh audit of `crates/ds-diag`'s renderer, after the display-cell fix (tabs to the tab stop, control scalars one blank cell) landed.

- `human` and `to_json` panic through `Files::clamp_span`/`Files::name` when a label's `FileId` is not registered in the renderer's `Files`. The fuzz mirror only builds registered files, so nothing pins the case. Decide the degrade (an `<unknown file>` arrow, the label skipped) or state the producer contract that every label's file is registered.
- The human `= help:` line prints the suggestion's prose only (`replace with \`x\``), never its span, so a cross-file edit names no location; JSON carries `suggestions[].span`. Whether the help line names file:line is a rendering ruling.
- The excerpt truncation marker (`... N lines skipped`) is the one excerpt line without the gutter, so a capped window breaks its own layout at the marker.
- JSON marks `spans[].primary` but carries no focus hint, so a consumer re-derives "first primary else first" to agree with the human header's `-->` line.
- No end-to-end golden covers the excerpt cap: a real diagnostic over a whole-construct span would spell the marker through `ds check`, which the negative goldens do not exercise (the cap is pinned in ds-diag's unit suite alone).
