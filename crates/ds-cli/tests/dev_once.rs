//! The one-shot `ds dev` face through the `ds` binary (no `--hot`): the
//! single round arms no suspension request, so a loop-carrying main
//! drives to completion exactly as a plain run's drive does — the
//! program's own prints land whole and the command answers on the
//! drive's outcome. The hot loop's window cadence (the per-round
//! suspension arming) lives in dev_hot.rs.

use std::process::Command;

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", support::guarded_dir("ds-cli-dev-once-cache-"));
    command
}

/// Runs one spawn to completion: (status, stdout, stderr).
fn out(command: &mut Command) -> (bool, String, String) {
    let produced = command.output().expect("the binary runs");
    (
        produced.status.success(),
        String::from_utf8_lossy(&produced.stdout).into_owned(),
        String::from_utf8_lossy(&produced.stderr).into_owned(),
    )
}

/// The card's repro: a main whose body carries a while loop.
fn loop_script() -> &'static str {
    concat!(
        "fn main() {\n",
        "  var i = 0\n",
        "  while i < 3 {\n",
        "    i += 1\n",
        "  }\n",
        "  println(\"done\")\n",
        "}\n",
    )
}

/// The loop-carrying main completes: the full program output on stdout
/// (the answer echo `()` rides behind it — the dev face echoes the
/// entry's answer where the default run face stays silent), exit 0, a
/// quiet stderr. The same script under `ds run` prints the same program
/// bytes alone.
#[test]
fn a_loop_carrying_main_completes_under_the_one_shot_dev() {
    let dir = support::guarded_dir("ds-cli-dev-once-loop-");
    let path = dir.join("loop.ds");
    std::fs::write(&path, loop_script()).expect("the loop script writes");
    let (ok, stdout, stderr) = out(ds().arg("dev").arg(&path));
    assert!(ok, "the one-shot dev completes: {stderr}");
    assert_eq!(stdout, "done\n()\n", "the loop script's full output");
    assert_eq!(stderr, "", "the completion is quiet");
    let (ok, stdout, stderr) = out(ds().arg("run").arg(&path));
    assert!(ok, "the plain run completes: {stderr}");
    assert_eq!(stdout, "done\n", "the run prints the program output alone");
    assert_eq!(stderr, "");
}

/// The one-shot dev answers byte-for-byte what the run path answers:
/// same script, identical stdout, stderr, and status. A declared int
/// entry makes the raw streams comparable — the run face prints its
/// answer under `--print-result`, the dev face echoes it either way,
/// and both spell each word through the same printer.
#[test]
fn the_one_shot_dev_answers_the_run_path_byte_for_byte() {
    let dir = support::guarded_dir("ds-cli-dev-once-parity-");
    let path = dir.join("parity.ds");
    let source = concat!(
        "fn main() -> int {\n",
        "  var i = 0\n",
        "  while i < 3 {\n",
        "    i += 1\n",
        "  }\n",
        "  println(\"counted\")\n",
        "  return 0\n",
        "}\n",
    );
    std::fs::write(&path, source).expect("the parity script writes");
    let run = out(ds().arg("run").arg("--print-result").arg(&path));
    let dev = out(ds().arg("dev").arg(&path));
    assert_eq!(run, dev, "the drives answer identical bytes and status");
}
