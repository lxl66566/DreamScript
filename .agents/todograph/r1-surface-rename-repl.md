---
id: r1-surface-rename-repl
description: P0-2 LSP rename writes a synthesized derive name into the source; B2 the REPL misroutes a fn staged after a lambda; C7 the ~ markers unexplained
status: done
priority: 0
type: task
tags: [review-2026-12-01, lsp, repl]
assignee: lane-b
created_at: 2026-11-30T21:40:41.33322831Z
updated_at: 2026-11-30T22:21:53.98689597Z
done_at: 2026-11-30T22:21:53.98689597Z
---
Lane r1-surface (sp-b), worktree wt/r1-surface, branch lane/r1-surface.
Review source: docs/reviews/2026-12-01-full.md items P0-2, B2, C7.
- P0-2: LSP rename over a #[derive(show)] type emits an edit landing inside the #[derive attribute (repro'd via JSON-RPC; #[derive(show)] becomes #[drivpoint(show)]). Root cause chain: crates/ds-meta/src/derive/mint.rs:35-49 mints synthesized impl spans inside the attributed declaration's range; crates/ds-check/src/resolve/file.rs:1471-1475 collects those names unconditionally; crates/ds-lsp/src/features.rs:1351-1354 and :1177 only filter on "target file not open" while tokens.rs:441-443 and autoimport.rs:317 already filter synthesized items. Fix rename/references to drop positions inside synthesized-item span ranges (reuse the Tokens filter criteria) and assert every emitted edit slices exactly the old name.
- B2: REPL order dependence - a lambda defined before a fn makes the fn install fail with StagedFnMisroute { module: "repl", index: 151, ... } printed raw (Rust Debug leaking to users) and the name staying unknown; reverse order works. Make session install order-independent and never surface internal Debug payloads; pin the failing order with a test.
- C7: the REPL answers `~ pure` / `~ trap` with no explanation; the banner only lists :quit/:drop/:reset. Explain the two markers in the banner or :help, short and in the repo's tone.
Verify: build, manual JSON-RPC repro before/after, nextest -p ds-lsp -p ds-cli (with flock -s /tmp/myflock.lock and timeouts).
- P0-2 done (00fdcca3): rename/references drop the derive's minted occurrences — the session reads the mint's skip-list contract back via ds_meta::derive::written_use_spans (new pub wrapper; ds-lsp gained the ds-meta dep edge), drops every recorded position inside an attributed declaration's range carrying none of the written spans, and asserts each rename edit slices the old name whole; a cursor on synthesized bytes names nothing; repro'd before/after via a JSON-RPC script driving `ds lsp` (/tmp/surface-p0/repro_rename.py, lane-local scratch); pinned by ds-lsp tests::rename_over_a_derived_type_never_edits_the_attribute.
- B2 root cause found, user-facing half fixed (def1b6d2): the raw StagedFnMisroute Debug no longer reaches users — install failures render through run::install_error (now pub(crate)); the lambda-then-declaration order is pinned refusing in prose with the session answerable, the reverse order installing outright.
- B2 residual OPEN, needs another lane: full install order-independence is impossible from the REPL side — any submission inserting a plan entry shifts every later function's index, and synthesized lambda names embed their index (ds-lower func/plan.rs push_lambda/push_spawn), so the staged-word judge loses the name match; the content rescue refuses on ambiguous trivial bodies (the ambient's list[int]#sum lambda hashes equal to a user's (a: int, b: int) => a+b). Reordering the session text (decls behind main) fixes the reported repro but regresses declaration-then-statement flows (a struct deinit shifts past a minted spawn child; vm/site.rs uop_site_index translates index-embedded callees only, so the pool-ref valve must refuse) — tried and reverted. The lift needs an index-independent synthesized name in ds-lower (per-lambda span, disambiguated per comptime instantiation) or a named-callee translation arm in vm/site.rs; recorded on docs/en/pitfalls/lowering.md (28078982).
- C7 done (def1b6d2): the banner's second line explains ~ pure / ~ trap / ~ world; the park test consumes the extra banner line.
- Verify: cargo nextest -j 4 -p ds-lsp -p ds-cli --no-fail-fast => 707 passed / 66 failed, the failure set byte-identical to the base commit's (verified by stashing; pre-existing package/ambient_dsmod/source/conformance failures, not this lane's).
