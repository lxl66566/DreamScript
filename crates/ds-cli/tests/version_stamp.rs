//! The build stamp through the binary: `ds --version` names the identity the
//! binary was built with, and `ds build-id` folds a tree's current bytes, so a
//! harness can compare two identities instead of reading file times.

use std::{path::Path, process::Command};

/// The workspace root this test builds in: crates/ds-cli is two levels below.
fn workspace_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("the ds-cli package sits under the workspace root")
}

fn ds(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ds"))
        .args(args)
        .output()
        .expect("the ds binary builds with the test")
}

/// The version line carries the baked digest in the spelling the bench
/// provenance line reads, so one field names the subject everywhere.
#[test]
fn the_version_line_carries_the_baked_identity() {
    let baked = env!("DS_BUILD_ID");
    assert_eq!(baked.len(), 64, "the baked identity is a blake3 hex digest");
    let output = ds(&["--version"]);
    assert!(output.status.success(), "`ds --version` exits zero");
    let line = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        line.trim_end(),
        format!("ds {} build={baked}", env!("CARGO_PKG_VERSION"))
    );
}

/// The fresh fold agrees with the baked digest in the tree the binary was
/// built from: this is the comparison the bench harnesses make, and the
/// in-process fresh-fold gate states it over `build_inputs` directly.
#[test]
fn the_working_tree_folds_the_identity_the_binary_carries() {
    let root = workspace_root();
    let output = ds(&["build-id", &root.to_string_lossy()]);
    assert!(
        output.status.success(),
        "`ds build-id` failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim_end(),
        env!("DS_BUILD_ID")
    );
}

/// A root that is not a workspace refuses instead of printing an empty digest:
/// the harnesses read the empty answer as a matching identity.
#[test]
fn a_tree_that_cannot_fold_refuses() {
    let dir = tempfile::tempdir().expect("temp root");
    let output = ds(&["build-id", &dir.path().to_string_lossy()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "a refused fold prints no digest");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("not a workspace root"),
        "the refusal names the root it cannot fold: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
