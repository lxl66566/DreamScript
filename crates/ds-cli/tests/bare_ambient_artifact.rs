//! End-to-end pins for a bare built artifact's ambient dep row: a
//! package root that spells no `@std` import still composes the merged
//! ambient, so `ds build` records the ambient's dep row on the artifact
//! and a bare `ds run` derives its shared-dep fold's ambient component
//! from exactly that row — the component every fill (the build's own, a
//! package run's walk) writes under. The identical tree with a spelled
//! import and the `--no-ambient` build keep the same keying.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_diag::FileId;
use ds_mod::{Hash128, read as read_module};
use ds_pkg::{Manifest, Package};

mod support;

/// The fixture dep's member over the composed ambient: the ambient
/// owns `int`, so the member just uses it.
const LIB_MEMBER: &str = "pub fn through(n: int) -> int {\nn\n}\n";

/// The no-ambient fixture dep's member: the scalars are ambient
/// declarations, so the member declares its own and exports it to the
/// root (a cross-shape source composes from tags alone).
const NO_AMBIENT_LIB_MEMBER: &str =
    "pub tag int\npub fn through(n: int) -> () {\n  const seen = n\n}\n";

/// The fixture dep's manifest, dependency-free.
fn lib_manifest() -> String {
    "name = \"@liby\"\nversion = \"1.0.0\"\n".to_owned()
}

