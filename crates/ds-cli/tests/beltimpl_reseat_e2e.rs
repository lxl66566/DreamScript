//! The bound-dispatch belt lift's end-to-end face: a generic algorithm
//! over a bound re-seats its element dispatch statically inside the
//! per-instance copy the concrete entering site plans — render_all over
//! records runs whole, the one-word tiers keep their routes beside it,
//! the ord faces keep their landed seams, and the keyed tier's floor
//! stays the payloaded union's honest refusal.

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
    support::shared_dir("ds-cli-beltimpl-cache-")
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

/// The slice's green gate: render_all over a two-word record answers
/// through the re-seated copy, and the ord faces keep their seams over
/// the same records.
#[test]
fn render_all_and_the_ord_faces_run_over_records() {
    run_golden(
        "beltimpl_render_records.ds",
        concat!(
            "point { x: 1, y: 2 };\n",
            "point { x: 1, y: 0 };point { x: 2, y: 9 };\n",
            "point { x: 2, y: 9 }\n",
        ),
    );
}

/// The one-word union element keeps the ONE body's staging: the
/// payload-free enum rides its Raw word beside the lift.
#[test]
fn the_one_word_union_keeps_its_route() {
    run_golden("beltimpl_union_flag.ds", "on;off;\n");
}

/// The one-word struct element reads at the struct's layout: the copy's
/// variable-typed binder place stages the word the serving body claims.
#[test]
fn the_one_word_struct_place_reads_the_layout() {
    run_golden("beltimpl_one_word_struct.ds", "w(a);w(b);\n");
}

/// The keyed tier's floor: a concrete payloaded union substitution
/// re-seats into the member-keyed cover, whose one-Tag-word chain refuses
/// the wider staged span at the staging — check stays clean, the run
/// names the seam, and no silent wrong answer ships.
#[test]
fn the_keyed_union_floor_refuses_the_wide_element() {
    let out = ds()
        .arg("run")
        .arg(file("beltimpl_keyed_union_floor.ds"))
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(1), "the floor refuses");
    assert_eq!(out.stdout, [] as [u8; 0], "stdout stays empty");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("error[DS4009]")
            && stderr.contains("a member-keyed union dispatch")
            && stderr.contains("spans more than one word"),
        "the floor names the staged span: {stderr}"
    );
    let checked = ds()
        .arg("check")
        .arg(file("beltimpl_keyed_union_floor.ds"))
        .output()
        .expect("the binary runs");
    assert_eq!(checked.status.code(), Some(0), "the checker stands down");
}
