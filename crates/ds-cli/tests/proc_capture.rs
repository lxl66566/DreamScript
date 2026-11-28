//! The process face's capture half end to end through the `ds` binary:
//! a piped `proc_spawn` answers the linear `proc_handle`, `write` feeds
//! the child's stdin (the `close_in` seam ending its input while the
//! handle stays live), `read_out` takes its captured stdout and
//! `read_err` its captured stderr (the empty string a pipe's orderly
//! end), `wait` answers the exit status idempotently (`try_wait` the
//! non-blocking poll over the same reaped word), and the closing deinit
//! kills and reaps a still-running child — a program dropping the
//! handle without a wait still exits clean and promptly. A failed spawn
//! answers `proc_handle | io_err`, so a missing program answers its io
//! class instead of halting. One child writing both streams answers
//! each pipe's bytes separately, and a child that writes nothing
//! answers the orderly end on both. Every child is the ds binary itself
//! running a local script: portable everywhere the tests run, no
//! external commands; every run carries a wall bound, so a wedged child
//! fails the test instead of hanging the gate.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

mod support;

/// One private cache root per test binary, so the runs never touch a
/// real user cache directory.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-proc-capture-cache-")
}

/// Writes one source program into the test's private source directory.
fn source_file(tag: &str, text: &str) -> PathBuf {
    let dir = support::guarded_dir("ds-cli-proc-capture-src-");
    let path = dir.join(format!("{tag}.ds"));
    fs::write(&path, text).expect("the source writes");
    path
}

/// The ds binary's path, forward-slipped so a ds string literal holds
/// it on every platform.
fn ds_path() -> String {
    PathBuf::from(env!("CARGO_BIN_EXE_ds"))
        .to_string_lossy()
        .replace('\\', "/")
}

