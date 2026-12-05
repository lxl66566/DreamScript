//! The member walk `ds save` and `ds info` run over one worktree: a
//! link never moves the member set — a directory link (junction or
//! symlink) never expands, a .ds link bundles only when its target
//! resolves inside the root — so the saved identity is a deterministic
//! function of the tree and a link-free tree keeps its canonical bytes.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_diag::FileId;
use ds_mod::Hash128;
use ds_pkg::{Manifest, Package};

mod support;

/// The fixture member.
const MEMBER: &str = "pub fn a() -> int {\n1\n}\n";

/// The aliased member: the link's own target, its declaration distinct
/// from the real member's — a link bundles its target's bytes under a
/// second member name, so a target repeating a declaration the walked
/// members already carry is a package the save-time compile refuses
/// for the redefinition.
const ALIASED: &str = "pub fn z() -> int {\n4\n}\n";

/// The fixture manifest.
const MANIFEST: &str = "name = \"@walk\"\nversion = \"1.0.0\"\n";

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

/// A unique guarded temp dir per tag, removed at the test thread's exit.
fn temp_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-save-{tag}-"))
}

/// A private per-thread store: spawned runs never touch a real user
/// cache directory, and the thread's exit removes the root.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-save-cache-")
}

/// Runs the built binary against the shared test store and flattens the
/// outcome.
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

/// Runs the built binary from one working directory against the shared
/// test store and flattens the outcome.
fn ds_in(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", test_cache())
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

/// The canonical bundle identity a member set frames to: the same bytes
/// `ds save` writes, computed without the walk.
fn bundle_identity(sources: &[(&str, &str)]) -> Hash128 {
    bundle_identity_of(MANIFEST, sources)
}

/// The canonical bundle identity a member set frames to under one
/// manifest text.
fn bundle_identity_of(manifest: &str, sources: &[(&str, &str)]) -> Hash128 {
    let manifest = Manifest::parse(manifest, FileId::new(0)).expect("fixture manifest parses");
    let bundle = Package::new(
        &manifest,
        sources
            .iter()
            .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec())),
    )
    .expect("fixture bundle builds");
    bundle.content_hash().expect("the fixture hashes")
}

/// The identity a successful `ds save` reports, as its `blake3:` token.
fn saved_hash(stdout: &str) -> &str {
    stdout
        .trim()
        .rsplit(' ')
        .next()
        .expect("the install reports its identity")
}

