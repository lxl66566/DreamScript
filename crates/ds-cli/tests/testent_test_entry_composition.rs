//! The `ds test` composition beside a package entry: a package whose
//! `main.ds` declares `fn main` composes its members beside the test
//! file's folded script entry, and the run is green — the fold names
//! its synthesized binder outside the written namespace (`$test_main`,
//! a `$` prefix no identifier spells), so the package's own `main`
//! never collides with the test entry. A test that genuinely redefines
//! `main` still refuses: a written `fn main` collides with the
//! package's own, and folded statements beside a written `main` refuse
//! the ambiguity at parse. A test that folds nothing runs its written
//! `main` — the fallback never masks a collision, since beside a
//! package entry the written `main` refuses at check time first. The
//! package's own run spellings are untouched: `ds run main.ds` beside
//! the manifest runs the package entry, and the DS1014 hint still
//! points a manifest-beside file's top-level statements at the
//! boundary.

use std::{env, fs, path::PathBuf, process::Command};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", support::shared_dir("ds-cli-testent-cache-"));
    command
}

/// One package root beside a declaring entry: `main.ds` holds the
/// package's `fn main` and one declaration the tests read. Answers the
/// root.
fn main_package(tag: &str) -> PathBuf {
    let root = support::guarded_dir(&format!("ds-cli-testent-pkg-{tag}-"));
    fs::create_dir_all(root.join("tests")).expect("the tree creates");
    fs::write(
        root.join("ds.pkg"),
        "name = \"main_app\"\nversion = \"0.1.0\"\n",
    )
    .expect("the manifest writes");
    fs::write(
        root.join("main.ds"),
        "fn main() -> () {\n  println(\"app runs\")\n}\n\npub fn seven() -> int {\n  7\n}\n",
    )
    .expect("the entry writes");
    root
}

/// A package with `fn main` tests green: the test file's top-level
/// statements fold into the synthesized test entry, the package's
/// declarations read in the one namespace, and the fold never collides
/// with the entry.
#[test]
fn a_package_with_fn_main_tests_green_through_the_folded_entry() {
    let root = main_package("green");
    fs::write(
        root.join("tests").join("a.ds"),
        "if seven() != 7 {\n  die(\"seven drifted\")\n  println(\"unreached\")\n}\n",
    )
    .expect("the test writes");

    let mut command = ds();
    command.arg("test").arg(&root);
    let produced = command.output().expect("the binary runs");
    assert!(
        produced.status.success(),
        "every test passes beside the package entry: {produced:?}"
    );
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(stdout.contains("test a.ds ... ok ("), "{stdout}");
    assert!(
        stdout.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "{stdout}"
    );

    // the warm run answers the same verdict from the cached module: the
    // re-entry resolves the same synthesized binder off the artifact
    let mut command = ds();
    command.arg("test").arg(&root);
    let produced = command.output().expect("the binary runs");
    assert!(
        produced.status.success(),
        "the warm run passes beside the package entry: {produced:?}"
    );
}

/// A test that genuinely redefines `main` refuses with a sane
/// diagnostic: the written `fn main` collides with the package's own
/// entry in the one namespace (DS2005, both definitions named).
#[test]
fn a_test_redefining_main_refuses_with_a_sane_diagnostic() {
    let root = main_package("redefine");
    fs::write(
        root.join("tests").join("a.ds"),
        "fn main() -> () {\n  if seven() != 7 {\n    die(\"seven drifted\")\n    \
         println(\"unreached\")\n  }\n}\n",
    )
    .expect("the test writes");

    let mut command = ds();
    command.arg("test").arg(&root);
    let produced = command.output().expect("the binary runs");
    assert_eq!(
        produced.status.code(),
        Some(1),
        "the redefinition fails the test, never a green run"
    );
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&produced.stdout),
        String::from_utf8_lossy(&produced.stderr)
    );
    assert!(output.contains("DS2005"), "{output}");
    assert!(output.contains("`main` is already defined"), "{output}");
    assert!(output.contains("main.ds"), "{output}");
    // The story leads with the refused redefinition: the header's own
    // excerpt names it `redefined here`, the earlier definition follows
    // as the labeled secondary.
    let redefined = output
        .find("redefined here")
        .expect("the redefinition label");
    let first = output
        .find("first defined here")
        .expect("the first-definition label");
    assert!(
        redefined < first,
        "the redefinition leads the story: {output}"
    );
}

