---
id: jit-ctx-probe-isolation
description: "Bare cargo test -p ds-jit gives 5 ctx_probe false failures: the writer probes share globals that in-process parallel tests step on; nextest is green"
status: done
priority: 3
type: task
tags: [M8, jit, tests, hygiene]
assignee: lane-probehyg
created_at: 2026-12-08T20:59:48.30395443Z
updated_at: 2026-12-08T21:04:16.924156061Z
done_at: 2026-12-08T21:04:16.924156061Z
---
Root cause: the ctx_probe writer probes in `crates/ds-jit/tests/word1.rs` kept twelve process-wide statics — the tallies (SEEN_CTX, INTERN_CALLS, RC_INCS, RC_DECS, RC_WORD, CAT_CALLS, CAT_A, CAT_B, DOOR_TICKS) and the fail switches (FAIL_NOW, RC_FAIL, CAT_FAIL). Bare `cargo test` runs one binary's tests on parallel in-process threads, so a concurrent `reset_probe()` cleared an armed switch mid-run and parallel shim calls inflated tallies or overwrote the observed context word; the false-failure count varied (2-5 observed) and nextest plus `--test-threads=1` never raced. No other package failed the same way in a bare `cargo test` baseline.

Fix: per-test instantiation, not serialization. The statics collapse into one `Cell`-field `Probe` struct held in a single `thread_local!` instance: the shims execute on the test's own thread (pages run synchronously through `enter`), so per-thread equals per-test under cargo test's thread-per-test and nextest's process-per-test alike, and the free-function shims the paste bakes by `sym` (unable to capture) still reach the state. `toy_ctx`, the shim bodies' register-preserving asm, and every probe assertion are unchanged; `reset_probe` now resets the instance.

Verified on lane/probe-hygiene 2e0fe84a: two consecutive bare `cargo test -p ds-jit -j 4` runs all green (word1 83/83 both times) and `cargo nextest run -p ds-jit -j 4` 127/127 green; clippy `-D warnings` clean.