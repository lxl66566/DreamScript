---
id: word1-stencil-degrade
description: A verified target whose stencil build fails degrades to the empty table and a green suite; decide fail-the-build, an opt-in, or a gate pin
status: open
priority: 2
type: decision
tags: [M8, word-1, jit]
created_at: 2026-12-04T08:49:47.084044552Z
updated_at: 2026-12-04T08:49:47.084044552Z
---
The stencil build's verification is whole-failure: any row whose emitted bytes disagree with the paste contract answers `Err`, and the build ships `AVAILABLE = false` with an empty `TABLE` behind one `cargo:warning`, so every function stays interpreted. H1.5 rules only the target class ("a target without a verified stencil build ships tier-1 only (windows-msvc degrades rather than fails CI)") and is silent on a verified target (x86-64 Linux) whose compiler stops satisfying the contract, which is a build-host regression rather than an unsupported target.

Current behavior, measured by injection on lane/stencilaudit (2026-12-04): dropping `ALT` from the `jmpif` row answers `an unknown hole immediate in jmpif`; the build prints one `cargo:warning`, `AVAILABLE` is false, and the whole ds-jit suite stays green, because the writer's pins return early on `!available()` and the differential's tier pairs derive their expectation from `compiled && covered.contains(...)`. No partial table can ship: `verify` is all-or-nothing over the manifest, so one bad row empties all 48 rows (the injection emptied the table, not the row). A warm target dir replays no warning, so a gate run can be green with nothing on the console at all.

Options:
1. Fail the build on the verified target class alone (arch x86_64 and os linux): the environmental surprise becomes a compile error naming the stencil and the check, and every other target keeps the degradation H1.5 rules.
2. Keep degrading and make it loud instead: an opt-in (`DS_JIT_STRICT_STENCILS`) that turns the warning into a build error, default off, so a lane that suspects a toolchain change can demand the strict build.
3. Keep the build silent and pin the fact in a gate: one test asserting `available()` on the verified target class alone, leaving the windows/darwin/aarch64 legs skipping as they do today.
4. Keep as is: a compiler regression is invisible until someone reads the build script's output.

Decision points: whether a verified target's compiler change is a build failure (1) or a gate red (3); whether an opt-in spelling (2) is enough for a lane that wants to verify locally; and whether the remaining channel needs a louder one than `cargo:warning`, which is printed once per build-script run.

Cheapest evidence: re-run the injection above (one row empties the table, the suite stays green, the warning prints once); option 3 costs one test, option 1 one branch in `main`.
