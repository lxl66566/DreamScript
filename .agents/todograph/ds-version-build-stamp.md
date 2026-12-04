---
id: ds-version-build-stamp
description: "`ds --version` prints no build identity, so the bench harnesses can only refuse a foreign or cached binary by mtime"
status: done
priority: 3
type: task
tags: [performance, plumbing]
created_at: 2026-12-04T10:48:06.652294865Z
updated_at: 2026-12-04T11:01:05.868605314Z
done_at: 2026-12-04T11:01:05.868605314Z
---
`crates/ds-cli/build.rs` bakes the pipeline's build identity into every binary as `DS_BUILD_ID` (`run_cache::BUILD_ID`, the blake3 fold of the ten bytecode crates' trees and manifests, the workspace lock, and the run-path files), and nothing prints it: `ds --version` answers `ds <crate version>` alone.

The bench harnesses therefore judge their subject by file modification time, which cannot tell a cache-restored build of this tree from a foreign one, and cannot say which commit a binary came from when both mtimes are plausible.

What closes it:

- `ds --version` (or a subcommand beside it) prints the baked digest.
- a companion prints a fresh fold over the working tree, i.e. the same comparison `build_identity_watch.rs` makes in-process.
- the harnesses compare the two instead of walking `crates/*/src` mtimes: `run.sh bench` and `startup.sh bench` refuse a mismatch outright, `ab.sh` refuses a pair whose two sides carry one identity (the A/B that measures one build twice), and every row records the digest, not only the commit it was run from.

`run.sh`/`startup.sh` already carry the refusal path this would sharpen; they sit in `benchmarks/`, the identity in `crates/ds-cli`.

## Closed 2026-12-04 (lane versionstamp)

`ds --version` prints `ds <crate version> build=<digest>`, the digest `build.rs` bakes as `DS_BUILD_ID`, and the hidden `ds build-id <workspace root>` re-folds that digest over a tree's current bytes (exit 1 when the root cannot fold: the empty answer would read as a matching identity). `build=` is the one spelling every record uses.

- `run.sh bench` and `startup.sh bench` refuse a binary whose baked digest differs from the fold of their own tree, and one that reports no digest at all; their `--json` meta line carries `ds_build` beside `ds` and `git`. `check` still neither records nor refuses.
- `ab.sh` records each side's digest in its provenance line (`# ab: A: <path> build=<digest> [foreign]`) and refuses a pair whose two sides carry one identity before any round runs, since that pair times one build twice.
- The harnesses no longer walk source mtimes: the digest tells a cache-restored or foreign build from this tree's, which file times could not.
- `benchmarks/selftest.sh` drives accept, refuse and one-identity over stand-ins that fabricate both probes; `crates/ds-cli/tests/version_stamp.rs` pins the version line, the tree fold and the refusal.

Open consequence: the digest folds the bytecode crates, the lock and the CLI's run path, not every crate, so a stale binary differing only in an unfolded crate (ds-vm among them) passes where the mtime probe refused it. `ab.sh` also refuses a same-source flag A/B (checked vs relaxed-slots) when both sides were built from one tree; that pair needs two identities, which the digest cannot invent.

Landed at 5e10e80d.
