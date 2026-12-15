---
id: r19-eng-round
description: "Engineering practice audit: CI, fuzz infra, build/release configs, impl-plan refresh"
status: done
priority: 2
type: task
tags: [audit, hygiene, ci]
assignee: r19eng
created_at: 2026-12-14T20:51:03.500550099Z
updated_at: 2026-12-14T21:11:34.800271386Z
done_at: 2026-12-14T21:11:34.800271386Z
---


## Findings (2026-12-15, machine-made, lane r19eng)

Carded: `stencil-extract-assert-polarity` (P1) — ds-jit build.rs asserts the extraction-failure polarity inverted vs its own contract and its helper doc, so the verified host degrades to an empty stencil table silently; live evidence: every cargo-fuzz build instruments stencil/x86_64.c with ASan (cargo-fuzz sanitizer CFLAGS), the relocation-free paste contract refuses, and the build ships a 105-line empty word1_stencils.rs with `ds_jit_stencil_target` on — campaigns run tier 1 only, silently. Fix and the shape adjudication (sanitizer-none campaigns, a fuzzing-env degrade, or tolerance) belong to a crates lane.

Noted: bench-wallclock-gate carries the stale ci.yml citation (the wallclock job moved to 237-259); job shape and the nextest pricing still match.

Fixed in the round commit: release.yml — the vsix job comment block sat inside the release job step list, moved above the vsix job; fuzz.yml — the concurrency group ci.yml and release.yml both carry was missing, added; implementation-plan.md — the stencil toolchain clause said clang/LLVM where the tree says GCC-family dialect with the musl-gcc pin, the ds-vm row missed the tier-2 install and staging seams, and the fuzz enumeration named five targets where fifteen live; fuzz/README.md — documented the cfg(fuzzing) verification trap (plain cargo check reds fuzz_net_frame; cargo fuzz build is the gate).

Verified clean: every ci.yml-referenced script, tool, bench, and test target exists; all twelve jobs carry timeouts and the concurrency group; fuzz.yml matrix legs all name live nextest targets with caps matching nextest.toml pricing; release.yml package, relaxed-slots passthrough, packed files, and target list match tools/check_release.py and the crates; nextest.toml bounds match the three gate cards (pin-bake 600s/1200s nine-kernel waves, miri 720s/1440s inside the 60-minute job); relaxed-slots face matches its recorded statement (ds-vm defines, ds-cli passthrough ships it, ds-pins dev-dep carries it, default off elsewhere); cargo check --workspace --all-targets green; workspace clippy on ds-vm -D warnings green (the fuzz crate floating lock pulling rustls 0.23.49 only warns, the workspace lock 0.23.46 has no deprecation); fuzz crate check under --cfg fuzzing green and cargo fuzz build green over all fifteen targets; the corpus regen tools rewrite corpus/fuzz_read_dsmod and corpus/fuzz_lower byte-identical to the committed seeds, so the dsmod re-key reseat is current; fifteen of fifteen smoke runs pass under cargo fuzz run -runs=128.

Probe record: the refused-target cfg combo (cargo check -p ds-jit --target aarch64-unknown-linux-gnu, the gate-false stencil path) is blocked on this host, not on the tree — blake3 and ring cross builds demand aarch64-linux-gnu-gcc, which is absent; zig exists, but wiring zig cc through the deps C builds is a slice of its own, and the release workflow dispatch dry-run remains the cross-build leg in CI. The fuzz smokes answered 15/15 under cargo fuzz run -runs=128 (asan, nightly), including fuzz_net_frame, whose plain-cargo-check red is the cfg seam the README now documents.