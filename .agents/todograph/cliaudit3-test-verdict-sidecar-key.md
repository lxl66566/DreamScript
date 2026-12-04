---
id: cliaudit3-test-verdict-sidecar-key
description: "The verdict sidecar's format tag rides no cache key: an undecodable sidecar serves as the data verdict, so a warm int-returning main exits 0"
status: open
priority: 2
type: task
tags: [cli, audit-2026-12]
assignee: lane-clitest
created_at: 2026-12-04T07:57:34.843791879Z
updated_at: 2026-12-04T07:57:34.843791879Z
---
`crates/ds-cli/src/verdict.rs` carries the sidecar framing tag (`BLOB`, `ds-verdict-v2`) and the per-entry classification, and it is not one of the build identity's `RUN_PATH_FILES` (`crates/ds-cli/build_inputs.rs`: `main.rs`, `run.rs`, `run_cache.rs`, `dsi_cache.rs`, `source.rs`, `ambient_dsmod.rs`, `package.rs`). A bump of the sidecar format therefore re-keys nothing, and both serve paths answer a decode failure with `no_verdicts()`: `run.rs`'s bare and package hit paths, and `test.rs`'s re-entry (`unwrap_or_default()`), so a declared `fn main() -> int { 3 }` exits 0 on the warm artifact instead of 3 — the `ds test` contract ("a test passes when its run exits 0") flips a failing test green until the cache is cleared, and `ds run` loses the deliberate status the die split promises.

Two fixes, either one closes it: fold `verdict.rs` into `RUN_PATH_FILES` (a `build_inputs.rs` edit, so it lands with the regenerated ambient dsmod and the `build_identity_watch` pin), or treat a sidecar `decode` refusal as a cache miss in `RunCache::lookup`/`lookup_root` so the fresh compile records the verdict again. The miss shape is the safer one — a served module and a foreign sidecar are a disagreement no key should forgive.

Pin: land a foreign sidecar over a warm artifact's `.verdict` path and require `ds test --run-one` (and `ds run`) to answer the edited verdict, not exit 0.
