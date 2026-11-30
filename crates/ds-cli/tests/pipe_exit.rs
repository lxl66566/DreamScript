//! The broken-pipe exit convention over `ds run`: a print-heavy run
//! whose stdout reader goes away (`ds run x.ds | head`) is an orderly
//! end, not a failure — the run answers success with no report at all,
//! every other write failure keeping its `OutputWrite` trap. What the
//! fixtures pin:
//!
//! - the closed pipe: one line read, the reader dropped, the run exits 0 with an empty stderr —
//!   never the broken-pipe trap and backtrace.
//! - a real write failure still traps: a write that answers ENOSPC keeps the `output write failed`
//!   report and exit 1 (Linux's /dev/full).

use std::{
    env, fs,
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Command, Stdio},
};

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
    support::shared_dir("ds-cli-pipe-cache-")
}

/// The many-line source: far more output than any reader consumes, so
/// the writes meet the closed pipe while the run still has lines to go.
fn source() -> String {
    r#"fn main() -> () {
  var i = 0
  while i < 100000 {
    println("line ${i}")
    i = i + 1
  }
}
"#
    .to_owned()
}

fn scratch() -> PathBuf {
    let dir = support::guarded_dir("ds-cli-pipe-src-");
    let path = dir.join("pipe_main.ds");
    fs::write(&path, source()).expect("scratch source writes");
    path
}

#[test]
fn a_closed_stdout_pipe_ends_the_run_cleanly_and_silently() {
    let path = scratch();
    let mut child = ds()
        .arg("run")
        .arg(&path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ds run spawns");
    // the consumer reads its one line, then goes away — the pipe closes
    // under the run, the next write answers BrokenPipe
    let mut line = String::new();
    {
        let reader = child.stdout.take().expect("piped stdout");
        let mut lines = BufReader::new(reader);
        lines
            .read_line(&mut line)
            .expect("the first output line reads");
    }
    assert!(
        line.starts_with("line 0"),
        "the run's own output reached the reader: {line}"
    );
    let status = child.wait().expect("ds run reaps");
    assert!(
        status.success(),
        "the closed pipe is an orderly end, exit 0"
    );
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("piped stderr")
        .read_to_string(&mut stderr)
        .expect("the stderr reads");
    assert!(
        stderr.is_empty(),
        "no report stands over the closed pipe: {stderr}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_real_write_failure_still_traps() {
    // /dev/full answers ENOSPC on every write: the trap keeps its
    // report and the failed status — only BrokenPipe is the filter's
    // orderly end
    let full = fs::File::create("/dev/full").expect("/dev/full opens");
    let out = ds()
        .arg("run")
        .arg(scratch())
        .stdout(Stdio::from(full))
        .stderr(Stdio::piped())
        .output()
        .expect("ds run spawns");
    assert_eq!(
        out.status.code(),
        Some(1),
        "the write failure answers exit 1"
    );
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        stderr.contains("output write failed"),
        "the trap report stands: {stderr}"
    );
}
