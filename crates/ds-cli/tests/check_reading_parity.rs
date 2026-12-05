//! The check-reading parity pins: `ds check` reads a bare file in the
//! reading its own run takes — the manifest-beside signal `ds run` and
//! `ds fmt` already key — so the same bytes answer one question on every
//! verb. The overlap spelling (a plain top-level `const` beside a fn
//! that reads it) parses in BOTH readings with different trees: the
//! library reading keeps the const a package declaration the fn sees,
//! the entry reading folds it into the synthesized `main`, hiding it
//! from the fn. Check taking the entry reading is what makes its
//! verdict the run's; beside a manifest the package reading keeps the
//! const a declaration and both verbs proceed.
//!
//! An `@std` import's selector rides the same parity: a merged
//! registration — the bare script's, check's, the REPL's — binds the
//! compile's own namespace, so a selection validates against it alone,
//! while the member segment must name a public module of the reserved
//! package (`io`, `json`, `codec`, `datetime`, `error`).

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

mod support;

/// Runs the built binary with a private cache root.
fn ds(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ds"))
        .env(
            "DS_CACHE",
            support::shared_dir("ds-cli-check-reading-cache-"),
        )
        .args(args)
        .output()
        .expect("the ds binary runs")
}

/// Runs one piped REPL session over the same private cache root.
fn repl(input: &str) -> Output {
    use std::io::Write as _;
    let mut child = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env(
            "DS_CACHE",
            support::shared_dir("ds-cli-check-reading-cache-"),
        )
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the ds binary spawns");
    child
        .stdin
        .as_mut()
        .expect("stdin pipes")
        .write_all(input.as_bytes())
        .expect("the session input writes");
    child.wait_with_output().expect("the session drains")
}

/// One scratch directory per test, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = support::guarded_dir(&format!("ds-cli-check-reading-{name}-"));
        Self(dir)
    }

    fn write(&self, name: &str, source: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, source).expect("the scratch source writes");
        path
    }
}

