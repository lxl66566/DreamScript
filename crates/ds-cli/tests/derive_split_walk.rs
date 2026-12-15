//! End-to-end through the `ds` binary over the real ambient: the codec
//! walks' split form — past the walk-split threshold a record's
//! synthesized decode walks through one helper per field
//! (`from_json f<i>`, the entry binding one decoded value per field and
//! checking them in one `&&` chain) and its synthesized encode walks
//! through consecutive field groups (`to_json g<n>`, the helpers
//! handing the map window back) — pinned to the same behavior through
//! the cold path's served artifacts and once bypassing every cache
//! (`--no-cache`), so the split splice and the fresh lowering agree.
//! The rows cover the seven-field mixed record that crossed the
//! 256-slot frame cap as a single body (decode happy, the optional
//! members absent, and each refusal shape answering parse_err), a
//! twenty-field record's split decode happy and refusing, a
//! forty-field record's grouped encode re-encoding every member, and
//! a width-scalar record's split decode/encode roundtrip (the byte,
//! u32, char, and bytes fields riding their per-field fallback
//! helpers — the width atoms spell no grouped-form zero, the
//! unsuffixed literal being an `int`, never contained).

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-derive-split-walk-{name}-"))
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join("derive_split_walk.ds")
}

/// Runs the command, removes the working directory, answers the
/// process output.
fn run(command: &mut Command, dir: &PathBuf) -> Output {
    let out = command.output().expect("the binary runs");
    let _ = fs::remove_dir_all(dir);
    out
}

/// One row per line: the seven-field record's happy walk, its optional
/// members absent (the optional int absent answers the unwrap default
/// and the optional list absent answers the empty list), the wrong
/// object shape, and the wrong optional member shape answering
/// parse_err; the twenty-field record's happy walk and its missing
/// member refusal; the forty-field record's grouped encode answering
/// every member re-encoded; the width-scalar record's roundtrip (the
/// byte, u32, char, and bytes members kept whole) and its missing
/// member refusal.
const GOLDEN: &str = concat!(
    "outer 3 t 8 2 2 1 2\n",
    "outer 3 t 0 2 2 1 0\n",
    "parse_err\n",
    "parse_err\n",
    "twenties 1 10 20\n",
    "parse_err\n",
    "{\"g0\":2,\"g1\":2,\"g2\":2,\"g3\":2,\"g4\":2,\"g5\":2,\"g6\":2,\"g7\":2,\"g8\":2,\"g9\":2,",
    "\"g10\":2,\"g11\":2,\"g12\":2,\"g13\":2,\"g14\":2,\"g15\":2,\"g16\":2,\"g17\":2,\"g18\":2,\"\
     g19\":2,",
    "\"g20\":2,\"g21\":2,\"g22\":2,\"g23\":2,\"g24\":2,\"g25\":2,\"g26\":2,\"g27\":2,\"g28\":2,\"\
     g29\":2,",
    "\"g30\":2,\"g31\":2,\"g32\":2,\"g33\":2,\"g34\":2,\"g35\":2,\"g36\":2,\"g37\":2,\"g38\":2,\"\
     g39\":2}\n",
    "{\"w0\":0,\"w1\":7,\"w2\":\"q\",\"w3\":[1],\"w4\":1,\"w5\":2,\"w6\":3,\"w7\":4}\n",
    "{\"w0\":0,\"w1\":7,\"w2\":\"q\",\"w3\":[1],\"w4\":1,\"w5\":2,\"w6\":3,\"w7\":4}\n",
    "parse_err\n",
    "",
);

#[test]
fn the_split_walk_answers_through_the_served_ambient() {
    let dir = workdir("served");
    let out = run(
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg(fixture())
            .env("DS_CACHE", dir.join("cache")),
        &dir,
    );
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), GOLDEN);
}

/// The same family bypassing every cache: the fresh lowering must agree
/// with the served splice byte for byte.
#[test]
fn the_split_walk_agrees_fresh() {
    let dir = workdir("fresh");
    let out = run(
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg("--no-cache")
            .arg(fixture())
            .env("DS_CACHE", dir.join("cache")),
        &dir,
    );
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), GOLDEN);
}
