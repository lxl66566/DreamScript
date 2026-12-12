//! The derive walk's composed member-path reporting through the `ds`
//! binary: a nested decode failure reports the member path it gave up
//! under (the object keys, the array indices, and the derived targets
//! the walk descends through, `a.b[2].c`), a missing key names its own
//! key, the split entry's group helpers compose their fields' keys
//! through the peel, and a top-level shape failure keeps the plain
//! position line.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

/// The binary with a private working directory and a private
/// script-cache root.
fn ds_in(dir: &PathBuf) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(dir);
    command.env("DS_CACHE", dir.join("cache"));
    command
}

/// A fresh empty working directory per call, below the OS temp root.
fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-derive-member-path-{name}-"))
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Runs the command and flattens the outcome.
fn run(command: &mut Command) -> Output {
    command.output().expect("the binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// walk-composed: the nested failure's payload carries the composed
/// member path — the wrong scalar shape at the third element reports
/// `a.b[2].c`, the missing key at the second element `a.b[1].c`, a
/// non-object element `a.b[0]` (the inner walk's shape failure naming
/// no member of its own, the index joining bare), the nested target's
/// own missing key `a.b`, the outer missing key `a`, and the
/// top-level shape failure keeps the plain position line. The wide
/// split entry composes the first group's peel (the transfer prices a
/// branch a group, so later groups' failures answer position-only at
/// the entry — `f19` pins that boundary beside `f1`).
#[test]
fn a_nested_derive_decode_failure_reports_the_composed_path() {
    let dir = workdir("composed");
    let out = run(ds_in(&dir).arg("run").arg(fixture("derive_member_path.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        text(&out.stdout),
        concat!(
            "top ok t 3\n",
            "top err [a.b[2].c] at 0\n",
            "top err [a.b[1].c] at 0\n",
            "top err [a.b[0]] at 0\n",
            "top err [a.b] at 0\n",
            "top err [a] at 0\n",
            "top err [] at 0\n",
            "wide ok\n",
            "wide err [f1] at 0\n",
            "wide err [] at 0\n",
            "wide err [f0] at 0\n",
        ),
        "the composed member paths pin the descent"
    );
}
