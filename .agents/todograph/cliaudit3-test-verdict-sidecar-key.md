---
id: cliaudit3-test-verdict-sidecar-key
description: "The verdict sidecar's format tag rides no cache key: an undecodable sidecar serves as the data verdict, so a warm int-returning main exits 0"
status: done
priority: 2
type: task
tags: [cli, audit-2026-12]
assignee: lane-clitest
created_at: 2026-12-04T07:57:34.843791879Z
updated_at: 2026-12-04T08:32:35.871913186Z
done_at: 2026-12-04T08:32:34.763447425Z
---
`crates/ds-cli/src/verdict.rs` carries the sidecar framing tag (`BLOB`, `ds-verdict-v2`) and the per-entry classification, and it is not one of the build identity's `RUN_PATH_FILES` (`crates/ds-cli/build_inputs.rs`: `main.rs`, `run.rs`, `run_cache.rs`, `dsi_cache.rs`, `source.rs`, `ambient_dsmod.rs`, `package.rs`). A bump of the sidecar format therefore re-keys nothing, and both serve paths answer a decode failure with `no_verdicts()`: `run.rs`'s bare and package hit paths, and `test.rs`'s re-entry (`unwrap_or_default()`), so a declared `fn main() -> int { 3 }` exits 0 on the warm artifact instead of 3 — the `ds test` contract ("a test passes when its run exits 0") flips a failing test green until the cache is cleared, and `ds run` loses the deliberate status the die split promises.

Two fixes, either one closes it: fold `verdict.rs` into `RUN_PATH_FILES` (a `build_inputs.rs` edit, so it lands with the regenerated ambient dsmod and the `build_identity_watch` pin), or treat a sidecar `decode` refusal as a cache miss in `RunCache::lookup`/`lookup_root` so the fresh compile records the verdict again. The miss shape is the safer one — a served module and a foreign sidecar are a disagreement no key should forgive.

Pin: land a foreign sidecar over a warm artifact's `.verdict` path and require `ds test --run-one` (and `ds run`) to answer the edited verdict, not exit 0.

## Landed (lane residburn, commit ea2e6424)

Took the fold option: `verdict.rs` joins `RUN_PATH_FILES` (`crates/ds-cli/build_inputs.rs`), so the sidecar's framing is part of the build identity and an encoding change re-keys every warm entry that holds one instead of serving an undecodable sidecar as the data verdict. The build script also watches `build_inputs.rs` itself: `mod build_inputs` puts the fold set outside every input root, so a set edit of its own left the baked identity standing.
Pin: `crates/ds-cli/tests/build_identity_watch.rs` `the_run_path_fold_set_is_pinned_by_name` pins the set by name (the existing count-based leg cannot see `verdict.rs` missing), beside the fresh-fold gate that catches a stale bake.
The miss-shape half stays open for a lane that holds the run-path files: `run.rs`'s bare and package hit paths and `test.rs`'s re-entry still answer a `decode` refusal with `no_verdicts()`, and the cache-miss fix for it lives in `run_cache.rs`. Either half closes the card; the fold keeps the format-bump route honest.
