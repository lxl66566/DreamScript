//! The hosted-call reentry bound over `ds run`: nested container
//! combinators each drive the dispatch loop again inside the outer
//! drive's Rust frames, so the nesting depth is Rust recursion the
//! value stack's limit never sees. A depth past the bound answers the
//! structured `ReentryOverflow` trap — the run reports, the kept
//! frames' deinit hooks fire, and the process exits 1 — never the raw
//! stack overflow a deep nest used to abort with. What the fixtures
//! pin:
//!
//! - a nest past the bound: exit 1 with the trap naming the depth and the limit, the backtrace
//!   standing, and no abort anywhere.
//! - the trap unwind runs the deinit hooks: a linear holder live across the refused call prints its
//!   freed line.
//! - a shallow nest still runs: the bound sits above every legitimate depth.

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
    support::shared_dir("ds-cli-reentry-cache-")
}

/// Writes `source` to a scratch file and runs it, answering (status,
/// stdout, stderr).
fn run_source(source: &str) -> (std::process::ExitStatus, String, String) {
    let dir = support::guarded_dir("ds-cli-reentry-src-");
    let path = dir.join("reentry_main.ds");
    fs::write(&path, source).expect("scratch source writes");
    let out = ds().arg("run").arg(&path).output().expect("ds run spawns");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn nest_source(depth: &str) -> String {
    format!(
        r#"fn nest(n: int) -> int {{
  [0].map((x) => if n <= 0 {{ x }} else {{ nest(n - 1) }})[0]
}}

fn main() -> () {{
  println("nest ${{nest({depth})}}")
}}
"#
    )
}

#[test]
fn a_nest_past_the_bound_traps_instead_of_aborting() {
    let (status, stdout, stderr) = run_source(&nest_source("200"));
    assert_eq!(
        status.code(),
        Some(1),
        "the trap answers exit 1, never a signal abort: {stderr}"
    );
    assert!(
        stderr.contains(
            "nested container calls reached 41 levels of the host's reentry, the limit is 40"
        ),
        "the trap names the depth and the bound: {stderr}"
    );
    assert!(
        stderr.contains("backtrace"),
        "the kept frames stand for the report: {stderr}"
    );
    assert!(
        !stderr.contains("overflowed its stack") && !stderr.contains("stack overflow"),
        "no raw stack overflow surfaces: {stderr}"
    );
    assert!(
        !stdout.contains("nest"),
        "the run never completed: {stdout}"
    );
}

#[test]
fn the_trap_unwind_fires_the_live_holders_deinit() {
    let source = r#"struct held: ~Copyable {
  id: int
  deinit { println("freed ${self.id}") }
}

fn nest(n: int) -> int {
  [0].map((x) => if n <= 0 { x } else { nest(n - 1) })[0]
}

fn main() -> () {
  const h = held { id: 7 }
  println("nest ${nest(200)}")
}
"#;
    let (status, stdout, stderr) = run_source(source);
    assert_eq!(status.code(), Some(1), "the trap answers exit 1: {stderr}");
    assert!(
        stdout.contains("freed 7"),
        "the holder live across the refused call released: {stdout}"
    );
    assert!(
        !stdout.contains("nest"),
        "the run never reached its own print: {stdout}"
    );
}

#[test]
fn a_shallow_nest_still_runs() {
    let (status, stdout, stderr) = run_source(&nest_source("3"));
    assert!(status.success(), "the shallow nest exits clean: {stderr}");
    assert_eq!(
        stdout.trim_end(),
        "nest 0",
        "the answer came back: {stdout}"
    );
}