/// Creates a directory link at `link` naming `target`: a junction on
/// Windows (no privilege), a symlink on Unix. The answer is whether the
/// platform created it; a caller whose link the platform refuses skips
/// the link's assertions.
fn link_dir(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    {
        Command::new("cmd")
            .arg("/c")
            .arg("mklink")
            .arg("/J")
            .arg(link.as_os_str())
            .arg(target.as_os_str())
            .output()
            .is_ok_and(|output| output.status.success())
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

/// Creates a file link at `link` naming `target`, skipping (a false
/// answer) when the platform refuses the privilege.
fn link_file(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link).is_ok()
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

/// Removes a link the tests created, the platform's own spelling: a
/// junction removes as a directory, a Unix symlink as a file.
fn remove_link(link: &Path) {
    let _ = if cfg!(windows) { fs::remove_dir(link) } else { fs::remove_file(link) };
}

/// A link-free tree saves its canonical identity: the walk collects
/// exactly the members the bundle grammar frames, so the install's hash
/// is the one a dependent's manifest pins.
#[test]
fn a_link_free_tree_saves_its_canonical_identity() {
    let work = temp_dir("plain");
    let pkg = work.join("pkg");
    write_pkg(&pkg, Some(MANIFEST), &[("a.ds", MEMBER)]);

    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the link-free save exits 0 (stderr: {err})");
    assert_eq!(
        saved_hash(&out),
        format!("blake3:{}", bundle_identity(&[("a.ds", MEMBER)])),
        "the identity is the canonical framing of the members"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A directory link never expands, whatever it names: a link looping
/// back into the root cannot multiply the tree into a member chain, a
/// link naming a directory outside the root pulls nothing in, and `ds
/// info` reads the same member set off the walked tree.
#[test]
fn a_directory_link_never_moves_the_member_set() {
    let work = temp_dir("dir-link");
    let pkg = work.join("pkg");
    write_pkg(&pkg, Some(MANIFEST), &[("a.ds", MEMBER)]);
    let identity = format!("blake3:{}", bundle_identity(&[("a.ds", MEMBER)]));
    let outside = work.join("outside");
    fs::create_dir_all(&outside).expect("the outside dir creates");
    fs::write(outside.join("x.ds"), "pub fn x() -> int {\n9\n}\n")
        .expect("the outside member writes");
    let looped = pkg.join("loop");
    let escaped = pkg.join("out");
    assert!(
        link_dir(&pkg, &looped) && link_dir(&outside, &escaped),
        "the platform creates directory links"
    );

    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the linked save exits 0 (stderr: {err})");
    assert_eq!(
        saved_hash(&out),
        identity,
        "both links contribute no member: the identity is the link-free one"
    );
    let (ok, out, err) = ds(&["info", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the linked info exits 0 (stderr: {err})");
    assert_eq!(
        out, "pub fn a() -> int\n",
        "the surface renders the one member"
    );

    remove_link(&looped);
    remove_link(&escaped);
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A .ds link bundles only inside the root: a link naming the tree's
/// own member joins under the link's path, and a link escaping the root
/// refuses the tree naming the link — the walk's admission every face
/// rides — never a silent drop that would answer an unresolved name far
/// from the cause.
#[test]
fn a_ds_link_bundles_only_inside_the_root() {
    let work = temp_dir("file-link");
    let pkg = work.join("pkg");
    write_pkg(&pkg, Some(MANIFEST), &[("a.ds", MEMBER)]);
    fs::write(pkg.join("linked.txt"), ALIASED).expect("the aliased target writes");
    let outside = work.join("outside");
    fs::create_dir_all(&outside).expect("the outside dir creates");
    fs::write(outside.join("x.ds"), "pub fn x() -> int {\n9\n}\n")
        .expect("the outside member writes");
    let escaped = pkg.join("escape.ds");
    let aliased = pkg.join("alias.ds");
    if !link_file(outside.join("x.ds").as_path(), &escaped) {
        // the platform refuses file links (no privilege); the walk's
        // directory-link rule is the platform-independent half
        return;
    }
    assert!(
        link_file(pkg.join("linked.txt").as_path(), &aliased),
        "the platform that linked one file links two"
    );

    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the escaping link refuses the save (stderr: {err})");
    assert!(
        err.contains("escape.ds") && err.contains("does not resolve to a file inside"),
        "the refusal names the link (stderr: {err})"
    );

    // the escaping link gone, the inside link bundles under its own path
    remove_link(&escaped);
    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the inside-linked save exits 0 (stderr: {err})");
    assert_eq!(
        saved_hash(&out),
        format!(
            "blake3:{}",
            bundle_identity(&[("a.ds", MEMBER), ("alias.ds", ALIASED)])
        ),
        "the inside link bundles under its own path"
    );

    remove_link(&aliased);
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The walk's admission moves every face together: one case-folded
/// member collision refuses the save, the info surface, the doc dump,
/// the run compile, and the test compose with the same answer — the one
/// member walk is the seam — and the same tree without the collision
/// answers each face.
#[test]
fn the_faces_answer_the_walk_s_admission_together() {
    let work = temp_dir("faces");
    let pkg = work.join("pkg");
    write_pkg(&pkg, Some(MANIFEST), &[(
        "entry.ds",
        "fn main() -> int {\n0\n}\n",
    )]);
    fs::create_dir_all(pkg.join("sub")).expect("the sub dir creates");
    fs::write(
        pkg.join("sub").join("A.ds"),
        "pub fn big() -> int {\n1\n}\n",
    )
    .expect("the member writes");
    // a case-insensitive filesystem holds one of the two names, so the
    // tree cannot even stage the collision there
    if pkg.join("sub").join("a.ds").exists() {
        eprintln!("skipping: the filesystem folds case");
        return;
    }
    fs::write(
        pkg.join("sub").join("a.ds"),
        "pub fn small() -> int {\n2\n}\n",
    )
    .expect("the colliding twin writes");

    let message = "fold to one member on a case-insensitive filesystem";
    let spelled = pkg.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds(&["save", spelled]);
    assert!(!ok, "the colliding tree refuses the save");
    assert!(
        err.contains(message),
        "the save names the collision (stderr: {err})"
    );
    let (ok, _, err) = ds(&["info", spelled]);
    assert!(!ok, "the colliding tree refuses the info surface");
    assert!(
        err.contains(message),
        "info names the collision (stderr: {err})"
    );
    let (ok, _, err) = ds(&["doc", spelled]);
    assert!(!ok, "the colliding tree refuses the doc dump");
    assert!(
        err.contains(message),
        "doc names the collision (stderr: {err})"
    );
    let entry = pkg.join("entry.ds");
    let (ok, _, err) = ds(&["run", entry.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the colliding tree refuses the run compile");
    assert!(
        err.contains(message),
        "the run names the collision (stderr: {err})"
    );
    let case = pkg.join("tests");
    fs::create_dir_all(&case).expect("the tests dir creates");
    let case_file = case.join("case.ds");
    fs::write(&case_file, "fn main() -> int {\n0\n}\n").expect("the test entry writes");
    // the driver prints the captured child streams on stdout
    let (ok, out, err) = ds(&["test", spelled]);
    assert!(!ok, "the colliding tree refuses the test compose");
    assert!(
        out.contains(message) || err.contains(message),
        "the test names the collision (stdout: {out}, stderr: {err})"
    );

    // the same tree without the collision answers every face: the
    // refusal is the walk's admission, not the tree's shape
    fs::remove_file(pkg.join("sub").join("a.ds")).expect("the colliding twin removes");
    let (ok, _, err) = ds(&["save", spelled]);
    assert!(ok, "the clean tree saves (stderr: {err})");
    let (ok, out, err) = ds(&["info", spelled]);
    assert!(ok, "the clean tree renders its surface (stderr: {err})");
    assert!(
        out.contains("pub fn big() -> int"),
        "the clean surface renders (stdout: {out})"
    );
    let (ok, _, err) = ds(&["run", entry.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the clean tree runs (stderr: {err})");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A producer's local declaration of an ambient trait's label refuses at
/// the save boundary, naming the producer's own error (the ambient's
/// first definition) — the link-relevant refusal a consumer's link
/// compile would raise, raised where the artifact is produced, and
/// nothing installs over it.
#[test]
fn a_spoofed_ambient_trait_declaration_refuses_at_save() {
    let work = temp_dir("spoof");
    let pkg = work.join("pkg");
    write_pkg(&pkg, Some(MANIFEST), &[(
        "a.ds",
        "trait show {\n  fn show(self) -> string\n}\n",
    )]);

    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(
        !ok,
        "the spoofing declaration refuses the save (stderr: {err})"
    );
    assert!(
        !out.contains("saved"),
        "a refused save installs nothing (stdout: {out})"
    );
    assert!(
        err.contains("`show` is already defined"),
        "the refusal names the duplicated label (stderr: {err})"
    );
    assert!(
        err.contains("std/ambient.ds") && err.contains("first defined here"),
        "the refusal names the ambient's first definition (stderr: {err})"
    );
    assert!(
        err.contains("ds save refuses to install"),
        "the save boundary names the gate (stderr: {err})"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A clean save compiles and stays byte-identical: the same tree saves
/// twice under the canonical framing's identity, the gate adding no
/// bytes of its own and the install answering the same content address
/// both times — the installed file's own bytes being what that address
/// hashes.
#[test]
fn a_clean_save_compiles_and_stays_byte_identical() {
    let work = temp_dir("clean");
    let pkg = work.join("pkg");
    let member = "pub fn shout(s: string) -> string {\n  s\n}\n";
    write_pkg(&pkg, Some(MANIFEST), &[("a.ds", member)]);
    let identity = format!("blake3:{}", bundle_identity(&[("a.ds", member)]));

    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the first clean save exits 0 (stderr: {err})");
    assert_eq!(
        saved_hash(&out),
        identity,
        "the compile gate leaves the canonical framing untouched"
    );
    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the second clean save exits 0 (stderr: {err})");
    assert_eq!(
        saved_hash(&out),
        identity,
        "the second save answers the same content address"
    );

    let installed = test_cache().join(ds_pkg::SEGMENT).join(format!(
        "{}.pkg",
        identity
            .strip_prefix("blake3:")
            .expect("the token names its domain")
    ));
    let bytes = fs::read(&installed).expect("the install wrote the bundle below its identity");
    assert_eq!(
        format!("blake3:{}", ds_pkg::bundle_content_hash(&bytes)),
        identity,
        "the installed bytes are the identity the save reported"
    );
    let decoded = Package::from_bytes(&bytes).expect("the installed bytes decode canonically");
    assert_eq!(
        decoded
            .members()
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
            .collect::<Vec<_>>(),
        vec![("a.ds", member.as_bytes()), ("ds.pkg", MANIFEST.as_bytes())],
        "the installed members are the walked tree's sources beside the manifest"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A producer whose members use a saved dep compiles over its own graph
/// at save: the dep resolves from the store the save runs against, the
/// import binds through the linked surface, and the save exits 0 — the
/// gate never refuses a dep-using producer its consumers link fine.
#[test]
fn a_producer_compiles_over_its_saved_dep_at_save() {
    let work = temp_dir("dep");
    let dep = work.join("dep");
    let dep_manifest = "name = \"@dep\"\nversion = \"1.0.0\"\n";
    write_pkg(&dep, Some(dep_manifest), &[(
        "d.ds",
        "pub fn f() -> int {\n7\n}\n",
    )]);
    let (ok, dep_out, err) = ds(&["save", dep.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the dep saves (stderr: {err})");

    let pkg = work.join("pkg");
    let manifest = format!(
        "name = \"@walk\"\nversion = \"1.0.0\"\n\n[deps]\n@dep = {{ ver = \"1.0.0\", hash = \
         \"{}\" }}\n",
        saved_hash(&dep_out)
    );
    let member = "import @dep/d (f)\n\npub fn g() -> int {\n  f()\n}\n";
    write_pkg(&pkg, Some(manifest.as_str()), &[("p.ds", member)]);

    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(
        ok,
        "the dep-using producer saves over its resolved dep (stderr: {err})"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A producer pinning a dep the store does not hold refuses at save,
/// naming the demand and where the fill comes from — an artifact no
/// consumer's resolution could link never installs.
#[test]
fn an_unresolved_dep_refuses_at_save() {
    let work = temp_dir("ghost-dep");
    let pkg = work.join("pkg");
    let manifest = concat!(
        "name = \"@walk\"\nversion = \"1.0.0\"\n\n[deps]\n",
        "@ghost = { ver = \"0.9.0\", hash = \"blake3:",
        "00000000000000000000000000000000\" }\n",
    );
    write_pkg(&pkg, Some(manifest), &[("a.ds", MEMBER)]);

    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the unresolved dep refuses the save (stderr: {err})");
    assert!(
        err.contains("`@ghost`") && err.contains("does not serve"),
        "the refusal names the demand (stderr: {err})"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A manifest carrying a path dep refuses at save: the installed
/// bundle keeps the row, and a store-served package declaring a path
/// dep is one no consumer's resolution links. The refusal names the
/// publish verb, the conversion point from path rows to pins.
#[test]
fn a_path_dep_refuses_at_save() {
    let work = temp_dir("path-dep");
    let dep = work.join("dep");
    write_pkg(&dep, Some("name = \"@dep\"\nversion = \"1.0.0\"\n"), &[(
        "d.ds",
        "pub fn f() -> int {\n7\n}\n",
    )]);
    let pkg = work.join("pkg");
    let manifest = "name = \"@walk\"\nversion = \"1.0.0\"\n\n[deps.@dep]\npath = \"../dep\"\n";
    write_pkg(&pkg, Some(manifest), &[("a.ds", MEMBER)]);

    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(
        !ok,
        "the path-dep manifest refuses the save (stderr: {err})"
    );
    assert!(
        err.contains("`@dep`") && err.contains("publishing converts"),
        "the refusal names the dep and the publish conversion (stderr: {err})"
    );
    assert_eq!(
        fs::read_to_string(pkg.join("ds.pkg")).expect("the manifest reads"),
        manifest,
        "the refused save rewrites nothing"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A member the platform encodes outside UTF-8 refuses at save: a
/// source member compiles or it does not save.
#[test]
fn a_non_utf8_member_refuses_at_save() {
    let work = temp_dir("non-utf8");
    let pkg = work.join("pkg");
    write_pkg(&pkg, Some(MANIFEST), &[("a.ds", MEMBER)]);
    fs::write(pkg.join("b.ds"), [0xff, 0xfe, 0x00]).expect("the raw member writes");

    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the raw-bytes member refuses the save (stderr: {err})");
    assert!(
        err.contains("`b.ds`") && err.contains("UTF-8"),
        "the refusal names the member (stderr: {err})"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A manifest-free root spelled `.` freezes: the walk resolves the
/// spelling to the directory it names, so the generated manifest takes
/// that directory's name and the frozen package runs from its written
/// files.
#[test]
fn a_dot_spelled_manifest_free_root_saves_and_runs() {
    let work = temp_dir("dot");
    let pkg = work.join("pkg");
    let member = "fn main() -> () {\n  println(\"dot\")\n}\n";
    write_pkg(&pkg, None, &[("main.ds", member)]);

    let (ok, out, err) = ds_in(&pkg, &["save", "."]);
    assert!(ok, "the dot-spelled save exits 0 (stderr: {err})");
    let generated = fs::read_to_string(pkg.join("ds.pkg")).expect("the manifest generates");
    assert_eq!(
        generated, "name = \"pkg\"\nversion = \"0.1.0\"\n",
        "the generated manifest names the directory the spelling resolves to"
    );
    assert_eq!(
        saved_hash(&out),
        format!(
            "blake3:{}",
            bundle_identity_of(&generated, &[("main.ds", member)])
        ),
        "the install frames the canonical bundle of the walked tree"
    );
    let (ok, out, err) = ds_in(&pkg, &["run", "main.ds"]);
    assert!(ok, "the frozen package runs (stderr: {err})");
    assert_eq!(out, "dot\n", "the entry's output is the frozen tree's");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// One tree may spell the reserved package both ways: a whole-package
/// link pins it, and the member selector beside it binds at the
/// declaring root the generated manifest makes of the tree.
#[test]
fn both_reserved_package_spellings_save_and_run() {
    let work = temp_dir("both-std");
    let pkg = work.join("pkg");
    let member = concat!(
        "import @std (println)\n",
        "import @std/io (file_exists)\n",
        "\n",
        "fn main() -> () {\n",
        "  println(\"both\")\n",
        "  const _ = file_exists(\".\")\n",
        "}\n",
    );
    write_pkg(&pkg, None, &[("main.ds", member)]);

    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the both-spellings save exits 0 (stderr: {err})");
    let generated = fs::read_to_string(pkg.join("ds.pkg")).expect("the manifest generates");
    assert!(
        generated.contains(&format!(
            "@std = {{ ver = \"{}\"",
            ds_stdlib::STD_PACKAGE_VERSION
        )),
        "the whole-package link pins the reserved dep (generated: {generated})"
    );
    assert_eq!(
        saved_hash(&out),
        format!(
            "blake3:{}",
            bundle_identity_of(&generated, &[("main.ds", member)])
        ),
        "the install frames the generated manifest"
    );
    let (ok, out, err) = ds_in(&pkg, &["run", "main.ds"]);
    assert!(ok, "the saved tree runs (stderr: {err})");
    assert_eq!(out, "both\n", "both spellings bind in the frozen package");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A member path no bundle can carry refuses the freeze: the member
/// grammar is `/`-separated printable ASCII, so a platform-legal file
/// name outside it names the offender instead of framing a bundle no
/// consumer reads back.
#[test]
fn a_member_path_outside_the_bundle_grammar_refuses_at_save() {
    let work = temp_dir("odd-path");
    let pkg = work.join("pkg");
    write_pkg(&pkg, Some(MANIFEST), &[("a.ds", MEMBER)]);
    fs::write(pkg.join("\u{e9}.ds"), MEMBER).expect("the non-ASCII member writes");

    let (ok, out, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(
        !ok,
        "the unframeable member refuses the save (stderr: {err})"
    );
    assert!(
        err.contains("\u{e9}.ds") && err.contains("outside the grammar"),
        "the refusal names the member path (stderr: {err})"
    );
    assert!(
        !out.contains("saved"),
        "a refused save installs nothing (stdout: {out})"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}
