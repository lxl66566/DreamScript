---
id: eng-practice-audit
description: "Engineering-surface audit: bench SIGTERM-only timeout and a redundant CI step fixed; CI matrix, fuzz nine, tools self-tests, and bench harness verified clean"
status: done
priority: 2
type: task
tags: [ci, tooling, benchmarks, fuzz]
created_at: 2026-12-03T06:40:00.000000000Z
updated_at: 2026-12-03T06:40:00.000000000Z
done_at: 2026-12-03T06:40:00.000000000Z
---
Audit of the engineering surface at main f248d6ea (lane/practice, 2026-12-03): `tools/`, `.github/workflows/`, `benchmarks/`, `fuzz/`, `editors/vscode`, and the `.gitignore`/workspace manifests, each claim checked against the file rather than the docs prose.

## Fixed

- `benchmarks/{run,startup,ab}.sh`: the `TIMEOUT` guard called bare `timeout "$TIMEOUT_SECS"`, whose SIGTERM a parked ds interpreter outlives; the round then wedged and burned CPU. Now `timeout -k "$TIMEOUT_GRACE_SECS" "$TIMEOUT_SECS"` (10 s SIGKILL grace). Reproduced with a SIGTERM-ignoring child: bare `timeout 1` never returned within 10 s; `-k 2` killed it (status 137) at 3 s. Harness re-run green: `run.sh check strings` (ds/c/python/node, lua SKIP), `startup.sh bench -n 1 floor`, `ab.sh <bin> <bin> 1 strings`.
- `.github/workflows/ci.yml`: dropped `cargo nextest run -p ds-rt` from the test job. The line dates to e1fb17bc, when it ran ds-rt with `--features diag` because the workspace gate lacked it; the gate has been `--workspace --all-features` since, so the step re-ran the same tests across all three OS legs. Also corrected the stale "ds-pins' four gungraun kernels" comment (the crate has eight bench files, nine pinned kernels) to a count-agnostic spelling.

## Verified clean (no change)

- `fuzz/Cargo.toml` carries exactly the nine documented targets (`fuzz_parse`, `fuzz_check`, `fuzz_check_gen`, `fuzz_read_dsmod`, `fuzz_query_engine`, `fuzz_vm`, `fuzz_fmt`, `fuzz_pkg`, `fuzz_run_diff`) plus the non-target `gen_dsmod_seeds`; `fuzz.yml`'s six mirror jobs all name existing `crates/*/tests/*.rs` targets.
- CI matrix: nine jobs, every job has `timeout-minutes`; the fmt job pins `nightly-2026-11-13`; clippy runs under the action's stable default with no `-j`; the ds-fmt job's `git ls-files` pathspecs resolve 129 files and `ds fmt --check` over them is green.
- `benchmarks/run.sh check strings` end-to-end green; the C column compiles under `-Wall` warning-free.
- `python3 tools/check_comment_refs.py --self-test` and the scan (tier 1 zero, all tier-2 budgets at or under the frozen counts), `tools/test_gc_targets.py`, and `cargo fmt --all --check` green; `cargo metadata --offline` resolves 20 workspace packages.
- `editors/vscode` package.json scripts, tsconfig, esbuild entry, and `.gitignore` are internally coherent; the chain has no CI job (filed separately).

## Residual

- `tools/regen_docs.py` runs `cargo run` with no `subprocess` timeout; a wedged cargo (build-dir lock, hung rustc) blocks the regen indefinitely. Left unset because the cold build can legitimately exceed any fixed bound.
- Host `tombi 1.8.4` wants to reformat five tracked TOML files; filed as a version-drift card rather than a silent reformat.