/// The overlap file: both readings parse, and the run refuses because
/// the fold hides `a` from `f`. Check refuses with the same unknown-name
/// diagnostic — the check answer predicts the run answer exactly.
#[test]
fn an_overlap_file_checks_the_reading_its_run_takes() {
    let scratch = Scratch::new("overlap");
    let path = scratch.write("entry.ds", "const a = 1\nfn f() { a }\n");
    let arg = path.to_str().expect("temp path is UTF-8");
    let out = ds(&["run", arg]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(err.contains("DS2004"), "the run's refusal: {err}");
    let out = ds(&["check", arg]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "check takes the entry reading: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(err.contains("DS2004"), "the check's refusal: {err}");
}

/// The reverse overlap edge refuses on both verbs: a top-level `const`
/// beside a written `main` is the script reading's collision (DS1015),
/// and bare the file is the entry — check reports what the run refuses.
#[test]
fn a_const_beside_a_written_main_refuses_on_both_verbs() {
    let scratch = Scratch::new("written-main");
    let path = scratch.write("bare.ds", "const a = 1\nfn main() -> () { print(\"x\") }\n");
    let arg = path.to_str().expect("temp path is UTF-8");
    let out = ds(&["run", arg]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(err.contains("DS1015"), "the run's refusal: {err}");
    let out = ds(&["check", arg]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "check refuses the collision: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(err.contains("DS1015"), "the check's refusal: {err}");
}

/// Beside a manifest the same bytes keep the package reading: the const
/// stays a declaration the written main reads, and both verbs proceed —
/// the run composes the package, check reads it library.
#[test]
fn a_manifest_beside_the_file_keeps_the_package_reading() {
    let scratch = Scratch::new("manifest");
    let pkg = scratch.0.join("pkg");
    fs::create_dir(&pkg).expect("the package dir creates");
    let source = "const a = 1\nfn main() -> () { print(\"pkg\") }\n";
    let main = pkg.join("main.ds");
    fs::write(&main, source).expect("the scratch source writes");
    fs::write(pkg.join("ds.pkg"), "name = \"app\"\nversion = \"0.1.0\"\n")
        .expect("the manifest writes");
    let arg = main.to_str().expect("temp path is UTF-8");
    let out = ds(&["check", arg]);
    assert!(
        out.status.success(),
        "the package reading checks clean: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = ds(&["run", arg]);
    assert!(
        out.status.success(),
        "the package run proceeds: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"pkg");
}

/// The pure-script file (statements only) checks clean like its run:
/// the library grammar refuses top-level statements, the entry reading
/// is what both verbs take.
#[test]
fn a_pure_script_file_checks_clean_like_its_run() {
    let scratch = Scratch::new("pure-script");
    let path = scratch.write("script.ds", "print(\"hi\")\n");
    let arg = path.to_str().expect("temp path is UTF-8");
    let out = ds(&["run", arg]);
    assert!(
        out.status.success(),
        "the script runs: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let out = ds(&["check", arg]);
    assert!(
        out.status.success(),
        "check takes the entry reading: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Library-shaped files keep checking clean without a manifest: a file
/// whose top-level entries are all functions parses to the identical
/// tree in both readings, so the multi-file library flow (the corpus
/// gates' shape) answers as before.
#[test]
fn library_shaped_files_check_clean_in_both_readings() {
    let scratch = Scratch::new("library");
    let a = scratch.write("a.ds", "pub fn f() -> int { 1 }\n");
    let b = scratch.write("b.ds", "fn g() -> int { f() + 1 }\n");
    let out = ds(&[
        "check",
        a.to_str().expect("temp path is UTF-8"),
        b.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(
        out.status.success(),
        "the library files check clean: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A script's `@std/<module>` selection binds the compile's own merged
/// namespace, so every entry session accepts it: check, run, and the
/// REPL answer one verdict, while the declaring graph's linked surface
/// stays its own rule.
#[test]
fn a_std_member_selector_is_accepted_on_every_entry_session() {
    let scratch = Scratch::new("std-selector");
    let path = scratch.write(
        "script.ds",
        "import @std/io (println)\n\nfn main() -> () {\nprintln(\"hi\")\n}\n",
    );
    let arg = path.to_str().expect("temp path is UTF-8");
    let out = ds(&["check", arg]);
    assert!(
        out.status.success(),
        "check accepts the selector: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = ds(&["run", arg]);
    assert!(
        out.status.success(),
        "the run accepts it too: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"hi\n");
    let out = repl("import @std/io (println)\nprintln(\"hi\")\n");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success() && stdout.contains("declared"),
        "the repl binds the selection: {stdout}"
    );
    assert!(
        stdout.contains("hi\n: ()"),
        "the selected name calls: {stdout}"
    );
}

/// The merged reading validates the selection alone: a name the ambient
/// namespace declares nowhere refuses on every entry session, with the
/// same diagnostic naming the selection rather than the selector.
#[test]
fn a_std_member_selector_naming_nothing_refuses_on_every_entry_session() {
    let scratch = Scratch::new("std-selector-missing");
    let path = scratch.write(
        "script.ds",
        "import @std/io (no_such_fn)\n\nfn main() -> () {\nno_such_fn()\n}\n",
    );
    let arg = path.to_str().expect("temp path is UTF-8");
    for verb in ["check", "run"] {
        let out = ds(&[verb, arg]);
        assert_eq!(out.status.code(), Some(1), "{verb}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(
            err.contains("DS4019") && err.contains("`no_such_fn`"),
            "the {verb} refusal names the selection: {err}"
        );
    }
    let out = repl("import @std/io (no_such_fn)\n");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        err.contains("DS4019") && err.contains("`no_such_fn`"),
        "the repl refusal names the selection: {err}"
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "the refused selection reports in the session's status"
    );
}

/// The member segment names a public module of the reserved package: a
/// segment the package's table does not carry refuses at the import on
/// every entry session, naming the segment (the tutorial's csv row),
/// while the whole-package spelling keeps binding the merged names.
#[test]
fn an_unknown_std_module_refuses_on_every_entry_session() {
    let scratch = Scratch::new("std-module-missing");
    let path = scratch.write(
        "script.ds",
        "import @std/csv\n\nfn main() -> () {\nprintln(\"hi\")\n}\n",
    );
    let arg = path.to_str().expect("temp path is UTF-8");
    for verb in ["check", "run"] {
        let out = ds(&[verb, arg]);
        assert_eq!(out.status.code(), Some(1), "{verb}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(
            err.contains("DS4019") && err.contains("`csv`"),
            "the {verb} refusal names the module: {err}"
        );
    }
    let out = repl("import @std/csv\n");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        err.contains("DS4019") && err.contains("`csv`"),
        "the repl refusal names the module: {err}"
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "the refused module reports in the session's status"
    );
    // the whole-package spelling binds the merged names beside it
    let path = scratch.write(
        "whole.ds",
        "import @std (println)\n\nfn main() -> () {\nprintln(\"hi\")\n}\n",
    );
    let arg = path.to_str().expect("temp path is UTF-8");
    for verb in ["check", "run"] {
        let out = ds(&[verb, arg]);
        assert!(
            out.status.success(),
            "the {verb} accepts the whole-package spelling: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
