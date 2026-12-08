---
id: link-resolution-refusal-plain-text
description: Missing-dep and cross-package-cycle refusals render as plain text without DS codes (DS4005 documented but unrendered on ds run)
status: done
priority: 3
type: task
tags: [link, diag]
assignee: lane2-cascade
created_at: 2026-12-07T22:02:55.177876703Z
updated_at: 2026-12-08T03:17:32.23253462Z
done_at: 2026-12-08T03:17:32.23253462Z
---
Minimal repro: probes/lane-linkprobe/g1-ghost-adv (dep row [deps.@ghost] path="../ghost" with no directory) and g3-cycle-adv (pkg_x deps pkg_y deps pkg_x).

Observed: both resolution-stage refusals render as plain stderr lines with no diagnostic code or span — the missing dep prints "`@ghost` at <path>: reading <path>: No such file or directory (os error 2)" (a raw anyhow io chain), the cycle prints "cross-package dependency cycle: @pkg_x -> @pkg_y -> @pkg_x" although DS4005 CrossPackageCycle exists in the code table and the doc assigns the cycle that code. Exit codes are correct (1) and the dep names/fill are named, so the content is there — only the rendering tier is missing.

Expected: both refusals render through the ds-diag renderer with their codes (DS4005 for the cycle, a Module-class code for the missing row) like every post-resolution refusal; a consumer of `ds check`-style tooling (LSP, CI greps for DS codes) cannot match plain text.
handoff to lane2-cascade
Landed (lane2-cascade, commit d52afbdf): refusal_diagnostics in ds-cli package.rs maps ResolveError::Cycle to DS4005 CrossPackageCycle and PathRefused to DS4006 MissingDependency, the taxonomy's message riding verbatim with no span (no file exists at the graph grain); refuse() takes the error format and renders coded classes through rendered_refusal over the ds-diag writer, so human and json both answer the documented shape while code-less classes keep their plain text. The DS4005/DS4006 registry entries left their "Reserved (no minting site)" wording and docs/en/errors.md regenerated via `ds doc --errors`. Verified: g1-ghost-adv renders `error[DS4006]: `@ghost` at <dir>: reading ...`, g3-cycle-adv renders `error[DS4005]: cross-package dependency cycle: @pkg_x -> @pkg_y -> @pkg_x`, --error-format json answers one span-free object per refusal, exit 1 kept. Pins: ds-cli package.rs a_cycle_refusal_renders_its_documented_code and a_missing_path_dep_renders_its_documented_code cover the human render, the json object, and the one-diagnostic cascade count over both renderings. Full nextest run over ds-check, ds-pkg, ds-cli: 1775 passed.
