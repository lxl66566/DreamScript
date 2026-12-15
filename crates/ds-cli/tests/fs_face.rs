//! End-to-end through the `ds` binary over the real ambient: the @std
//! fs face. The path members compose around the host's own separator
//! (`fs_sep`), and every fact the fixture prints derives from that
//! answer, so the golden stdout is host-independent — no hardcoded
//! absolute path and no host-shaped literal anywhere. The pins cover
//! each op's happy and failure faces: the composition, the empty-part
//! pass-throughs, the never-doubled joining edge, the parent and
//! file-name splits (a bare name its own file name, a bare name's
//! parent none, the drive-colon head parenting to the drive's own root
//! on windows and the plain directory name on unix, the bare drive
//! parentless), the directory probe over a directory, a file, and a
//! missing path, the rename round with its read-back, and the missing
//! source's `not_found` class.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

/// The binary with a private working directory (the fixture's fs
/// operations run against it by relative path) and a private
/// script-cache root.
fn ds_in(dir: &PathBuf) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(dir);
    command.env("DS_CACHE", dir.join("cache"));
    command
}

/// A fresh empty working directory per call, below the OS temp root.
fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-fs-face-{name}-"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Runs the command, removes the working directory, answers the
/// process output.
fn run(command: &mut Command, dir: &PathBuf) -> Output {
    let out = command.output().expect("the binary runs");
    let _ = fs::remove_dir_all(dir);
    out
}

/// The acceptance: every path fact composes, the probe and rename
/// faces answer, and the failure classes stay branchable.
#[test]
fn the_fs_face_runs_over_a_tempdir_cwd() {
    let dir = workdir("face");
    let out = run(ds_in(&dir).arg("run").arg(fixture("fs_face.ds")), &dir);
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "join true\n",
            "join-empty true\n",
            "join-edge true\n",
            "parent true\n",
            "parent-bare true\n",
            "parent-root true\n",
            "parent-drive true\n",
            "parent-drive-spelled true\n",
            "parent-drive-bare true\n",
            "name true\n",
            "name-bare true\n",
            "name-tail true\n",
            "mkdir ok\n",
            "dir true\n",
            "write ok\n",
            "file false\n",
            "missing false\n",
            "rename ok\n",
            "moved hello\n",
            "rename-missing not_found\n",
            "cwd-ok true\n",
        ),
        "the golden stdout drifted"
    );
}
