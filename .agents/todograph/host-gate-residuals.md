---
id: host-gate-residuals
description: "Linux main gate reds: the LSP rename test opens a four-slash file URI, and the SIGINT/SIGTERM 130/143 shutdown legs die at the bare signal disposition"
status: done
priority: 1
type: task
tags: [bug, gate, linux]
assignee: coordinator
created_at: 2026-12-01T13:10:21.295870029Z
updated_at: 2026-12-01T13:24:35.921484962Z
done_at: 2026-12-01T13:24:35.921484962Z
---
Found 2026-12-01 while landing rev-script-tail-face, reproduced on pristine main 39f0f1a2 with the host's `cargo nextest run -p ds-cli`:

1. `dsi_surface::ds_lsp_serves_the_cross_package_rename_from_a_path_deps_cached_dsi` — the test spells its document URI with `format!("file:///{}", entry)` over an absolute path, so it opens `file:////tmp/...` (four slashes) and then looks the reply's document segment up by that same spelling; the LSP normalizes to `file:///tmp/...`, so the lookup panics at dsi_surface.rs:612. Fix the construction to be shape-correct on both platforms (a leading `/` gets two slashes after `file:`, a Windows drive letter three) and keep the reply-echo assertion.
2. `shutdown_run::a_sigint_cuts_the_parked_accept_and_answers_130` and `a_sigterm_cuts_the_parked_accept_and_answers_143` — the child prints `serving` then dies at the bare signal disposition (exit status `None`), so the CLI host's SIGINT/SIGTERM shutdown handler never runs; both legs answer `None` where the test expects 130/143. Suspects: the recent `ds-cli` body-thread change (af1d9fbb) and `shutdown.rs` (6f062160). Also re-check whether the third leg passes only because it never signals.

Both are real red gate items on Linux main, not host-only noise. Next slice: fix each with its pinned test and record the invariant in docs/en/pitfalls/{front-end,coordination}.md as appropriate.