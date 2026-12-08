---
id: jit-stencil-gate-cross-host
description: The stencil build's verified-target gate keys on the target cfg alone, so a non-Linux host cross-building for x86-64 Linux panics with a paste-contract message
status: done
priority: 2
type: task
tags: [jit, build]
assignee: lane-gate-wiring
created_at: 2026-12-05T18:00:00Z
updated_at: 2026-12-05T21:59:48.412693751Z
done_at: 2026-12-05T21:59:48.412693751Z
---
`crates/ds-jit/build.rs` decides the verified-target gate from `CARGO_CFG_TARGET_ARCH`/`CARGO_CFG_TARGET_OS` alone, so a macOS or Windows host running `cargo check --target x86_64-unknown-linux-gnu` compiles `stencil/x86_64.c` with its own toolchain, gets "the stencil symbol is missing" from the extraction, and reads a paste-contract regression that never happened. The panic now requires `HOST == TARGET` and a cross-build warns and degrades instead.

Residual: the degradation path on a cross-build is unexercised by any gate (no CI or release leg cross-builds x86-64 Linux), so the shape is reasoned only. Reopen with a cross-check leg for this crate if one lands.