/// The path spelling a ds string literal holds.
fn ds_str(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The wall bound one fixture run may take: generous against parallel load,
/// short enough that a wedged child never holds the gate.
const RUN_BOUND: Duration = Duration::from_secs(60);

/// Runs `ds run <source>` under the private cache, killing the run at
/// [`RUN_BOUND`] so a hung capture reads as this test's failure.
fn ds_run(source: &Path) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", test_cache())
        .arg("run")
        .arg(source)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the ds binary spawns");
    let deadline = Instant::now() + RUN_BOUND;
    while child.try_wait().expect("the run polls").is_none() {
        if Instant::now() >= deadline {
            child.kill().expect("the wedged run dies");
            let out = child.wait_with_output().expect("the killed run reports");
            panic!(
                "the run exceeded {RUN_BOUND:?}: stdout {} stderr {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("the run lands")
}

#[test]
fn the_capture_rows_answer_output_and_status() {
    // the child prints one line and answers the deliberate status 7
    let child = source_file(
        "child_status",
        "fn main() -> () {\n  println(\"child speaks\")\n  exit(7)\n  \
         println(\"unreachable\")\n}\n",
    );
    let source = source_file(
        "capture",
        &format!(
            r#"fn main() -> int {{
  const p = proc_spawn("{ds}", ["run", "{child}"])
  if p is io_err {{
    println("spawn failed")
    return 2
  }}
  const captured = drain(p)
  const status = wait(p).err((_: io_err) => -1)
  const again = wait(p).err((_: io_err) => -1)
  println("captured=${{captured}}")
  println("status=${{status}} again=${{again}}")
  0
}}

fn drain(p: proc_handle) -> string {{
  var captured = ""
  var done = false
  while !done {{
    const text = read_out(p, 4096)
    match text {{
      not_found => println("not_found")
      permission_denied => println("permission_denied")
      already_exists => println("already_exists")
      timed_out => println("timed_out")
      unexpected_eof => println("unexpected_eof")
      io_other {{ msg }} => println("other: ${{msg}}")
      piece => {{
        if piece == "" {{
          done = true
        }} else {{
          captured = captured + piece
        }}
      }}
    }}
  }}
  captured
}}
"#,
            ds = ds_path(),
            child = ds_str(&child),
        ),
    );
    let out = ds_run(&source);
    assert!(
        out.status.success(),
        "status {:?} stdout {} stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("captured=child speaks\n"),
        "the child's stdout rides the pipe: {stdout:?}"
    );
    assert!(
        stdout.contains("status=7 again=7"),
        "the wait answers the child's status idempotently: {stdout:?}"
    );
}

#[test]
fn the_two_streams_answer_their_own_bytes_and_a_silent_child_the_end() {
    // the loud child writes one line on each stream, the quiet one
    // writes nothing at all
    let loud = source_file(
        "child_loud",
        "fn main() -> () {\n  println(\"out one\")\n  eprintln(\"err one\")\n}\n",
    );
    let quiet = source_file("child_quiet", "fn main() -> () {}\n");
    let source = source_file(
        "both",
        &format!(
            r#"fn main() -> int {{
  const loud = proc_spawn("{ds}", ["run", "{loud}"])
  if loud is io_err {{
    println("spawn failed")
    return 2
  }}
  const out = drain_out(loud)
  const err = drain_err(loud)
  const loud_status = wait(loud).err((_: io_err) => -1)
  println("out=[${{out}}]")
  println("err=[${{err}}]")
  println("loud status=${{loud_status}}")
  const quiet = proc_spawn("{ds}", ["run", "{quiet}"])
  if quiet is io_err {{
    println("spawn failed")
    return 2
  }}
  const quiet_out = drain_out(quiet)
  const quiet_err = drain_err(quiet)
  const quiet_status = wait(quiet).err((_: io_err) => -1)
  println("quiet out=[${{quiet_out}}] err=[${{quiet_err}}] status=${{quiet_status}}")
  0
}}

fn drain_out(p: proc_handle) -> string {{
  var captured = ""
  var done = false
  while !done {{
    const text = read_out(p, 4096)
    match text {{
      not_found => println("not_found")
      permission_denied => println("permission_denied")
      already_exists => println("already_exists")
      timed_out => println("timed_out")
      unexpected_eof => println("unexpected_eof")
      io_other {{ msg }} => println("other: ${{msg}}")
      piece => {{
        if piece == "" {{
          done = true
        }} else {{
          captured = captured + piece
        }}
      }}
    }}
  }}
  captured
}}

fn drain_err(p: proc_handle) -> string {{
  var captured = ""
  var done = false
  while !done {{
    const text = read_err(p, 4096)
    match text {{
      not_found => println("not_found")
      permission_denied => println("permission_denied")
      already_exists => println("already_exists")
      timed_out => println("timed_out")
      unexpected_eof => println("unexpected_eof")
      io_other {{ msg }} => println("other: ${{msg}}")
      piece => {{
        if piece == "" {{
          done = true
        }} else {{
          captured = captured + piece
        }}
      }}
    }}
  }}
  captured
}}
"#,
            ds = ds_path(),
            loud = ds_str(&loud),
            quiet = ds_str(&quiet),
        ),
    );
    let out = ds_run(&source);
    assert!(
        out.status.success(),
        "status {:?} stdout {} stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("out=[out one\n]"),
        "the child's stdout answers its own pipe byte for byte: {stdout:?}"
    );
    assert!(
        stdout.contains("err=[err one\n]"),
        "the child's stderr answers the other pipe, never the output buffer: {stdout:?}"
    );
    assert!(
        stdout.contains("loud status=0"),
        "the loud child exits clean: {stdout:?}"
    );
    assert!(
        stdout.contains("quiet out=[] err=[] status=0"),
        "a child that writes nothing answers the orderly end on both pipes: {stdout:?}"
    );
}

#[test]
fn the_write_row_feeds_the_childs_stdin() {
    // the child answers one line of its own stdin back on stdout
    let child = source_file(
        "child_reads",
        "fn main() -> () {\n  const line = read_line().ok((l: string) => l).err((_: none) => \
         \"<eof>\")\n  println(\"got: ${line}\")\n}\n",
    );
    let source = source_file(
        "feeds",
        &format!(
            r#"fn main() -> int {{
  const p = proc_spawn("{ds}", ["run", "{child}"])
  if p is io_err {{
    println("spawn failed")
    return 2
  }}
  write(p, "ping\n")
  println("wrote")
  const text = read_out(p, 4096)
  match text {{
    not_found => println("not_found")
    permission_denied => println("permission_denied")
    already_exists => println("already_exists")
    timed_out => println("timed_out")
    unexpected_eof => println("unexpected_eof")
    io_other {{ msg }} => println("other: ${{msg}}")
    out => println("read=${{out}}")
  }}
  const status = wait(p).err((_: io_err) => -1)
  println("status=${{status}}")
  0
}}
"#,
            ds = ds_path(),
            child = ds_str(&child),
        ),
    );
    let out = ds_run(&source);
    assert!(
        out.status.success(),
        "status {:?} stdout {} stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("read=got: ping\n"),
        "the write reaches the child's stdin and the read takes its answer: {stdout:?}"
    );
    assert!(
        stdout.contains("status=0"),
        "the child exits clean: {stdout:?}"
    );
}

