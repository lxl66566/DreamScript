//! The a2 demanded-ONE-body lift's end-to-end face over the built `ds`:
//! the container show face renders wide element values (the map and
//! list carriers over two-word tuples) through the anticipated
//! per-shape serving bodies, and the keyed tier's floor stays the
//! wide-union element's honest refusal.

use std::{path::PathBuf, process::Command};

use ds_corpus_path::file;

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
    support::shared_dir("ds-cli-unionlift-cache-")
}

fn run_golden(name: &str, golden: &str) {
    let out = ds()
        .arg("run")
        .arg(file(name))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "{name} failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        golden,
        "{name}: the golden stdout drifted"
    );
}

/// The container show face answers wide element values through the
/// built binary, the same golden the ds-lower suite pins in-process.
#[test]
fn the_container_show_face_renders_wide_elements_through_the_ds_binary() {
    run_golden(
        "unionlift_container_show_wide.ds",
        "{\"a\": (1, 2)}\n[(1, \"a\")]\n",
    );
}

/// The negative leg beside the lift: the wide-union element keeps the
/// keyed tier's floor (check clean, the run naming the staged span at
/// the staging) — the multi-word member-keyed tier is its own
/// follower card, never this lift's scope.
#[test]
fn the_wide_union_element_keeps_the_keyed_floor_through_the_ds_binary() {
    let probe =
        "fn main() -> () {\n  const xs: list[int | none] = [1, none]\n  println(xs.show())\n}\n";
    let dir = test_cache();
    std::fs::create_dir_all(&dir).expect("the cache root creates");
    let path = dir.join("unionlift_wide_union_floor.ds");
    std::fs::write(&path, probe).expect("the probe writes");
    let out = ds()
        .arg("run")
        .arg(&path)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(1), "the floor refuses");
    assert_eq!(out.stdout, [] as [u8; 0], "stdout stays empty");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("error[DS4009]") && stderr.contains("spans more than one word"),
        "the floor names the staged span: {stderr}"
    );
    let checked = ds()
        .arg("check")
        .arg(&path)
        .output()
        .expect("the binary runs");
    assert_eq!(checked.status.code(), Some(0), "the checker stands down");
}
