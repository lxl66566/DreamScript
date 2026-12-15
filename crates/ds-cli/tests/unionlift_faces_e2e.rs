//! The a2 demanded-ONE-body lift's end-to-end face over the built `ds`:
//! the container show face renders wide element values (the map and
//! list carriers over two-word tuples) through the anticipated
//! per-shape serving bodies, and the keyed serving tier renders the
//! wide-union element through the same binary.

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

/// The keyed serving tier through the built binary: the wide-union
/// element renders through the per-member serving copies (check clean,
/// the run answering each member's own rendering) — the same golden the
/// ds-lower suite pins in-process.
#[test]
fn the_wide_union_element_renders_through_the_keyed_copies_via_the_ds_binary() {
    let probe =
        "fn main() -> () {\n  const xs: list[int | none] = [1, none]\n  println(xs.show())\n}\n";
    let dir = test_cache();
    std::fs::create_dir_all(&dir).expect("the cache root creates");
    let path = dir.join("unionlift_wide_union_keyed.ds");
    std::fs::write(&path, probe).expect("the probe writes");
    run_golden_via(&path, "[1, none]\n");
    let checked = ds()
        .arg("check")
        .arg(&path)
        .output()
        .expect("the binary runs");
    assert_eq!(checked.status.code(), Some(0), "the checker stands down");
}

/// The keyed serving tier's consuming face through the built binary:
/// a deinit-carrying member consumed through the keyed dispatch (over a
/// generic carrier's own bound) fires its hook exactly once, and the
/// container death over the surviving elements fires each remaining
/// hook once.
#[test]
fn the_consuming_keyed_member_fires_its_claim_once_via_the_ds_binary() {
    let probe = concat!(
        "struct held: ~Copyable {\n",
        "  n: int\n",
        "  deinit { println(\"dropped ${str(self.n)}\") }\n",
        "}\n",
        "tag gone\n",
        "trait eat {\n",
        "  fn eat(move self) -> ()\n",
        "}\n",
        "impl eat for held {\n",
        "  fn eat(move self) -> () { println(\"ate ${str(self.n)}\") }\n",
        "}\n",
        "impl eat for gone {\n",
        "  fn eat(move self) -> () { println(\"nothing\") }\n",
        "}\n",
        "fn take[t: eat](move v: t) -> () {\n",
        "  v.eat()\n",
        "}\n",
        "fn main() -> () {\n",
        "  take(held { n: 3 })\n",
        "  const keep: list[held | gone] = [gone, held { n: 9 }]\n",
        "  println(\"scope ends\")\n",
        "  ()\n",
        "}\n",
    );
    let dir = test_cache();
    std::fs::create_dir_all(&dir).expect("the cache root creates");
    let path = dir.join("unionlift_consuming_keyed.ds");
    std::fs::write(&path, probe).expect("the probe writes");
    run_golden_via(&path, "ate 3\ndropped 3\nscope ends\ndropped 9\n");
}

fn run_golden_via(path: &PathBuf, golden: &str) {
    let out = ds().arg("run").arg(path).output().expect("the binary runs");
    assert!(out.status.success(), "{} failed: {out:?}", path.display());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        golden,
        "{}: the golden stdout drifted",
        path.display()
    );
}