/// A missing program answers the `not_found` class through a match arm:
/// no handle is constructed, so nothing prints or halts and no deinit
/// exists for the dropped construction.
#[test]
fn a_missing_program_answers_the_spawns_io_floor() {
    let source = source_file(
        "failed_spawn",
        "fn main() -> int {\n  const p = proc_spawn(\"ds-proc-capture-no-such-program\", [])\n  \
         match p {\n    not_found => println(\"not_found\")\n    permission_denied => \
         println(\"permission_denied\")\n    already_exists => println(\"already_exists\")\n    \
         timed_out => println(\"timed_out\")\n    unexpected_eof => println(\"unexpected_eof\")\n    \
         io_other { msg } => println(\"other: ${msg}\")\n    _ => println(\"spawned\")\n  }\n  \
         0\n}\n",
    );
    let out = ds_run(&source);
    assert!(
        out.status.success(),
        "the union answer never halts: status {:?} stdout {:?} stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.lines().any(|line| line == "not_found"),
        "the missing program answers the not_found class: {stdout:?}"
    );
}

#[test]
fn the_closing_deinit_kills_a_still_running_child() {
    // the child sleeps far past the parent's whole run, so only the
    // handle's closing deinit can end it — the parent drops the handle
    // without a wait and still exits clean and promptly
    let child = source_file(
        "child_sleeps",
        "fn main() -> () {\n  sleep(60000000000)\n}\n",
    );
    let source = source_file(
        "drops",
        &format!(
            r#"fn main() -> int {{
  const p = proc_spawn("{ds}", ["run", "{child}"])
  if p is io_err {{
    println("spawn failed")
    return 2
  }}
  println("spawned")
  0
}}
"#,
            ds = ds_path(),
            child = ds_str(&child),
        ),
    );
    let started = Instant::now();
    let out = ds_run(&source);
    let elapsed = started.elapsed();
    assert!(
        out.status.success(),
        "a dropped handle's deinit keeps the exit clean: status {:?} stdout {} stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "spawned\n");
    // generous against parallel load: the child sleeps a minute, the
    // run ends when the deinit kills it
    assert!(
        elapsed.as_secs() < 30,
        "the deinit reaps the child instead of waiting it out: {elapsed:?}"
    );
}

/// The stdin-close seam: `close_in` ends the child's input while the
/// handle stays live, so a child reading its stdin to the end sees the
/// orderly end and exits on its own — the parent never closes the
/// whole handle before the wait.
#[test]
fn the_stdin_close_seam_ends_the_childs_input() {
    // the child counts its stdin lines until the end of input
    let child = source_file(
        "child_counts",
        "fn main() -> () {\n  var n = 0\n  var done = false\n  while !done {\n    const line = \
         read_line().ok((l: string) => l).err((_: none) => \"<eof>\")\n    if line == \"<eof>\" \
         {\n      done = true\n    } else {\n      n = n + 1\n    }\n  }\n  \
         println(\"lines=${n}\")\n}\n",
    );
    let source = source_file(
        "closes_in",
        &format!(
            r#"fn main() -> int {{
  const p = proc_spawn("{ds}", ["run", "{child}"])
  if p is io_err {{
    println("spawn failed")
    return 2
  }}
  write(p, "one\ntwo\n")
  close_in(p)
  const captured = drain(p)
  const status = wait(p).err((_: io_err) => -1)
  println("captured=${{captured}}")
  println("status=${{status}}")
  0
}}

fn drain(p: proc_handle) -> string {{
  var captured = ""
  var done = false
  while !done {{
    const text = read_out(p, 4096)
    match text {{
      not_found => println("not_found")
      permission_denied => println("permission_denied")
      already_exists => println("already_exists")
      timed_out => println("timed_out")
      unexpected_eof => println("unexpected_eof")
      io_other {{ msg }} => println("other: ${{msg}}")
      piece => {{
        if piece == "" {{
          done = true
        }} else {{
          captured = captured + piece
        }}
      }}
    }}
  }}
  captured
}}
"#,
            ds = ds_path(),
            child = ds_str(&child),
        ),
    );
    let out = ds_run(&source);
    assert!(
        out.status.success(),
        "status {:?} stdout {} stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("captured=lines=2\n"),
        "the closed stdin ends the child's input, so it counts its two lines: {stdout:?}"
    );
    assert!(
        stdout.contains("status=0"),
        "the child exits clean on its own: {stdout:?}"
    );
}

