//! The bytes join end to end through the `ds` binary: the multi-chunk
//! answer lays the parts end to end into one fresh counted block, the
//! empty list the empty block, the one-element list a fresh copy of
//! its own bytes, and the empty parts inside a list ride whole — the
//! byte cursor's chunk accumulator, never the bridge pair's
//! one-word-per-byte round trip.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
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
    support::shared_dir("ds-cli-bytes-join-cache-")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(command: &mut Command) -> Output {
    command.output().expect("the binary runs")
}

/// The acceptance: the multi-chunk render and length, the empty list's
/// empty answer, the one-element copy, and the empty parts riding
/// whole. The entry's unit answer prints nothing.
#[test]
fn stdfurn_bytes_join_multi_empty_and_one() {
    let out = run(ds().arg("run").arg(fixture("bytes_join.ds")));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "bytes[97, 98, 99, 100, 101, 102]\n",
            "6\n",
            "0\n",
            "true\n",
            "true\n",
            "true\n",
            "2\n",
            "bytes[]\n",
            "",
        )
    );
}

/// The built round trip reproduces the source run exactly.
#[test]
fn stdfurn_bytes_join_built_module_reproduces_the_source_run() {
    let module = env::temp_dir().join(format!("ds_bytes_join_probe-{}.dsmod", std::process::id()));
    let _ = fs::remove_file(&module);
    let build = run(ds()
        .arg("build")
        .arg(fixture("bytes_join.ds"))
        .arg("-o")
        .arg(&module));
    assert!(build.status.success(), "the build failed: {build:?}");
    let out = run(ds().arg("run").arg(&module));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "bytes[97, 98, 99, 100, 101, 102]\n",
            "6\n",
            "0\n",
            "true\n",
            "true\n",
            "true\n",
            "2\n",
            "bytes[]\n",
            "",
        )
    );
    let _ = fs::remove_file(&module);
}
