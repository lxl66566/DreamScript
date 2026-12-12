//! The scaffolding verbs end to end: `ds init` manifests the current
//! directory, `ds new` manifests a fresh subdirectory with the runnable
//! skeleton beside it, `ds link` records a local package as a path dep
//! row, and `ds save` over a manifest-free root freezes the deps the
//! members import into a generated ds.pkg the ordinary save then reads
//! back, compiles, and installs. The manifest is always the canonical
//! serializer's bytes and loads back clean; every refusal names what it
//! refuses and writes nothing.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_diag::FileId;
use ds_pkg::{Manifest, Package};

mod support;

/// The fixture member: a leaf package's one declaration.
const MEMBER: &str = "pub fn a() -> int {\n1\n}\n";

/// The fixture member importing the reserved package: the dep the
/// generated manifest pins.
const STD_USER: &str = "import @std (rand)\n\npub fn a() -> int {\n1\n}\n";

/// The fixture member selecting a member of the reserved package: the
/// merged reading's spelling, which a declaring graph cannot serve —
/// the generation must record no dep row for it.
const STD_SELECTOR_USER: &str =
    "import @std/io (println)\n\npub fn a() -> int {\nprintln(\"a\")\n\n1\n}\n";

/// The fixture member importing a package nothing resolves
/// manifest-free.
const GHOST_USER: &str = "import ghostpkg/g (f)\n\npub fn a() -> int {\n1\n}\n";

/// The linked dep's member.
const DEP_MEMBER: &str = "pub fn f() -> int {\n7\n}\n";

/// The linking package's member, binding the dep's export.
const APP_MEMBER: &str = "import @mydep/d (f)\n\npub fn g() -> int {\n  f()\n}\n";

/// A unique guarded temp dir per tag, removed at the test thread's exit.
fn temp_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-scaffold-{tag}-"))
}

/// A private per-process store: spawned runs never touch a real user
/// cache directory.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-scaffold-cache-")
}

/// Runs the built binary from one working directory against the shared
/// test store and flattens the outcome.
fn ds_in(dir: &Path, args: &[&str]) -> (bool, String, String) {
    ds_in_cached(dir, args, &test_cache())
}

/// The run against one explicit store: the cold e2e pins the fresh
/// package against its own guarded cache root, nothing warm serving it.
fn ds_in_cached(dir: &Path, args: &[&str], cache: &Path) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
        .env_remove("DS_REGISTRY")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Runs the built binary against the shared test store, no working
/// directory assumed: every target is an absolute temp path.
fn ds(args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", test_cache())
        .env_remove("DS_REGISTRY")
        .args(args)
        .output()
        .expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Writes one package tree: the manifest when one is given, then its
/// sources.
fn write_pkg(dir: &Path, manifest: Option<&str>, sources: &[(&str, &str)]) {
    fs::create_dir_all(dir).expect("the package dir creates");
    if let Some(manifest) = manifest {
        fs::write(dir.join("ds.pkg"), manifest).expect("the manifest writes");
    }
    for (path, text) in sources {
        fs::write(dir.join(path), text).expect("the member writes");
    }
}

/// The identity a successful `ds save` reports, as its `blake3:` token.
fn saved_hash(stdout: &str) -> &str {
    stdout
        .trim()
        .rsplit(' ')
        .next()
        .expect("the install reports its identity")
}

/// The canonical bundle identity a member set frames to under one
/// manifest, computed without the walk.
fn bundle_identity(manifest: &Manifest, sources: &[(&str, &str)]) -> String {
    let bundle = Package::new(
        manifest,
        sources
            .iter()
            .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec())),
    )
    .expect("fixture bundle builds");
    format!(
        "blake3:{}",
        bundle.content_hash().expect("the fixture hashes")
    )
}

/// Parses manifest text, refusing the test on drift.
fn parse_manifest(text: &str) -> Manifest {
    Manifest::parse(text, FileId::new(0)).expect("the manifest parses")
}

