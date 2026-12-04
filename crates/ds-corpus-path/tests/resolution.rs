//! The two resolution candidates, pinned end to end: the checkout the
//! binary runs from answers for it, a binary copied outside every checkout
//! falls back to the compile-time tree, and a corpus nothing holds fails
//! the run instead of answering a path.
//!
//! Each case needs a binary somewhere else, so the probe runs as a copy of
//! this test binary spawned with [`PROBE_REL`] naming the file it resolves.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

/// The child-mode selector: the parent sets this to the corpus file the
/// relocated copy resolves.
const PROBE_REL: &str = "CORPUS_PATH_PROBE_REL";

/// The path the relocated copy must answer, absent when the expectation is
/// a panic instead.
const PROBE_EXPECT: &str = "CORPUS_PATH_PROBE_EXPECT";

/// A corpus file the suite's staged expectations pin, so the live-resolution
/// cases name a file every checkout holds.
const LIVE_FILE: &str = "types_hybrid.ds";

/// The child mode: resolves [`PROBE_REL`] and asserts it against
/// [`PROBE_EXPECT`], which is absent where the resolution must panic.
#[test]
fn a_relocated_binary_probe() {
    let Some(rel) = env::var_os(PROBE_REL) else {
        return;
    };
    let got = ds_corpus_path::resolve(&rel.to_string_lossy());
    let Some(expect) = env::var_os(PROBE_EXPECT) else {
        panic!("the resolution answered {}", got.display());
    };
    assert!(
        canonical(&got) == canonical(Path::new(&expect)),
        "the relocated binary answers {} instead of {}",
        got.display(),
        expect.to_string_lossy()
    );
}

/// The live corpus answers in the ordinary case: the directory and the file
/// resolvers agree, and a file beyond the directory's grain is still named.
#[test]
fn the_live_checkout_answers_its_own_corpus() {
    let file = ds_corpus_path::file(LIVE_FILE);
    assert!(file.is_file(), "{} reads", file.display());
    assert_eq!(file.parent(), Some(ds_corpus_path::dir().as_path()));
}

/// A binary running inside another checkout serves that checkout's corpus,
/// not the one its build tree carried: the fabricated file is one the build
/// tree holds too, so a bake-first answer is caught instead of skipped.
#[test]
fn the_corpus_beside_the_running_binary_wins() {
    let scratch = Scratch::new("checkout");
    let checkout = scratch.root.join("checkout");
    let corpus = checkout.join("conformance").join(LIVE_FILE);
    fs::create_dir_all(corpus.parent().expect("the corpus dir has a parent"))
        .expect("the fabricated corpus dir creates");
    fs::write(&corpus, "// a fabricated checkout's corpus\n")
        .expect("the fabricated corpus writes");
    let (ok, said) = relocate(
        &checkout.join("target").join("debug").join("deps"),
        &format!("../../conformance/{LIVE_FILE}"),
        Some(&corpus),
    );
    assert!(ok, "the relocated binary answers its own checkout: {said}");
}

/// A binary copied outside every checkout still reaches the tree it was
/// built in.
#[test]
fn a_binary_outside_every_checkout_falls_back_to_its_build_tree() {
    let scratch = Scratch::new("outside");
    let (ok, said) = relocate(
        &scratch.root.join("lonely"),
        &format!("../../conformance/{LIVE_FILE}"),
        Some(&ds_corpus_path::file(LIVE_FILE)),
    );
    assert!(ok, "the copied binary answers its build tree: {said}");
}

/// Nothing holding the corpus is a loud failure naming both places it
/// looked, never a path a caller then reads as an empty corpus.
#[test]
fn a_corpus_nothing_holds_fails_the_run() {
    let scratch = Scratch::new("missing");
    let (ok, said) = relocate(
        &scratch.root.join("lonely"),
        "../../conformance/no_such_corpus_file.ds",
        None,
    );
    assert!(!ok, "a missing corpus fails the run");
    assert!(
        said.contains("conformance corpus unresolved"),
        "a missing corpus names itself: {said}"
    );
    assert!(
        said.contains("crates/ds-corpus-path"),
        "the refusal names the compiled-in tree: {said}"
    );
}

/// Copies this test binary under `dir` and runs its probe there, answering
/// the child's status and what it said.
fn relocate(dir: &Path, rel: &str, expect: Option<&Path>) -> (bool, String) {
    let exe = env::current_exe().expect("the test binary knows its own path");
    let name = exe.file_name().expect("the test binary has a file name");
    fs::create_dir_all(dir).expect("the relocation dir creates");
    let copy = dir.join(name);
    fs::copy(&exe, &copy).expect("the test binary copies");
    let mut command = Command::new(&copy);
    command.arg("a_relocated_binary_probe").arg("--exact");
    command.env(PROBE_REL, rel);
    if let Some(expect) = expect {
        command.env(PROBE_EXPECT, expect);
    }
    let output = command.output().expect("the relocated binary runs");
    let said = [
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    ]
    .concat();
    (output.status.success(), said)
}

/// Both sides of a comparison through the filesystem's own spelling, since a
/// joined `..` segment is a different `PathBuf` for the same file.
fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).expect("the resolved corpus file canonicalizes")
}

/// A scratch tree under the host's temp dir, removed on drop.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(tag: &str) -> Self {
        let root = env::temp_dir().join(format!("ds-corpus-path-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("the scratch root creates");
        Self { root }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
