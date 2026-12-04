---
id: bench-stale-binary
description: No harness records which commit the binary under test was built from, so a stale or foreign ds shows a phantom A/B delta
status: open
priority: 3
type: task
tags: [performance, plumbing]
created_at: 2026-12-04T09:57:28.348873797Z
updated_at: 2026-12-04T09:57:28.348873797Z
---
`ds --version` answers the crate version alone (`ds 0.1.0`), so neither bench harness can tell which commit the binary under test was built from. A `DS_BIN` from another worktree or commit, or a `target/release/ds` left over from a pre-edit build, measures the wrong program: the delta against a committed table is phantom, and the same class is already recorded for the corpus byte-diff base binary ("rebuild it from the worktree's own HEAD, since a shared-cache binary from another commit shows phantom diffs").

Ruling needed: refuse, warn, or record.
- A build stamp is the unambiguous fix (`ds --version` also printing the `DS_BUILD_ID` the dsmod seam already folds), but that lives in `crates/ds-cli`, outside the benchmark harness's own files.
- An mtime probe in the harnesses (`crates/*/src/**/*.rs` newer than the binary) is benchmarks-only but heuristic.
- The harnesses already print the binary path (`run.sh`/`startup.sh` header, and `ab.sh`'s `# ab: A=... B=...` line), so attribution is possible by hand; nothing puts the binary's identity in the `run.sh bench --json` meta line, which is what a saved campaign reads.
