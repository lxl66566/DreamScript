---
id: stencil-extract-assert-polarity-adjudication
description: "the stencil extraction failure polarity: hermetic quarry compile plus the structural flip, no fuzz degrade branch"
status: open
priority: 2
type: decision
tags: [ds-jit, stencil]
created_at: 2026-12-14T21:55:03.513788258Z
updated_at: 2026-12-14T21:56:28.731964023Z
---
# Machine adjudication (pending author review) — r19polarity lane, 2026-12-15

The card's three candidate shapes, re-judged on a root-cause finding that supersedes the card's "sanitizer CFLAGS" premise.

## New root-cause fact (probed live on this host, cargo-fuzz 0.13.2)

cargo-fuzz sets no CFLAGS at all. The instrumentation channel is the cc crate itself: since cc inherits the sanitizers rustc instruments the Rust code for (cargo lists them for build scripts in `CARGO_CFG_SANITIZE`, filled from `-Zsanitizer=address` in cargo-fuzz's RUSTFLAGS) and, on GCC/Clang x86_64-linux-gnu — exactly the verified target class — appends `-fsanitize=address` to the C compile, the stencil object lands instrumented, the relocation-free paste contract refuses, and the inverted assert turns the host regression face into warn-and-degrade. cc also inherits the environment's CFLAGS family and translates the rustc codegen flags from `CARGO_ENCODED_RUSTFLAGS`; all three channels can reshape the quarried bytes. cc snapshots the build-script process environment lazily (first consult), so a build script can strip the channels before `cc::Build` runs.

## Decision (machine-made)

Shape (c) of the task's list — fix the interference at the root instead of special-casing fuzz — combined with the required polarity flip. No fuzz-environment degrade branch is added; the candidate (b) degrade path was rejected as dead code that could only mask a real regression under fuzz.

1. Polarity flip, stated structurally (`if failure_is_regression { panic }`, not `assert!(!...)`): a failed extraction on the build host's own target fails the build; a cross-build failure warns and ships the empty table (unchanged contract).
2. Hermetic quarry compile: `extract()` strips `CARGO_CFG_SANITIZE`, `CARGO_ENCODED_RUSTFLAGS`, and the CFLAGS family from the build script environment before cc snapshots it. The stencil compile answers to its contract's own curated flag set alone.
3. Consequence for fuzz: a `cargo fuzz` build quarries the same bytes a release build ships, so campaigns paste the real tier-2 table under a sanitizer-instrumented Rust side — strictly more coverage than either a silent degrade or a declared one, and no `--sanitizer none` requirement. The pasted bytes being uninstrumented inside an ASan process is the intended shape (the contract-verified fixed machine code needs no ASan; all Rust-side checks stay instrumented).
4. Residual failure policy: if some future channel still breaks extraction on the host target, the build fails loudly on every face including fuzz — never silent tier-1-only; the resolution (a new strip, or `--sanitizer none`) is then an explicit human act.

The crate-facing contract surface (`stencil_target::failure_is_regression`, the emitted cfg, the gate assert, `AVAILABLE`) is unchanged by this decision; only build.rs's failure branch polarity and the quarry compile's environment change.


Follow-up while landing: extract() rode cc's panicking compile_intermediates, so a cross toolchain that refuses the C died the build before the gate could degrade — the degrade contract's own words ('its failure says nothing about the paste contract') own that face, so extract() moved to try_compile_intermediates and maps the compile error into the same Err the flipped gate judges. The host face still fails the build either way; only the cross face's spelling changes (panic to degrade).