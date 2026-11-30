---
id: r1-surface-rename-repl
description: P0-2 LSP rename writes a synthesized derive name into the source; B2 the REPL misroutes a fn staged after a lambda; C7 the ~ markers unexplained
status: in_progress
priority: 0
type: task
tags: [review-2026-12-01, lsp, repl]
assignee: lane-b
created_at: 2026-11-30T21:40:41.33322831Z
updated_at: 2026-11-30T21:41:46.246430996Z
---
Lane r1-surface (sp-b), worktree wt/r1-surface, branch lane/r1-surface.
Review source: docs/reviews/2026-12-01-full.md items P0-2, B2, C7.
- P0-2: LSP rename over a #[derive(show)] type emits an edit landing inside the #[derive attribute (repro'd via JSON-RPC; #[derive(show)] becomes #[drivpoint(show)]). Root cause chain: crates/ds-meta/src/derive/mint.rs:35-49 mints synthesized impl spans inside the attributed declaration's range; crates/ds-check/src/resolve/file.rs:1471-1475 collects those names unconditionally; crates/ds-lsp/src/features.rs:1351-1354 and :1177 only filter on "target file not open" while tokens.rs:441-443 and autoimport.rs:317 already filter synthesized items. Fix rename/references to drop positions inside synthesized-item span ranges (reuse the Tokens filter criteria) and assert every emitted edit slices exactly the old name.
- B2: REPL order dependence - a lambda defined before a fn makes the fn install fail with StagedFnMisroute { module: "repl", index: 151, ... } printed raw (Rust Debug leaking to users) and the name staying unknown; reverse order works. Make session install order-independent and never surface internal Debug payloads; pin the failing order with a test.
- C7: the REPL answers `~ pure` / `~ trap` with no explanation; the banner only lists :quit/:drop/:reset. Explain the two markers in the banner or :help, short and in the repo's tone.
Verify: build, manual JSON-RPC repro before/after, nextest -p ds-lsp -p ds-cli (with flock -s /tmp/myflock.lock and timeouts).
