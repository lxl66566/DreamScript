---
id: cross-target-check-legs
description: ds-vm, ds-cli, ds-ffi, and ds-comptime have no local non-Linux compile leg; the two reachable legs and their blocking dependencies
status: open
priority: 3
type: task
tags: [build, ci, platform]
assignee: lane-wincheck
created_at: 2026-12-04T23:10:00.000000000Z
updated_at: 2026-12-04T23:10:00.000000000Z
---
## Current state

The `#[cfg]`-gated-field class (card `word1-fiber-route`'s sibling, landed as `2669191c`) is closed on both locally reachable legs. Measured on the Linux dev host with `cargo check -j 3 --workspace --all-targets --keep-going --target <leg>`:

- `x86_64-pc-windows-gnu` exits on `ring` (rustls' provider needs `x86_64-w64-mingw32-gcc`) and `libffi-sys` (its `configure` wants the same), which blocks `ds-vm`, `ds-ffi`, `ds-cli`, `ds-comptime`, and the test and bench targets whose dev-dependency pulls `ds-vm` (`ds-jit`, `ds-lower`, `ds-stdlib`, `ds-pkg`, `ds-pins`). Every other crate and target checks green.
- `wasm32-unknown-unknown` reaches the same pure crates and stops at `ds-lsp` (tokio's wasm feature set), `gungraun`, `tourbillon`, and `tempfile`'s `getrandom`.
- `x86_64-pc-windows-msvc`, `x86_64-apple-darwin`, and `aarch64-unknown-linux-gnu` reach nothing past `blake3` (C), `psm` (assembly), `ring`, `libffi-sys`, and msvc's `lib.exe`.

No `cfg` gap was found in the reachable surface or in a static pass over the platform seams of the four blocked crates: every gated field, function, constant, module, and match arm in `ds-vm`, `ds-cli`, `ds-ffi`, and `ds-jit` carries its twin (`not(unix, windows)` fallback, `all(unix, not(target_os = "linux"))` arm, or a `#[cfg]` at the read site).

## How to close

Install a mingw-w64 toolchain for `x86_64-pc-windows-gnu` so `ring` and `libffi-sys` build: that unlocks `ds-vm`, `ds-comptime`, and (with libffi) `ds-ffi` and `ds-cli`, which is the whole remaining `cfg` surface. Until then the four crates are verified by the CI `test` job's windows and macos legs alone, and a lane touching their platform seams audits the twin arms instead of claiming a cross-compile.
