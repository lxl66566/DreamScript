//! The bytes concat member end to end through the `ds` binary: the
//! empty payload answers the identity on either side (the structural
//! `==` over the joined block), the empty pair answers the empty
//! block, and the multi-payload join renders one counted block
//! through the show face — never the bridge pair's one-word-per-byte
//! round trip.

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
    support::shared_dir("ds-cli-bytes-concat-cache-")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(command: &mut Command) -> Output {
    command.output().expect("the binary runs")
}

/// The acceptance: the joined block's show render and length, the
/// identity answers on either side, and the empty pair's empty
/// answer. The entry's unit answer prints nothing.
#[test]
fn stdfurn_bytes_concat_identity_empty_and_multi() {
    let out = run(ds().arg("run").arg(fixture("bytes_concat.ds")));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "bytes[97, 98, 99, 100]\n",
            "4\n",
            "true\n",
            "true\n",
            "true\n",
            "bytes[]\n",
            "",
        )
    );
}

/// The built round trip reproduces the source run exactly.
#[test]
fn stdfurn_bytes_concat_built_module_reproduces_the_source_run() {
    let module = env::temp_dir().join(format!(
        "ds_bytes_concat_probe-{}.dsmod",
        std::process::id()
    ));
    let _ = fs::remove_file(&module);
    let build = run(ds()
        .arg("build")
        .arg(fixture("bytes_concat.ds"))
        .arg("-o")
        .arg(&module));
    assert!(build.status.success(), "the build failed: {build:?}");
    let out = run(ds().arg("run").arg(&module));
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        concat!(
            "bytes[97, 98, 99, 100]\n",
            "4\n",
            "true\n",
            "true\n",
            "true\n",
            "bytes[]\n",
            "",
        )
    );
    let _ = fs::remove_file(&module);
}