/// `ds init` manifests the current directory: the directory's own name
/// at the scaffold version, canonical bytes, nothing else created.
#[test]
fn init_writes_the_canonical_manifest() {
    let work = temp_dir("init");
    let dir = work.join("app");
    fs::create_dir_all(&dir).expect("the dir creates");
    let (ok, out, err) = ds_in(&dir, &["init"]);
    assert!(ok, "init exits 0 (stderr: {err})");
    let expected = "name = \"app\"\nversion = \"0.1.0\"\n";
    let text = fs::read_to_string(dir.join("ds.pkg")).expect("the manifest writes");
    assert_eq!(text, expected, "the manifest is the canonical scaffold");
    assert_eq!(
        parse_manifest(&text).to_text(),
        text,
        "the bytes round-trip"
    );
    assert!(
        out.contains("0.1.0"),
        "the report names the written manifest (stdout: {out})"
    );
    let entries = fs::read_dir(&dir).expect("the dir reads").count();
    assert_eq!(entries, 1, "init creates the manifest alone");
}

/// `ds init` refuses over an existing manifest, naming it, and the
/// file's bytes stay untouched.
#[test]
fn init_refuses_over_an_existing_manifest() {
    let work = temp_dir("init-existing");
    let dir = work.join("app");
    let manifest = "name = \"mine\"\nversion = \"9.9.9\"\n";
    write_pkg(&dir, Some(manifest), &[]);
    let (ok, out, err) = ds_in(&dir, &["init"]);
    assert!(!ok, "init refuses an existing manifest (stdout: {out})");
    assert!(
        err.contains("ds.pkg") && err.contains("never overwrite"),
        "the refusal names the manifest (stderr: {err})"
    );
    assert_eq!(
        fs::read_to_string(dir.join("ds.pkg")).expect("the manifest reads"),
        manifest,
        "the existing manifest keeps its bytes"
    );
}

/// `ds init` in a directory whose name is no package name refuses
/// naming the grammar, and writes nothing.
#[test]
fn init_refuses_a_directory_outside_the_name_grammar() {
    let work = temp_dir("init-grammar");
    let dir = work.join("MyApp");
    fs::create_dir_all(&dir).expect("the dir creates");
    let (ok, _, err) = ds_in(&dir, &["init"]);
    assert!(
        !ok,
        "init refuses a name outside the grammar (stderr: {err})"
    );
    assert!(
        err.contains("not a package name"),
        "the refusal names the grammar (stderr: {err})"
    );
    assert!(
        !dir.join("ds.pkg").exists(),
        "the refused init writes nothing"
    );
}

