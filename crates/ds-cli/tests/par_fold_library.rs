//! The par_reduce associativity residual's library answer end to end
//! through the `ds` binary: the chunked fold — the caller splits k
//! chunks over the landed list members (the range-for split, the
//! take/drop slices, the fold member), folds each chunk, and merges the
//! partials in input order — answers the flat fold's own answer on
//! every shape, the empty-input and over-chunked edges included, and
//! replays byte-identically across runs. The merge being ordered by
//! construction is what replaces the refused `associative` marker
//! trait; the pooled half of the composition (the fork_map seam folding
//! the chunks on workers) rides the fork pool's admission round, so the
//! pin runs the sequential drive the CLI hosts keep.

use std::{env, path::PathBuf, process::Command};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", test_cache());
    command
}

/// A private per-thread script-cache root: spawned runs never read or
/// write a real user cache directory.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-parfold-cache-")
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/par_fold_chunks.ds")
}

fn run_ok() -> String {
    let out = ds()
        .arg("run")
        .arg(fixture())
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the run failed: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn the_chunked_fold_answers_the_flat_fold_and_replays() {
    let first = run_ok();
    assert_eq!(first, "ok\n");
    // The warm-cache replay answers byte-identically: the merge is
    // ordered by construction, so the answer replays whatever the
    // drive does.
    assert_eq!(run_ok(), first);
}
