//! The `--multithread-executor` flag through the `ds` binary: the
//! opt-in arms the nursery drives, a gate-passing sibling batch rides a
//! worker thread (the executor suite's overlap witness at the CLI
//! level), and the observable bytes never move — the flagged run
//! answers what the plain run answers. Default off: the plain run is
//! the byte baseline and the sequential wall baseline.

use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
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
    support::shared_dir("ds-cli-mx-cache-")
}

/// The spin bound: long enough that one ride's wall separates an
/// overlapped batch (about the single wall) from a sequential one
/// (about the double), well above scheduler noise, short enough that
/// the file keeps the suite quick.
const SPIN_N: u64 = 3_000_000;

/// The witness: two nurseries measured against the monotonic clock —
/// one spin child, then two identical ones. stdout keeps the answers
/// (the deterministic bytes); stderr keeps the walls for the harness.
fn witness_source() -> String {
    format!(
        r#"fn spin(n: int) -> int {{
  var acc = 0
  var i = n
  while i > 0 {{
    acc = acc + i
    i = i - 1
  }}
  acc
}}

fn main() -> int {{
  const n = {SPIN_N}
  const t0 = mono()
  const one = nursery {{
    spawn {{ spin(n) }}
  }}
  const t1 = mono()
  const two = nursery {{
    spawn {{ spin(n) }}
    spawn {{ spin(n) }}
  }}
  const t2 = mono()
  println("answers ${{one[0]}} ${{two[0]}} ${{two[1]}}")
  eprintln("single ${{t1 - t0}}")
  eprintln("batch ${{t2 - t1}}")
  0
}}
"#,
    )
}

fn run_witness(flag: bool) -> Output {
    let dir = support::guarded_dir("ds-cli-mx-run-");
    let file = dir.join("mx_witness.ds");
    fs::write(&file, witness_source()).expect("source writes");
    let mut command = ds();
    command.arg("run").arg(&file);
    if flag {
        command.arg("--multithread-executor");
    }
    command.output().expect("ds run spawns")
}

/// `single <nanos>` / `batch <nanos>` off the witness's stderr.
fn wall(stderr: &[u8], label: &str) -> u128 {
    let text = String::from_utf8_lossy(stderr);
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(label) {
            return rest.trim().parse().expect("the wall parses");
        }
    }
    panic!("the {label} wall prints: {text}");
}

/// The flag's ride is real: the two spin siblings' batch wall reads
/// about one ride's wall, not the sequential double — the children ran
/// on worker threads. The plain run answers the sequential shape:
/// default off, the single-thread executor drives both itself.
#[test]
fn the_flag_rides_the_batch_on_worker_threads() {
    let plain = run_witness(false);
    assert!(
        plain.status.success(),
        "the plain run exits clean: {:?} {}",
        plain.status.code(),
        String::from_utf8_lossy(&plain.stdout)
    );
    let plain_single = wall(&plain.stderr, "single");
    let plain_batch = wall(&plain.stderr, "batch");
    assert!(
        plain_batch * 3 >= plain_single * 4,
        "the plain run drives the siblings sequentially: single {plain_single}, batch \
         {plain_batch}"
    );

    let flagged = run_witness(true);
    assert!(
        flagged.status.success(),
        "the flagged run exits clean: {:?} {}",
        flagged.status.code(),
        String::from_utf8_lossy(&flagged.stdout)
    );
    let single = wall(&flagged.stderr, "single");
    let batch = wall(&flagged.stderr, "batch");
    assert!(
        batch * 3 < single * 5,
        "the batch overlaps on the worker threads: single {single}, batch {batch}"
    );
}

/// The ride changes scheduling, never the observable bytes: the
/// flagged run's stdout equals the plain run's, byte for byte (the
/// answers collected in spawn order either way).
#[test]
fn the_flagged_run_answers_the_plain_bytes() {
    let plain = run_witness(false);
    let flagged = run_witness(true);
    assert!(plain.status.success(), "the plain run exits clean");
    assert!(flagged.status.success(), "the flagged run exits clean");
    assert_eq!(
        plain.stdout, flagged.stdout,
        "the answers read identically either way"
    );
    assert!(!plain.stdout.is_empty(), "the answers print");
}