/// Folded statements beside a written `main` in one test file refuse
/// the ambiguity at parse (DS1015): the file cannot both fold its
/// top level and declare the entry.
#[test]
fn folded_statements_beside_a_written_main_refuse_at_parse() {
    let root = main_package("mix");
    fs::write(
        root.join("tests").join("a.ds"),
        "if true {\n  println(\"x\")\n}\n\nfn main() -> () {\n  println(\"written\")\n}\n",
    )
    .expect("the test writes");

    let mut command = ds();
    command.arg("test").arg(&root);
    let produced = command.output().expect("the binary runs");
    assert_eq!(
        produced.status.code(),
        Some(1),
        "the mixed file fails the test, never a green run"
    );
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&produced.stdout),
        String::from_utf8_lossy(&produced.stderr)
    );
    assert!(output.contains("DS1015"), "{output}");
    assert!(output.contains("already declares `main`"), "{output}");
}

/// A test file that only declares its own `fn main` folds nothing, so
/// the re-entry runs the written entry: green beside a package without
/// its own `main` (the composed members stay readable).
#[test]
fn a_written_main_test_runs_when_it_folds_nothing() {
    let root = support::guarded_dir("ds-cli-testent-written-");
    fs::create_dir_all(root.join("tests")).expect("the tree creates");
    fs::write(
        root.join("ds.pkg"),
        "name = \"lib_app\"\nversion = \"0.1.0\"\n",
    )
    .expect("the manifest writes");
    fs::write(root.join("lib.ds"), "pub fn seven() -> int {\n  7\n}\n").expect("the member writes");
    fs::write(
        root.join("tests").join("a.ds"),
        "fn main() -> () {\n  if seven() != 7 {\n    die(\"seven drifted\")\n    \
         println(\"unreached\")\n  }\n}\n",
    )
    .expect("the test writes");

    let mut command = ds();
    command.arg("test").arg(&root);
    let produced = command.output().expect("the binary runs");
    assert!(
        produced.status.success(),
        "the written-entry test passes: {produced:?}"
    );
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert!(
        stdout.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "{stdout}"
    );
}

/// The package's own run spellings are untouched: the entry beside the
/// manifest runs as the package entry, and a manifest-beside file's
/// top-level statements keep the boundary hint (DS1014).
#[test]
fn the_package_run_and_the_script_boundary_are_untouched() {
    let root = main_package("runface");
    let entry = root.join("main.ds");
    let mut command = ds();
    command.arg("run").arg(&entry);
    let produced = command.output().expect("the binary runs");
    assert!(
        produced.status.success(),
        "the package entry runs: {produced:?}"
    );
    let stdout = String::from_utf8_lossy(&produced.stdout).into_owned();
    assert_eq!(stdout, "app runs\n", "{stdout}");

    let side = root.join("side.ds");
    fs::write(&side, "println(\"top level\")\n").expect("the side file writes");
    let mut command = ds();
    command.arg("run").arg(&side);
    let produced = command.output().expect("the binary runs");
    assert_eq!(
        produced.status.code(),
        Some(1),
        "top-level statements beside a manifest refuse"
    );
    let stderr = String::from_utf8_lossy(&produced.stderr).into_owned();
    assert!(
        stderr.contains("DS1014") && stderr.contains("drop the `ds.pkg`"),
        "{stderr}"
    );
}