/// The root's manifest, pinning the fixture dep and declaring no `@std`.
fn root_manifest(lib: Hash128) -> String {
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@liby = {{ ver = \"1.0.0\", hash = \
         \"blake3:{lib}\" }}\n"
    )
}

/// The root without a spelled `@std` import: the composed ambient still
/// answers (`println`, `str`), the dep does the arithmetic.
const BARE_ROOT_SOURCE: &str = concat!(
    "import @liby (through)\n",
    "\n",
    "fn main() -> () {\n",
    "println(str(through(3)))\n",
    "}\n",
);

/// The identical tree with the spelled import: the same ambient row.
const STD_ROOT_SOURCE: &str = concat!(
    "import @std/io\n",
    "import @liby (through)\n",
    "\n",
    "fn main() -> () {\n",
    "println(str(through(3)))\n",
    "}\n",
);

/// The no-ambient root: nothing ambient answers, so the root imports
/// the dep's own tag beside the function it calls.
const NO_AMBIENT_ROOT_SOURCE: &str = concat!(
    "import @liby (int, through)\n",
    "\n",
    "fn main() -> () {\n",
    "through(3)\n",
    "}\n",
);

/// The bundle identity a saved package installs under: the same
/// canonical bytes `ds save` frames from the tree.
fn bundle_identity(manifest: &str, sources: &[(&str, &str)]) -> Hash128 {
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

/// The merged ambient's content identity, the hash the checked-in
/// ambient artifact serves under.
fn merged_ambient() -> Hash128 {
    Hash128::compute(ds_stdlib::AMBIENT_SOURCE.as_bytes())
}

/// A guarded temp dir per tag: a clean private cache per test, no warm
/// tier answering ahead of the write.
fn temp_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-bare-ambient-{tag}-"))
}

/// Runs the built binary against one cache directory and flattens the
/// outcome.
fn ds(cache: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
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

/// Runs the binary with the debug observable on against one cache
/// directory: the `ds dep shared cache:` lines on stderr name the
/// shared tier's lookup decisions, the proof a bare walk keyed exactly
/// what a fill wrote.
fn ds_debug(cache: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
        .env("DS_RUN_CACHE_DEBUG", "1")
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

/// Writes one `@liby` fixture beside `work` and saves it into the
/// cache's store, answering the identity the root pins it at.
fn save_lib(cache: &Path, work: &Path, member: &str) -> Hash128 {
    let lib = work.join("liby");
    fs::create_dir_all(&lib).expect("the dep dir creates");
    fs::write(lib.join("ds.pkg"), lib_manifest()).expect("the manifest writes");
    fs::write(lib.join("liby.ds"), member).expect("the member writes");
    let (ok, _, err) = ds(cache, &["save", lib.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "ds save installs the fixture dep (stderr: {err})");
    bundle_identity(&lib_manifest(), &[("liby.ds", member)])
}

/// Writes the root's package tree beside `work`, answering its entry
/// path.
fn write_root(work: &Path, manifest: &str, source: &str) -> PathBuf {
    let root = work.join("app");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(root.join("ds.pkg"), manifest).expect("the manifest writes");
    fs::write(root.join("app.ds"), source).expect("the entry writes");
    root
}

/// Builds one artifact and answers the build outcome.
fn build_artifact(cache: &Path, entry: &str, out: &Path, extra: &[&str]) -> (bool, String, String) {
    let mut args = vec![
        "build",
        entry,
        "--out",
        out.to_str().expect("temp path is UTF-8"),
    ];
    args.extend_from_slice(extra);
    ds(cache, &args)
}

/// The built artifact's dep rows, read off the written bytes.
fn artifact_deps(out: &Path) -> Vec<(String, Hash128)> {
    let bytes = fs::read(out).expect("the artifact reads");
    read_module(&bytes)
        .map(|module| {
            module
                .deps()
                .iter()
                .map(|dep| (dep.name.clone(), dep.content_hash))
                .collect()
        })
        .expect("the built artifact decodes")
}

/// A package root that spells no `@std` import builds and runs bare
/// over a clean private cache end to end: the artifact records the
/// composed ambient's dep row at the merged identity, the build's own
/// fill and the bare walk derive the same shared-dep keys, and the
/// linked demand serves warm. The second run serves the walk's stored
/// ambient beside the linked dep.
#[test]
fn a_root_without_a_std_import_builds_and_runs_bare() {
    let work = temp_dir("bare");
    let cache = temp_dir("bare-cache");
    let lib_id = save_lib(&cache, &work, LIB_MEMBER);
    let root = write_root(&work, &root_manifest(lib_id), BARE_ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    // the source run answers over the composed ambient
    let (ok, out, err) = ds(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the source run exits 0 (stderr: {err})");
    assert_eq!(out, "3\n");

    let out_path = work.join("app.dsmod");
    let (ok, _, err) = build_artifact(&cache, entry, &out_path, &[]);
    assert!(ok, "the package build exits 0 (stderr: {err})");

    // the artifact carries the ambient's dep row even though no source
    // spells the import
    let deps = artifact_deps(&out_path);
    assert_eq!(
        deps.iter()
            .find(|(name, _)| name == "@std")
            .map(|(_, hash)| *hash),
        Some(merged_ambient()),
        "the composed ambient rides the dep table at the merged identity"
    );

    // the bare run over the same cache: the fill answers the linked
    // demand, the walk's first ambient demand stores its own serve
    let artifact = out_path.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_debug(&cache, &["run", "--print-result", artifact]);
    assert!(ok, "the bare artifact run exits 0 (stderr: {err})");
    assert_eq!(out, "3\n", "the composed ambient answers in the artifact");
    assert_eq!(
        err.matches("ds dep shared cache: hit").count(),
        1,
        "the build's fill serves the linked dep: {err}"
    );
    let (ok, out, err) = ds_debug(&cache, &["run", "--print-result", artifact]);
    assert!(ok, "the second bare run exits 0 (stderr: {err})");
    assert_eq!(out, "3\n");
    assert_eq!(
        err.matches("ds dep shared cache: hit").count(),
        2,
        "the walk's stored ambient serves warm beside the linked dep: {err}"
    );
}

/// The identical tree with a spelled `import @std/io` stays green: the
/// writer records the row before the tree spells the import, and a
/// manifest
/// that declares no `@std` dep spells the row at the same merged
/// identity — one row, one reading, on both sides of the fold.
#[test]
fn the_identical_tree_with_a_spelled_std_import_stays_green() {
    let work = temp_dir("spelled");
    let cache = temp_dir("spelled-cache");
    let lib_id = save_lib(&cache, &work, LIB_MEMBER);
    let root = write_root(&work, &root_manifest(lib_id), STD_ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the source run exits 0 (stderr: {err})");
    assert_eq!(out, "3\n");

    let out_path = work.join("app.dsmod");
    let (ok, _, err) = build_artifact(&cache, entry, &out_path, &[]);
    assert!(ok, "the package build exits 0 (stderr: {err})");
    let deps = artifact_deps(&out_path);
    assert_eq!(
        deps.iter()
            .find(|(name, _)| name == "@std")
            .map(|(_, hash)| *hash),
        Some(merged_ambient()),
        "the spelled import's row names the same merged identity"
    );

    let artifact = out_path.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_debug(&cache, &["run", "--print-result", artifact]);
    assert!(ok, "the bare artifact run exits 0 (stderr: {err})");
    assert_eq!(out, "3\n");
    assert_eq!(
        err.matches("ds dep shared cache: hit").count(),
        2,
        "the spelled import's source run fills the ambient's tier beside the linked dep, so the \
         bare run serves both warm: {err}"
    );
}

/// A `--no-ambient` build keeps its keying: no ambient row rides the
/// artifact, the fills fold the absence, and the bare walk derives the
/// same absence — the linked dep serves, and no ambient demand exists.
#[test]
fn a_no_ambient_build_keys_the_shared_tier_row_free() {
    let work = temp_dir("no-ambient");
    let cache = temp_dir("no-ambient-cache");
    let lib_id = save_lib(&cache, &work, NO_AMBIENT_LIB_MEMBER);
    let root = write_root(&work, &root_manifest(lib_id), NO_AMBIENT_ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let out_path = work.join("app.dsmod");
    let (ok, _, err) = build_artifact(&cache, entry, &out_path, &["--no-ambient"]);
    assert!(ok, "the no-ambient build exits 0 (stderr: {err})");
    let deps = artifact_deps(&out_path);
    assert!(
        deps.iter().all(|(name, _)| name != "@std"),
        "a no-ambient artifact records no ambient row"
    );

    let artifact = out_path.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds_debug(&cache, &["run", artifact]);
    assert!(ok, "the no-ambient artifact runs bare (stderr: {err})");
    assert_eq!(
        err.matches("ds dep shared cache: hit").count(),
        1,
        "the walk demands the linked dep alone: {err}"
    );
}