/// The stderr read row: `read_err` takes the child's captured
/// diagnostics the way `read_out` takes its output, the empty string
/// the pipe's orderly end.
#[test]
fn the_stderr_read_row_takes_the_childs_diagnostics() {
    // the child complains on stderr and answers the deliberate status 5
    let child = source_file(
        "child_complains",
        "fn main() -> () {\n  eprintln(\"child complains\")\n  exit(5)\n  \
         println(\"unreachable\")\n}\n",
    );
    let source = source_file(
        "reads_err",
        &format!(
            r#"fn main() -> int {{
  const p = proc_spawn("{ds}", ["run", "{child}"])
  if p is io_err {{
    println("spawn failed")
    return 2
  }}
  const captured = drain_err(p)
  const status = wait(p).err((_: io_err) => -1)
  println("captured=${{captured}}")
  println("status=${{status}}")
  0
}}

fn drain_err(p: proc_handle) -> string {{
  var captured = ""
  var done = false
  while !done {{
    const text = read_err(p, 4096)
    match text {{
      not_found => println("not_found")
      permission_denied => println("permission_denied")
      already_exists => println("already_exists")
      timed_out => println("timed_out")
      unexpected_eof => println("unexpected_eof")
      io_other {{ msg }} => println("other: ${{msg}}")
      piece => {{
        if piece == "" {{
          done = true
        }} else {{
          captured = captured + piece
        }}
      }}
    }}
  }}
  captured
}}
"#,
            ds = ds_path(),
            child = ds_str(&child),
        ),
    );
    let out = ds_run(&source);
    assert!(
        out.status.success(),
        "status {:?} stdout {} stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("captured=child complains\n"),
        "the child's stderr rides its own pipe: {stdout:?}"
    );
    assert!(
        stdout.contains("status=5"),
        "the child's deliberate status answers the wait: {stdout:?}"
    );
}

/// The non-blocking poll: `try_wait` answers the already-reaped status
/// of an exited child (the wait's own word, idempotently), the none
/// member while a child runs — the sleeping child's handle dying by
/// the scope-exit deinit, the same kill-and-reap as the drop row.
#[test]
fn the_try_wait_row_polls_without_blocking() {
    // the quick child prints one line and answers the status 7
    let quick = source_file(
        "child_quick",
        "fn main() -> () {\n  println(\"quick speaks\")\n  exit(7)\n  \
         println(\"unreachable\")\n}\n",
    );
    // the sleeper runs far past the parent's whole run
    let sleeper = source_file(
        "child_sleeps_again",
        "fn main() -> () {\n  sleep(60000000000)\n}\n",
    );
    let source = source_file(
        "polls",
        &format!(
            r#"fn main() -> int {{
  const quick = proc_spawn("{ds}", ["run", "{quick}"])
  if quick is io_err {{
    println("spawn failed")
    return 2
  }}
  const status = wait(quick).err((_: io_err) => -1)
  const again = try_wait(quick)
  if again is none {{
    println("again=none")
  }} else {{
    println("again=${{again}}")
  }}
  const sleeper = proc_spawn("{ds}", ["run", "{sleeper}"])
  if sleeper is io_err {{
    println("spawn failed")
    return 2
  }}
  const poll = try_wait(sleeper)
  if poll is none {{
    println("poll=none")
  }} else {{
    println("poll=${{poll}}")
  }}
  println("status=${{status}}")
  0
}}
"#,
            ds = ds_path(),
            quick = ds_str(&quick),
            sleeper = ds_str(&sleeper),
        ),
    );
    let started = Instant::now();
    let out = ds_run(&source);
    let elapsed = started.elapsed();
    assert!(
        out.status.success(),
        "status {:?} stdout {} stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("again=7"),
        "the poll answers the already-reaped status: {stdout:?}"
    );
    assert!(
        stdout.contains("poll=none"),
        "the sleeper is still running, so the poll answers none: {stdout:?}"
    );
    assert!(
        stdout.contains("status=7"),
        "the quick child's status answers the wait: {stdout:?}"
    );
    assert!(
        elapsed.as_secs() < 30,
        "the sleeper's handle dies by the deinit, never the wait: {elapsed:?}"
    );
}
