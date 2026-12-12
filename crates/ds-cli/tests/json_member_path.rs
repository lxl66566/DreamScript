//! The json grammar walk's member-path reporting through the `ds`
//! binary: the parser threads the member keys and array indices it
//! descends through, so a nested wrong literal fails under the
//! composed path (`a.b[2].c`) — readable from the failure's payload in
//! source, and rendered by the script boundary's failure line past the
//! position — while a top-level failure keeps the plain position line
//! the earlier pins spell byte for byte.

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
    support::guarded_dir(&format!("ds-cli-json-member-path-{name}-"))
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

/// jsonpath-payload: the nested failure carries the composed member
/// path — the object keys and the array index the walk sat in — beside
/// the offset, both readable as the tag's payload fields in source.
#[test]
fn jsonpath_nested_member_failure_reports_the_composed_path() {
    let dir = workdir("payload");
    let out = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("json_member_path_payload.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        text(&out.stdout),
        "at a.b[2].c position 25\n",
        "the failure's payload carries the composed member path"
    );
}

/// jsonpath-boundary: the boundary's failure line renders the position
/// with the composed member path in parentheses behind it, the later
/// statement never runs, and the host reports the unhandled failure
/// beside a nonzero exit.
#[test]
fn jsonpath_nested_member_failure_renders_the_path_at_the_boundary() {
    let dir = workdir("boundary");
    let out = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("json_member_path_boundary.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "the failed parse must exit nonzero");
    assert_eq!(
        text(&out.stdout),
        "parse error: at position 25 (a.b[2].c)\n",
        "the boundary renders the position with the member path behind it"
    );
    assert!(
        text(&out.stderr).contains("unhandled parse failure"),
        "the host reports the unhandled failure: {out:?}"
    );
}

/// jsonpath-compat: the top-level failure keeps the plain position
/// line — the empty path composes nothing — byte for byte with the
/// earlier parse-family pin.
#[test]
fn jsonpath_top_level_failure_keeps_the_position_line() {
    let dir = workdir("top-level");
    let out = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("script_try_parse_fail.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "the failed parse must exit nonzero");
    assert_eq!(
        text(&out.stdout),
        "parse error: at position 2\n",
        "the empty path keeps the plain position line"
    );
}
