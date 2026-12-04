---
id: fuzz-unreached-surfaces
description: "Both halves landed: the frame guard and the typed-SSA lowering carry fuzz targets and mirrors"
status: done
priority: 3
type: task
tags: [fuzz, audit]
created_at: 2026-12-04T08:03:33.967841743Z
updated_at: 2026-12-04T11:08:11.457674275Z
done_at: 2026-12-04T11:08:05.409559085Z
---
The 2026-12-04 fuzz audit rated two un-fuzzed surfaces cost-gated because their legs need dependencies `fuzz/Cargo.toml` did not carry. The ruling is yes for both, and both legs carry a cargo-fuzz target, a shared leg, a seeded corpus, a nextest mirror, and a `fuzz.yml` matrix entry.

- `ds_jit::lower` (the typed-SSA/word-1 lowering over a module body, `crates/ds-jit/src/lower.rs`), committed at 137898fa: target `fuzz_lower` (`fuzz/fuzz_targets/fuzz_lower.rs`, shared leg `fuzz/ssa_leg.rs`, seeded corpus `fuzz/corpus/fuzz_lower`, nextest mirror `crates/ds-jit/tests/fuzz_lower.rs`). The property: the lowering is total over arbitrary module bytes, an accepted module's SSA re-reads consistently and re-lowers to the identical IR, and every refusal is a typed `LowerError`.
- The `ds-lsp` frame guard (`crates/ds-lsp/src/frame.rs`), the one reader that takes bytes from an outside process, committed at 7d2f0ae7: target `fuzz_lsp_frame` (`fuzz/fuzz_targets/fuzz_lsp_frame.rs`, shared leg `fuzz/lsp_leg.rs`, seeded corpus `fuzz/corpus/fuzz_lsp_frame`, nextest mirror `crates/ds-lsp/tests/fuzz_lsp_frame.rs`). The property: arbitrary client bytes never panic and every session folds at its input's EOF; every frame it writes back keeps the `Content-Length` framing and a JSON body; a `Content-Length` past the frame's extent refuses with the guard's `-32700` class; a well-framed request round-trips its `id`; and a resync after a malformed frame answers the next good frame.
