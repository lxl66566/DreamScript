//! The bytes search members end to end through the `ds` binary: the
//! checked `index_of` and the windowed `find` over the ambient, the
//! byte-index twins of the string face's search pair, the empty
//! needle and the out-of-range from each answering the checked shape.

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
    support::shared_dir("ds-cli-bytes-search-cache-")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(command: &mut Command) -> Output {
    command.output().expect("the binary runs")
}

const EXPECTED: &str = concat!(
    "6\n", "true\n", "0\n", "7\n", "true\n", "true\n", "11\n", "true\n",
);

/// The acceptance: the byte-index answers, the none over a miss and
/// over the out-of-range from, the empty needle's position answers,
/// and the composition with byte_at.
#[test]
fn stdgaps_bytes_search_checked_answers_and_none_sides() {
    let out = run(ds().arg("run").arg(fixture("bytes_index_of.ds")));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), EXPECTED);
}

/// The built round trip reproduces the source run exactly.
#[test]
fn stdgaps_bytes_search_built_module_reproduces_the_source_run() {
    let module = env::temp_dir().join(format!(
        "ds_bytes_search_probe-{}.dsmod",
        std::process::id()
    ));
    let _ = fs::remove_file(&module);
    let build = run(ds()
        .arg("build")
        .arg(fixture("bytes_index_of.ds"))
        .arg("-o")
        .arg(&module));
    assert!(build.status.success(), "the build failed: {build:?}");
    let out = run(ds().arg("run").arg(&module));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), EXPECTED);
    let _ = fs::remove_file(&module);
}
