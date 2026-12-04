//! Drop-time temp roots for the harness: every directory a test creates
//! under the system tmp registers on the test's own thread, so the guard
//! list's drop — a parallel harness's thread exit, or a single-test
//! process's main return — removes the tree, panics included.

#![allow(dead_code)]

use std::{cell::RefCell, env, fs, path::PathBuf, process::Command};

thread_local! {
    static GUARDS: RefCell<Vec<tempfile::TempDir>> = const { RefCell::new(Vec::new()) };
}

/// One fresh guarded temp dir per call, named `{prefix}{random}`: the
/// caller keeps the path, the thread's guard list keeps the removal,
/// and the random tail replaces a pid-keyed name that a pid reuse could
/// collide on.
pub fn guarded_dir(prefix: &str) -> PathBuf {
    let dir = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir()
        .expect("the guarded temp dir creates");
    let path = dir.path().to_owned();
    GUARDS.with(|guards| guards.borrow_mut().push(dir));
    path
}

/// The bound fixture cdylib, built by the host's rustc at test time
/// (cargo sets `RUSTC`): the C-ABI surface the bound tier's pins bind —
/// a build failure is a test failure carrying rustc's own stderr, never
/// a silent pass. Answers (bytes, library path); the guarded temp root
/// removes at the test thread's exit.
pub fn bound_cdylib_bytes(prefix: &str) -> (Vec<u8>, PathBuf) {
    let dir = guarded_dir(prefix);
    let name = if cfg!(windows) {
        "dsbound_fixture.dll"
    } else if cfg!(target_os = "macos") {
        "libdsbound_fixture.dylib"
    } else {
        "libdsbound_fixture.so"
    };
    let out = dir.join(name);
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let built = Command::new(rustc)
        .arg("--edition=2024")
        .arg("--crate-type=cdylib")
        .arg("--crate-name=dsbound_fixture")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/bound_cdylib.rs"
        ))
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap_or_else(|error| panic!("the fixture's rustc runs: {error}"));
    assert!(
        built.status.success(),
        "the fixture cdylib builds (rustc stderr: {})",
        String::from_utf8_lossy(&built.stderr)
    );
    (fs::read(&out).expect("the built fixture reads back"), out)
}
