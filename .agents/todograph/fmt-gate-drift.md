---
id: fmt-gate-drift
description: "Tooling gate drift: cargo fmt red on 4 files under the host nightly, a clamped rustfmt option, and a Linux-only unnecessary_wraps in proc.rs"
status: done
priority: 2
type: task
tags: [tooling, ci, fmt]
assignee: coordinator
created_at: 2026-12-01T13:09:29.544742744Z
updated_at: 2026-12-01T13:22:22.56996873Z
done_at: 2026-12-01T13:22:22.56996873Z
---
Found 2026-12-01: `cargo fmt --all --check` is red on pristine main under the host nightly (rustfmt 1.12.0-nightly 2026-11-13) in four files (`ds-cli/src/main.rs`, `ds-pkg/src/lib.rs`, `ds-pkg/tests/resolve.rs`, `ds-vm/tests/time_sched.rs`), and `rustfmt.toml`'s `single_line_if_else_max_width = 100` is clamped with a warning (it may not equal/exceed `max_width`). CI's fmt job floats `dtolnay/rust-toolchain@nightly`, so every PR inherits the drift. Also `cargo +stable clippy -p ds-vm` reports `unnecessary_wraps` on `proc.rs`'s `read_step` on Linux (its only Err arm is `cfg(not(target_os = "linux"))`), so the Linux clippy gate is red on pristine main. Next slice: fix the four files, repair/clamp the rustfmt option, pin the fmt toolchain in CI (a dated nightly plus a bump-is-deliberate note) and the Linux-only allow, then reseat the ambient artifacts.