//! The script boundary's `?` end to end through the `ds` binary: the
//! fold's synthesized entry carries the failure taxonomy as its return
//! union, so a top-level `?` splits the operand there — the success
//! members stay in the binding and the script continues, a failing
//! member propagates to the boundary, which renders the failure line
//! and halts (the later statements never run, the exit is nonzero, the
//! host reports the unhandled failure), and an operand naming no
//! success part answers the existing propagation refusals.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

/// The binary with a private working directory (the fixture writes its
/// probe file by a relative path) and a private script-cache root.
fn ds_in(dir: &PathBuf) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(dir);
    command.env("DS_CACHE", dir.join("cache"));
    command
}

/// A fresh empty working directory per call, below the OS temp root.
fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-script-try-{name}-"))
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

/// The success side: both reads narrow (`text` takes the string, `n`
/// the int — neither carries a failure member any later statement
/// could trip over), every statement runs, the exit is 0.
#[test]
fn the_successful_try_narrows_and_continues() {
    let dir = workdir("ok");
    let out = run(ds_in(&dir).arg("run").arg(fixture("script_try_ok.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        text(&out.stdout),
        "read key=value\nn is 7\n",
        "the narrowed bindings carry the success members alone"
    );
}

/// The io family across the boundary: the failing read's member
/// propagates, the boundary renders the failure line (the path rides
/// the member's payload), the later statement never runs, and the host
/// reports the unhandled failure beside a nonzero exit.
#[test]
fn the_failing_io_try_stops_the_script_nonzero() {
    let dir = workdir("io");
    let out = run(ds_in(&dir).arg("run").arg(fixture("script_try_io_fail.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "the failed read must exit nonzero");
    assert_eq!(
        text(&out.stdout),
        "io error: script_try_absent.cfg\n",
        "the boundary renders the failure line and nothing else"
    );
    assert!(
        text(&out.stderr).contains("unhandled io failure"),
        "the host reports the unhandled failure: {out:?}"
    );
}

/// The parse family across the boundary: the position payload renders
/// through the int renderer, the later statement never runs, the exit
/// is nonzero.
#[test]
fn the_failing_parse_try_stops_the_script_nonzero() {
    let dir = workdir("parse");
    let out = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("script_try_parse_fail.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "the failed parse must exit nonzero");
    assert_eq!(
        text(&out.stdout),
        "parse error: at position 2\n",
        "the boundary renders the position the parse gave up at"
    );
    assert!(
        text(&out.stderr).contains("unhandled parse failure"),
        "the host reports the unhandled failure: {out:?}"
    );
}

/// The operand must carry a success member for `?` to split: a bare
/// scalar at the script's tail propagates everything, so the existing
/// containment refusals answer and the script never runs.
#[test]
fn a_scalar_operand_answers_the_existing_refusals() {
    let dir = workdir("scalar");
    let out = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("script_try_scalar_refusal.ds")));
    let _ = fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "the refusal must exit nonzero");
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("DS2008") && stderr.contains("leaves nothing"),
        "the propagation refusals answer: {stderr}"
    );
}
