---
id: workspace-verification-1
description: The full CI gate matrix verified green on the fixed lane tip; the 4 dsi_surface 120s timeouts are host-environmental, reproduced identically on pristine main
status: done
priority: 2
type: audit
tags: [M7, ci, verification]
assignee: lane-wv
created_at: 2026-12-03T04:22:00.000000000Z
updated_at: 2026-12-03T04:22:00.000000000Z
done_at: 2026-12-03T04:22:00.000000000Z
---
Full gate matrix on the lane tip (base f51e9935 plus the comment-refs fix, worktree /root/programs/DreamScript-wt/wv): comment-refs `python3 tools/check_comment_refs.py` exit 0 (tier 1 zero hits, landed 68/68, retired 161/162, all other tier-2 budgets ok; `--self-test` exit 0); `cargo fmt --all --check` exit 0; `cargo +stable clippy --workspace --all-targets --all-features -j 4 -- -D warnings` exit 0; `cargo doc --workspace --no-deps` with `RUSTDOCFLAGS=-D warnings` exit 0; ds fmt gate `target/debug/ds fmt --check` over the CI pathspecs (`examples/*.ds` `benchmarks/*.ds` `conformance/*.ds`) exit 0, 129 files unchanged; `cargo nextest run -p ds-rt` 33/33 passed; workspace suite `cargo nextest run --workspace --all-features --no-fail-fast -j 4` 3924 tests: 3920 passed, 1 skipped (nextest platform skip, same as the prior partial run), 0 real failures, only the 4 known dsi_surface 120s timeouts. Identity/tombstone/run_cache/package/drift gates rode green inside the suite, including `ambient_dsmod::tests::the_artifact_matches_a_fresh_generation` and `std_dsmod::tests::the_artifact_matches_a_fresh_generation`, so the checked-in dsmod artifacts stayed fresh after the comment edits and no reseat ran.

The 4 timeouts (`ds-cli::dsi_surface`: a_mid_session_repin_serves_the_new_surface_without_restart, a_registry_deps_rename_refuses_at_the_served_surface, ds_lsp_hovers_the_linked_name_from_the_cached_dsi, ds_lsp_serves_the_cross_package_rename_from_a_path_deps_cached_dsi) are environmental, not code: all four drive a live `ds lsp` child over piped stdio (the `session` helper in crates/ds-cli/tests/dsi_surface.rs) and hang inside the LSP session; the corpus round already recorded the identical count and roster on this host's pristine main checkout, and a solo rerun of a_mid_session_repin at `-j 1` under nextest still hits exactly 120.003s (log wv-scratch/dsi-isolation.log), so the hang is host-specific session behavior, not parallel-load contention and not introduced by the lane.

Comment-refs fix: tier 1 had 7 deny hits from the cfc6ce6e/ca160164/9b9180a3 test-comment batches — crates/ds-lower/tests/caller_kind_ownership.rs (header date + item/decision id + ruling attribution, and the ruling attribution at the union-extraction belt), crates/ds-lower/tests/generic_impl_refusals.rs (the date + item id + ruling text at three sites), and crates/ds-lsp/tests/handshake.rs:642 (the "residual filed on the card" narration) — all reworded to state current behavior. The same reword pass cleared the tier-2 overage: landed 74 -> 68 (removed "the landed staging discipline" in caller_kind_ownership.rs, the two "ruling landed" sites in generic_impl_refusals.rs, and three phase-word uses in crates/ds-cli/tests/bare_ambient_artifact.rs) and retired 163 -> 161 ("the three retired spellings" -> "the three mutable spellings" at the header and the section line of caller_kind_ownership.rs). No tier-2 count rose; no allowance was touched.
