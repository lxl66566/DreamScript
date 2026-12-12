---
id: release-zigcc-stencil
description: "The release workflow's zigbuild musl build fails: zigcc (clang) rejects the GCC-only stencil flags, so the v0.4.0 linux artifact never built"
status: done
priority: 1
type: task
tags: [M8, jit, release, ci]
assignee: lane-relgreen
created_at: 2026-12-08T20:17:28.585933154Z
updated_at: 2026-12-08T20:44:39.988656862Z
done_at: 2026-12-08T20:44:39.988656862Z
---
## Ruling (2026-12-09, machine-made)

Route b chosen: the release job pins `CC_x86_64_unknown_linux_musl: musl-gcc`, so the stencil C compiles on the gcc family while zig keeps linking; one job-level env covers both build paths because the tag-push action inherits the caller env (its build.py copies os.environ and only appends RUSTFLAGS) and the dispatch rehearsal step runs in the same job.

Route a is out on evidence: with the GCC-only flag dropped, zigcc (zig 0.17 clang) still refuses to compile the stencil source at all — clang rejects the GCC dialect itself ("register 'r11' unsuitable for global register variables" on r8/r10/r11, "indirect goto in function with no address-of-label expressions" across the dispatch stencils) — so flag gating can never reach the extraction; the build.rs flag block now states the gcc-family coupling in a comment. Route c is moot: extraction passes under musl-gcc (AVAILABLE=true, all 59 rows).

Verified locally: reproduced the unknown-clang-option failure; the full `cargo zigbuild --release --target x86_64-unknown-linux-musl --features relaxed-slots -p ds-cli` with the pin produced a static musl binary whose table is AVAILABLE=true and which answers arithmetic, string-compare, and concatenation scripts correctly; `cargo check --target aarch64-unknown-linux-musl -p ds-jit` passes with the gate closed (AVAILABLE=false degradation); `cargo nextest run -p ds-jit` is 127/127 green; clippy -D warnings and fmt clean. cargo-zigbuild 0.24.1 sets its zigcc CC wrapper only when CC_<target> is unset, so the explicit env wins.

Runner note for this host: a plain `cargo test -p ds-jit` shows 5 ctx_probe failures that vanish under nextest and under `-- --test-threads=1` — cargo's in-process parallelism races the probe globals that nextest's per-test process isolation (the CI runner) keeps apart; a runner artifact, not a paste-contract break.
