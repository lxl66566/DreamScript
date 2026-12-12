//! The @std args face end to end through the `ds` binary: the
//! spec-driven split over a literal argv (positionals, bare and valued
//! flags, the short spelling sharing the long's key, the `--`
//! terminator, the last-wins repeat, the unknown flag answering
//! `args_err`) and the same parse over the process's own staged argv —
//! the `--args` words staging verbatim, hyphen-prefixed words included.

use std::{
    env,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", support::shared_dir("ds-cli-test-cache-"));
    command
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(command: &mut Command) -> Output {
    command.output().expect("the binary runs")
}

/// The literal-argv legs: every split shape over one fixture, the
/// answer lines spelling the parsed face. The fixture's last leg parses
/// the process's own staged argv — empty over a bare run, so the tail
/// repeats the empty leg.
#[test]
fn the_args_face_parses_the_literal_argv() {
    let out = run(ds().arg("run").arg(fixture("args_face.ds")));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "pos in.txt\n",
            "out x.csv\n",
            "verbose \n",
            "pos a|b\n",
            "out -\n",
            "verbose -\n",
            "pos --verbose\n",
            "out \n",
            "verbose -\n",
            "pos \n",
            "out b\n",
            "verbose -\n",
            "err --nope\n",
            "pos \n",
            "out -\n",
            "verbose -\n",
            "pos \n",
            "out -\n",
            "verbose -\n",
            "",
        )
    );
}

/// The process's own staged argv: the `--args` words carry hyphen
/// prefixes verbatim (`allow_hyphen_values` on the CLI surface), the
/// fixture's last leg parsing them through the same face — the bare
/// `--verbose` the empty value, `--out=z.bin` valued, `data` the
/// positional.
#[test]
fn the_args_face_parses_the_staged_process_argv() {
    let out = run(ds().arg("run").arg(fixture("args_face.ds")).args([
        "--args",
        "--verbose",
        "--out=z.bin",
        "data",
    ]));
    assert!(out.status.success(), "the run failed: {out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let tail: Vec<&str> = stdout.lines().rev().take(3).collect::<Vec<_>>();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    assert_eq!(tail, vec!["pos data", "out z.bin", "verbose "], "{stdout}");
}