/// The capturing-child witness: a spawn child builds a closure over a
/// deinit-carrying binding and then makes one more call, so the
/// capture fact's fire door stands at a dispatch boundary inside the
/// child. The construction that mints the fact is a hook-minting seam
/// outside the call resolution, so a worker-owned child parks its
/// construction Preempted and the host re-executes it — the fact
/// stages host-side and the fire drains before the trailing call
/// enters.
fn closure_source() -> String {
    r#"struct lone: ~Copyable {
  id: int
  deinit { println("lone ${self.id} gone") }
}

fn main() -> int | net_err {
  const joined = nursery {
    spawn {
      const r = lone { id: 1 }
      const f = () => r.id
      const k = f()
      println("in ${k}")
      0
    }
  }
  println("joined ${joined.len()}")
  0
}
"#
    .to_string()
}

/// The flagged run answers the plain run's bytes: the hook fires
/// inside the child, the trailing call answers after it, and the
/// child's answer joins.
#[test]
fn a_child_closures_capture_fact_fires_either_way() {
    let dir = support::guarded_dir("ds-cli-mx-closure-");
    let file = dir.join("closure_fire.ds");
    fs::write(&file, closure_source()).expect("source writes");

    let plain = ds().arg("run").arg(&file).output().expect("ds run spawns");
    assert!(
        plain.status.success(),
        "the plain run exits clean: {:?} {}",
        plain.status.code(),
        String::from_utf8_lossy(&plain.stdout)
    );

    let flagged = ds()
        .arg("run")
        .arg(&file)
        .arg("--multithread-executor")
        .output()
        .expect("ds run spawns");
    assert!(
        flagged.status.success(),
        "the flagged run exits clean: {:?} {} {}",
        flagged.status.code(),
        String::from_utf8_lossy(&flagged.stdout),
        String::from_utf8_lossy(&flagged.stderr)
    );

    assert_eq!(
        plain.stdout, flagged.stdout,
        "the capture fact's fire reads identically either way"
    );
    let stdout = String::from_utf8_lossy(&plain.stdout).into_owned();
    assert!(
        stdout.contains("lone 1 gone"),
        "the captured binding's hook fires inside the child: {stdout}"
    );
    assert!(
        stdout.contains("in 1"),
        "the trailing call answers after the fire: {stdout}"
    );
    assert!(
        stdout.contains("joined 1"),
        "the child's answer joins: {stdout}"
    );
}

/// The repl takes the flag: the session starts and evaluates a line
/// with the executor opt-in armed.
#[test]
fn the_repl_takes_the_flag() {
    let mut child = ds()
        .arg("repl")
        .arg("--multithread-executor")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary spawns");
    child
        .stdin
        .as_mut()
        .expect("stdin pipes")
        .write_all(b"1 + 1\n")
        .expect("the input writes");
    let out = child.wait_with_output().expect("the session drains");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "the session exits cleanly: {stdout}");
    assert!(
        stdout.contains("DreamScript repl"),
        "the banner prints: {stdout}"
    );
    assert!(stdout.contains(">>> 2"), "the line answers: {stdout}");
}

/// The dev host takes the flag: without `--hot` the entry runs once
/// and the command exits.
#[test]
fn the_dev_takes_the_flag() {
    let dir = support::guarded_dir("ds-cli-mx-dev-");
    let file = dir.join("dev_flag.ds");
    fs::write(
        &file,
        "fn main() -> int {\n  println(\"flag dev\")\n  0\n}\n",
    )
    .expect("source writes");
    let out = ds()
        .arg("dev")
        .arg("--multithread-executor")
        .arg(&file)
        .output()
        .expect("ds dev spawns");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "the run exits clean: stdout {stdout}");
    assert!(
        stdout.contains("flag dev"),
        "the entry ran: stdout {stdout:?}"
    );
}