/// `ds new` creates the named directory below the current one and
/// manifests it with the runnable skeleton beside it, reporting the
/// path.
#[test]
fn new_creates_the_directory_and_manifest() {
    let work = temp_dir("new");
    let (ok, out, err) = ds_in(&work, &["new", "svc"]);
    assert!(ok, "new exits 0 (stderr: {err})");
    let expected = "name = \"svc\"\nversion = \"0.1.0\"\n";
    let text = fs::read_to_string(work.join("svc").join("ds.pkg")).expect("the manifest writes");
    assert_eq!(
        text, expected,
        "the created package's manifest is canonical"
    );
    assert!(
        out.contains(&work.join("svc").display().to_string()),
        "the report names the created path (stdout: {out})"
    );
    let mut entries: Vec<String> = fs::read_dir(work.join("svc"))
        .expect("the package reads")
        .map(|entry| {
            entry
                .expect("the entry reads")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        vec![".gitignore", "README.md", "ds.pkg", "main.ds", "tests"],
        "the fresh package carries the runnable skeleton alone"
    );
}

/// The skeleton's files, exact: the entry a value-less `fn main` (the
/// run's answer unit, exit 0 silent, no cute output), one example test
/// folding its top-level statements beside the package's members, the
/// `.gitignore` naming the only in-tree artifact shape, and the
/// three-line README naming the layout and the two commands.
#[test]
fn new_writes_the_runnable_skeleton() {
    let work = temp_dir("new-skeleton");
    let (ok, _, err) = ds_in(&work, &["new", "svc"]);
    assert!(ok, "new exits 0 (stderr: {err})");
    let pkg = work.join("svc");
    let entry = "/// The package's entry: a value-less main answers unit, the run\n/// exiting 0 \
                 silent.\nfn main() {}\n";
    assert_eq!(
        fs::read_to_string(pkg.join("main.ds")).expect("the entry writes"),
        entry,
        "the entry is the minimal value-less main"
    );
    let test = "// One test: the file's top-level statements fold into the test entry,\n// \
                composed beside the package's own members, and exit 0 is the verdict.\nimport \
                @std (assert_eq_int)\n\nassert_eq_int(2 + 2, 4, \"arithmetic holds\")\n";
    assert_eq!(
        fs::read_to_string(pkg.join("tests").join("example.ds")).expect("the test writes"),
        test,
        "the example test rides the composition model"
    );
    assert_eq!(
        fs::read_to_string(pkg.join(".gitignore")).expect("the gitignore writes"),
        "*.dsmod\n",
        "the gitignore names the one in-tree artifact shape"
    );
    assert_eq!(
        fs::read_to_string(pkg.join("README.md")).expect("the readme writes"),
        "# svc\n\nThe entry `main.ds` declares `fn main`; every `.ds` below `tests/` is a test \
         composed beside the package's members. `ds run .` runs the entry and `ds test .` runs \
         the tests.\n",
        "the README is the package's three-line manifest"
    );
}

/// The fresh package runs and tests cold: `ds run .` exits 0 silent
/// over the empty entry and `ds test .` answers one green test, every
/// generated file `ds fmt`-clean — no hand-written file between the
/// scaffold and the verbs. The store is the test's own guarded root, so
/// nothing warm serves the run.
#[test]
fn a_fresh_package_runs_and_tests_cold() {
    let work = temp_dir("new-cold");
    let cache = support::guarded_dir("ds-cli-scaffold-cold-cache-");
    let (ok, _, err) = ds_in(&work, &["new", "svc"]);
    assert!(ok, "new exits 0 (stderr: {err})");
    let pkg = work.join("svc");
    let (ok, out, err) = ds_in_cached(&pkg, &["run", "."], &cache);
    assert!(ok, "the fresh package runs (stderr: {err})");
    assert_eq!(out, "", "the empty entry prints nothing");
    let (ok, _, err) = ds_in_cached(&pkg, &["fmt", "--check", "."], &cache);
    assert!(ok, "every generated file is fmt-clean (stdout/err: {err})");
    let (ok, out, err) = ds_in_cached(&pkg, &["test", "."], &cache);
    assert!(ok, "the fresh package tests (stderr: {err})");
    assert!(
        out.contains("test example.ds ... ok"),
        "the example test runs green (stdout: {out})"
    );
    assert!(
        out.contains("test result: ok. 1 passed; 0 failed; 1 total"),
        "the run closes green (stdout: {out})"
    );
}

/// `ds new` refuses a name whose directory already exists.
#[test]
fn new_refuses_an_existing_directory() {
    let work = temp_dir("new-existing");
    fs::write(work.join("keep.ds"), MEMBER).expect("the file writes");
    let (ok, _, err) = ds_in(&work, &["new", "keep.ds"]);
    assert!(!ok, "new refuses an existing path (stderr: {err})");
    assert!(
        err.contains("already exists"),
        "the refusal names the target (stderr: {err})"
    );
    assert_eq!(
        fs::read_to_string(work.join("keep.ds")).expect("the file reads"),
        MEMBER,
        "the existing path keeps its bytes"
    );
}

/// `ds new` refuses a name outside the package-name grammar, creating
/// nothing.
#[test]
fn new_refuses_a_name_outside_the_grammar() {
    let work = temp_dir("new-grammar");
    let (ok, _, err) = ds_in(&work, &["new", "Svc"]);
    assert!(
        !ok,
        "new refuses a name outside the grammar (stderr: {err})"
    );
    assert!(
        err.contains("not a package name"),
        "the refusal names the grammar (stderr: {err})"
    );
    assert!(
        !work.join("Svc").exists(),
        "the refused new creates nothing"
    );
}

/// `ds new` refuses a sigil across name segments: the import path's
/// sigil form reads the first segment as the package stem, so a name
/// like `@acme/util` would mint a package no import can bind — the
/// scoped spelling is plain (`acme/util`), the sigil one stem (`@dep`).
#[test]
fn new_refuses_a_sigil_across_name_segments() {
    let work = temp_dir("new-sigil-scope");
    let (ok, _, err) = ds_in(&work, &["new", "@acme/util"]);
    assert!(!ok, "new refuses a sigil across segments (stderr: {err})");
    assert!(
        err.contains("not a package name") && err.contains("single segment"),
        "the refusal names the tightened grammar (stderr: {err})"
    );
    assert!(
        !work.join("@acme").exists(),
        "the refused new creates nothing"
    );
}

/// `ds new` refuses the reserved standard-library name.
#[test]
fn new_refuses_the_reserved_std_name() {
    let work = temp_dir("new-std");
    let (ok, _, err) = ds_in(&work, &["new", "@std"]);
    assert!(!ok, "new refuses the reserved name (stderr: {err})");
    assert!(
        err.contains("reserved"),
        "the refusal names the reservation (stderr: {err})"
    );
    assert!(
        !work.join("@std").exists(),
        "the refused new creates nothing"
    );
}

/// `ds link` writes the linked package's row into the current
/// manifest — canonical bytes, the row printed — and the save refuses
/// the path-dep row naming the publish verb as the conversion point:
/// an installed bundle keeps the row, and a store-served package
/// declaring a path dep is one no consumer's resolution links. The
/// refused save rewrites nothing.
#[test]
fn link_writes_the_row_and_save_refuses_the_path_dep() {
    let work = temp_dir("link");
    let dep = work.join("dep");
    write_pkg(&dep, Some("name = \"@mydep\"\nversion = \"0.1.0\"\n"), &[(
        "d.ds", DEP_MEMBER,
    )]);
    let app = work.join("app");
    write_pkg(&app, Some("name = \"app\"\nversion = \"0.1.0\"\n"), &[(
        "a.ds", APP_MEMBER,
    )]);
    let (ok, out, err) = ds_in(&app, &["link", "../dep"]);
    assert!(ok, "link exits 0 (stderr: {err})");
    assert!(
        out.contains("linked @mydep at ../dep"),
        "the report names the dep and its path (stdout: {out})"
    );
    assert!(
        out.contains("[deps.@mydep]") && out.contains("path = \"../dep\""),
        "the report prints the written row (stdout: {out})"
    );
    let expected = "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@mydep]\npath = \"../dep\"\n";
    let text = fs::read_to_string(app.join("ds.pkg")).expect("the manifest reads");
    assert_eq!(text, expected, "the manifest carries the row canonically");
    assert_eq!(
        parse_manifest(&text).to_text(),
        text,
        "the bytes round-trip"
    );

    let (ok, _, err) = ds(&["save", app.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the save refuses the path-dep row (stderr: {err})");
    assert!(
        err.contains("`@mydep`") && err.contains("publishing converts"),
        "the refusal names the dep and the publish conversion (stderr: {err})"
    );
    assert_eq!(
        fs::read_to_string(app.join("ds.pkg")).expect("the manifest reads"),
        text,
        "the refused save rewrites nothing"
    );
}

/// `ds link` over a root with no manifest scaffolds one with the init
/// semantics, then writes the row.
#[test]
fn link_creates_the_manifest_when_absent() {
    let work = temp_dir("link-init");
    let dep = work.join("dep");
    write_pkg(&dep, Some("name = \"@mydep\"\nversion = \"0.1.0\"\n"), &[(
        "d.ds", DEP_MEMBER,
    )]);
    let app = work.join("app");
    write_pkg(&app, None, &[("a.ds", MEMBER)]);
    let (ok, out, err) = ds_in(&app, &["link", "../dep"]);
    assert!(ok, "link over a manifest-free root exits 0 (stderr: {err})");
    assert!(
        out.contains("initialized app 0.1.0"),
        "the created manifest is reported (stdout: {out})"
    );
    let expected = format!(
        "name = \"{}\"\nversion = \"0.1.0\"\n\n[deps.@mydep]\npath = \"../dep\"\n",
        app.file_name()
            .and_then(|name| name.to_str())
            .expect("temp path is UTF-8")
    );
    let text = fs::read_to_string(app.join("ds.pkg")).expect("the manifest writes");
    assert_eq!(text, expected, "the scaffolded manifest carries the row");
}

/// `ds link` refuses a target that holds no manifest, and the
/// declaring manifest keeps its bytes.
#[test]
fn link_refuses_a_target_without_a_manifest() {
    let work = temp_dir("link-bare");
    let bare = work.join("bare");
    write_pkg(&bare, None, &[("x.ds", MEMBER)]);
    let app = work.join("app");
    let manifest = "name = \"app\"\nversion = \"0.1.0\"\n";
    write_pkg(&app, Some(manifest), &[("a.ds", MEMBER)]);
    let (ok, _, err) = ds_in(&app, &["link", "../bare"]);
    assert!(!ok, "link refuses a bare target (stderr: {err})");
    assert!(
        err.contains("holds no ds.pkg"),
        "the refusal names the missing manifest (stderr: {err})"
    );
    assert_eq!(
        fs::read_to_string(app.join("ds.pkg")).expect("the manifest reads"),
        manifest,
        "the declaring manifest keeps its bytes"
    );
}

/// `ds link` over a dep the manifest already declares refuses, and the
/// existing row keeps its spelling.
#[test]
fn link_refuses_an_existing_row() {
    let work = temp_dir("link-twice");
    let dep = work.join("dep");
    write_pkg(&dep, Some("name = \"@mydep\"\nversion = \"0.1.0\"\n"), &[(
        "d.ds", DEP_MEMBER,
    )]);
    let app = work.join("app");
    write_pkg(&app, Some("name = \"app\"\nversion = \"0.1.0\"\n"), &[(
        "a.ds", MEMBER,
    )]);
    let (ok, _, err) = ds_in(&app, &["link", "../dep"]);
    assert!(ok, "the first link writes the row (stderr: {err})");
    let first = fs::read_to_string(app.join("ds.pkg")).expect("the manifest reads");
    let (ok, _, err) = ds_in(&app, &["link", "../dep"]);
    assert!(
        !ok,
        "the second link refuses the existing row (stderr: {err})"
    );
    assert!(
        err.contains("already declares a dep"),
        "the refusal names the existing row (stderr: {err})"
    );
    assert_eq!(
        fs::read_to_string(app.join("ds.pkg")).expect("the manifest reads"),
        first,
        "the manifest keeps the first row's bytes"
    );
}

/// `ds save` over a manifest-free root freezes a generated ds.pkg and
/// installs: the file is the canonical name-and-version scaffold, the
/// install frames it, and a second save reads it back to the same
/// identity, rewriting nothing.
#[test]
fn save_generates_the_manifest_of_a_manifest_free_root() {
    let work = temp_dir("gen");
    let pkg = work.join("pkg");
    write_pkg(&pkg, None, &[("a.ds", MEMBER)]);
    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the generating save exits 0 (stderr: {err})");
    let expected = format!(
        "name = \"{}\"\nversion = \"0.1.0\"\n",
        pkg.file_name()
            .and_then(|name| name.to_str())
            .expect("temp path is UTF-8")
    );
    let text = fs::read_to_string(pkg.join("ds.pkg")).expect("the manifest generates");
    assert_eq!(
        text, expected,
        "the generated manifest is the canonical scaffold"
    );
    let manifest = parse_manifest(&text);
    assert_eq!(
        saved_hash(&out),
        bundle_identity(&manifest, &[("a.ds", MEMBER)]),
        "the install frames the generated manifest"
    );
    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the second save exits 0 (stderr: {err})");
    assert_eq!(
        saved_hash(&out),
        bundle_identity(&manifest, &[("a.ds", MEMBER)]),
        "the second save answers the same identity"
    );
    assert_eq!(
        fs::read_to_string(pkg.join("ds.pkg")).expect("the manifest reads"),
        text,
        "the second save rewrites nothing"
    );
}

/// The generated manifest pins the dep the members import: the
/// reserved package at the toolchain's own version and bundle content,
/// and the round-trip save resolves the pin clean.
#[test]
fn the_generated_manifest_pins_the_std_dep_the_members_import() {
    let work = temp_dir("gen-std");
    let pkg = work.join("pkg");
    write_pkg(&pkg, None, &[("a.ds", STD_USER)]);
    let (ok, _out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the generating save exits 0 (stderr: {err})");
    let expected = format!(
        "name = \"{}\"\nversion = \"0.1.0\"\n\n[deps]\n@std = {{ ver = \"{}\", hash = \
         \"blake3:{}\" }}\n",
        pkg.file_name()
            .and_then(|name| name.to_str())
            .expect("temp path is UTF-8"),
        ds_stdlib::STD_PACKAGE_VERSION,
        ds_stdlib::std_package()
            .content_hash()
            .expect("the fixture hashes"),
    );
    let text = fs::read_to_string(pkg.join("ds.pkg")).expect("the manifest generates");
    assert_eq!(
        text, expected,
        "the generated manifest pins the imported package at its content"
    );
    let manifest = parse_manifest(&text);
    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(
        ok,
        "the round-trip save resolves the generated pin clean (stderr: {err})"
    );
    assert_eq!(
        saved_hash(&out),
        bundle_identity(&manifest, &[("a.ds", STD_USER)]),
        "the round-trip install frames the same manifest"
    );
}

/// A member-selector import of the reserved package records no dep row:
/// the generated manifest is the bare scaffold, and the save gate
/// accepts the package it just generated (the merged reading serves the
/// selector import).
#[test]
fn a_member_selector_std_import_generates_no_dep_row() {
    let work = temp_dir("gen-std-selector");
    let pkg = work.join("pkg");
    write_pkg(&pkg, None, &[("a.ds", STD_SELECTOR_USER)]);
    let (ok, _out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the generating save exits 0 (stderr: {err})");
    let expected = format!(
        "name = \"{}\"\nversion = \"0.1.0\"\n",
        pkg.file_name()
            .and_then(|name| name.to_str())
            .expect("temp path is UTF-8"),
    );
    let text = fs::read_to_string(pkg.join("ds.pkg")).expect("the manifest generates");
    assert_eq!(
        text, expected,
        "a member selector declares no dep: the linked reading it would select does not serve the \
         spelling"
    );
    let manifest = parse_manifest(&text);
    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(
        ok,
        "the round-trip save compiles the generated manifest clean (stderr: {err})"
    );
    assert_eq!(
        saved_hash(&out),
        bundle_identity(&manifest, &[("a.ds", STD_SELECTOR_USER)]),
        "the round-trip install frames the same manifest"
    );
}

/// A manifest-free import nothing resolves refuses the generation
/// naming the import, and nothing is written or installed.
#[test]
fn an_unresolvable_import_refuses_the_generation() {
    let work = temp_dir("gen-ghost");
    let pkg = work.join("pkg");
    write_pkg(&pkg, None, &[("a.ds", GHOST_USER)]);
    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(
        !ok,
        "the unresolvable import refuses the save (stdout: {out})"
    );
    assert!(
        err.contains("ghostpkg/g") && err.contains("manifest-free"),
        "the refusal names the import and the shape (stderr: {err})"
    );
    assert!(
        !out.contains("saved"),
        "a refused save installs nothing (stdout: {out})"
    );
    assert!(
        !pkg.join("ds.pkg").exists(),
        "a refused generation writes no manifest"
    );
}
