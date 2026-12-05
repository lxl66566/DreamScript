//! The `--multithread-executor` flag through the `ds` binary: the
//! opt-in arms the nursery drives, a gate-passing sibling batch rides a
//! worker thread (the executor suite's overlap witness at the CLI
//! level), and the observable bytes never move — the flagged run
//! answers what the plain run answers. Default off: the plain run is
//! the byte baseline and the sequential wall baseline. The cut-child
//! drain rides the same rule: a child's minted extern handle fires its
//! deinit exactly once, the plain and flagged runs reading the one
//! counter line.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use ds_mod::Hash128;
use ds_pkg::Store;

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", test_cache());
    command.env_remove("DS_REGISTRY");
    command
}

/// A private per-thread script-cache root: spawned runs never read or
/// write a real user cache directory, and the thread's exit removes it.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-mx-cache-")
}

/// The fixture library's file name per platform: the loader-recognized
/// spelling rustc emits for a cdylib.
fn library_name() -> &'static str {
    if cfg!(windows) {
        "dscli_mx_fixture.dll"
    } else if cfg!(target_os = "macos") {
        "libdscli_mx_fixture.dylib"
    } else {
        "libdscli_mx_fixture.so"
    }
}

/// The host's target triple, the spelling the fixture's manifest pins.
fn host_triple() -> &'static str {
    if cfg!(all(target_arch = "x86_64", target_os = "windows")) {
        "x86_64-pc-windows-msvc"
    } else if cfg!(all(target_arch = "aarch64", target_os = "windows")) {
        "aarch64-pc-windows-msvc"
    } else if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        "x86_64-unknown-linux-gnu"
    } else if cfg!(all(target_arch = "aarch64", target_os = "linux")) {
        "aarch64-unknown-linux-gnu"
    } else if cfg!(all(target_arch = "x86_64", target_os = "macos")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_arch = "aarch64", target_os = "macos")) {
        "aarch64-apple-darwin"
    } else {
        "unknown-unknown"
    }
}

/// Compiles one fixture source as the cdylib into `dir` and answers its
/// bytes. Cargo sets `RUSTC` for the test binary, so a build failure is
/// a test failure carrying rustc's own stderr — never a silent pass.
fn build_fixture_source(dir: &Path, source: &str) -> Vec<u8> {
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let source_path = dir.join("fixture.rs");
    fs::write(&source_path, source).expect("the fixture source writes");
    let out = dir.join(library_name());
    let built = Command::new(rustc)
        .arg("--edition=2024")
        .arg("--crate-type=cdylib")
        .arg("--crate-name=dscli_mx_fixture")
        .arg(&source_path)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap_or_else(|error| panic!("the fixture's rustc runs: {error}"));
    assert!(
        built.status.success(),
        "the fixture cdylib builds (rustc stderr: {})",
        String::from_utf8_lossy(&built.stderr)
    );
    fs::read(&out).expect("the built fixture reads back")
}

/// The fixture package's manifest, pinning the library under
/// [artifacts].
fn root_manifest(artifact: Hash128) -> String {
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts]\nmath = {{ ver = \"1.0.0\", target = \
         \"{}\", hash = \"blake3:{artifact}\" }}\n",
        host_triple()
    )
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
        .stderr(Stdio::piped())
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
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success(),
        "the session exits cleanly: {stdout}{stderr}"
    );
    assert!(
        stderr.contains("DreamScript repl"),
        "the banner rides stderr: {stderr}"
    );
    assert!(stdout.contains("2\n: int"), "the line answers: {stdout}");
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

/// The deinit-carrying handle fixture: a table of opened handles whose
/// keys the exports hand out and close, both counters exported, so a
/// handle opened and never closed reads apart from one closed twice.
const CUT_HANDLE_FIXTURE_SOURCE: &str = r#"
use std::sync::atomic::{AtomicI64, Ordering};

static OPENED: AtomicI64 = AtomicI64::new(0);
static CLOSED: AtomicI64 = AtomicI64::new(0);

