//! The `ds build` input face: a wrong-shaped target refuses in the
//! verb's own words — the convention-naming refusal `ds run` answers
//! for the identical input, the same exit-code class beside it — never
//! the raw OS error the compile's read printed before the shape gate.

use std::{path::PathBuf, process::Command};

mod support;

fn ds(args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", support::shared_dir("ds-cli-build-face-cache-"))
        .args(args)
        .output()
        .expect("the ds binary runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// One existing directory without an extension: the refused input shape.
fn input_dir() -> PathBuf {
    let dir = support::guarded_dir("ds-cli-build-face-");
    std::fs::create_dir_all(dir.join("num")).expect("the input directory creates");
    dir.join("num")
}

/// The refusal line's subject half, before the shared fact.
fn subject(line: &str) -> &str {
    line.split("has no extension").next().unwrap_or("")
}

/// An output path the refusal never writes: a guarded temp file.
fn out_path() -> PathBuf {
    let dir = support::guarded_dir("ds-cli-build-face-out-");
    dir.join("out.dsmod")
}

#[test]
fn a_directory_input_refuses_naming_the_convention() {
    let input = input_dir();
    let out = out_path();
    let (code, stdout, err) = ds(&[
        "build",
        input.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(
        code,
        Some(1),
        "the refusal exits the sibling verbs' class: {err}"
    );
    assert!(stdout.is_empty(), "no stdout rides the refusal: {stdout}");
    assert!(
        err.contains("has no extension; ds build compiles .ds sources"),
        "the refusal names the one-file convention: {err}"
    );
    assert!(
        !err.contains("os error"),
        "no raw OS text rides the refusal: {err}"
    );
    assert!(
        !out.exists(),
        "the refusal writes no artifact: {}",
        out.display()
    );
}

#[test]
fn the_same_input_refuses_through_run_with_the_same_fact() {
    // the parity the gate pins: `ds run` over the identical directory
    // states the same extension fact in its own verb's words, at the
    // same exit-code class
    let input = input_dir();
    let (build_code, _, build_err) = ds(&[
        "build",
        input.to_str().unwrap(),
        "-o",
        out_path().to_str().unwrap(),
    ]);
    let (run_code, _, run_err) = ds(&["run", input.to_str().unwrap()]);
    assert_eq!(build_code, run_code, "one refusal class per input shape");
    assert!(
        run_err.contains("has no extension; ds run executes .ds sources and .dsmod modules"),
        "the sibling's own wording, the diff's anchor: {run_err}"
    );
    let build_fact = build_err
        .lines()
        .find(|line| line.contains("has no extension"))
        .expect("the build refusal names the fact");
    let run_fact = run_err
        .lines()
        .find(|line| line.contains("has no extension"))
        .expect("the run refusal names the fact");
    assert_eq!(
        subject(build_fact),
        subject(run_fact),
        "both verbs name the identical input: {build_fact} | {run_fact}"
    );
}

#[test]
fn a_ds_named_directory_refuses_naming_the_fact() {
    // the corner the extension arm alone would read(2): a directory
    // wearing the accepted extension refuses on the directory fact
    let dir = support::guarded_dir("ds-cli-build-face-");
    let input = dir.join("wears.ds");
    std::fs::create_dir_all(&input).expect("the .ds-named directory creates");
    let (code, _, err) = ds(&[
        "build",
        input.to_str().unwrap(),
        "-o",
        out_path().to_str().unwrap(),
    ]);
    assert_eq!(
        code,
        Some(1),
        "the refusal exits the sibling verbs' class: {err}"
    );
    assert!(
        err.contains("is a directory; ds build compiles .ds sources"),
        "the refusal names the directory fact: {err}"
    );
    assert!(
        !err.contains("os error"),
        "no raw OS text rides the refusal: {err}"
    );
}
