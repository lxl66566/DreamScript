//! End-to-end through the `ds` binary over the real ambient: the
//! additive string face's walk — `for c in s` yields one `char` per
//! code point over the stored UTF-8 bytes, `c.utf8_len()` answers the
//! scalar's encoded width, `s.byte_len()` the O(1) stored byte count,
//! and `starts_with`/`ends_with` the byte-prefix facts over CJK and
//! empty operands. The scalar-indexed `substring`/`char_at` keep the
//! one coordinate, so a slice never cuts a code point.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-string-walk-{name}-"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(command: &mut Command, dir: &PathBuf) -> Output {
    let out = command.output().expect("the binary runs");
    let _ = fs::remove_dir_all(dir);
    out
}

/// `aé世😀` is four scalars in ten bytes; the family emoji is five
/// scalars in eighteen bytes, and the empty text walks zero times.
const GOLDEN: &str = concat!(
    "rebuilt aé世😀 true\n",
    "width 10 bytes 10\n",
    "cjks true true\n",
    "empty true true\n",
    "miss false false\n",
    "scalars 5 bytes 18\n",
    "none 0 0\n",
    "slice él char é\n",
);

#[test]
fn the_string_walk_and_byte_facts_cover_multi_byte_text() {
    let dir = workdir("served");
    let out = run(
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg(fixture("string_walk_face.ds"))
            .env("DS_CACHE", dir.join("cache")),
        &dir,
    );
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), GOLDEN);
}

#[test]
fn the_string_walk_and_byte_facts_agree_fresh() {
    let dir = workdir("fresh");
    let out = run(
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg("--no-cache")
            .arg(fixture("string_walk_face.ds"))
            .env("DS_CACHE", dir.join("cache")),
        &dir,
    );
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), GOLDEN);
}
