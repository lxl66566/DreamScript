---
id: clippy-clean-regions
description: Four clippy-warning regions break the -D warnings gate for ds-check/ds-meta/ds-cli pullers - fix them idiomatically and get the crates clean
status: done
priority: 1
type: task
tags: [review-2026-12-01, hygiene]
assignee: lane-y
created_at: 2026-11-30T23:56:20.711744284Z
updated_at: 2026-12-01T00:11:25.673728525Z
done_at: 2026-12-01T00:11:25.673728525Z
---
Lane d6 flagged four regions whose clippy warnings break `clippy --all-targets -- -D warnings` for any lane pulling these crates, all pre-existing from merged rounds: crates/ds-check/src/type_of/pattern.rs:970, crates/ds-meta/src/derive/mint.rs:427, crates/ds-cli/src/package.rs:1738-9, crates/ds-cli/src/run.rs:677-871. Reproduce with cargo clippy -p ds-check -p ds-meta -p ds-cli --all-targets (flocked), fix each warning the idiomatic way (no #[allow] unless the lint is genuinely wrong for the site, in which case a scoped allow with a one-line reason), and get the three crates clippy-clean under -D warnings. Touch nothing else; these files are otherwise owned by landed lanes, so keep the edits minimal and re-run each crate's targeted nextest subsets after.
Done on lane/r3-clippy commit aa1e17c0: seven warnings fixed across the four regions (let_and_return pattern.rs, must_use_candidate mint.rs, needless_borrow x3 package.rs+run.rs, format_push_string x2 run.rs via the file's own let _ = write! idiom; no #[allow] anywhere). Gate cargo clippy -p ds-check -p ds-meta -p ds-cli --all-targets -- -D warnings exits 0. nextest -j 4 --no-fail-fast: ds-check and ds-meta fully green; ds-cli has 67 failures all from one pre-existing root at parent d64be71a, 'the checked-in ambient artifact does not verify' (checked-in ds_stdlib::AMBIENT_DSMOD fails its validating decode; ambient_dsmod unit tests assert it too), verified independent of this diff by running on a stashed pristine tree - the artifact needs regeneration, owned by the lowerer/stdlib side. Hazard for other lanes: a concurrent agent edits wt/r3-clippy uncommitted (ds-fmt/src/ctx.rs, ds-parse/src/guardtail.rs, ds-parse/src/lib.rs, ds-parse/tests/parse_suite.rs seen modified in this worktree mid-task); committed only the four explicit lint paths.