//! Run-time resolution of the `conformance/` corpus for test binaries.
//!
//! A test binary can outlive the worktree it was built in and then be
//! served from another checkout, its compile-time `env!("CARGO_MANIFEST_DIR")`
//! path dangling into the deleted checkout. Callers resolve the corpus at
//! run time instead: the checkout the binary runs from first (a target dir
//! inside a checkout sits under that root, so the walk up reaches its
//! corpus), then the compile-time checkout (a binary copied outside every
//! checkout still reaches the tree it was built in).

use std::path::{Path, PathBuf};

/// The repository's `conformance/` directory, resolved at run time.
///
/// Panics when neither the binary's checkout nor the compile-time checkout
/// holds the corpus (a target dir outside every checkout).
#[must_use]
pub fn dir() -> PathBuf {
    resolve("../../conformance")
}

/// One file in the corpus: `file("types_hybrid.ds")`.
///
/// Panics like [`dir`] when nothing holds the file. Both candidates are
/// probed at file grain rather than at the directory's: a checkout that
/// carries a `conformance/` without the named file (a corpus addition that
/// never reached it) must not shadow the one that does.
#[must_use]
pub fn file(name: &str) -> PathBuf {
    resolve(&format!("../../conformance/{name}"))
}

/// Resolves `rel`, a manifest-relative path in the tests'
/// `"../../conformance/<file>.ds"` spelling, at run time.
///
/// The walk-up drops `rel`'s leading parent-directory climb (the climb out
/// of `crates/<crate>` to the repo root) and joins the remainder against
/// each ancestor of the binary, so the contract covers paths that climb to
/// the repo root. The compile-time checkout is the fallback, never the
/// first answer: a checkout that still exists with a stale corpus of the
/// same file names would serve it silently from a binary running in
/// another tree. Panics when neither resolves.
#[must_use]
pub fn resolve(rel: &str) -> PathBuf {
    let mut rest = Path::new(rel);
    while let Ok(tail) = rest.strip_prefix("..") {
        rest = tail;
    }
    let exe = std::env::current_exe().expect("the test binary knows its own path");
    for ancestor in exe.ancestors().skip(1) {
        let candidate = ancestor.join(rest);
        if candidate.exists() {
            return candidate;
        }
    }
    let baked = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    if baked.exists() {
        return baked;
    }
    panic!(
        "conformance corpus unresolved: no ancestor of {} holds {} and {} is gone",
        exe.display(),
        rest.display(),
        baked.display(),
    );
}
