---
id: link-resolution-refusal-plain-text
description: Missing-dep and cross-package-cycle refusals render as plain text without DS codes (DS4005 documented but unrendered on ds run)
status: in_progress
priority: 3
type: task
tags: [link, diag]
assignee: lane-cascade
created_at: 2026-12-07T22:02:55.177876703Z
updated_at: 2026-12-07T23:01:53.837352515Z
---
Minimal repro: probes/lane-linkprobe/g1-ghost-adv (dep row [deps.@ghost] path="../ghost" with no directory) and g3-cycle-adv (pkg_x deps pkg_y deps pkg_x).

Observed: both resolution-stage refusals render as plain stderr lines with no diagnostic code or span — the missing dep prints "`@ghost` at <path>: reading <path>: No such file or directory (os error 2)" (a raw anyhow io chain), the cycle prints "cross-package dependency cycle: @pkg_x -> @pkg_y -> @pkg_x" although DS4005 CrossPackageCycle exists in the code table and the doc assigns the cycle that code. Exit codes are correct (1) and the dep names/fill are named, so the content is there — only the rendering tier is missing.

Expected: both refusals render through the ds-diag renderer with their codes (DS4005 for the cycle, a Module-class code for the missing row) like every post-resolution refusal; a consumer of `ds check`-style tooling (LSP, CI greps for DS codes) cannot match plain text.
