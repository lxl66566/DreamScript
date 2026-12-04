---
id: ds-version-build-stamp
description: "`ds --version` prints no build identity, so the bench harnesses can only refuse a foreign or cached binary by mtime"
status: open
priority: 3
type: task
tags: [performance, plumbing]
created_at: 2026-12-04T10:48:06.652294865Z
updated_at: 2026-12-04T10:48:06.652294865Z
---
`crates/ds-cli/build.rs` bakes the pipeline's build identity into every binary as `DS_BUILD_ID` (`run_cache::BUILD_ID`, the blake3 fold of the ten bytecode crates' trees and manifests, the workspace lock, and the run-path files), and nothing prints it: `ds --version` answers `ds <crate version>` alone.

The bench harnesses therefore judge their subject by file modification time, which cannot tell a cache-restored build of this tree from a foreign one, and cannot say which commit a binary came from when both mtimes are plausible.

What closes it:

- `ds --version` (or a subcommand beside it) prints the baked digest.
- a companion prints a fresh fold over the working tree, i.e. the same comparison `build_identity_watch.rs` makes in-process.
- the harnesses compare the two instead of walking `crates/*/src` mtimes: `run.sh bench` and `startup.sh bench` refuse a mismatch outright, `ab.sh` refuses a pair whose two sides carry one identity (the A/B that measures one build twice), and every row records the digest, not only the commit it was run from.

`run.sh`/`startup.sh` already carry the refusal path this would sharpen; they sit in `benchmarks/`, the identity in `crates/ds-cli`.
