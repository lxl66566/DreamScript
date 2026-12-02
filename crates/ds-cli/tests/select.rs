//! The bounded thunk race through `ds run`: `thunks.select(nanos)` answers the first arrival
//! under one deadline, or the race's own `race_err` when none lands in time. Each candidate runs
//! as its own racer under that deadline, the first settled one deposits its answer into the
//! bounded answers channel and ends the race by the nursery's first-failure door, and the
//! deadline-cut losers are cut at their parks with their kept deinits firing. What the fixtures
//! pin:
//!
//! - the first arrival: a parked candidate spawned first, a fast one behind it — the fast answer
//!   wins, the parked loser never runs on, and its kept deinit fires exactly once.
//! - a deadline that wins: the one candidate parks past the deadline, so the call answers the
//!   failure member and the cut candidate's kept deinit fires exactly once.
//! - the two causes apart: a candidate answering the io taxonomy's `timed_out` itself keeps that
//!   member, and only the race's own expiry answers `race_err`.
//! - the past deadline: `select(0)` answers the failure member at once and no candidate runs.
//! - the empty candidate set: the zero-bound answers channel's plain receive parks with no fiber to
//!   serve it, the stall guard answering the honest deadlock (the empty race's own shape).
//! - the answer span: a multi-word answer crosses through the answers channel whole.

use std::{env, fs, path::PathBuf, process::Command};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", test_cache());
    command
}

/// A private per-thread script-cache root: spawned runs never read or
/// write a real user cache directory, and the thread's exit removes it.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-select-cache-")
}

/// Writes `source` to a scratch file and runs it, answering (status,
/// stdout, stderr).
fn run_source(source: &str) -> (std::process::ExitStatus, String, String) {
    let dir = support::guarded_dir("ds-cli-select-src-");
    let path = dir.join("select_main.ds");
    fs::write(&path, source).expect("scratch source writes");
    let out = ds().arg("run").arg(&path).output().expect("ds run spawns");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Every `freed <id>` line of the run, in print order.
fn freed_lines(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|line| line.starts_with("freed "))
        .collect()
}

#[test]
fn the_first_arrival_wins_and_the_parked_loser_is_cut_once() {
    let (status, stdout, stderr) = run_source(
        r#"struct res: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn fast() -> int {
  const held = res { id: 1 }
  held.id + 40
}

fn slow() -> int {
  const held = res { id: 2 }
  sleep(2000000000)
  println("slow ran on")
  held.id + 50
}

fn main() -> int {
  const answer = [slow, fast].select(500000000).err((e) => -1)
  println("won ${answer}")
  0
}
"#,
    );
    assert!(status.success(), "the race exits clean: {stderr}");
    assert!(stdout.contains("won 41"), "the fast thunk won: {stdout}");
    assert!(
        !stdout.contains("slow ran on"),
        "the parked loser never ran on: {stdout}"
    );
    assert_eq!(
        freed_lines(&stdout),
        ["freed 1", "freed 2"],
        "the winner's value and the cut loser's fire exactly once each: {stdout}"
    );
}

#[test]
fn the_deadline_wins_and_the_cut_candidate_fires_once() {
    let (status, stdout, stderr) = run_source(
        r#"struct res: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn late() -> int {
  const held = res { id: 3 }
  sleep(2000000000)
  println("late ran on")
  held.id + 60
}

fn main() -> int {
  const cut = [late].select(20000000).err((e) => -1)
  println("cut ${cut}")
  0
}
"#,
    );
    assert!(status.success(), "the cut exits clean: {stderr}");
    assert!(stdout.contains("cut -1"), "the deadline answered: {stdout}");
    assert!(
        !stdout.contains("late ran on"),
        "the cut candidate never ran on: {stdout}"
    );
    assert_eq!(
        freed_lines(&stdout),
        ["freed 3"],
        "the cut candidate's kept value fires exactly once: {stdout}"
    );
}

#[test]
fn a_past_deadline_answers_at_once_with_no_candidate() {
    let (status, stdout, stderr) = run_source(
        r#"fn loud() -> int {
  println("candidate ran")
  9
}

fn main() -> int {
  const past = [loud].select(0).err((e) => -1)
  println("past ${past}")
  0
}
"#,
    );
    assert!(status.success(), "the at-once answer exits clean: {stderr}");
    assert!(stdout.contains("past -1"), "the failure answered: {stdout}");
    assert!(
        !stdout.contains("candidate ran"),
        "no racer spawned under a past deadline: {stdout}"
    );
}

#[test]
fn the_empty_candidate_set_parks_the_honest_deadlock() {
    let (status, _stdout, stderr) = run_source(
        r"fn main() -> int {
  const x = list[fn() -> int]().select(500000000)
  x.err((e) => -1)
}
",
    );
    assert_eq!(
        status.code(),
        Some(1),
        "the empty select deadlocks: {status}"
    );
    assert!(
        stderr.contains("nothing runnable"),
        "the stall guard reports: {stderr}"
    );
}

#[test]
fn an_honest_answer_keeps_its_own_member_apart_from_the_race_expiry() {
    let (status, stdout, stderr) = run_source(
        r#"fn honest() -> int | io_err::timed_out {
  io_err::timed_out
}

fn late() -> int | io_err::timed_out {
  sleep(2000000000)
  9
}

fn main() -> int {
  const kept = [honest].select(500000000)
  if kept is race_err {
    println("honest read as the race's expiry")
  } else {
    println("honest kept")
  }
  const cut = [late].select(20000000)
  if cut is race_err {
    println("expired")
  } else {
    println("expiry read as a candidate's")
  }
  0
}
"#,
    );
    assert!(status.success(), "both races exit clean: {stderr}");
    assert!(
        stdout.contains("honest kept"),
        "a candidate answering the deadline's member is no race expiry: {stdout}"
    );
    assert!(
        stdout.contains("expired"),
        "the deadline's own class answers the cut: {stdout}"
    );
}

#[test]
fn a_multi_word_answer_crosses_the_answers_channel_whole() {
    let (status, stdout, stderr) = run_source(
        r#"struct pair { a: int, b: string }

fn main() -> int {
  const p = [() => pair { a: 3, b: "xy" }].select(500000000).err((e) => pair { a: -1, b: "" })
  println("pair ${p.a} ${p.b}")
  0
}
"#,
    );
    assert!(status.success(), "the wider answer exits clean: {stderr}");
    assert!(
        stdout.contains("pair 3 xy"),
        "the answer's whole span crossed: {stdout}"
    );
}