#[unsafe(no_mangle)]
pub extern "C" fn ds_open_handle() -> i64 {
    OPENED.fetch_add(1, Ordering::SeqCst)
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_close_handle(key: i64) {
    let _ = key;
    CLOSED.fetch_add(1, Ordering::SeqCst);
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_opened() -> i64 {
    OPENED.load(Ordering::SeqCst)
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_closed() -> i64 {
    CLOSED.load(Ordering::SeqCst)
}
"#;

/// The cut child's source: the first spawn opens a bound extern's
/// `~Copyable` handle and parks in `sleep`, so the handle is minted and
/// its claim established before the second spawn's `cancel` raises the
/// nursery flag; the cut then has a minted handle's deinit to fire,
/// exactly once. The counters print the verdict.
const CUT_HANDLE_SOURCE: &str = concat!(
    "struct fixture_handle: ~Copyable {\n",
    "  key: int\n",
    "  deinit { ds_close_handle(self.key) }\n",
    "}\n",
    "\n",
    "extern \"math\" fn ds_open_handle () -> fixture_handle\n",
    "extern \"math\" fn ds_close_handle (key: int)\n",
    "extern \"math\" fn ds_opened () -> int\n",
    "extern \"math\" fn ds_closed () -> int\n",
    "\n",
    "fn cut () -> int | net_err {\n",
    "  const joined = nursery {\n",
    "    spawn {\n",
    "      const h = ds_open_handle()\n",
    "      sleep(2000000000)\n",
    "      println(\"survived\")\n",
    "      0\n",
    "    }\n",
    "    spawn { cancel(net_err::timeout) }\n",
    "  }\n",
    "  0\n",
    "}\n",
    "\n",
    "fn main () -> int {\n",
    "  const r = cut().err((e: net_err) => 0)\n",
    "  println(\"opened ${ds_opened()} closed ${ds_closed()} joined ${r}\")\n",
    "  0\n",
    "}\n",
);

/// The handle fixture's package: the library built and installed under
/// its content hash, the manifest pinning it, the source written, and
/// the bundle saved into the run's own store.
fn cut_handle_package(tag: &str) -> PathBuf {
    let work = support::guarded_dir(tag);
    let library = build_fixture_source(&work, CUT_HANDLE_FIXTURE_SOURCE);
    let identity = ds_pkg::artifact_content_hash(&library);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(root.join("ds.pkg"), root_manifest(identity)).expect("the manifest writes");
    let entry = root.join("app.ds");
    fs::write(&entry, CUT_HANDLE_SOURCE).expect("the source writes");
    Store::open(&test_cache())
        .install_artifact(identity, &library)
        .expect("the fixture library installs into the store");
    let save = ds()
        .arg("save")
        .arg(&root)
        .output()
        .expect("ds save spawns");
    let stdout = String::from_utf8_lossy(&save.stdout).into_owned();
    assert!(
        save.status.success() && stdout.starts_with("saved "),
        "the bundle saves (stdout: {stdout}, stderr: {})",
        String::from_utf8_lossy(&save.stderr)
    );
    entry
}

/// A cut child that minted its handle before the cut fires that handle's
/// deinit exactly once, and the executor opt-in answers the plain run's
/// own counters: the mint sits on the host for both drives — a worker
/// bounces a bound callee before it runs, so the handle's claim is
/// established host-side and the cut's drain is the sequential drive's
/// own. Only a child cut before its first foreign call mints nothing,
/// which is the containment the ordering decides, never a lost fire.
#[test]
fn a_cut_child_fires_its_minted_handles_deinit_on_both_drives() {
    let entry = cut_handle_package("ds-cli-mx-cut-handle-");
    let run = |flag: bool| {
        let mut command = ds();
        command.arg("run").arg(&entry);
        if flag {
            command.arg("--multithread-executor");
        }
        let out = command.output().expect("ds run spawns");
        assert!(
            out.status.success(),
            "the run exits clean (flag: {flag}, stdout: {}, stderr: {})",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    let plain = run(false);
    let flagged = run(true);
    assert!(
        !plain.contains("survived"),
        "the cut ends the sleeping child, never its deadline: {plain}"
    );
    assert!(
        plain.contains("opened 1 closed 1"),
        "the sequential cut fires the minted handle's deinit exactly once: {plain}"
    );
    assert!(
        !flagged.contains("survived"),
        "the batched cut ends the sleeping child: {flagged}"
    );
    assert_eq!(
        flagged, plain,
        "the batched cut fires it identically: the mint and its claim are host-side either way"
    );
}
