---
id: bench-stale-binary
description: No harness records which commit the binary under test was built from, so a stale or foreign ds shows a phantom A/B delta
status: done
priority: 3
type: task
tags: [performance, plumbing]
created_at: 2026-12-04T09:57:28.348873797Z
updated_at: 2026-12-04T10:50:22.8838851Z
done_at: 2026-12-04T10:48:17.593837147Z
---
`ds --version` answers the crate version alone (`ds 0.1.0`), so neither bench harness can tell which commit the binary under test was built from. A `DS_BIN` from another worktree or commit, or a `target/release/ds` left over from a pre-edit build, measures the wrong program: the delta against a committed table is phantom, and the same class is already recorded for the corpus byte-diff base binary ("rebuild it from the worktree's own HEAD, since a shared-cache binary from another commit shows phantom diffs").

Ruling needed: refuse, warn, or record.
- A build stamp is the unambiguous fix (`ds --version` also printing the `DS_BUILD_ID` the dsmod seam already folds), but that lives in `crates/ds-cli`, outside the benchmark harness's own files.
- An mtime probe in the harnesses (`crates/*/src/**/*.rs` newer than the binary) is benchmarks-only but heuristic.
- The harnesses already print the binary path (`run.sh`/`startup.sh` header, and `ab.sh`'s `# ab: A=... B=...` line), so attribution is possible by hand; nothing puts the binary's identity in the `run.sh bench --json` meta line, which is what a saved campaign reads.

## Closed 2026-12-04 (lane cihygiene)

Every harness now records the subject of its rows and refuses a build that cannot be this tree's:

- `run.sh bench` prints `# ds: <path> (<version>) git=<commit>`, and its `--json` meta line carries `git` and `ds_path` beside the interpreter versions. `startup.sh` writes the same meta object first under `--json` and carries `git=` on its plain header. `ab.sh` prints one provenance line per side.
- `run.sh bench` and `startup.sh bench` refuse a binary older than the newest file under `crates/*/src` beside the workspace manifests and lock. A leftover `target/release/ds` or one lifted from another worktree times another commit's code, which reads as a phantom delta against every committed table. `check` reads correctness rather than timing, so it neither records nor refuses.
- `ab.sh` reports instead of refusing, since its two sides come from two builds by design: `foreign` for a path outside this tree, `predates:<source>` for a build older than the sources beside it.
- `benchmarks/selftest.sh` pins the four verdicts over stand-ins fixed to `touch -t 200001010000`.

The stamp itself is still missing: `ds --version` answers the crate version alone, so the probe is an mtime heuristic and does not tell a cache-restored build from a foreign one. That half lives in `crates/ds-cli` and is carded as `ds-version-build-stamp`.
Landed at 60bf9042.
