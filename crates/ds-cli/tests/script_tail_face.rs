//! The script boundary's bare failure tail end to end through the `ds`
//! binary: a top-level statement answering a pure failure union with no `?`
//! halts at the folded entry the way a propagated member does — the failure
//! line on stdout, the armed error trace, the host's unhandled-failure note,
//! exit 1. `--print-result` stays orthogonal, and a clean tail keeps the
//! ordinary exit-0 run.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod support;

/// The binary with a private working directory and a private script-cache
/// root.
fn ds_in(dir: &PathBuf) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(dir);
    command.env("DS_CACHE", dir.join("cache"));
    command
}

/// A fresh empty working directory per call, below the OS temp root.
fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-script-tail-{name}-"))
}

/// Writes one source into the workdir and answers its path.
fn source(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, text).expect("the source writes");
    path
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

/// The bare tail and the propagated `?` over the same failing path render
/// the same failure line and exit 1: the boundary halt is one gate, so the
/// tail's shape never changes the report.
#[test]
fn the_bare_failure_tail_renders_like_the_propagated_try() {
    let dir = workdir("same-report");
    let propagated = source(
        &dir,
        "propagated.ds",
        concat!(
            "const text = read_file(\"script_tail_absent.cfg\")?\n",
            "println(\"past\")\n",
        ),
    );
    let bare = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("script_tail_io_fail.ds")));
    let propagated = run(ds_in(&dir).arg("run").arg(&propagated));
    let _ = fs::remove_dir_all(&dir);
    for (tag, out) in [("bare", &bare), ("propagated", &propagated)] {
        assert_eq!(
            out.status.code(),
            Some(1),
            "the {tag} failure exits 1: {out:?}"
        );
        assert_eq!(
            text(&out.stdout),
            "io error: script_tail_absent.cfg\n",
            "the {tag} failure renders the line and nothing after it"
        );
        let err = text(&out.stderr);
        assert!(
            err.contains("error trace (innermost first):"),
            "the {tag} failure arms the trace: {err}"
        );
        assert!(
            err.contains("unhandled io failure"),
            "the {tag} failure carries the host note: {err}"
        );
    }
}

/// The answer switch never reaches a halted run: the failure line is the
/// whole report either way, and a clean unit tail keeps exit 0.
#[test]
fn the_switch_and_the_clean_tail_stay_orthogonal() {
    let dir = workdir("switch");
    let clean = source(&dir, "clean.ds", "println(\"clean tail\")\n");
    let bare = run(ds_in(&dir)
        .arg("run")
        .arg(fixture("script_tail_io_fail.ds")));
    let printed = run(ds_in(&dir)
        .arg("run")
        .arg("--print-result")
        .arg(fixture("script_tail_io_fail.ds")));
    let plain = run(ds_in(&dir).arg("run").arg(&clean));
    let _ = fs::remove_dir_all(&dir);
    for (tag, out) in [("plain", &bare), ("printed", &printed)] {
        assert_eq!(
            text(&out.stdout),
            "io error: script_tail_absent.cfg\n",
            "the {tag} switch prints no raw answer words beside the failure line"
        );
        assert_eq!(out.status.code(), Some(1), "the {tag} run failed");
    }
    assert_eq!(plain.status.code(), Some(0), "the clean tail run is clean");
    assert_eq!(text(&plain.stdout), "clean tail\n");
}

/// A `() | io_err` tail answering the success member is data: the run exits
/// 0 silent, and only the failure member halts.
#[test]
fn a_success_member_at_the_tail_stays_data() {
    let dir = workdir("success-member");
    let quiet = source(
        &dir,
        "quiet.ds",
        concat!(
            "fn quiet() -> () | io_err {\n",
            "  ()\n",
            "}\n",
            "quiet()\n",
        ),
    );
    let out = run(ds_in(&dir).arg("run").arg(&quiet));
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(0), "the success member is data");
    assert_eq!(text(&out.stdout), "", "the run prints nothing");
    assert_eq!(text(&out.stderr), "", "the run reports nothing");
}
