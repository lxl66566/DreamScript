//! End-to-end package runs through the `ds` binary: `ds save` installs
//! fixture packages into the test store, and a root whose `ds.pkg` sits
//! beside it resolves over the store, compiles against the graph, and
//! installs through the deps-first walk — the script-mode dsmod cache
//! serving the root across runs under a key that folds the graph's dep
//! identities.

use std::{
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_diag::FileId;
use ds_mod::{Dep, Hash128, Module, TargetClass, write as write_module};
use ds_pkg::{Manifest, Package, Store, member_identity};
use ds_vm::abi::{FrameLayout, SlotType};

mod support;

/// The deepest fixture package's member.
const DEEP_MEMBER: &str = "pub fn base() -> int {\n21\n}\n";

/// The middle fixture package's member: it imports the deepest package
/// and calls through, so the walk installs a two-deep chain and the
/// cross-module call lowers through the link position.
const LIB_MEMBER: &str = concat!(
    "import @deep (base)\n",
    "\n",
    "pub fn twice(n: int) -> int {\n",
    "base() + n\n",
    "}\n",
    "\n",
    "fn main() -> int {\n",
    "twice(21)\n",
    "}\n",
);

/// The fixture root's source: imports the ambient and the middle
/// package's helper member, calls the selected function, and prints its
/// answer.
const ROOT_SOURCE: &str = concat!(
    "import @std/io\n",
    "import @lib/helper (twice)\n",
    "\n",
    "fn main() -> () {\n",
    "println(\"hi\")\n",
    "println(\"${twice(21)}\")\n",
    "}\n",
);

/// The deepest package's manifest, dependency-free.
fn deep_manifest() -> String {
    "name = \"@deep\"\nversion = \"1.0.0\"\n".to_owned()
}

/// The middle package's manifest, pinning the deepest package.
fn lib_manifest(deep: Hash128) -> String {
    format!(
        "name = \"@lib\"\nversion = \"1.2.0\"\n\n[deps]\n@deep = {{ ver = \"1.0.0\", hash = \
         \"blake3:{deep}\" }}\n"
    )
}

/// The root's manifest, pinning the middle package (and optionally a
/// second, never-installed package the refusal tests name).
fn root_manifest(lib: Hash128, ghost: bool) -> String {
    let ghost = if ghost {
        format!(
            "\n@ghost = {{ ver = \"0.9.0\", hash = \"blake3:{}\" }}\n",
            Hash128::ZERO
        )
    } else {
        String::new()
    };
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n{ghost}@lib = {{ ver = \"1.2.0\", hash = \
         \"blake3:{lib}\" }}"
    )
}

/// The bundle identity a saved package installs under: the same canonical
/// bytes `ds save` frames from the tree.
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

/// Installs one fixture bundle straight into the shared test store, in
/// process, answering the identity the install records: rows a
/// consumer's link compile would refuse — the packages the save gate
/// exists to stop at the boundary — stay reachable as store rows the
/// way a pre-gate save or a registry fetch leaves one, so the
/// consumer-side refusals over them keep their coverage.
fn install_bundle(manifest: &str, sources: &[(&str, &str)]) -> Hash128 {
    let manifest = Manifest::parse(manifest, FileId::new(0)).expect("fixture manifest parses");
    let bundle = Package::new(
        &manifest,
        sources
            .iter()
            .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec())),
    )
    .expect("fixture bundle builds");
    Store::open(&test_cache())
        .install(&bundle)
        .expect("the fixture bundle installs")
}

/// Writes one package tree: the manifest plus its sources.
fn write_pkg(dir: &Path, manifest: &str, sources: &[(&str, &str)]) {
    fs::create_dir_all(dir).expect("the package dir creates");
    fs::write(dir.join("ds.pkg"), manifest).expect("the manifest writes");
    for (path, text) in sources {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().expect("the member has a parent"))
            .expect("the member dir creates");
        fs::write(file, text).expect("the member writes");
    }
}

/// A unique guarded temp dir per tag, removed at the test thread's exit.
fn temp_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-pkg-{tag}-"))
}

/// A private per-thread store: spawned runs never touch a real user
/// cache directory, and the thread's exit removes the root.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-pkg-cache-")
}

/// Runs the built binary against the shared test store and flattens the
/// outcome.
fn ds(args: &[&str]) -> (bool, String, String) {
    ds_env(&test_cache(), None, args)
}

/// `ds` answering the exit code instead of the success flag: a written
/// main's int verdict is the code its answer names, so a run that
/// drives one pins the answer's own value.
fn ds_code(args: &[&str]) -> (Option<i32>, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command
        .env("DS_CACHE", test_cache())
        .env_remove("DS_REGISTRY");
    let output = command.args(args).output().expect("the ds binary runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Runs the built binary against one cache directory and an optional
/// registry index root ($DS_REGISTRY), flattening the outcome.
fn ds_env(cache: &Path, registry: Option<&Path>, args: &[&str]) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.env("DS_CACHE", cache).env_remove("DS_REGISTRY");
    if let Some(registry) = registry {
        command.env("DS_REGISTRY", registry);
    }
    let output = command.args(args).output().expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// `ds_env` staging one `DS_TARGET` spelling: the artifact fixtures
/// declare a non-host triple and name it through the override.
fn ds_env_target(
    cache: &Path,
    registry: Option<&Path>,
    target: &str,
    args: &[&str],
) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.env("DS_CACHE", cache).env_remove("DS_REGISTRY");
    if let Some(registry) = registry {
        command.env("DS_REGISTRY", registry);
    }
    command.env("DS_TARGET", target);
    let output = command.args(args).output().expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Runs the binary with the debug observable on against one cache
/// directory: the `ds run cache:` and `ds dep cache:` lines on stderr
/// name the path every lookup took — the observable that proves a warm
/// run compiled nothing in-process, where byte-identical output alone
/// cannot (a fresh compile answers the same bytes).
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

/// Every `.dsmod` below the cache root: the run-cache artifact count
/// (the store's bundles and the `.dsi` prefix tier answer other
/// extensions).
fn run_artifacts(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "dsmod") {
                found.push(path);
            }
        }
    }
    found
}

/// The fixture packages saved into the test store, and the identity the
/// root pins the middle package at.
fn fixtures(tag: &str) -> (PathBuf, Hash128) {
    let work = temp_dir(tag);
    let deep = work.join("deep");
    write_pkg(&deep, &deep_manifest(), &[("deep.ds", DEEP_MEMBER)]);
    let lib_manifest = lib_manifest(bundle_identity(&deep_manifest(), &[(
        "deep.ds",
        DEEP_MEMBER,
    )]));
    let lib = work.join("lib");
    write_pkg(&lib, &lib_manifest, &[("helper.ds", LIB_MEMBER)]);
    for dir in [&deep, &lib] {
        let (ok, out, err) = ds(&["save", dir.to_str().expect("temp path is UTF-8")]);
        assert!(ok, "ds save {} exits 0 (stderr: {err})", dir.display());
        assert!(
            out.starts_with("saved "),
            "the install reports the identity it pinned (stdout: {out})"
        );
    }
    let lib_id = bundle_identity(&lib_manifest, &[("helper.ds", LIB_MEMBER)]);
    (work, lib_id)
}

/// The root fixture tree, beside whose entry file the manifest sits.
fn write_root(work: &Path, manifest: &str, source: &str) -> PathBuf {
    let root = work.join("root");
    write_pkg(&root, manifest, &[("app.ds", source)]);
    root
}

/// A local case label refuses a linked type registration of the same
/// label: the selection names the local shadow (the loud behavior the
/// shared type namespace gave every label before the case namespace's
/// exit), never a silent coexistence.
#[test]
fn a_local_case_label_refuses_a_linked_type_of_the_same_label() {
    let work = temp_dir("case-shadow");
    let wide = work.join("wide");
    let manifest = "name = \"@wide\"\nversion = \"1.0.0\"\n".to_owned();
    let member = concat!(
        "pub struct gadget { n: int }\n",
        "pub fn use_gadget(g: gadget) -> int {\n",
        "g.n\n",
        "}\n",
        "fn main() -> int {\n",
        "0\n",
        "}\n",
    );
    let members = [("a.ds", member)];
    write_pkg(&wide, &manifest, &members);
    let (ok, _, err) = ds(&["save", wide.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the bundle installs (stderr: {err})");
    let wide_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@wide = {{ ver = \"1.0.0\", hash = \
         \"blake3:{wide_id}\" }}\n"
    );
    let source = concat!(
        "import @wide (gadget)\n",
        "\n",
        "enum my_err { gadget, halt }\n",
        "\n",
        "fn main() -> int {\n",
        "0\n",
        "}\n",
    );
    let root = write_root(&work, &root_manifest, source);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "the local case label refuses the linked registration");
    assert!(
        err.contains("the local declaration would shadow the linked type"),
        "{err}"
    );
}

/// The happy-path pair the fixture assertions share: the run prints and
/// exits clean over the resolved graph, and the built artifact's link
/// table pins the ambient and the middle package at the identities the
/// walk validates.
#[test]
fn a_saved_dep_serves_a_package_run_and_build() {
    let (work, lib_id) = fixtures("saved");
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(ok, "the package run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n42\n", "the call crosses two linked packages");

    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds(&[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the package build exits 0 (stderr: {err})");
    let bytes = fs::read(&out_path).expect("the artifact writes");
    let module = ds_mod::read(&bytes).expect("the built artifact reads");
    assert_eq!(
        module.deps(),
        &[
            Dep {
                name: "@std".to_owned(),
                content_hash: Hash128::compute(ds_stdlib::AMBIENT_SOURCE.as_bytes()),
            },
            Dep {
                name: "@lib".to_owned(),
                content_hash: lib_id,
            },
        ],
        "the writer records the ambient and the package's transitive bundle identity"
    );
    assert_eq!(module.name(), "app");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The dep-member cache over package runs: the cold run compiles the
/// linked members in-process and writes one artifact per member beside
/// the root's own; the warm run serves the root artifact and every
/// linked member from disk — the debug markers proving the walk never
/// compiled, byte-identity alone unable to — and prints the cold run's
/// output; a repinned dep (new content in the store as a version bump,
/// new manifest pins) re-keys both artifact families, so a stale dep
/// artifact never serves the new resolution while the old pins keep
/// serving their own.
#[test]
fn a_warm_package_run_serves_the_dep_members_from_the_cache() {
    let (work, lib_id) = fixtures("depcache");
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");
    // the private cache root is the store too, so the fixtures install
    // into it ahead of the runs
    for dir in [work.join("deep"), work.join("lib")] {
        let (ok, out, err) = ds_env(&cache, None, &[
            "save",
            dir.to_str().expect("temp path is UTF-8"),
        ]);
        assert!(ok, "ds save {} exits 0 (stderr: {err})", dir.display());
        assert!(
            out.starts_with("saved "),
            "the install reports its identity: {out}"
        );
    }

    // the cold run: the root misses, both linked members miss and
    // compile in-process, and one artifact lands per compiled module —
    // the graph-keyed artifact and the shared-tier copy each dep
    // write, so the ambient and both members double
    let (ok, cold, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the cold package run succeeds (stderr: {err})");
    assert_eq!(cold, "hi\n42\n");
    assert!(err.contains("ds run cache: miss"), "the root misses: {err}");
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        2,
        "both linked members miss cold: {err}"
    );
    assert_eq!(
        run_artifacts(&cache).len(),
        6,
        "the root and both members land one artifact each, shared tier beside"
    );

    // the warm run: the root serves and both members serve from disk —
    // the dep hit markers are the walk's own lookup decisions, so
    // nothing compiled in-process — and the output is byte-identical
    let (ok, warm, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm package run succeeds (stderr: {err})");
    assert_eq!(warm, cold, "the warm run prints the cold output");
    assert!(err.contains("ds run cache: hit"), "the root serves: {err}");
    assert_eq!(
        err.matches("ds dep cache: hit").count(),
        2,
        "both linked members serve from disk: {err}"
    );
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        0,
        "no member recompiles on the warm run: {err}"
    );
    assert_eq!(
        run_artifacts(&cache).len(),
        6,
        "the warm run writes nothing"
    );

    // the repin: new dep content ships as a version bump, so both
    // graph identities move and both artifact families re-key — the
    // run over the new pins answers the new content, never the stale
    // member artifact
    let deep_two = DEEP_MEMBER.replace("21", "22");
    let deep_two_manifest = "name = \"@deep\"\nversion = \"1.1.0\"\n".to_owned();
    let deep_two_dir = work.join("deep-two");
    write_pkg(&deep_two_dir, &deep_two_manifest, &[("deep.ds", &deep_two)]);
    let lib_two_manifest = format!(
        "name = \"@lib\"\nversion = \"1.3.0\"\n\n[deps]\n@deep = {{ ver = \"1.1.0\", hash = \
         \"blake3:{}\" }}\n",
        bundle_identity(&deep_two_manifest, &[("deep.ds", &deep_two)])
    );
    let lib_two_dir = work.join("lib-two");
    write_pkg(&lib_two_dir, &lib_two_manifest, &[(
        "helper.ds",
        LIB_MEMBER,
    )]);
    for dir in [&deep_two_dir, &lib_two_dir] {
        let (ok, out, err) = ds_env(&cache, None, &[
            "save",
            dir.to_str().expect("temp path is UTF-8"),
        ]);
        assert!(ok, "ds save {} exits 0 (stderr: {err})", dir.display());
        assert!(
            out.starts_with("saved "),
            "the install reports its identity: {out}"
        );
    }
    let lib_two_id = bundle_identity(&lib_two_manifest, &[("helper.ds", LIB_MEMBER)]);
    let root_two_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.3.0\", hash = \
         \"blake3:{lib_two_id}\" }}"
    );
    fs::write(root.join("ds.pkg"), &root_two_manifest).expect("the repin writes");

    let (ok, repinned, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the repinned run succeeds (stderr: {err})");
    assert_eq!(
        repinned, "hi\n43\n",
        "the new dep content serves, never the stale"
    );
    assert!(
        err.contains("ds run cache: miss"),
        "the moved graph re-keys the root: {err}"
    );
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        2,
        "the moved identities re-key both member artifacts: {err}"
    );
    assert_eq!(
        run_artifacts(&cache).len(),
        11,
        "the repinned resolution re-keys the root, both graph dep members, and both shared \
         artifacts: the middle package's row moves with the transitive identity although its own \
         member bytes stayed"
    );

    let (ok, warm_two, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the repinned warm run succeeds (stderr: {err})");
    assert_eq!(
        warm_two, repinned,
        "the repinned warm run prints its cold output"
    );
    assert!(
        err.contains("ds run cache: hit"),
        "the repinned root serves: {err}"
    );
    assert_eq!(
        err.matches("ds dep cache: hit").count(),
        2,
        "the repinned members serve warm: {err}"
    );

    // the old pins keep their own artifacts: the original resolution
    // still serves warm over its content
    fs::write(root.join("ds.pkg"), root_manifest(lib_id, false)).expect("the revert writes");
    let (ok, reverted, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the reverted run succeeds (stderr: {err})");
    assert_eq!(
        reverted, cold,
        "the original pins still serve their content"
    );
    assert!(
        err.contains("ds run cache: hit"),
        "the original artifacts remain: {err}"
    );
    assert_eq!(
        err.matches("ds dep cache: hit").count(),
        2,
        "the original member artifacts remain: {err}"
    );
    assert_eq!(run_artifacts(&cache).len(), 11, "nothing rewrites");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The library fixture over the same resolution the app root pins: a
/// main-less member importing the middle package, one test asserting
/// through it, and the manifest pinning @lib at the app's identity.
fn write_tested_library(work: &Path, lib_id: Hash128) -> PathBuf {
    let libroot = work.join("libroot");
    let manifest = format!(
        "name = \"strkit\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.2.0\", hash = \
         \"blake3:{lib_id}\" }}\n"
    );
    let member = "import @lib/helper (twice)\n\npub fn seven() -> int {\ntwice(21)\n}\n";
    write_pkg(&libroot, &manifest, &[("lib.ds", member)]);
    let test = libroot.join("tests");
    fs::create_dir_all(&test).expect("the tests directory creates");
    fs::write(
        test.join("pass.ds"),
        "import @std/io\n\nfn main() -> () {\nif seven() != 42 \
         {\ndie(\"drifted\")\n}\nprintln(\"seven answers\")\n}\n",
    )
    .expect("the test writes");
    libroot
}

/// The run and the test session over one resolution share the dep
/// tier: a linked member compiles package-shaped under every session
/// shape, so the dep keys a package run composes are the keys a test
/// session over the same identities composes — the cold run compiles
/// and lands both linked members, the test session serves them from
/// disk and lands its own root artifact alone, and the warm run keeps
/// serving untouched.
#[test]
fn a_run_then_a_test_session_share_the_dep_members() {
    let (work, lib_id) = fixtures("runtest-share");
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");
    for dir in [work.join("deep"), work.join("lib")] {
        let (ok, out, err) = ds_env(&cache, None, &[
            "save",
            dir.to_str().expect("temp path is UTF-8"),
        ]);
        assert!(ok, "ds save {} exits 0 (stderr: {err})", dir.display());
        assert!(
            out.starts_with("saved "),
            "the install reports its identity: {out}"
        );
    }

    // the cold package run compiles the graph and lands the root, both
    // graph dep members, and the shared copies
    let (ok, cold, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the cold package run succeeds (stderr: {err})");
    assert_eq!(cold, "hi\n42\n");
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        2,
        "both linked members miss cold: {err}"
    );
    assert_eq!(run_artifacts(&cache).len(), 6, "the cold run lands six");

    // the test session over a second root pinning the same resolution:
    // the linked members serve from the run's dep artifacts, only the
    // session's own root artifact lands
    let libroot = write_tested_library(&work, lib_id);
    let test = libroot.join("tests").join("pass.ds");
    let (ok, _, err) = ds_debug(&cache, &[
        "test",
        libroot.to_str().expect("temp path is UTF-8"),
        "--run-one",
        test.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the test session passes (stderr: {err})");
    assert_eq!(
        err.matches("ds dep cache: hit").count(),
        2,
        "the test session serves the run's dep members from disk: {err}"
    );
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        0,
        "no linked member recompiles for the test session: {err}"
    );
    assert_eq!(
        run_artifacts(&cache).len(),
        7,
        "only the session's own root artifact lands: {err}"
    );

    // the warm run over the untouched tiers keeps serving
    let (ok, warm, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm run succeeds (stderr: {err})");
    assert_eq!(warm, cold, "the warm run prints the cold output");
    assert_eq!(
        err.matches("ds dep cache: hit").count(),
        2,
        "the warm run keeps serving: {err}"
    );
    assert_eq!(
        run_artifacts(&cache).len(),
        7,
        "the warm run writes nothing"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The shared tier a test session fills is the tier a bare built
/// artifact's walk consumes: the test session's dep compiles compose
/// the package reading, the same reading the walk derives off the
/// artifact's own `@std` row, so a dev loop's tests alone fill the
/// tier the artifact runs on — the store's bundles removed ahead of
/// the artifact run, so the shared tier is the only serve there is.
#[test]
fn a_test_session_fills_the_shared_tier_an_artifact_walk_consumes() {
    let (work, lib_id) = fixtures("testfill-shared");
    let app = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = app.join("app.ds");

    // the artifact builds over one cache; the test session fills a
    // second over the same bundles, so the walk's serves name the
    // test session's fill alone
    let build_cache = work.join("build-cache");
    let test_cache = work.join("test-cache");
    for cache in [&build_cache, &test_cache] {
        for dir in [work.join("deep"), work.join("lib")] {
            let (ok, out, err) = ds_env(cache, None, &[
                "save",
                dir.to_str().expect("temp path is UTF-8"),
            ]);
            assert!(ok, "ds save {} exits 0 (stderr: {err})", dir.display());
            assert!(
                out.starts_with("saved "),
                "the install reports its identity: {out}"
            );
        }
    }
    let libroot = write_tested_library(&work, lib_id);
    let test = libroot.join("tests").join("pass.ds");
    let (ok, _, err) = ds_debug(&test_cache, &[
        "test",
        libroot.to_str().expect("temp path is UTF-8"),
        "--run-one",
        test.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the test session passes (stderr: {err})");

    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds_env(&build_cache, None, &[
        "build",
        entry.to_str().expect("temp path is UTF-8"),
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the package build exits 0 (stderr: {err})");

    // the store's bundles leave the test-filled cache: the artifact
    // run serves compiled modules alone, and the tier the test session
    // filled answers every linked demand
    let pkg_dir = test_cache.join("pkg");
    for row in fs::read_dir(&pkg_dir)
        .expect("the store segment reads")
        .flatten()
    {
        if row.path().extension().is_some_and(|ext| ext == "pkg") {
            fs::remove_file(row.path()).expect("the bundle removes");
        }
    }

    let artifact = out_path.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_debug(&test_cache, &["run", "--print-result", artifact]);
    assert!(
        ok,
        "the built artifact runs over the test session's fill (stderr: {err})"
    );
    assert_eq!(out, "hi\n42\n", "the walk serves the linked graph");
    assert_eq!(
        err.matches("ds dep shared cache: hit").count(),
        3,
        "the walk serves @std, @lib, and @deep from the tier the tests filled: {err}"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A built package artifact runs through the walk on the shared
/// compiled-dep tier: the package run and the build fill the tier, and
/// the artifact's own dep table drives the same deps-first walk with
/// every linked demand served warm — the store's bundles removed ahead
/// of the artifact run, so nothing compiles and no source exists to
/// compile, the debug observable naming the serve.
#[test]
fn a_built_artifact_runs_through_the_walk_on_the_shared_dep_tier() {
    let (work, lib_id) = fixtures("barewalk");
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = test_cache();

    // the cold package run compiles the graph and fills both dep tiers
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(ok, "the package run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n42\n");

    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds(&[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the package build exits 0 (stderr: {err})");

    // the bundles leave the store: the artifact run serves compiled
    // modules alone, no bundle decodes, no source compiles
    let pkg_dir = cache.join("pkg");
    for row in fs::read_dir(&pkg_dir)
        .expect("the store segment reads")
        .flatten()
    {
        if row.path().extension().is_some_and(|ext| ext == "pkg") {
            fs::remove_file(row.path()).expect("the bundle removes");
        }
    }

    let artifact = out_path.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_debug(&cache, &["run", "--print-result", artifact]);
    assert!(ok, "the built artifact runs (stderr: {err})");
    assert_eq!(out, "hi\n42\n", "the walk serves the linked graph");
    assert_eq!(
        err.matches("ds dep shared cache: hit").count(),
        3,
        "the walk serves @std, @lib, and @deep from the shared tier: {err}"
    );
    assert!(
        !err.contains("ds dep cache: hit"),
        "the graph-keyed tier never answers a bare artifact's walk: {err}"
    );

    // the second run re-serves the same three
    let (ok, out, _) = ds_debug(&cache, &["run", "--print-result", artifact]);
    assert!(ok);
    assert_eq!(out, "hi\n42\n");
    assert_eq!(
        err.matches("ds dep shared cache: hit").count(),
        3,
        "the same three re-serve: {err}"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// An edited dep re-keys the bare artifact walk: the edit moves the
/// demanded dep's own member bytes, so the rebuilt artifact's link for
/// it re-keys and the new content serves, while the old artifact's own
/// world stays cached under its own identities and keeps running.
#[test]
fn an_edited_dep_rekeys_the_bare_artifact_walk() {
    let (work, lib_id) = fixtures("barewalk-rekey");
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(ok, "the cold run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n42\n");

    let old_artifact = work.join("old.dsmod");
    let (ok, _, err) = ds(&[
        "build",
        entry,
        "--out",
        old_artifact.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the build exits 0 (stderr: {err})");

    // the edit: @lib's own member bytes move as a version bump and the
    // root repins, so the moved bundle identity re-keys every tier the
    // walk names
    let lib_member_v2 = LIB_MEMBER.replace("base() + n", "base() + n + 1");
    let deep_id = bundle_identity(&deep_manifest(), &[("deep.ds", DEEP_MEMBER)]);
    let lib_manifest_v2 = format!(
        "name = \"@lib\"\nversion = \"1.3.0\"\n\n[deps]\n@deep = {{ ver = \"1.0.0\", hash = \
         \"blake3:{deep_id}\" }}\n"
    );
    let lib_id_v2 = bundle_identity(&lib_manifest_v2, &[("helper.ds", &lib_member_v2)]);
    let lib_dir = work.join("lib2");
    write_pkg(&lib_dir, &lib_manifest_v2, &[("helper.ds", &lib_member_v2)]);
    let (ok, _, err) = ds(&["save", lib_dir.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "ds save {} exits 0 (stderr: {err})", lib_dir.display());
    let root_v2_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.3.0\", hash = \
         \"blake3:{lib_id_v2}\" }}\n"
    );
    let root_v2 = write_root(&work, &root_v2_manifest, ROOT_SOURCE);
    let entry_v2 = root_v2.join("app.ds");
    let entry_v2 = entry_v2.to_str().expect("temp path is UTF-8");

    // the new content serves through the walk, never the stale
    let (ok, out, err) = ds(&["run", "--print-result", entry_v2]);
    assert!(ok, "the repinned run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n43\n", "the edited dep answers");

    let new_artifact = work.join("new.dsmod");
    let (ok, _, err) = ds(&[
        "build",
        entry_v2,
        "--out",
        new_artifact.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the rebuild exits 0 (stderr: {err})");

    let artifact = new_artifact.to_str().expect("temp path is UTF-8");
    let (ok, out, _) = ds(&["run", "--print-result", artifact]);
    assert!(ok, "the rebuilt artifact runs (stderr: {err})");
    assert_eq!(out, "hi\n43\n", "the rebuilt artifact pins the new content");

    // the old artifact's world remains cached under its own identities
    let old = old_artifact.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", old]);
    assert!(ok, "the old artifact keeps its own world (stderr: {err})");
    assert_eq!(out, "hi\n42\n");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A transitive-only repin keeps the bare walk's worlds apart: the
/// deepest package's content moves while the middle package's own
/// member bytes stay, so only the transitive bundle identity tells the
/// two compiles of that member apart. The shared tier holds both worlds
/// under their own keys and each artifact runs the world its own dep
/// rows pin, and an artifact run where its world was never compiled
/// refuses naming the fill instead of serving whichever world compiled
/// first.
#[test]
fn a_transitive_only_repin_keeps_the_bare_walks_worlds_apart() {
    let work = temp_dir("barewalk-transitive");
    let first = work.join("cache-first");
    let second = work.join("cache-second");
    for cache in [&first, &second] {
        fs::create_dir_all(cache).expect("the private cache creates");
    }
    // world one into both caches: the bundles the resolution reads and,
    // through the run below, the shared tier each artifact's walk reads
    let lib_id = warm_fixtures(&work, &first);
    let world_one = work.join("deep");
    let lib_one = work.join("lib");
    for cache in [&first, &second] {
        save_into(cache, &world_one);
        save_into(cache, &lib_one);
    }
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    for cache in [&first, &second] {
        let (ok, out, err) = ds_env(cache, None, &["run", "--print-result", entry]);
        assert!(ok, "the first world's run exits 0 (stderr: {err})");
        assert_eq!(out, "hi\n42\n");
    }
    let old_artifact = work.join("old.dsmod");
    let (ok, _, err) = ds_env(&first, None, &[
        "build",
        entry,
        "--out",
        old_artifact.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the first world's build exits 0 (stderr: {err})");

    // the transitive-only repin: @deep's member moves, @lib's own
    // member bytes stay, its manifest repins @deep and the root repins
    // @lib — so @lib's row moves only through its bundle identity
    let deep_two = DEEP_MEMBER.replace("21", "22");
    let deep_two_dir = work.join("deep-two");
    write_pkg(&deep_two_dir, &deep_manifest(), &[("deep.ds", &deep_two)]);
    let deep_two_id = bundle_identity(&deep_manifest(), &[("deep.ds", &deep_two)]);
    let lib_two_manifest = lib_manifest(deep_two_id);
    let lib_two_dir = work.join("lib-two");
    write_pkg(&lib_two_dir, &lib_two_manifest, &[(
        "helper.ds",
        LIB_MEMBER,
    )]);
    let lib_two_id = bundle_identity(&lib_two_manifest, &[("helper.ds", LIB_MEMBER)]);
    assert_ne!(lib_two_id, lib_id, "the repinned pin names another bundle");
    // world two lands in the first cache alone: the second cache keeps
    // world one only, the shape a bare artifact meets off its builder
    save_into(&first, &deep_two_dir);
    save_into(&first, &lib_two_dir);
    let root_two = write_root(&work, &root_manifest(lib_two_id, false), ROOT_SOURCE);
    let entry_two = root_two.join("app.ds");
    let entry_two = entry_two.to_str().expect("temp path is UTF-8");
    let new_artifact = work.join("new.dsmod");
    let (ok, _, err) = ds_env(&first, None, &[
        "build",
        entry_two,
        "--out",
        new_artifact.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the second world's build exits 0 (stderr: {err})");

    // both worlds live in the first cache: each artifact runs the world
    // its own rows pin
    let old = old_artifact.to_str().expect("temp path is UTF-8");
    let new = new_artifact.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&first, None, &["run", "--print-result", new]);
    assert!(ok, "the rebuilt artifact runs (stderr: {err})");
    assert_eq!(
        out, "hi\n43\n",
        "the rebuilt artifact answers its own transitive world"
    );
    let (ok, out, err) = ds_env(&first, None, &["run", "--print-result", old]);
    assert!(ok, "the old artifact still runs (stderr: {err})");
    assert_eq!(out, "hi\n42\n", "the old artifact keeps its own world");

    // the second cache never compiled world two: the artifact refuses
    // loudly naming the fill, and world one's artifact still runs there
    let (ok, _, err) = ds_env(&second, None, &["run", "--print-result", new]);
    assert!(!ok, "a world nothing compiled refuses");
    assert!(
        err.contains("run or build the package beside its manifest once"),
        "the refusal names the fill: {err}"
    );
    let (ok, out, err) = ds_env(&second, None, &["run", "--print-result", old]);
    assert!(ok, "the first world's artifact runs there (stderr: {err})");
    assert_eq!(out, "hi\n42\n");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A bare artifact's links judge against what serves: a drifted
/// ambient hash refuses naming both hashes, and a member hash nothing
/// compiled refuses naming the fill.
#[test]
fn a_bare_artifacts_drifted_links_refuse_loudly() {
    let work = temp_dir("barewalk-drift");

    // the drifted ambient: a dep row the toolchain's ambient cannot
    // answer, the refusal naming both hashes
    let drifted = drift_module();
    let path = work.join("drifted.dsmod");
    fs::write(&path, &drifted).expect("the drifted artifact writes");
    let (ok, _, err) = ds(&["run", path.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "a drifted ambient link refuses");
    assert!(
        err.contains("links `@std` at content hash")
            && err.contains("no compiled module serves it")
            && err.contains(&Hash128::compute(b"drifted").to_string())
            && err.contains(&ds_stdlib_hash().to_string()),
        "the refusal names the linked hash beside the toolchain's own: {err}"
    );

    // an uncached member: the miss names where a fill comes from
    let uncached = uncached_member_module();
    let path = work.join("uncached.dsmod");
    fs::write(&path, &uncached).expect("the uncached artifact writes");
    let (ok, _, err) = ds(&["run", path.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "an uncached member link refuses");
    assert!(
        err.contains("run or build the package beside its manifest once"),
        "the miss names the fill: {err}"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The merged ambient's content identity, the hash the checked-in
/// artifact serves under.
fn ds_stdlib_hash() -> Hash128 {
    Hash128::compute(ds_stdlib::AMBIENT_SOURCE.as_bytes())
}

/// One trivial module with one dep row: the walk refuses at the link
/// demand before any entry resolves.
fn drift_module() -> Vec<u8> {
    link_refusal_module("drifted", "@std", Hash128::compute(b"drifted"))
}

/// One trivial module linking a member nothing compiled.
fn uncached_member_module() -> Vec<u8> {
    link_refusal_module("uncached", "@lib", Hash128::compute(b"never compiled"))
}

/// One main that halts beside one dep row the walk must demand.
fn link_refusal_module(name: &str, dep: &str, linked: Hash128) -> Vec<u8> {
    let main = ds_mod::Function::new(
        "main",
        FrameLayout::new(vec![SlotType::I64], 0, 0).expect("valid fixture layout"),
        vec![],
        vec![
            ds_vm::abi::uop::Uop::Funcf { frame_slots: 1 },
            ds_vm::abi::uop::Uop::Halt { slot: 0 },
        ],
    )
    .expect("valid function");
    let module = Module::new(
        name,
        TargetClass::Bytecode,
        Hash128::compute(name.as_bytes()),
    )
    .with_dep(dep, linked)
    .with_function(main);
    write_module(&module)
}

/// The missing dep no provider serves: without a registry the refusal
/// names `ds save` and $DS_REGISTRY; with a registry that answered, the
/// taxonomy speaks alone.
#[test]
fn a_missing_dep_refuses_naming_the_fill() {
    let (work, lib_id) = fixtures("missing");
    let root = write_root(&work, &root_manifest(lib_id, true), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "a package run with a missing dep exits nonzero");
    assert_eq!(out, "");
    assert!(err.contains("`@ghost`"), "the refusal names the dep: {err}");
    assert!(
        err.contains("set $DS_REGISTRY to a registry index root"),
        "the refusal names the fill: {err}"
    );

    // a registry that answered carries its own taxonomy: the unknown
    // name refuses without the local-fill hint
    let cache = work.join("cache");
    let registry = write_registry(&work, lib_id);
    let (ok, out, err) = ds_env(&cache, Some(&registry), &["run", "--print-result", entry]);
    assert!(!ok, "a registry that never heard the name exits nonzero");
    assert_eq!(out, "");
    assert!(
        err.contains("`@ghost` at 0.9.0, which the provider does not serve"),
        "the registry's taxonomy refuses: {err}"
    );
    assert!(!err.contains("DS_REGISTRY"), "no local-fill hint: {err}");

    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds(&[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(!ok, "a package build with a missing dep exits nonzero");
    assert!(err.contains("`@ghost`"), "the refusal names the dep: {err}");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Writes one registry index root below `work`: a row file per name under
/// `index/`, the bundles content-addressed under `pkg/`. The rows offer
/// the saved fixture pair at the identities the manifests pin.
fn write_registry(work: &Path, lib_id: Hash128) -> PathBuf {
    let deep_manifest = deep_manifest();
    let deep_id = bundle_identity(&deep_manifest, &[("deep.ds", DEEP_MEMBER)]);
    let lib_manifest = lib_manifest(deep_id);
    let root = work.join("registry");
    for (name, version, hash, manifest, sources) in [
        (
            "@deep",
            "1.0.0",
            deep_id,
            deep_manifest.as_str(),
            &[("deep.ds", DEEP_MEMBER)] as &[(&str, &str)],
        ),
        ("@lib", "1.2.0", lib_id, lib_manifest.as_str(), &[(
            "helper.ds",
            LIB_MEMBER,
        )]),
    ] {
        let row = root.join("index").join(name);
        fs::create_dir_all(row.parent().expect("the row file has a parent"))
            .expect("the index segment creates");
        fs::write(&row, format!("{version} blake3:{hash}\n")).expect("the row writes");
        let bundle = bundle_bytes(manifest, sources);
        fs::create_dir_all(root.join("pkg")).expect("the index storage creates");
        fs::write(root.join("pkg").join(format!("{hash}.pkg")), bundle).expect("the bundle writes");
    }
    root
}

/// The canonical bundle bytes a package's identity names.
fn bundle_bytes(manifest: &str, sources: &[(&str, &str)]) -> Vec<u8> {
    let manifest = Manifest::parse(manifest, FileId::new(0)).expect("fixture manifest parses");
    Package::new(
        &manifest,
        sources
            .iter()
            .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec())),
    )
    .expect("fixture bundle builds")
    .to_bytes()
    .expect("the fixture frames")
}

/// A cold store plus a registry index: the misses fetch from the index's
/// rows, verify against them, install through the store's atomic path,
/// and the package run compiles and runs over the fetched graph.
#[test]
fn a_registry_index_fills_a_cold_store_run() {
    let work = temp_dir("registry");
    let deep_manifest = deep_manifest();
    let deep_id = bundle_identity(&deep_manifest, &[("deep.ds", DEEP_MEMBER)]);
    let lib_manifest = lib_manifest(deep_id);
    let lib_id = bundle_identity(&lib_manifest, &[("helper.ds", LIB_MEMBER)]);
    let registry = write_registry(&work, lib_id);
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let cache = work.join("cache");
    let (ok, out, err) = ds_env(&cache, Some(&registry), &["run", "--print-result", entry]);
    assert!(ok, "the registry-filled run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n42\n");
    // the fetched, verified bundles installed through the store
    for id in [deep_id, lib_id] {
        assert!(
            cache.join("pkg").join(format!("{id}.pkg")).is_file(),
            "the verified bundle installs: {id}"
        );
    }

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A registry row whose fetched bytes hash to another identity refuses
/// hard naming both hashes: the index cannot serve content its own rows
/// do not verify.
#[test]
fn a_registry_hash_mismatch_refuses_naming_both_hashes() {
    let work = temp_dir("registry-mismatch");
    let deep_manifest = deep_manifest();
    let deep_id = bundle_identity(&deep_manifest, &[("deep.ds", DEEP_MEMBER)]);
    let lib_manifest = lib_manifest(deep_id);
    let lib_id = bundle_identity(&lib_manifest, &[("helper.ds", LIB_MEMBER)]);
    // the @lib row pins the deep identity; the storage file named by it
    // holds the lib bundle's bytes, which hash to another identity
    let registry = work.join("registry");
    let row = registry.join("index").join("@lib");
    fs::create_dir_all(row.parent().expect("the row file has a parent"))
        .expect("the index segment creates");
    fs::write(&row, format!("1.2.0 blake3:{deep_id}\n")).expect("the row writes");
    fs::create_dir_all(registry.join("pkg")).expect("the index storage creates");
    fs::write(
        registry.join("pkg").join(format!("{deep_id}.pkg")),
        bundle_bytes(&lib_manifest, &[("helper.ds", LIB_MEMBER)]),
    )
    .expect("the drifted bundle writes");

    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");
    let (ok, out, err) = ds_env(&cache, Some(&registry), &["run", "--print-result", entry]);
    assert!(!ok, "the mismatched fetch exits nonzero");
    assert_eq!(out, "");
    assert!(
        err.contains(&format!("blake3:{deep_id}")),
        "the refusal names the row's pin: {err}"
    );
    assert!(
        err.contains(&format!("blake3:{lib_id}")),
        "the refusal names the fetched bytes' own hash: {err}"
    );
    // nothing installed: unverified content never reaches the store
    assert!(
        !cache.join("pkg").join(format!("{lib_id}.pkg")).exists(),
        "unverified content never installs"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// An import the manifest never declares refuses: the recorded link
/// names no package the graph resolves, and the refusal says so.
#[test]
fn an_undeclared_import_refuses() {
    let (work, lib_id) = fixtures("undeclared");
    let source = concat!(
        "import @std/io\n",
        "import @other (helper)\n",
        "\n",
        "fn main() -> int {\n",
        "7\n",
        "}\n",
    );
    let root = write_root(&work, &root_manifest(lib_id, false), source);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "an undeclared import exits nonzero");
    assert_eq!(out, "");
    assert!(
        err.contains("`@other` names no member of the linked package"),
        "the refusal names the link: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A package whose bundle carries more than one source member composes
/// one module under its link name: each member file joins one
/// compile unit, an import's member segment selects the member file's
/// grain, and the root calls functions from two members through one
/// link. The built artifact pins the package at the composed identity —
/// the ascending-path fold, not any single member's hash.
#[test]
fn a_multi_member_package_composes_one_module() {
    let (work, _lib_id) = fixtures("multi");
    let wide = work.join("wide");
    let manifest = "name = \"@wide\"\nversion = \"1.0.0\"\n".to_owned();
    let a_member = "pub fn a() -> int {\n1\n}\n";
    let b_member = "pub fn triple(n: int) -> int {\n3 * n\n}\n";
    let members = [("a.ds", a_member), ("b.ds", b_member)];
    write_pkg(&wide, &manifest, &members);
    let (ok, _, err) = ds(&["save", wide.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the multi-member bundle installs (stderr: {err})");
    let wide_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@wide = {{ ver = \"1.0.0\", hash = \
         \"blake3:{wide_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @wide/a (a)\n",
            "import @wide/b (triple)\n",
            "\n",
            "fn main() -> int {\n",
            "a() + triple(4)\n",
            "}\n",
        ),
    );
    // the members' composed fold, kept as the negative against the row's
    // identity: the writer records the dep's transitive bundle hash
    let folded = {
        let mut buffer = Vec::new();
        for (path, text) in members {
            buffer.extend_from_slice(&(path.len() as u64).to_le_bytes());
            buffer.extend_from_slice(path.as_bytes());
            buffer.extend_from_slice(&(text.len() as u64).to_le_bytes());
            buffer.extend_from_slice(text.as_bytes());
        }
        Hash128::compute(&buffer)
    };
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(13), "the run answers its verdict: {err}");
    assert_eq!(out, "13\n");

    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds(&[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the package build exits 0 (stderr: {err})");
    let bytes = fs::read(&out_path).expect("the artifact writes");
    let module = ds_mod::read(&bytes).expect("the built artifact reads");
    assert_eq!(
        module.deps(),
        &[
            Dep {
                name: "@wide".to_owned(),
                content_hash: wide_id,
            },
            Dep {
                name: "@std".to_owned(),
                content_hash: ds_stdlib_hash(),
            },
        ],
        "the writer records the dep's transitive bundle identity beside the composed ambient's row"
    );
    assert_ne!(folded, wide_id, "the member fold is not the row's identity");
    assert_ne!(
        folded,
        Hash128::compute(a_member.as_bytes()),
        "the fold is not a single member's hash"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Runs the binary with both script-mode cache-debug observables on:
/// the `ds run cache:` and `ds prefix cache:` lines on stderr name
/// which tier each lookup took, the observable byte-identical output
/// cannot prove.
fn ds_caches_debug(cache: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ds"))
        .env("DS_CACHE", cache)
        .env("DS_RUN_CACHE_DEBUG", "1")
        .env("DS_PREFIX_CACHE_DEBUG", "1")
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

/// A multi-member package root composes one namespace at the root:
/// `ds run` and `ds build` compile the entry member and every
/// sibling below the root into one module — the same member walk a
/// dep-side compile rides — so the root that resolves when it is a dep
/// resolves when it runs. Both script-mode caches key on the composed
/// member fold, so a sibling edit is another key (the warm legs prove
/// both tiers re-serve) and the built artifact's header carries the
/// composed identity, exactly a dep-side dsmod's. A broken sibling
/// refuses under the sibling's own member path, the member grammar's
/// diagnostic spelling.
#[test]
fn a_multi_member_root_composes_and_rekeys_on_sibling_edits() {
    let work = temp_dir("multi-root");
    let root = work.join("root");
    let manifest = "name = \"app\"\nversion = \"0.1.0\"\n".to_owned();
    let entry_source = "fn main() -> () {\nprintln(\"${twice(3)}\")\n}\n";
    let helper = "pub fn twice(n: int) -> int {\n2 * n\n}\n";
    let members = [("app.ds", entry_source), ("helper.ds", helper)];
    write_pkg(&root, &manifest, &members);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");

    // the cold run: both tiers miss and the compose answers
    let (ok, out, err) = ds_caches_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the multi-member root run exits 0 (stderr: {err})");
    assert_eq!(out, "6\n", "the sibling member binds inside the root");
    assert!(err.contains("ds run cache: miss"), "the root misses: {err}");
    assert!(
        err.contains("ds prefix cache: miss"),
        "the prefix misses: {err}"
    );

    // the warm run: the run artifact serves, byte-identical output (a
    // run-cache hit installs without the front end, so the prefix tier's
    // own observable rides the build leg below)
    let (ok, out, err) = ds_caches_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm multi-member root run exits 0 (stderr: {err})");
    assert_eq!(out, "6\n", "the warm run prints the cold output");
    assert!(err.contains("ds run cache: hit"), "the root serves: {err}");

    // the build leg carries the prefix tier's observable: a build always
    // compiles, so the stored prefix's hit line proves the same member
    // set's `.dsi` serves; the artifact is one module over both members,
    // its header the composed fold, exactly a dep-side dsmod's
    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds_caches_debug(&cache, &[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the multi-member root build exits 0 (stderr: {err})");
    assert!(
        err.contains("ds prefix cache: hit"),
        "the stored prefix serves the same member set: {err}"
    );
    let bytes = fs::read(&out_path).expect("the artifact writes");
    let module = ds_mod::read(&bytes).expect("the built artifact reads");
    assert_eq!(module.name(), "app");
    let folded = {
        let mut buffer = Vec::new();
        for (path, text) in members {
            buffer.extend_from_slice(&(path.len() as u64).to_le_bytes());
            buffer.extend_from_slice(path.as_bytes());
            buffer.extend_from_slice(&(text.len() as u64).to_le_bytes());
            buffer.extend_from_slice(text.as_bytes());
        }
        Hash128::compute(&buffer)
    };
    assert_eq!(
        module.source_hash(),
        folded,
        "the artifact's header carries the composed member identity"
    );
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the built artifact runs (stderr: {err})");
    assert_eq!(out, "6\n");

    // the sibling edit: the composed fold moves, so both tiers re-key
    // and the run answers the new member set, never a warm artifact of
    // the old one
    fs::write(
        root.join("helper.ds"),
        "pub fn twice(n: int) -> int {\n3 * n\n}\n",
    )
    .expect("the sibling edit writes");
    let (ok, out, err) = ds_caches_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the sibling-edited run exits 0 (stderr: {err})");
    assert_eq!(out, "9\n", "the new member set serves");
    assert!(
        err.contains("ds run cache: miss"),
        "the sibling edit re-keys: {err}"
    );
    assert!(
        err.contains("ds prefix cache: miss"),
        "the sibling edit re-keys the prefix tier: {err}"
    );
    let (ok, out, err) = ds_caches_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the re-keyed warm run exits 0 (stderr: {err})");
    assert_eq!(out, "9\n");
    assert!(
        err.contains("ds run cache: hit"),
        "the new key serves warm: {err}"
    );
    let (ok, _, err) = ds_caches_debug(&cache, &[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the sibling-edited build exits 0 (stderr: {err})");
    assert!(
        err.contains("ds prefix cache: hit"),
        "the new member set's prefix serves warm: {err}"
    );

    // a broken sibling refuses under its own member path: the sibling
    // joined the compile, so its diagnostic names it
    fs::write(root.join("helper.ds"), "fn broken {\n").expect("the broken sibling writes");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "a broken sibling member refuses the run");
    assert_eq!(out, "");
    assert!(
        err.contains("--> helper.ds:"),
        "the diagnostic names the sibling: {err}"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A three-member root binds a cross-member impl: the struct lives in
/// one member, its trait impl in a second, and the entry calls through
/// the trait's dispatch from the third — one namespace, the members
/// composing exactly as `ds check` over the same three files checks.
#[test]
fn a_three_member_root_binds_a_cross_member_impl() {
    let work = temp_dir("three-root");
    let root = work.join("root");
    let manifest = "name = \"app\"\nversion = \"0.1.0\"\n".to_owned();
    write_pkg(&root, &manifest, &[
        ("cellrow.ds", "pub struct cellrow {\n  n: int,\n}\n"),
        (
            "impls.ds",
            "impl show for cellrow {\n  fn show(self) -> string {\n    \"cellrow ${self.n}\"\n  \
             }\n}\n",
        ),
        (
            "app.ds",
            concat!(
                "import @std/io\n",
                "\n",
                "fn main() -> int {\n",
                "  const c = cellrow { n: 3 }\n",
                "  println(\"${c.show()}\")\n",
                "  c.show().len()\n",
                "}\n",
            ),
        ),
    ]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(9), "the run answers its verdict: {err}");
    assert_eq!(out, "cellrow 3\n9\n", "the cross-member impl dispatches");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A whole-package import and a module alias bind: `import @wide`
/// selects from every member's exports, and `as` binds a reference the
/// dotted call sites resolve through the linked member surface.
#[test]
fn a_whole_package_import_and_an_alias_bind() {
    let (work, _lib_id) = fixtures("alias");
    let wide = work.join("wide");
    let manifest = "name = \"@wide\"\nversion = \"1.0.0\"\n".to_owned();
    let a_member = "pub fn a() -> int {\n1\n}\n";
    let b_member = "pub fn triple(n: int) -> int {\n3 * n\n}\n";
    let members = [("a.ds", a_member), ("b.ds", b_member)];
    write_pkg(&wide, &manifest, &members);
    let (ok, _, err) = ds(&["save", wide.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the bundle installs (stderr: {err})");
    let wide_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@wide = {{ ver = \"1.0.0\", hash = \
         \"blake3:{wide_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @wide as w\n",
            "\n",
            "fn main() -> int {\n",
            "w.a() + w.triple(5)\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(16), "the run answers its verdict: {err}");
    assert_eq!(out, "16\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The import selection tiers refuse at the use they fail: a
/// private name, an unexported name, a duplicate binding, and a member
/// segment naming no member file each exit nonzero with their own
/// diagnostic wording. A linked generic fn left the refusal tiers: the
/// import binds when the linked module carries a template row serving
/// its body (the replay tests pin the binding), leaving the no-row
/// refusal to the served-ambient tiers.
#[test]
fn the_import_tiers_refuse() {
    let (work, _lib_id) = fixtures("tiers");
    // a name the sibling tests never install: the store row is shared
    // per run, so two fixtures of one name race their saves against
    // each other's resolutions
    let pkg = work.join("tiers");
    let manifest = "name = \"@tiers\"\nversion = \"1.0.0\"\n".to_owned();
    let member = concat!(
        "pub fn a() -> int {\n",
        "1\n",
        "}\n",
        "\n",
        "fn hidden() -> int {\n",
        "2\n",
        "}\n",
        "\n",
        "pub fn gen[t: show](v: t) -> int {\n",
        "3\n",
        "}\n",
    );
    let members = [("a.ds", member)];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the bundle installs (stderr: {err})");
    let pkg_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@tiers = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    for (tag, source, refused) in [
        (
            "private",
            "import @tiers/a (hidden)\n\nfn main() -> int {\n7\n}\n",
            "is `pub(pkg)` or private in its package",
        ),
        (
            "missing",
            "import @tiers/a (nope)\n\nfn main() -> int {\n7\n}\n",
            "names no definition the imported member exports",
        ),
        (
            "duplicate",
            "import @tiers/a (a)\nimport @tiers/a (a)\n\nfn main() -> int {\n7\n}\n",
            "two imports bind the name `a` into this file",
        ),
        (
            "member",
            "import @tiers/nope (a)\n\nfn main() -> int {\n7\n}\n",
            "names no member of the linked package",
        ),
    ] {
        let root = write_root(&work, &root_manifest, source);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8");
        let (ok, out, err) = ds(&["run", "--print-result", entry]);
        assert!(!ok, "the {tag} selection refuses");
        assert_eq!(out, "");
        assert!(
            err.contains(refused),
            "the {tag} refusal names its tier (stderr: {err})"
        );
        fs::remove_dir_all(&root).expect("the temp tree removes");
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The fixture package whose surface carries every literal fact shape
/// beside the refused ones, installed once for the const tests.
fn facts_fixtures(tag: &str) -> (PathBuf, String) {
    let (work, _lib_id) = fixtures(tag);
    let pkg = work.join("facts");
    let manifest = "name = \"@facts\"
version = \"1.0.0\"
"
    .to_owned();
    let member = concat!(
        "pub const limit = 100
",
        "pub const step = -3
",
        "pub const greeting = \"hi\"
",
        "pub const ratio = 0.5
",
        "pub const ready = true
",
        "pub const initial = 'd'
",
        "pub const code = b'x'
",
        "const tucked = 5
",
        "pub const computed = 6 * 7
",
        "pub const shout = \"dr\".concat(\"eam\")
",
        "pub var counter = 0
",
        "pub tag point
",
        "pub fn bump(n: int) -> int {
",
        "  n + 1
",
        "}
",
    );
    let members = [("facts.ds", member)];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the facts fixture installs (stderr: {err})");
    let pkg_id = bundle_identity(&manifest, &members).to_string();
    (work, pkg_id)
}

/// A linked package's plain-literal and computed consts bind and run:
/// the value is the per-target link fact — a plain initializer's
/// literal, a computed initializer's dep-side evaluation answer — so
/// every root use embeds it exactly as the literal a user would have
/// written, over every scalar shape (int with a negation, string,
/// float, bool, char, byte) and the computed int and string beside
/// them.
#[test]
fn linked_const_facts_bind_and_run() {
    let (work, pkg_id) = facts_fixtures("consts");
    let root_manifest = format!(
        "name = \"app\"
version = \"0.1.0\"

[deps]
@facts = {{ ver = \"1.0.0\", hash =          \"blake3:{pkg_id}\" }}
"
    );
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io
",
            "import @facts (limit, step, greeting, ratio, ready, initial, code, computed, shout)
",
            "
",
            "fn main() -> int {
",
            "  println(greeting)
",
            "  println([\"a\", \"b\"].join(initial))
",
            "  println(\"ratio = ${ratio}\")
",
            "  println(\"computed = ${computed} shout = ${shout}\")
",
            "  limit + step + computed + (if ready { 1 } else { 0 }) + bytes_of([code, \
             code]).len()
",
            "}
",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(142), "the run answers its verdict: {err}");
    assert_eq!(
        out,
        "hi
adb
ratio = 0.5
computed = 42 shout = dream
142
"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked package's alias-qualified const reads in value position:
/// the qualified spelling binds through the same value fact the
/// selection embeds — plain and computed alike, over every scalar shape
/// and the nested contexts (an argument, a list element, an
/// interpolation hole, an `if` condition) — so the run answers exactly
/// what the selection's does.
#[test]
fn linked_const_alias_value_reads_bind_and_run() {
    let (work, pkg_id) = facts_fixtures("alias-value");
    let root_manifest = format!(
        "name = \"app\"
version = \"0.1.0\"

[deps]
@facts = {{ ver = \"1.0.0\", hash = \"blake3:{pkg_id}\" }}
"
    );
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io
",
            "import @facts as w
",
            "
",
            "fn main() -> int {
",
            "  println(w.greeting)
",
            "  println([\"a\", \"b\"].join(w.initial))
",
            "  println(\"ratio = ${w.ratio}\")
",
            "  println(\"computed = ${w.computed} shout = ${w.shout}\")
",
            "  w.limit + w.step + w.computed + (if w.ready { 1 } else { 0 }) + bytes_of([w.code, \
             w.code]).len()
",
            "}
",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(142), "the run answers its verdict: {err}");
    assert_eq!(
        out,
        "hi
adb
ratio = 0.5
computed = 42 shout = dream
142
"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The const shapes with no value fact keep their refusals at the same
/// walk: a mutable binding and the alias-qualified spellings — the
/// const's call form, a private const, a missing name, a function
/// value, and a type name in value position.
#[test]
fn the_non_literal_const_tiers_refuse() {
    let (work, pkg_id) = facts_fixtures("tiers2");
    let root_manifest = format!(
        "name = \"app\"
version = \"0.1.0\"

[deps]
@facts = {{ ver = \"1.0.0\", hash =          \"blake3:{pkg_id}\" }}
"
    );
    for (tag, source, refused) in [
        (
            "mutable",
            concat!(
                "import @facts (counter)
",
                "
",
                "fn main() -> int {
",
                "7
",
                "}
",
            ),
            "its value is no const fact",
        ),
        (
            "alias-const",
            concat!(
                "import @facts as w
",
                "
",
                "fn main() -> int {
",
                "  w.limit()
",
                "}
",
            ),
            "serves callables at call sites",
        ),
        (
            "alias-private",
            concat!(
                "import @facts as w
",
                "
",
                "fn main() -> int {
",
                "  w.tucked
",
                "}
",
            ),
            "is `pub(pkg)` or private in its package",
        ),
        (
            "alias-missing",
            concat!(
                "import @facts as w
",
                "
",
                "fn main() -> int {
",
                "  w.nope
",
                "}
",
            ),
            "names no definition the module `w` exports",
        ),
        (
            "alias-fn",
            concat!(
                "import @facts as w
",
                "
",
                "fn main() -> int {
",
                "  w.bump
",
                "}
",
            ),
            "serves through the alias at its call sites alone",
        ),
        (
            "alias-type",
            concat!(
                "import @facts as w
",
                "
",
                "fn main() -> int {
",
                "  w.point
",
                "}
",
            ),
            "a linked type is a type-namespace name",
        ),
    ] {
        let root = write_root(&work, &root_manifest, source);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8");
        let (ok, out, err) = ds(&["run", "--print-result", entry]);
        assert!(!ok, "the {tag} selection refuses");
        assert_eq!(out, "");
        assert!(
            err.contains(refused),
            "the {tag} refusal names its tier (stderr: {err})"
        );
        fs::remove_dir_all(&root).expect("the temp tree removes");
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Installs one single-member fixture package under `@probe` and
/// answers its bundle identity: the dep-side const evaluation's
/// refusal tests' producer, its member the caller's own text. The
/// member's exported const refuses the compile, so the bundle installs
/// straight into the store — the row the gate keeps the save path from
/// writing lands the way a registry fetch would leave it.
fn probe_fixtures(tag: &str, member: &str) -> (PathBuf, String) {
    let work = temp_dir(tag);
    let manifest = "name = \"@probe\"\nversion = \"1.0.0\"\n";
    let members = [("probe.ds", member)];
    let pkg_id = install_bundle(manifest, &members).to_string();
    (work, pkg_id)
}

/// One probe fixture's consumer root: a manifest depending on `@probe`
/// and a main importing `safe` alone — the refusals under test fire on
/// the producer's own compile, whatever the consumer selects.
fn probe_root(work: &Path, pkg_id: &str) -> PathBuf {
    let root_manifest = format!(
        "name = \"app\"
version = \"0.1.0\"

[deps]
@probe = {{ ver = \"1.0.0\", hash = \"blake3:{pkg_id}\" }}
"
    );
    write_root(
        work,
        &root_manifest,
        concat!(
            "import @probe (safe)
",
            "
",
            "fn main() -> int {
",
            "  safe()
",
            "}
",
        ),
    )
}

/// A linked package's exported const whose initializer traps refuses
/// the producer's own artifact build: the dep-side evaluation runs
/// on the producer's compile, and a trapping initializer means the
/// value a dependent would read does not exist — the refusal names the
/// const and its initializer with the const's own code, never a silent
/// drop or a consumer-side mystery.
#[test]
fn a_trapping_exported_const_refuses_the_producer_build() {
    let (work, pkg_id) = probe_fixtures(
        "const-trap",
        concat!(
            "pub const bad = 1 / 0
",
            "
",
            "pub fn safe() -> int {
",
            "  1
",
            "}
",
        ),
    );
    let root = probe_root(&work, &pkg_id);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "the trapping const refuses the producer build");
    assert_eq!(out, "");
    assert!(
        err.contains("DS2043") && err.contains("pub const bad") && err.contains("trapped"),
        "the refusal names the const and the trap (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked package's exported const whose initializer touches the
/// world surface refuses at the same producer-side build: the
/// evaluation fence admits only pure and trap-only reaches, so a world
/// call inside an initializer is a compile error naming the capability.
#[test]
fn a_world_reaching_exported_const_refuses_the_producer_build() {
    let (work, pkg_id) = probe_fixtures(
        "const-world",
        concat!(
            "import @std/io
",
            "
",
            "pub fn safe() -> int {
",
            "  1
",
            "}
",
            "
",
            "pub const noise = { println(\"side\")
",
            "5 }
",
        ),
    );
    let root = probe_root(&work, &pkg_id);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "the world-reaching const refuses the producer build");
    assert_eq!(out, "");
    assert!(
        err.contains("DS2043") && err.contains("world surface") && err.contains("pub const noise"),
        "the refusal names the const and the capability (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The fixture package whose surface carries a fact-carrying struct over
/// every word kind beside the refused type shapes, installed once for
/// the type-fact tests.
fn shapes_fixtures(tag: &str) -> (PathBuf, String) {
    let work = temp_dir(tag);
    let pkg = work.join("shapes");
    let manifest = "name = \"@shapes\"
version = \"1.0.0\"
"
    .to_owned();
    let member = concat!(
        "pub struct cellrow {\n",
        "  n: int,\n",
        "  label: string,\n",
        "  tags: list[string],\n",
        "  ratio: float,\n",
        "  on: bool,\n",
        "  initial: char,\n",
        "  code: byte,\n",
        "}\n",
        "pub struct pair {\n",
        "  a: int,\n",
        "  b: int,\n",
        "}\n",
        "pub fn make(n: int) -> cellrow {\n",
        "  cellrow { n: n, label: \"made\", tags: [\"a\", \"b\"], ratio: 0.5, on: true, initial: \
         'm', code: b'm' }\n",
        "}\n",
        "pub fn area(c: cellrow) -> int {\n",
        "  c.n * 2\n",
        "}\n",
        "pub fn opt(n: int) -> cellrow? {\n",
        "  if n > 0 {\n",
        "    cellrow { n: n, label: \"o\", tags: [], ratio: 0.5, on: true, initial: 'o', code: \
         b'o' }\n",
        "  } else {\n",
        "    none\n",
        "  }\n",
        "}\n",
        "pub fn total(p: pair) -> int {\n",
        "  p.a + p.b\n",
        "}\n",
        "pub enum shade {\n",
        "  red,\n",
        "  green,\n",
        "  blue { n: int, label: string },\n",
        "}\n",
        "pub fn pick(n: int) -> shade {\n",
        "  if n < 0 {\n",
        "    red\n",
        "  } else {\n",
        "    if n == 0 {\n",
        "      green\n",
        "    } else {\n",
        "      blue(n, \"b\")\n",
        "    }\n",
        "  }\n",
        "}\n",
        "pub fn score(s: shade) -> int {\n",
        "  match s {\n",
        "    red => 0,\n",
        "    green => 1,\n",
        "    blue(n, _) => n,\n",
        "  }\n",
        "}\n",
        "pub tag ping\n",
        "pub tag pong\n",
        "pub fn rally(n: int) -> ping | pong {\n",
        "  if n > 0 {\n",
        "    ping\n",
        "  } else {\n",
        "    pong\n",
        "  }\n",
        "}\n",
        "pub fn point(p: ping | pong) -> int {\n",
        "  match p {\n",
        "    ping => 1,\n",
        "    pong => 2,\n",
        "  }\n",
        "}\n",
        "pub enum trip {\n",
        "  one(int, int),\n",
        "}\n",
        "pub fn trip_first(t: trip) -> int {\n",
        "  match t {\n",
        "    one(a, _) => a,\n",
        "  }\n",
        "}\n",
        "pub fn trip_make(a: int, b: int) -> trip {\n",
        "  one(a, b)\n",
        "}\n",
        "pub fn drain(g: guard) -> int {\n",
        "  g.n\n",
        "}\n",
        "pub struct owned: ~Copyable {\n",
        "  n: int,\n",
        "  deinit { }\n",
        "}\n",
        "pub enum hollow {\n",
        "}\n",
        "pub enum mixed[t] {\n",
        "  just { v: t },\n",
        "}\n",
        "pub struct slot[t] {\n",
        "  v: t,\n",
        "}\n",
        "pub struct guard: ~Copyable {\n",
        "  n: int,\n",
        "}\n",
        "pub struct nested {\n",
        "  c: cellrow,\n",
        "}\n",
        "pub struct spread {\n",
        "  xs: list[int]?,\n",
        "  grid: list[list[byte]],\n",
        "  table: map[string, int],\n",
        "}\n",
        "pub fn sparse(n: int) -> spread {\n",
        "  var table = map[string, int]()\n",
        "  table.set(\"k\", 7)\n",
        "  if n > 0 {\n",
        "    spread { xs: [n], grid: [[b'a'], [b'b']], table: table }\n",
        "  } else {\n",
        "    spread { xs: none, grid: [], table: table }\n",
        "  }\n",
        "}\n",
        "pub fn weigh(s: spread) -> int {\n",
        "  const head = match s.xs {\n",
        "    none => 0,\n",
        "    only => only.len(),\n",
        "  }\n",
        "  const keyed = match s.table.get(\"k\") {\n",
        "    none => 0,\n",
        "    v => v,\n",
        "  }\n",
        "  head + s.grid.len() + keyed\n",
        "}\n",
        "pub struct fleet {\n",
        "  head: cellrow,\n",
        "  tail: list[cellrow],\n",
        "  pick: cellrow?,\n",
        "  index: map[string, cellrow],\n",
        "  tint: shade,\n",
        "}\n",
        "pub fn fleet_of(n: int) -> fleet {\n",
        "  var index = map[string, cellrow]()\n",
        "  index.set(\"k\", cellrow { n: n, label: \"i\", tags: [], ratio: 0.5, on: true, \
         initial: 'i', code: b'i' })\n",
        "  fleet { head: make(n), tail: [make(1)], pick: opt(n), index: index, tint: pick(n + 1) \
         }\n",
        "}\n",
        "pub fn fleet_weight(f: fleet) -> int {\n",
        "  const picked = match f.pick {\n",
        "    none => 0,\n",
        "    other => other.n,\n",
        "  }\n",
        "  const keyed = match f.index.get(\"k\") {\n",
        "    none => 0,\n",
        "    v => v.n,\n",
        "  }\n",
        "  area(f.head) + f.tail.len() + picked + keyed + score(f.tint)\n",
        "}\n",
        "pub type words = list[string]\n",
        "pub type chain = words\n",
        "pub type wide[k] = map[k, int]\n",
        "pub type either = int | string\n",
        "pub type cells = list[cellrow]\n",
        "pub struct partisan {\n",
        "  pick: red | green,\n",
        "}\n",
        "pub fn mk_partisan(n: int) -> partisan {\n",
        "  if n > 0 {\n",
        "    partisan { pick: green }\n",
        "  } else {\n",
        "    partisan { pick: red }\n",
        "  }\n",
        "}\n",
        "pub fn tally(p: partisan) -> int {\n",
        "  match p.pick {\n",
        "    red => 5,\n",
        "    green => 6,\n",
        "  }\n",
        "}\n",
        "pub fn head_of(xs: cells) -> int {\n",
        "  const first = xs.get(0)\n",
        "  match first {\n",
        "    none => 0,\n",
        "    c => c.n,\n",
        "  }\n",
        "}\n",
        "pub trait shapey {\n",
        "  fn size(self) -> int\n",
        "}\n",
        "impl shapey for pair {\n",
        "  fn size(self) -> int {\n",
        "    self.a + self.b\n",
        "  }\n",
        "}\n",
        "impl shapey for cellrow {\n",
        "  fn size(self) -> int {\n",
        "    self.n\n",
        "  }\n",
        "}\n",
        "pub trait defaulted {\n",
        "  fn answer(self) -> int {\n",
        "    7\n",
        "  }\n",
        "}\n",
        "impl defaulted for int {\n",
        "}\n",
        "impl defaulted for string {\n",
        "  fn answer(self) -> int {\n",
        "    5\n",
        "  }\n",
        "}\n",
    );
    let members = [("shapes.ds", member)];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the shapes fixture installs (stderr: {err})");
    let pkg_id = bundle_identity(&manifest, &members).to_string();
    (work, pkg_id)
}

/// The root manifest pinning the shapes fixture.
fn shapes_root_manifest(pkg_id: &str) -> String {
    format!(
        "name = \"app\"
version = \"0.1.0\"

[deps]
@shapes = {{ ver = \"1.0.0\", hash =          \"blake3:{pkg_id}\" }}
"
    )
}

/// A linked flat struct binds through its structural fact: the
/// word layout is the per-target fact, so the link walk registers a
/// struct def the file's type positions reach, the consumer constructs,
/// reads, and narrows over it exactly like a local declaration, and a
/// linked fn's signature mentioning the type checks against the minted
/// shape — values crossing both ways over the same words.
#[test]
fn linked_struct_facts_bind_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (cellrow, make, area)\n",
            "\n",
            "fn widen(n: int) -> cellrow? {\n",
            "  if n > 0 {\n",
            "    cellrow { n: n, label: \"wide\", tags: [], ratio: 1.5, on: false, initial: 'w', \
             code: b'w' }\n",
            "  } else {\n",
            "    none\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const c = cellrow { n: 3, label: \"x\", tags: [\"a\"], ratio: 0.5, on: true, \
             initial: 'd', code: b'x' }\n",
            "  const made = make(10)\n",
            "  var total = c.n + area(c) + made.n + made.tags.len() + area(make(4))\n",
            // the linked struct's `tags: list[string]` field crosses the
            // packages: the structural `==` chain compares it through the
            // list content compare, the linked-type facts minting exactly
            // this collection field
            "  const twin = cellrow { n: 3, label: \"x\", tags: [\"a\"], ratio: 0.5, on: true, \
             initial: 'd', code: b'x' }\n",
            "  const other = cellrow { n: 3, label: \"x\", tags: [\"b\"], ratio: 0.5, on: true, \
             initial: 'd', code: b'x' }\n",
            "  if c == twin { total = total + 1 }\n",
            "  if c == other { println(\"bad\") } else { total = total + 1 }\n",
            "  if made == make(10) { total = total + 1 }\n",
            "  const maybe = widen(2)\n",
            "  if maybe is cellrow {\n",
            "    total = total + maybe.n\n",
            "  }\n",
            "  const back = match widen(-1) {\n",
            "    none => 0,\n",
            "    other => other.n,\n",
            "  }\n",
            "  println(\"${total + back}\")\n",
            "  total + back\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(34), "the run answers its verdict: {err}");
    // 3 + 6 + 10 + 2 + 8 = 29 through the linked and local spellings, the
    // narrowed arm adding widen(2).n = 2, the match arm adding 0, and the
    // linked `==` chain adding 3 (the equal twin, the differing tags
    // answered unequal, the anonymous make(10) operand); the run echoes
    // the entry's return after the println
    assert_eq!(out, "34\n34\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked struct whose fields ride the word vocabulary's own closure
/// binds and runs across the boundary: an optional over a list, a
/// nested list, and a map over scalars all mint exactly the local
/// spelling's declaration products, so the consumer constructs each
/// field (the optional's `none` side included), reads them through the
/// collection faces, and moves whole values into the linked module's
/// own functions — the map field crossing both directions with no
/// e2e before it.
#[test]
fn linked_container_word_fields_bind_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes-spread");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (spread, sparse, weigh)\n",
            "\n",
            "fn main() -> int {\n",
            "  const s = spread { xs: [3], grid: [[b'x'], [b'y']], table: map[string, int]() }\n",
            "  const made = sparse(2)\n",
            "  var total = weigh(s) + weigh(made)\n",
            "  const own = spread { xs: none, grid: [], table: map[string, int]() }\n",
            "  total = total + weigh(own)\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(13), "the run answers its verdict: {err}");
    // weigh(s) = len([3]) + len(grid) + miss = 1 + 2 + 0 = 3; the sparse
    // twin adds 1 + 2 + 7 = 10 over its filled table; the empty own adds
    // 0 — 13 in all, the run echoing the entry's return after the println
    assert_eq!(out, "13\n13\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked struct whose fields name another linked declared type of
/// the same member binds and runs across the boundary: the Named
/// word — a direct nested field, a `list[cellrow]`, a `cellrow?`, a
/// `map[string, cellrow]`, and a field naming the member's enum — resolves
/// onto the consumer's own mint for that same declaration, so the
/// consumer constructs every field (the nested literal, a list literal
/// of linked calls, the optional's absent side, the empty map), reads
/// the nested fields back, and moves whole values into the linked
/// module's own functions.
#[test]
fn linked_named_type_fields_bind_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes-fleet");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (cellrow, make, fleet, fleet_of, fleet_weight, green)\n",
            "\n",
            "fn main() -> int {\n",
            "  const made = fleet_of(3)\n",
            "  var total = fleet_weight(made)\n",
            "  const own = fleet {\n",
            "    head: cellrow { n: 5, label: \"x\", tags: [], ratio: 0.5, on: true, initial: \
             'd', code: b'x' },\n",
            "    tail: [make(1), make(2)],\n",
            "    pick: none,\n",
            "    index: map[string, cellrow](),\n",
            "    tint: green,\n",
            "  }\n",
            "  total = total + fleet_weight(own)\n",
            "  const picked = match own.pick {\n",
            "    none => 0,\n",
            "    other => other.n,\n",
            "  }\n",
            "  total = total + own.head.n + own.tail.len() + picked\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(37), "the run answers its verdict: {err}");
    // fleet_weight(made) = area(make(3)) 6 + len([make(1)]) 1 + opt(3).n 3
    // + index["k"].n 3 + score(pick(4)) 4 = 17; fleet_weight(own) = 10 + 2
    // + 0 + 0 + score(green) 1 = 13; the reads add 5 + 2 + 0 — 37 in
    // all, the run echoing the entry's return after the println
    assert_eq!(out, "37\n37\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The fixture package whose surface carries the bytes-word shapes
/// beside the still-refused field shapes, installed once for the
/// bytes-field tests.
fn blobs_fixtures(tag: &str) -> (PathBuf, String) {
    let work = temp_dir(tag);
    let pkg = work.join("blobs");
    let manifest = "name = \"@blobs\"\nversion = \"1.0.0\"\n".to_owned();
    let member = concat!(
        "pub struct blob {\n",
        "  n: int,\n",
        "  data: bytes,\n",
        "}\n",
        "pub struct maybe {\n",
        "  n: int?,\n",
        "}\n",
        "pub struct widemap {\n",
        "  index: map[string, blob],\n",
        "}\n",
        "pub struct pairfield {\n",
        "  p: (int, int),\n",
        "}\n",
        "pub struct tagged_pair {\n",
        "  t: (string, list[byte]),\n",
        "}\n",
        "pub enum tone {\n",
        "  flat,\n",
        "  loaded { n: int, data: bytes },\n",
        "}\n",
        "pub fn mk(n: int) -> blob {\n",
        "  blob { n: n, data: utf8_encode(\"hi\") }\n",
        "}\n",
        "pub fn wrap(b: blob, label: string) -> blob? {\n",
        "  if b.n > 0 {\n",
        "    blob { n: b.n, data: utf8_encode(label) }\n",
        "  } else {\n",
        "    none\n",
        "  }\n",
        "}\n",
        "pub fn total(b: blob) -> int {\n",
        "  b.n + b.data.len()\n",
        "}\n",
        "pub fn pick(n: int) -> tone {\n",
        "  if n > 0 {\n",
        "    loaded(n, utf8_encode(\"picked\"))\n",
        "  } else {\n",
        "    flat\n",
        "  }\n",
        "}\n",
        "pub fn score(t: tone) -> int {\n",
        "  match t {\n",
        "    flat => 0,\n",
        "    loaded(n, _) => n,\n",
        "  }\n",
        "}\n",
        "pub fn mk_pair(a: int, b: int) -> pairfield {\n",
        "  pairfield { p: (a, b) }\n",
        "}\n",
        "pub fn pair_sum(pf: pairfield) -> int {\n",
        "  const (a, b) = pf.p\n",
        "  a + b\n",
        "}\n",
        "pub fn mk_tagged(label: string) -> tagged_pair {\n",
        "  tagged_pair { t: (label, [b'k']) }\n",
        "}\n",
        "pub fn tag_weight(tp: tagged_pair) -> int {\n",
        "  const (label, raw) = tp.t\n",
        "  label.len() + raw.len()\n",
        "}\n",
    );
    let members = [("blobs.ds", member)];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the blobs fixture installs (stderr: {err})");
    let pkg_id = bundle_identity(&manifest, &members).to_string();
    (work, pkg_id)
}

/// The root manifest pinning the blobs fixture.
fn blobs_root_manifest(pkg_id: &str) -> String {
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@blobs = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    )
}

/// A linked struct with a `bytes` field binds through its word-layout
/// fact: the field is one Ref word like a string field, so it joins
/// the linked word vocabulary and the consumer constructs it through the
/// utf8 bridge, matches, `is`-narrows, and structurally `==`-compares
/// across the boundary, the value flowing into the ambient bytes natives
/// (`len`, the checked `byte_at` read, the `show` dispatch) where the
/// type checks — and a linked enum's payload carries the same bytes
/// word beside its scalar fields.
#[test]
fn linked_bytes_field_facts_bind_and_run() {
    let (work, pkg_id) = blobs_fixtures("blobs");
    let root_manifest = blobs_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @blobs (blob, mk, wrap, total, tone, flat, loaded, pick, score)\n",
            "\n",
            "fn main() -> int {\n",
            "  const b = blob { n: 3, data: utf8_encode(\"hi\") }\n",
            "  const made = mk(10)\n",
            "  var count = total(b) + total(made)\n",
            "  const twin = blob { n: 3, data: utf8_encode(\"hi\") }\n",
            "  const other = blob { n: 3, data: utf8_encode(\"no\") }\n",
            "  if b == twin { count = count + 1 }\n",
            "  if b == other { println(\"bad\") } else { count = count + 1 }\n",
            "  const maybe = wrap(made, \"made\")\n",
            "  if maybe is blob {\n",
            "    count = count + maybe.n\n",
            "  }\n",
            "  const back = match wrap(b, \"x\") {\n",
            "    none => 0,\n",
            "    other => other.n,\n",
            "  }\n",
            "  count = count + back + score(pick(2))\n",
            "  const localmatch = match pick(1) {\n",
            "    flat => 1,\n",
            "    loaded(n, _) => n,\n",
            "  }\n",
            "  count = count + localmatch\n",
            "  var w = 0\n",
            "  const probe = pick(4)\n",
            "  if probe is loaded {\n",
            "    w = probe.data.len()\n",
            "  }\n",
            "  count = count + w\n",
            "  const head = match byte_at(b.data, 0) {\n",
            "    none => 0,\n",
            "    code => int_of_byte(code),\n",
            "  }\n",
            "  count = count + head\n",
            "  println(\"${b.data}\")\n",
            "  count\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(145), "the run answers its verdict: {err}");
    // total(b) = 3+2 and total(made) = 10+2 open at 17, the == chain adds 2
    // (the equal twin, the differing content answered unequal), the
    // is-narrow adds 10, the match arm adds 3, the enum round adds 2
    // (score) + 1 (local match) + 6 (the narrowed payload's len), the
    // checked byte_at read adds 104 ('h'), and the show dispatch prints
    // the payload; the run echoes the entry's return after the println
    assert_eq!(out, "bytes[104, 105]\n145\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked struct's tuple field binds through its word-layout fact
/// fact: the positional product is one plain word per member, so it
/// joins the linked word vocabulary and the consumer constructs,
/// destructures in place, and passes values through the producer's own
/// tuple-taking functions — a scalar pair and a pair over the Ref
/// words (string, list[byte]) both crossing the packages.
#[test]
fn the_tuple_fields_cross_and_run() {
    let (work, pkg_id) = blobs_fixtures("blobs-tuple");
    let root_manifest = blobs_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @blobs (pairfield, tagged_pair, mk_pair, pair_sum, mk_tagged, tag_weight)\n",
            "\n",
            "fn main() -> int {\n",
            "  const own = pairfield { p: (3, 4) }\n",
            "  const (a, b) = own.p\n",
            "  const made = mk_pair(10, 20)\n",
            "  var total = a + b + pair_sum(made) + pair_sum(own)\n",
            "  const tagged = mk_tagged(\"hey\")\n",
            "  const (label, raw) = tagged.t\n",
            "  total = total + label.len() + raw.len() + tag_weight(tagged)\n",
            "  const own_tagged = tagged_pair { t: (\"hi\", [b'z', b'q']) }\n",
            "  total = total + tag_weight(own_tagged)\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(56), "the run answers its verdict: {err}");
    // the destructure 7, the made pair 30, the own pair 7, the tagged
    // legs 3+1+4, and the consumer-built tagged pair 2+2 — 56 in all,
    // the run echoing the entry's return after the println
    assert_eq!(out, "56\n56\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A producer's trait impls cross the link seam: the trait's
/// member rows bind as foreign method-registry rows, the impl's
/// owner-keyed member links declare the instance over the minted head,
/// and the consumer's dot-call dispatches through CALLG to the linked
/// member body — a plain site, a tail site, and a second head all
/// answering, over both a consumer-built value and the producer's own.
#[test]
fn the_trait_impls_cross_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes-traits");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (pair, cellrow, shapey, make)\n",
            "\n",
            "fn weigh(p: pair) -> int {\n",
            "  p.size()\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const made = pair { a: 30, b: 12 }\n",
            "  const once = made.size()\n",
            "  const c = make(4)\n",
            "  println(\"${once + weigh(made) + c.size()}\")\n",
            "  once + weigh(made) + c.size()\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(88), "the run answers its verdict: {err}");
    // the plain site 42, the tail site 42, and the second head's
    // producer-made value 4 — 88 in all, the run echoing the return
    assert_eq!(out, "88\n88\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A producer's derived impls of the ambient driver face cross onto the
/// consumer's own ambient trait id: the derived `show` impl rides the
/// member-link row flagged ambient (the trait is the compile unit's own
/// leading member's declaration, so the consumer's install resolves the
/// row through its own ambient registry — the identity key is the
/// declared name over the compose-first ambient, and the foreign
/// registrations are never consulted), the consumer's dot-call
/// dispatches through CALLG into the linked body, and the ambient's own
/// instances keep answering over the same trait. The json face's derived
/// member (receiverless, the type-keyed seam) composes beside it, and a
/// warm run serves the cold run's bytes.
#[test]
fn the_derived_ambient_trait_impls_cross_and_run() {
    let (work, pkg_id) = bespoke_pkg(
        "lib-derive-link",
        concat!(
            "#[derive(show)]\n",
            "#[derive(to_json)]\n",
            "pub struct marked {\n",
            "  n: int,\n",
            "  label: string,\n",
            "}\n",
        ),
    );
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @lib (marked)\n",
            "\n",
            "fn main() -> () {\n",
            "  const m = marked { n: 3, label: \"hi\" }\n",
            "  println(m.show())\n",
            "  println(str(3.show()))\n",
            "  println(marked.to_json(m).to_json())\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = test_cache();
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the derived-impl run exits 0 (stderr: {err})");
    // the linked derived show body, the ambient's own int instance over
    // the same trait, and the json face's derived member over the
    // type-keyed seam
    assert_eq!(
        out,
        "marked { n: 3, label: \"hi\" }\n3\n{\"n\":3,\"label\":\"hi\"}\n"
    );
    let (warm_ok, warm_out, warm_err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(warm_ok, "the warm run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the second run serves the cold run's artifact (stderr: {warm_err})"
    );
    assert_eq!(warm_out, out, "the served run answers the fresh bytes");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The second serialization driver: the derive pair routes by the driver
/// name — `to_<driver>`/`from_<driver>` run the one encode/decode
/// synthesis with the named driver (the shared codec face's seed and
/// members unchanged, the driver's own face binding answering at the
/// check) — and the derived members cross the member-link seam like the
/// json pair's: the producer's encode member dispatching the driver
/// package's own `encoder` impl over its document type, the consumer
/// calling the crossed encode and decode members and the driver's face
/// members over the crossed doc, a warm run serving the cold bytes.
#[test]
fn the_second_driver_derive_synthesizes_and_crosses() {
    let work = temp_dir("drv-second");
    let drv = work.join("drv");
    let drv_manifest = "name = \"@wiredrv\"\nversion = \"1.0.0\"\n".to_owned();
    let drv_member = concat!(
        "pub struct wire {\n",
        "  parts: list[string],\n",
        "}\n",
        "\n",
        "impl wire {\n",
        "  fn default() -> wire { wire { parts: [] } }\n",
        "  fn note(self, part: string) -> wire {\n",
        "    var xs = self.parts\n",
        "    xs.push(part)\n",
        "    wire { parts: xs }\n",
        "  }\n",
        "}\n",
        "\n",
        "impl encoder for wire {\n",
        "  fn enc_bool (self, value: bool) -> Self { self.note(\"b\") }\n",
        "  fn enc_int (self, value: int) -> Self { self.note(\"i\") }\n",
        "  fn enc_float (self, value: float) -> Self { self.note(\"f\") }\n",
        "  fn enc_string (self, value: string) -> Self { self.note(\"s\") }\n",
        "  fn enc_byte (self, value: byte) -> Self { self.note(\"B\") }\n",
        "  fn enc_u32 (self, value: u32) -> Self { self.note(\"U\") }\n",
        "  fn enc_char (self, value: char) -> Self { self.note(\"c\") }\n",
        "  fn enc_bytes (self, value: bytes) -> Self { self.note(\"Y\") }\n",
        "  fn enc_array (self, items: list[Self]) -> Self { self.note(\"a\") }\n",
        "  fn enc_object (self, fields: map[string, Self]) -> Self { self.note(\"o\") }\n",
        "}\n",
        "\n",
        "impl decoder for wire {\n",
        "  fn dec_object (self) -> map[string, Self] | parse_err { map[string, Self]() }\n",
        "  fn dec_array (self) -> list[Self] | parse_err { list[Self]() }\n",
        "  fn dec_member (self, key: string) -> Self | none { none }\n",
        "  fn dec_string (self) -> string | parse_err { \"\" }\n",
        "  fn dec_int (self) -> int | parse_err { 0 }\n",
        "  fn dec_float (self) -> float | parse_err { 0.0 }\n",
        "  fn dec_bool (self) -> bool | parse_err { false }\n",
        "  fn dec_byte (self) -> byte | parse_err { parse_err(pos: 0, path: \"\") }\n",
        "  fn dec_u32 (self) -> u32 | parse_err { parse_err(pos: 0, path: \"\") }\n",
        "  fn dec_char (self) -> char | parse_err { parse_err(pos: 0, path: \"\") }\n",
        "  fn dec_bytes (self) -> bytes | parse_err { parse_err(pos: 0, path: \"\") }\n",
        "}\n",
        "\n",
        "pub fn render (w: wire) -> string { w.parts.join(\",\") }\n",
    );
    write_pkg(&drv, &drv_manifest, &[("drv.ds", drv_member)]);
    let (ok, _, err) = ds(&["save", drv.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the driver fixture installs (stderr: {err})");
    let drv_id = bundle_identity(&drv_manifest, &[("drv.ds", drv_member)]).to_string();
    let use_pkg = work.join("use");
    let use_manifest = format!(
        "name = \"@wireuse\"\nversion = \"1.0.0\"\n\n[deps]\n@wiredrv = {{ ver = \"1.0.0\", hash \
         = \"blake3:{drv_id}\" }}\n"
    );
    let use_member = concat!(
        "import @wiredrv (wire)\n",
        "\n",
        "#[derive(to_wire, from_wire)]\n",
        "pub struct thing {\n",
        "  n: int,\n",
        "  label: string,\n",
        "}\n",
    );
    write_pkg(&use_pkg, &use_manifest, &[("lib.ds", use_member)]);
    let (ok, _, err) = ds(&["save", use_pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the producer fixture installs (stderr: {err})");
    let use_id = bundle_identity(&use_manifest, &[("lib.ds", use_member)]).to_string();
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@wiredrv = {{ ver = \"1.0.0\", hash = \
         \"blake3:{drv_id}\" }}\n@wireuse = {{ ver = \"1.0.0\", hash = \"blake3:{use_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @wiredrv (wire, render)\n",
            "import @wireuse (thing)\n",
            "\n",
            "fn main() -> () {\n",
            "  const t = thing { n: 3, label: \"hi\" }\n",
            "  const d = thing.to_wire(t)\n",
            "  println(render(d))\n",
            "  const back = thing.from_wire(d)\n",
            "  match back {\n",
            "    parse_err { pos, path } => println(\"err${pos}\")\n",
            "    t2 => println(\"got${str(t2.n)}\")\n",
            "  }\n",
            "  const d2 = d.enc_int(7)\n",
            "  println(render(d2))\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = test_cache();
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the second-driver run exits 0 (stderr: {err})");
    // the derived encode member composing the driver's own encoder impl
    // (one object note), the decode member answering the face's failure
    // class over the unreadable doc, and the consumer's own face dispatch
    // over the crossed doc composing beside it
    assert_eq!(out, "o\nerr0\no,i\n");
    let (warm_ok, warm_out, warm_err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(warm_ok, "the warm run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the second run serves the cold run's artifact (stderr: {warm_err})"
    );
    assert_eq!(warm_out, out, "the served run answers the fresh bytes");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A consumer's local declaration of an ambient trait's label cannot
/// capture the crossing: the declaration refuses at the consumer's own
/// compile (DS2005) naming the ambient's first definition, so the
/// identity seam leaves no route for a same-named local declaration to
/// stand between the linked row and the consumer's own ambient trait.
#[test]
fn a_local_trait_of_an_ambient_label_refuses_and_never_captures() {
    let (work, pkg_id) = bespoke_pkg(
        "lib-derive-spoof",
        concat!(
            "#[derive(show)]\n",
            "pub struct marked {\n",
            "  n: int,\n",
            "}\n",
        ),
    );
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @lib (marked)\n",
            "\n",
            "trait show {\n",
            "  fn show(self) -> string\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const m = marked { n: 3 }\n",
            "  println(m.show())\n",
            "  0\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds(&["run", "--print-result", entry]);
    assert!(
        !ok,
        "the local declaration of the ambient label refuses (stderr: {err})"
    );
    assert!(
        err.contains("`show` is already defined"),
        "the refusal names the duplicated label (stderr: {err})"
    );
    assert!(
        err.contains("std/ambient.ds") && err.contains("first defined here"),
        "the refusal names the ambient's first definition (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A producer's named impls cross the link seam with their vocabulary:
/// the linked row declares into its slot, a
/// consumer call site's `as` selection resolves and dispatches the named
/// body through the same CALLG machinery, the qualified spelling selects
/// the same instance, and the unnamed row keeps answering the plain
/// spelling — the default vocabulary unchanged beside the named slot.
#[test]
fn the_named_impls_cross_and_select_at_call_sites() {
    let (work, pkg_id) = bespoke_pkg(
        "lib-named-instances",
        concat!(
            "pub trait gauge {\n",
            "  fn weight(self) -> int\n",
            "}\n",
            "pub struct lump {\n",
            "  n: int,\n",
            "}\n",
            "impl gauge for lump {\n",
            "  fn weight(self) -> int { self.n }\n",
            "}\n",
            "impl gauge for lump as heavy {\n",
            "  fn weight(self) -> int { self.n * 10 }\n",
            "}\n",
        ),
    );
    let (code, out, err) = bespoke_run_code(
        &work,
        &pkg_id,
        concat!(
            "import @lib (gauge, lump)\n",
            "\n",
            "fn main() -> int {\n",
            "  const m = lump { n: 3 }\n",
            "  const plain = m.weight()\n",
            "  const named = m.weight() as heavy\n",
            "  const viaq = gauge::weight(m) as heavy\n",
            "  println(\"${plain} ${named} ${viaq}\")\n",
            "  plain + named + viaq\n",
            "}\n",
        ),
    );
    assert_eq!(
        code,
        Some(63),
        "the named-impl run answers its verdict: {err}",
    );
    // The plain site 3 over the unnamed row, both selections 30 over
    // the named one — the run echoing the return 63.
    assert_eq!(out, "3 30 30\n63\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A consumer's selection naming no impl the link carries refuses at
/// the consumer's own compile (DS2051): the vocabulary is the closed
/// set of the consuming compile's slots.
#[test]
fn a_selection_no_linked_impl_carries_refuses() {
    let (work, pkg_id) = bespoke_pkg(
        "lib-named-missing",
        concat!(
            "pub trait gauge {\n",
            "  fn weight(self) -> int\n",
            "}\n",
            "pub struct lump {\n",
            "  n: int,\n",
            "}\n",
            "impl gauge for lump as heavy {\n",
            "  fn weight(self) -> int { self.n * 10 }\n",
            "}\n",
        ),
    );
    let (ok, _, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @lib (gauge, lump)\n",
            "\n",
            "fn main() -> int {\n",
            "  const m = lump { n: 3 }\n",
            "  m.weight() as brisk\n",
            "}\n",
        ),
    );
    assert!(!ok, "the missing selection must refuse");
    assert!(
        err.contains("DS2051") && err.contains("`as brisk`"),
        "the refusal names the selection: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// One bespoke fixture package answering a single root: writes the
/// member source as `lib.ds`, installs it, and returns the work dir
/// with the root manifest pinning the installed identity.
fn bespoke_pkg(tag: &str, member: &str) -> (PathBuf, String) {
    let work = temp_dir(tag);
    let pkg = work.join("lib");
    let manifest = "name = \"@lib\"\nversion = \"1.0.0\"\n".to_owned();
    write_pkg(&pkg, &manifest, &[("lib.ds", member)]);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the {tag} fixture installs (stderr: {err})");
    let pkg_id = bundle_identity(&manifest, &[("lib.ds", member)]).to_string();
    (work, pkg_id)
}

/// One bespoke fixture package installed straight into the test store,
/// in process, without the save gate: a member whose consumer-side walk
/// refuses rides the store the way a pre-gate save or a registry fetch
/// leaves the row, so the refusal the test pins stays the walk's.
fn bespoke_pkg_row(tag: &str, member: &str) -> (PathBuf, String) {
    let work = temp_dir(tag);
    let manifest = "name = \"@lib\"\nversion = \"1.0.0\"\n";
    let pkg_id = install_bundle(manifest, &[("lib.ds", member)]).to_string();
    (work, pkg_id)
}

/// One bespoke root over the installed fixture: the run's flattened
/// outcome.
fn bespoke_run(work: &Path, pkg_id: &str, source: &str) -> (bool, String, String) {
    let entry = bespoke_root(work, pkg_id, source);
    ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ])
}

/// `bespoke_run` answering the exit code: a written main's int verdict
/// is the code its answer names.
fn bespoke_run_code(work: &Path, pkg_id: &str, source: &str) -> (Option<i32>, String, String) {
    let entry = bespoke_root(work, pkg_id, source);
    ds_code(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ])
}

/// Writes the bespoke root's app tree and answers its entry path.
fn bespoke_root(work: &Path, pkg_id: &str, source: &str) -> PathBuf {
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(work, &manifest, source);
    root.join("app.ds")
}

/// The qualified `Trait::f` spelling crosses the link seam over a
/// linked trait: the import's registration mints the trait's def
/// outside the type namespace, so the qualified head resolves through
/// the foreign table and the call dispatches through the same per-site
/// record the dot spelling takes — plain and tail sites both.
#[test]
fn the_qualified_trait_spelling_dispatches_over_the_link() {
    let (work, pkg_id) = shapes_fixtures("shapes-qualified");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @shapes (pair, shapey)\n",
            "\n",
            "fn weigh(p: pair) -> int {\n",
            "  shapey::size(p)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const p = pair { a: 30, b: 12 }\n",
            "  const viaq = shapey::size(p)\n",
            "  println(\"${viaq} ${weigh(p)}\")\n",
            "  viaq + weigh(p)\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (code, out, err) = ds_code(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert_eq!(code, Some(84), "the run answers its verdict: {err}");
    // the plain site 42, the tail site 42 — the run echoing the return
    assert_eq!(out, "42 42\n84\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A producer's trait default bodies cross the link seam: the
/// member's row carries the declared body's table index, the mint
/// marks the member omittable, and a consumer's dispatch whose solving
/// impl spells no member — the producer's own omitting impl or the
/// consumer's local one — CALLGs into the linked default body, the
/// spelled impl answering its own body over the same trait. A warm run
/// serves the cold run's module bytes over the crossed default bodies.
#[test]
fn the_trait_default_bodies_cross_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes-defaults");
    // the fixture installs into this test's own store so the run's
    // cold compile and its served replay share one cache tier
    let cache = temp_dir("shapes-defaults-run");
    let pkg = work.join("shapes");
    let (ok, _, err) = ds_env(&cache, None, &[
        "save",
        pkg.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the shapes fixture installs (stderr: {err})");
    let manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @shapes (defaulted)\n",
            "\n",
            "impl defaulted for float {\n",
            "}\n",
            "\n",
            "fn weigh(s: string) -> int {\n",
            "  s.answer()\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  const once = 3.answer()\n",
            "  const own = 2.5.answer()\n",
            "  println(\"${once + own + weigh(\"x\")}\")\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, cold_out, cold_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the default-body run exits 0 (stderr: {cold_err})");
    // the linked omitting impl's site 7, the consumer's own omitting
    // impl 7, and the spelled string head's tail site 5
    assert_eq!(cold_out, "19\n", "the run echoes the dispatched total");
    let cold_module = fs::read(the_cached_artifact(&cache)).expect("the dsmod persists");

    let (ok, warm_out, warm_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm default-body run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the warm run serves the cold module (stderr: {warm_err})"
    );
    assert_eq!(warm_out, cold_out, "the served run answers the fresh bytes");
    assert_eq!(
        fs::read(the_cached_artifact(&cache)).expect("the hit run rewrites"),
        cold_module,
        "the served module is byte-identical to the cold compile's"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A default body the link walk cannot carry refuses at the producer's
/// own walk, naming the member at its declaration: a body dispatching
/// on `self` stages runtime evidence a consumer cannot build, and a
/// body carrying an effect row unions nothing at the consumer's
/// dispatch — both fail the producer's compile before any consumer
/// sees them, exactly like a dep member's own checker refusals.
#[test]
fn the_uncarriable_default_bodies_refuse_at_the_producer() {
    for (tag, member, refused) in [
        (
            "demanded-body",
            concat!(
                "pub trait chained {\n",
                "  fn a(self) -> int\n",
                "  fn b(self) -> int {\n",
                "    self.a()\n",
                "  }\n",
                "}\n",
                "impl chained for int {\n",
                "  fn a(self) -> int {\n",
                "    3\n",
                "  }\n",
                "}\n",
            ),
            "default body for `b` cannot cross packages: the body stages runtime evidence",
        ),
        (
            "effectful-body",
            concat!(
                "import @std/io\n",
                "\n",
                "pub trait noisy {\n",
                "  fn speak(self) -> int {\n",
                "    7\n",
                "  }\n",
                "  fn quiet(self) -> int {\n",
                "    println(\"x\")\n",
                "    7\n",
                "  }\n",
                "}\n",
            ),
            "default body for `quiet` cannot cross packages: the body carries an effect row",
        ),
    ] {
        let (work, pkg_id) = bespoke_pkg_row(tag, member);
        let root_source = match tag {
            "demanded-body" => "import @lib (chained)\n\nfn main() -> int {\n  7\n}\n",
            _ => "import @lib (noisy)\n\nfn main() -> int {\n  7\n}\n",
        };
        let (ok, out, err) = bespoke_run(&work, &pkg_id, root_source);
        assert!(!ok, "the {tag} producer refuses");
        assert_eq!(out, "");
        assert!(
            err.contains(refused),
            "the {tag} refusal names the member (stderr: {err})"
        );
        fs::remove_dir_all(&work).expect("the temp tree removes");
    }
}

/// A linked default body's receiver claims its `Self` variable's single
/// Raw word, so a consumer dispatch over a multi-word head keeps the
/// local one-word instantiation boundary's own refusal: the
/// consumer's omitting impl over a two-word linked struct refuses at
/// the lowering, naming the linked default body's receiver.
#[test]
fn a_wide_receiver_into_a_linked_default_body_refuses() {
    let (work, pkg_id) = shapes_fixtures("shapes-wide-default");
    let manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @shapes (pair, defaulted)\n",
            "\n",
            "impl defaulted for pair {\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const made = pair { a: 30, b: 12 }\n",
            "  made.answer()\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "the wide receiver refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("a linked default body's receiver"),
        "the refusal names the seam (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked trait's own impl obligations run over its crossed member
/// rows exactly like a local declaration's: a consumer's impl of a
/// linked trait that spells a member the trait never declared, spells
/// a member against the trait's registered signature, or omits a
/// bodiless member refuses at the impl's own door — never as a
/// runtime ABI trap behind a clean check — while the omittable member
/// (its declared default body crossed) still omits and dispatches.
#[test]
fn the_consumer_impl_obligations_check_over_a_linked_trait() {
    let (work, pkg_id) = bespoke_pkg(
        "linked-impl-obligations",
        concat!(
            "pub trait mixed {\n",
            "  fn need(self) -> int\n",
            "  fn give(self) -> int {\n",
            "    7\n",
            "  }\n",
            "}\n",
        ),
    );
    for (tag, source, refusal) in [
        (
            "bogus-member",
            concat!(
                "import @lib (mixed)\n",
                "\n",
                "impl mixed for float {\n",
                "  fn bogus(self) -> int {\n",
                "    1\n",
                "  }\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "  0\n",
                "}\n",
            ),
            "the implemented trait has no member `bogus`",
        ),
        (
            "wrong-signature",
            concat!(
                "import @lib (mixed)\n",
                "\n",
                "impl mixed for float {\n",
                "  fn need(self) -> string {\n",
                "    \"x\"\n",
                "  }\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "  0\n",
                "}\n",
            ),
            "impl member `need` returns `string`, the trait member declares `int`",
        ),
        (
            "bodiless-omission",
            concat!(
                "import @lib (mixed)\n",
                "\n",
                "impl mixed for float {\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "  0\n",
                "}\n",
            ),
            "implements no `need` member, and the trait member declares no default body",
        ),
    ] {
        let (ok, out, err) = bespoke_run(&work, &pkg_id, source);
        assert!(!ok, "the {tag} impl refuses");
        assert_eq!(out, "");
        assert!(
            err.contains(refusal),
            "the {tag} refusal names the seam (stderr: {err})"
        );
        fs::remove_dir_all(&work).expect("the temp tree removes");
    }
    // the obligation gate sits at its exact boundary: spelling the
    // bodiless member and omitting the defaulted one still runs, the
    // linked default body answering the omitted member's call
    let (ok, out, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @std/io\n",
            "import @lib (mixed)\n",
            "\n",
            "impl mixed for float {\n",
            "  fn need(self) -> int {\n",
            "    3\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  const f: float = 1.5\n",
            "  println(\"${f.need() + f.give()}\")\n",
            "  println(\"${f.need() + f.give()}\")\n",
            "}\n",
        ),
    );
    assert!(
        ok,
        "the spelled impl omitting the defaulted member runs (stderr: {err})"
    );
    assert_eq!(
        out, "10\n10\n",
        "the linked default body answers the omitted call"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// An impl spelling its trait through a local type alias follows the
/// alias to the linked trait underneath: every obligation door the
/// direct spelling runs refuses at the impl's own door (a bogus member,
/// a divergent signature, a bodiless omission), and the spelled impl
/// declares its instance and dispatches, the linked default body
/// answering the omitted member's call — an alias chain ends at the
/// same trait. No same-named alias ever shadows the linked trait at
/// the reference: the import row refuses the bind (DS4021), and a
/// package-declared alias over a trait stays unbindable across
/// packages.
#[test]
fn the_alias_spelled_impl_obligations_and_dispatch_over_a_linked_trait() {
    let (work, pkg_id) = bespoke_pkg(
        "linked-impl-alias",
        concat!(
            "pub trait mixed {\n",
            "  fn need(self) -> int\n",
            "  fn give(self) -> int {\n",
            "    7\n",
            "  }\n",
            "}\n",
        ),
    );
    for (tag, source, refusal) in [
        (
            "bogus-member",
            concat!(
                "import @lib (mixed)\n",
                "\n",
                "type my_mixed = mixed\n",
                "\n",
                "impl my_mixed for float {\n",
                "  fn bogus(self) -> int {\n",
                "    1\n",
                "  }\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "  0\n",
                "}\n",
            ),
            "the implemented trait has no member `bogus`",
        ),
        (
            "wrong-signature",
            concat!(
                "import @lib (mixed)\n",
                "\n",
                "type my_mixed = mixed\n",
                "\n",
                "impl my_mixed for float {\n",
                "  fn need(self) -> string {\n",
                "    \"x\"\n",
                "  }\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "  0\n",
                "}\n",
            ),
            "impl member `need` returns `string`, the trait member declares `int`",
        ),
        (
            "bodiless-omission",
            concat!(
                "import @lib (mixed)\n",
                "\n",
                "type my_mixed = mixed\n",
                "\n",
                "impl my_mixed for float {\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "  0\n",
                "}\n",
            ),
            "implements no `need` member, and the trait member declares no default body",
        ),
        (
            "same-named-alias-shadow",
            concat!(
                "import @lib (mixed)\n",
                "\n",
                "trait local_gauge {\n",
                "  fn gauge(self) -> int\n",
                "}\n",
                "\n",
                "type mixed = local_gauge\n",
                "\n",
                "impl mixed for float {\n",
                "  fn gauge(self) -> int {\n",
                "    3\n",
                "  }\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "  0\n",
                "}\n",
            ),
            "`mixed` cannot bind across packages: this package already declares `mixed`",
        ),
    ] {
        let (ok, out, err) = bespoke_run(&work, &pkg_id, source);
        assert!(!ok, "the {tag} alias-spelled impl refuses");
        assert_eq!(out, "");
        assert!(
            err.contains(refusal),
            "the {tag} refusal names the seam (stderr: {err})"
        );
        fs::remove_dir_all(&work).expect("the temp tree removes");
    }
    // the spelled impl through the alias declares its instance and
    // dispatches, the linked default body answering the omitted member
    for (tag, alias_rows, spelled, need, echoed) in [
        (
            "one-link",
            "type my_mixed = mixed\n",
            "my_mixed",
            3,
            "10\n10\n",
        ),
        (
            "alias-chain",
            concat!("type one = mixed\n", "type two = one\n",),
            "two",
            4,
            "11\n11\n",
        ),
    ] {
        let (ok, out, err) = bespoke_run(
            &work,
            &pkg_id,
            &format!(
                concat!(
                    "import @std/io\n",
                    "import @lib (mixed)\n",
                    "\n",
                    "{alias_rows}\n",
                    "impl {spelled} for float {{\n",
                    "  fn need(self) -> int {{\n",
                    "    {need}\n",
                    "  }}\n",
                    "}}\n",
                    "\n",
                    "fn main() -> () {{\n",
                    "  const f: float = 1.5\n",
                    "  println(\"${{f.need() + f.give()}}\")\n",
                    "  println(\"${{f.need() + f.give()}}\")\n",
                    "}}\n",
                ),
                alias_rows = alias_rows,
                spelled = spelled,
                need = need,
            ),
        );
        assert!(ok, "the {tag} alias-spelled impl runs (stderr: {err})");
        assert_eq!(out, echoed, "the {tag} dispatch answers through the alias");
        fs::remove_dir_all(&work).expect("the temp tree removes");
    }
    // a package-declared alias over a trait stays unbindable across
    // packages: the import row owns the refusal
    let (work, pkg_id) = bespoke_pkg(
        "linked-declared-alias",
        concat!(
            "pub trait mixed {\n",
            "  fn need(self) -> int\n",
            "}\n",
            "pub type lib_alias = mixed\n",
        ),
    );
    let (ok, out, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @std/io\n",
            "import @lib (lib_alias)\n",
            "\n",
            "impl lib_alias for float {\n",
            "  fn need(self) -> int {\n",
            "    3\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const f: float = 1.5\n",
            "  println(\"${{f.need()}}\")\n",
            "  f.need()\n",
            "}\n",
        ),
    );
    assert!(!ok, "the lib-declared alias over a trait refuses its bind");
    assert_eq!(out, "");
    assert!(
        err.contains("DS4021") && err.contains("`lib_alias` cannot bind across packages"),
        "the lib-declared alias refusal owns the import row (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked trait spelling an associated type keeps its selection
/// refusal at the consumer's import: an associated type is member
/// machinery of its own — a per-impl type member the fact format does
/// not carry — so the pair refuses typed at the
/// import row. A supertrait crosses; only
/// the associated type keeps the refusal.
#[test]
fn a_linked_traits_associated_type_keeps_its_selection_refusal() {
    let tag = "linked-associated-type";
    let member = concat!(
        "pub trait has_a {\n",
        "  type A\n",
        "  fn take(self) -> int\n",
        "}\n",
    );
    let name = "has_a";
    let (work, pkg_id) = bespoke_pkg(tag, member);
    let (ok, out, err) = bespoke_run(
        &work,
        &pkg_id,
        &format!("import @lib ({name})\n\nfn main() -> int {{\n  0\n}}\n"),
    );
    assert!(!ok, "the {tag} trait refuses its selection");
    assert_eq!(out, "");
    assert!(
        err.contains("DS4021") && err.contains(&format!("`{name}` cannot bind across packages")),
        "the {tag} refusal names the trait at its import row (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked trait's supertraits cross the link seam: the fact carries
/// each super's name, the consumer's own impl of the derived trait owes
/// the same obligation a local declaration does — its door served by
/// the linked base impl over the same head — and the base-typed hole
/// reads the face the linked memberships widen. The warm run serves the
/// cold compile's module bytes.
#[test]
fn the_linked_supertraits_cross_and_run() {
    let (work, pkg_id) = bespoke_pkg(
        "linked-supertraits-run",
        concat!(
            "pub trait base {\n",
            "  fn one(self) -> int\n",
            "}\n",
            "\n",
            "pub trait derived: base {\n",
            "  fn two(self) -> int\n",
            "}\n",
            "\n",
            "impl base for int {\n",
            "  fn one(self) -> int {\n",
            "    1\n",
            "  }\n",
            "}\n",
        ),
    );
    // the fixture installs into this test's own store so the cold
    // compile and its served replay share one cache tier
    let cache = temp_dir("linked-supertraits-run");
    let pkg = work.join("lib");
    let (ok, _, err) = ds_env(&cache, None, &[
        "save",
        pkg.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the fixture installs (stderr: {err})");
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io\n",
            "import @lib (base, derived)\n",
            "\n",
            "impl derived for int {\n",
            "  fn two(self) -> int {\n",
            "    99\n",
            "  }\n",
            "}\n",
            "\n",
            "fn grab_derived(x: derived) -> int {\n",
            "  x.two()\n",
            "}\n",
            "\n",
            "fn grab_base(x: base) -> int {\n",
            "  x.one()\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  const a = grab_derived(5)\n",
            "  const b = grab_base(7)\n",
            "  println(\"${a} ${b}\")\n",
            "  println(\"${a + b}\")\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, cold_out, cold_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the linked-supertrait run exits 0 (stderr: {cold_err})");
    assert_eq!(cold_out, "99 1\n100\n", "the run answers every dispatch");
    let cold_module = fs::read(the_cached_artifact(&cache)).expect("the dsmod persists");

    let (ok, warm_out, warm_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the warm run serves the cold module (stderr: {warm_err})"
    );
    assert_eq!(warm_out, cold_out, "the served run answers the fresh bytes");
    assert_eq!(
        fs::read(the_cached_artifact(&cache)).expect("the hit run rewrites"),
        cold_module,
        "the served module is byte-identical to the cold compile's"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The sealed-super interaction: a sealed base trait admits only its
/// declaring package's impls, so a consumer's derived impl runs only
/// where a linked base impl serves the obligation — the linked base row
/// over `int` standing behind the consumer's own impl — and a derived
/// impl over a head no base impl stood behind refuses at its own impl
/// item.
#[test]
fn the_sealed_super_serves_only_where_a_linked_base_impl_stands() {
    let (work, pkg_id) = bespoke_pkg(
        "sealed-super",
        concat!(
            "#[sealed]\n",
            "pub trait base {\n",
            "  fn one(self) -> int\n",
            "}\n",
            "\n",
            "pub trait derived: base {\n",
            "  fn two(self) -> int\n",
            "}\n",
            "\n",
            "impl base for int {\n",
            "  fn one(self) -> int {\n",
            "    1\n",
            "  }\n",
            "}\n",
        ),
    );
    for (tag, head, served) in [("served", "int", true), ("unserved", "float", false)] {
        let source = format!(
            "import @lib (base, derived)\n\nimpl derived for {head} {{\n  fn two(self) -> int \
             {{\n    99\n  }}\n}}\n\nfn grab(x: derived) -> int {{\n  x.two()\n}}\n\nfn main() -> \
             () {{\n  const v = grab(5)\n  println(\"${{v}}\")\n  println(\"${{v}}\")\n}}\n"
        );
        let (ok, out, err) = bespoke_run(&work, &pkg_id, &source);
        if served {
            assert!(ok, "the served {tag} impl runs (stderr: {err})");
            assert_eq!(out, "99\n99\n", "the served impl dispatches");
        } else {
            assert!(!ok, "the unserved {tag} impl refuses");
            assert_eq!(out, "");
            assert!(
                err.contains("DS2013")
                    && err.contains("no instance of `base` for `float`")
                    && err.contains("impl missing a supertrait instance"),
                "the refusal names the obligation at the impl item (stderr: {err})"
            );
        }
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A consumer's impl of a linked derived trait with no base instance
/// over its head refuses at its own impl item: the obligation the
/// checker moves from the call site to the declaration door.
#[test]
fn a_missing_base_impl_refuses_at_the_consumer_impl_door() {
    let (work, pkg_id) = bespoke_pkg(
        "super-no-base",
        concat!(
            "pub trait base {\n",
            "  fn one(self) -> int\n",
            "}\n",
            "\n",
            "pub trait derived: base {\n",
            "  fn two(self) -> int\n",
            "}\n",
        ),
    );
    let (ok, out, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @lib (base, derived)\n",
            "\n",
            "impl derived for float {\n",
            "  fn two(self) -> int {\n",
            "    2\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  0\n",
            "}\n",
        ),
    );
    assert!(!ok, "the missing base impl refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("DS2013")
            && err.contains("no instance of `base` for `float`")
            && err.contains("impl missing a supertrait instance"),
        "the refusal names the super and the head at the impl item (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The obligation chains transitively: with no `base` impl in scope,
/// the `derived` impl misses its own door and the `more_derived` impl
/// misses after it — the fixed-point settle scores the deepest link
/// only once the link before it withdrew its evidence.
#[test]
fn the_supertrait_obligations_chain_transitively() {
    let dir = temp_dir("super-chain");
    let path = dir.join("chain.ds");
    fs::write(
        &path,
        concat!(
            "trait base {\n",
            "  fn one(self) -> int\n",
            "}\n",
            "\n",
            "trait derived: base {\n",
            "  fn two(self) -> int\n",
            "}\n",
            "\n",
            "trait more_derived: derived {\n",
            "  fn three(self) -> int\n",
            "}\n",
            "\n",
            "impl more_derived for int {\n",
            "  fn three(self) -> int {\n",
            "    3\n",
            "  }\n",
            "}\n",
            "\n",
            "impl derived for int {\n",
            "  fn two(self) -> int {\n",
            "    2\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  0\n",
            "}\n",
        ),
    )
    .expect("the chain fixture writes");
    let (ok, out, err) = ds(&["check", path.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the chain refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("no instance of `base` for `int`: the `derived` impl")
            && err.contains("no instance of `derived` for `int`: the `more_derived` impl"),
        "the cascade names every unmet link at its own impl item (stderr: {err})"
    );
    fs::remove_dir_all(&dir).expect("the temp tree removes");
}

/// A base-bound generic call dispatches over a derived-implemented
/// receiver: the derived impl's obligation proves through the generic
/// base impl under the `num` assumption, the transitive membership
/// widens the base face the base-typed hole and the is-test read, and
/// the call dispatches into the generic base body.
#[test]
fn a_base_bound_call_dispatches_over_a_derived_implemented_receiver() {
    let dir = temp_dir("super-generic-dispatch");
    let path = dir.join("main.ds");
    fs::write(
        &path,
        concat!(
            "trait num {\n",
            "  fn zero(self) -> int\n",
            "}\n",
            "\n",
            "trait base {\n",
            "  fn one(self) -> int\n",
            "}\n",
            "\n",
            "trait derived: base {\n",
            "  fn two(self) -> int\n",
            "}\n",
            "\n",
            "impl num for int {\n",
            "  fn zero(self) -> int {\n",
            "    0\n",
            "  }\n",
            "}\n",
            "\n",
            "impl [t: num] base for list[t] {\n",
            "  fn one(self) -> int {\n",
            "    1\n",
            "  }\n",
            "}\n",
            "\n",
            "impl derived for list[int] {\n",
            "  fn two(self) -> int {\n",
            "    2\n",
            "  }\n",
            "}\n",
            "\n",
            "fn grab(x: base) -> int {\n",
            "  x.one()\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const xs = [7, 8]\n",
            "  const member = xs is base\n",
            "  if member {\n",
            "    const v = grab(xs)\n",
            "    println(\"${v}\")\n",
            "    v\n",
            "  } else {\n",
            "    2\n",
            "  }\n",
            "}\n",
        ),
    )
    .expect("the dispatch fixture writes");
    let (code, out, err) = ds_code(&[
        "run",
        "--print-result",
        path.to_str().expect("temp path is UTF-8"),
    ]);
    assert_eq!(code, Some(1), "the dispatch run answers its verdict: {err}");
    assert_eq!(
        out, "1\n1\n",
        "the run dispatches through the generic base body"
    );
    fs::remove_dir_all(&dir).expect("the temp tree removes");
}

/// A supertrait cycle refuses at the trait declaration.
#[test]
fn a_supertrait_cycle_refuses_at_the_declaration() {
    let dir = temp_dir("super-cycle");
    let path = dir.join("cycle.ds");
    fs::write(
        &path,
        concat!(
            "trait a: b {\n",
            "  fn pa(self) -> int\n",
            "}\n",
            "\n",
            "trait b: a {\n",
            "  fn pb(self) -> int\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  0\n",
            "}\n",
        ),
    )
    .expect("the cycle fixture writes");
    let (ok, out, err) = ds(&["check", path.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the cycle refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("DS2060") && err.contains("`b`'s supertraits reach back to itself"),
        "the refusal names the cycle at the declaration (stderr: {err})"
    );
    fs::remove_dir_all(&dir).expect("the temp tree removes");
}

/// A producer's inherent impls cross the link seam (the type-keyed
/// receiver seam): the impl's member rows bind as foreign method-registry
/// rows keyed by the owner type's name, and the consumer's calls — the
/// value-receiver dot-call and the receiverless static spelling —
/// dispatch into the linked member bodies, a plain site, a tail site,
/// and the producer's own function riding through beside them.
#[test]
fn the_inherent_impls_cross_and_run() {
    let (work, pkg_id) = bespoke_pkg(
        "inherent-traits",
        concat!(
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "  fn make(a: int, b: int) -> pair {\n",
            "    pair { a: a, b: b }\n",
            "  }\n",
            "}\n",
            "pub fn base(p: pair) -> int {\n",
            "  p.size()\n",
            "}\n",
        ),
    );
    let (code, out, err) = bespoke_run_code(
        &work,
        &pkg_id,
        concat!(
            "import @std/io\n",
            "import @lib (pair, base)\n",
            "\n",
            "fn weigh(p: pair) -> int {\n",
            "  p.size()\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const made = pair.make(30, 12)\n",
            "  println(\"${made.size()} ${weigh(made)} ${base(made)}\")\n",
            "  made.size() + weigh(made) + base(made)\n",
            "}\n",
        ),
    );
    assert_eq!(
        code,
        Some(126),
        "the inherent-impl run answers its verdict: {err}",
    );
    // the static spelling's made pair, the value receiver's plain and
    // tail sites, and the producer's own function — 42 each, the run
    // echoing the total
    assert_eq!(out, "42 42 42\n126\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The root package's own impl over a linked type owns the members it
/// spells (the link layering's root-over-deps rule): a linked member of
/// the same name loses at the link pass with the shadowing warning
/// naming both sides, and the consumer's calls keep the root's bodies —
/// the linked row's own package keeping its behavior through its baked
/// direct calls, exactly like every inherent site.
#[test]
fn the_root_impl_shadows_the_linked_members() {
    let (work, pkg_id) = bespoke_pkg(
        "inherent-shadow",
        concat!(
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "  fn make(a: int, b: int) -> pair {\n",
            "    pair { a: a, b: b }\n",
            "  }\n",
            "}\n",
        ),
    );
    let (code, out, err) = bespoke_run_code(
        &work,
        &pkg_id,
        concat!(
            "import @std/io\n",
            "import @lib (pair)\n",
            "\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a * 100\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const made = pair.make(30, 12)\n",
            "  println(\"${made.size()}\")\n",
            "  made.size()\n",
            "}\n",
        ),
    );
    assert_eq!(
        code,
        Some(255),
        "the shadowing run answers its clamped verdict: {err}",
    );
    // the root's body answers both sites: 30 * 100
    assert_eq!(out, "3000\n3000\n");
    assert!(
        err.contains("DS2052"),
        "the shadowing warning names the class: {err}"
    );
    assert!(
        err.contains("the root package's impl member `size` of `pair` shadows"),
        "the warning names the winner and the loser: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A member the producer's walk refuses to carry keeps the consumer's
/// own call refusal (the type-keyed seam's own DS2044 story): a
/// defaulted member stages its literal at the linked module's own call
/// sites and a generic member's bodies are per-instantiation facts, so
/// neither row crosses — the value-receiver spelling and the static
/// spelling both refuse naming the missing member.
#[test]
fn the_unplanned_inherent_members_keep_their_call_refusals() {
    let (work, pkg_id) = bespoke_pkg(
        "inherent-refusals",
        concat!(
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "  fn defaulted(self, scale: int = 2) -> int {\n",
            "    (self.a + self.b) * scale\n",
            "  }\n",
            "  fn generic[t](self) -> int {\n",
            "    self.a + 1\n",
            "  }\n",
            "  fn make(a: int, b: int = 5) -> pair {\n",
            "    pair { a: a, b: b }\n",
            "  }\n",
            "}\n",
        ),
    );
    for (member, spelling) in [
        ("defaulted", "  made.defaulted()\n"),
        ("generic", "  made.generic()\n"),
        ("make", "  pair.make(3, 4)\n"),
    ] {
        let body = format!(
            "import @lib (pair)\n\nfn main() -> int {{\n  const made = pair {{ a: 1, b: 2 \
             }}\n{spelling}}}\n"
        );
        let (ok, out, err) = bespoke_run(&work, &pkg_id, &body);
        assert!(!ok, "the `{member}` call refuses cross-link");
        assert_eq!(out, "");
        let expected = if member == "make" {
            format!("type `pair` carries no member `{member}`")
        } else {
            format!("no name `{member}` behind the dot")
        };
        assert!(
            err.contains(&expected),
            "the `{member}` refusal names the missing member: {err}"
        );
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked fn's signature binds over its own type without the type's
/// selection: the fact registers from the member's surface alone,
/// so values of the type flow between linked calls — the consumer never
/// spelling the name, field access keyed on the minted atom.
#[test]
fn linked_signatures_bind_over_an_unselected_type() {
    let (work, pkg_id) = shapes_fixtures("shapes-opaque");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (make, area)\n",
            "\n",
            "fn main() -> int {\n",
            "  const answer = area(make(3)) + make(4).n\n",
            "  println(\"${answer}\")\n",
            "  answer\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(10), "the run answers its verdict: {err}");
    assert_eq!(out, "10\n10\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked enum binds through its tag rows: the fact registers the
/// enum and each case exactly like a local declaration, so the consumer
/// constructs, matches, and `is`-narrows over the type — and the shared
/// tag mapping (the linked module's own table rows seeded into the
/// consumer's) lets union-typed values cross both directions: the
/// producer's match over the consumer's construction, the consumer's
/// match and narrowing over the producer's, and the optional-over-struct
/// signature the tag seam used to refuse.
#[test]
fn linked_enum_facts_bind_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes-enum");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (shade, red, green, blue, pick, score, opt)\n",
            "\n",
            "fn widen(n: int) -> shade? {\n",
            "  if n > 0 {\n",
            "    blue(n, \"w\")\n",
            "  } else {\n",
            "    none\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const own: shade = blue(5, \"m\")\n",
            "  const ownhit = match own {\n",
            "    red => 1,\n",
            "    green => 2,\n",
            "    blue(n, _) => n + 10,\n",
            "  }\n",
            "  const producer_scores = score(pick(-3)) + score(pick(0)) + score(pick(11))\n",
            "  const localmatch = match pick(2) {\n",
            "    red => 1,\n",
            "    green => 2,\n",
            "    blue(n, _) => n + 10,\n",
            "  }\n",
            "  var narrowed = 0\n",
            "  const probe = pick(4)\n",
            "  if probe is blue {\n",
            "    narrowed = probe.n\n",
            "  }\n",
            "  const opthit = match opt(9) {\n",
            "    none => 0,\n",
            "    other => other.n,\n",
            "  }\n",
            "  var w = 0\n",
            "  const wp = widen(3)\n",
            "  if wp is blue {\n",
            "    w = wp.n\n",
            "  }\n",
            "  const total = ownhit + producer_scores + localmatch + narrowed + opthit + w\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(55), "the run answers its verdict: {err}");
    // 15 (own construct + match) + 0 + 1 + 11 (producer scores the
    // producer-made values) + 12 (consumer match over a producer value)
    // + 4 (is-narrowed payload) + 9 (the optional-over-struct answer the
    // tag seam used to refuse) + 3 (the consumer's own union over the
    // linked enum) = 55
    assert_eq!(out, "55\n55\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked enum's tuple payload binds through its positional-word
/// fact: the consumer constructs by call form, matches positionally,
/// and hands values to the producer's own functions over the same
/// positional shape the richer fact encoding spells.
#[test]
fn linked_tuple_payloads_bind_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes-trip");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (trip, one, trip_first, trip_make)\n",
            "\n",
            "fn main() -> int {\n",
            "  const own = trip_first(one(3, 4))\n",
            "  const made = trip_first(trip_make(9, 1))\n",
            "  const localmatch = match one(5, 6) {\n",
            "    one(a, _) => a,\n",
            "  }\n",
            "  const total = own + made + localmatch\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(17), "the run answers its verdict: {err}");
    assert_eq!(out, "17\n17\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked linear struct binds with its move-discipline bit:
/// the consumer constructs the linked linear shape, moves it into the
/// producer's consuming function, and the linearity discipline holds
/// exactly like a local declaration — the fact carrying the bit.
#[test]
fn linked_linear_structs_bind_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes-linear");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (guard, drain)\n",
            "\n",
            "fn main() -> int {\n",
            "  const total = drain(guard { n: 5 })\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(5), "the run answers its verdict: {err}");
    assert_eq!(out, "5\n5\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A lone tag binds through its unit-atom fact: the link walk
/// registers the tag def exactly like a local `tag` declaration, so
/// the consumer constructs, annotates, narrows, and matches over
/// unions of linked tags, and a linked fn's union-typed signature
/// spells — the values crossing both ways over the shared tag
/// mapping the producer's rows seed.
#[test]
fn linked_tag_facts_bind_and_run() {
    let (work, pkg_id) = shapes_fixtures("shapes-tags");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (ping, pong, rally, point)\n",
            "\n",
            "fn main() -> int {\n",
            "  const own: ping | pong = ping\n",
            "  const ownhit = match own {\n",
            "    ping => 1,\n",
            "    pong => 2,\n",
            "  }\n",
            "  const producer = point(rally(5)) + point(rally(-1))\n",
            "  const localmatch = match rally(3) {\n",
            "    ping => 1,\n",
            "    pong => 2,\n",
            "  }\n",
            "  const crossed: ping | pong = rally(2)\n",
            "  var narrowed = 0\n",
            "  if crossed is ping {\n",
            "    narrowed = 4\n",
            "  }\n",
            "  const total = ownhit + producer + localmatch + narrowed\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(9), "the run answers its verdict: {err}");
    // 1 (own construct + match) + 1 + 2 (the producer scores its
    // own values both ways) + 1 (the consumer match over a
    // producer value) + 4 (the is-narrowed member) = 9
    assert_eq!(out, "9\n9\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked payloaded tag binds through its field-signature fact: the
/// struct-shaped atom a local `tag name { field: type }` mints, so the
/// consumer constructs by call form, matches by struct pattern, `is`-
/// narrows, and `?`-propagates over it exactly like the local
/// spelling — the producer's own bodies answering over the same shape,
/// values crossing both ways. The taxonomy face around it crosses
/// beside it: the alias over the linked tags annotates, the box tag's
/// payload field holds the whole union, and the box's static `of`
/// member (an inherent impl over the linked tag) serves the consumer's
/// call — the owner's structural fact the inherent row rides.
#[test]
fn linked_payloaded_tag_facts_bind_and_run() {
    let member = concat!(
        "pub tag perr { pos: int }\n",
        "pub tag uerr\n",
        "pub enum werr {\n",
        "  w_other { msg: string },\n",
        "}\n",
        "pub type lib_err = perr | uerr | werr\n",
        "pub tag berr { payload: lib_err, msg: string }\n",
        "impl berr {\n",
        "  fn of(e: lib_err, msg: string) -> berr {\n",
        "    berr(payload: e, msg: msg)\n",
        "  }\n",
        "}\n",
        "pub fn mk(n: int) -> int | perr {\n",
        "  if n < 0 {\n",
        "    perr(0 - n)\n",
        "  } else {\n",
        "    n\n",
        "  }\n",
        "}\n",
        "pub fn examine(e: int | perr) -> int {\n",
        "  match e {\n",
        "    perr { pos } => pos,\n",
        "    n => n,\n",
        "  }\n",
        "}\n",
        "pub fn classify(e: lib_err) -> string {\n",
        "  match e {\n",
        "    perr { pos } => \"p${pos}\"\n",
        "    uerr => \"u\"\n",
        "    w_other { msg } => \"w${msg}\"\n",
        "  }\n",
        "}\n",
    );
    let (work, pkg_id) = bespoke_pkg("shapes-ptag", member);
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io\n",
            "import @lib (perr, uerr, werr, w_other, berr, lib_err, mk, examine, classify)\n",
            "\n",
            "fn probe(n: int) -> string | perr {\n",
            "  const v = mk(n)?\n",
            "  \"n${v}\"\n",
            "}\n",
            "\n",
            "fn boxed(e: lib_err) -> string {\n",
            "  const b = berr.of(e, \"boundary\")\n",
            "  match b {\n",
            "    berr { payload, msg } => \"${msg}:${classify(payload)}\"\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const propagated = match probe(-6) {\n",
            "    perr { pos } => pos,\n",
            "    s => s.len(),\n",
            "  }\n",
            "  const own: lib_err = perr(9)\n",
            "  const said = classify(own)\n",
            "  const qual = match w_other(msg: \"xy\") {\n",
            "    werr::w_other { msg } => msg.len(),\n",
            "  }\n",
            "  var narrowed = 0\n",
            "  const crossed: int | perr = mk(-2)\n",
            "  if crossed is perr {\n",
            "    narrowed = crossed.pos\n",
            "  }\n",
            "  const hit = match mk(-4) {\n",
            "    perr { pos } => pos,\n",
            "    n => n,\n",
            "  }\n",
            "  println(\"${propagated} ${said} ${qual} ${narrowed} ${hit}\")\n",
            "  println(boxed(uerr))\n",
            "  println(boxed(perr(3)))\n",
            "  propagated + said.len() + qual + narrowed + hit\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(16), "the run answers its verdict: {err}");
    // 6 (the ?-propagated position), p9 (the bare arm's answer), 2 (the
    // qualified case arm), 2 (the is-narrowed position), 4 (the
    // consumer's own match over a producer value) — the two boxed
    // boundary lines answering the alias payload whole, and the return
    // 6 + 2 + 2 + 2 + 4 = 16 echoed after the printlns
    assert_eq!(
        out, "6 p9 2 2 4\nboundary:u\nboundary:p3\n16\n",
        "the payloaded-tag face answers"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The tutorial's cross-package error-surface idiom: a producer alias
/// over the ambient failure taxonomy's whole enums (`io_err | net_err`)
/// crosses the link — each side carries the enum's identity word, the
/// consumer's mint lays it onto its own ambient namespace — so the
/// consumer annotates with the linked alias, `?`-propagates through it,
/// `is`-narrows and matches its members, and the producer's own bodies
/// answer over the same union, exactly like a local alias over local
/// tags. The box composition rides beside it: `?`'s containment absorbs
/// the alias into the ambient box at the boundary.
#[test]
fn the_whole_enum_error_alias_crosses_and_runs() {
    let member = concat!(
        "pub type http_err = io_err | net_err\n",
        "pub fn fetch(port_text: string) -> int | http_err {\n",
        "  port_text.trim().parse_int().map_err((e: parse_err) => io_err::timed_out)?\n",
        "}\n",
        "pub fn say(e: http_err) -> string {\n",
        "  match e {\n",
        "    timed_out => \"timeout\",\n",
        "    refused => \"refused\",\n",
        "    _ => \"other\",\n",
        "  }\n",
        "}\n",
    );
    let (work, pkg_id) = bespoke_pkg("err-alias-whole", member);
    let source = concat!(
        "import @std/io\n",
        "import @lib (http_err, fetch, say)\n",
        "\n",
        "fn widen(port_text: string) -> int | box_err {\n",
        "  fetch(port_text).map_err((e: http_err) => box_err.of(e, \"fetch failed\"))?\n",
        "}\n",
        "\n",
        "fn probe(port_text: string) -> string | http_err {\n",
        "  const v = fetch(port_text)?\n",
        "  \"n${v}\"\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const r = widen(\"80\")\n",
        "  const bad = widen(\"zz\")\n",
        "  if r is box_err {\n",
        "    println(\"boxed ${r.msg}\")\n",
        "  } else {\n",
        "    println(\"port ${r}\")\n",
        "  }\n",
        "  if bad is box_err {\n",
        "    println(\"boxed ${bad.msg}\")\n",
        "  } else {\n",
        "    println(\"port ${bad}\")\n",
        "  }\n",
        "  const crossed = probe(\"zz\")\n",
        "  if crossed is timed_out {\n",
        "    println(\"timeout crossed\")\n",
        "  }\n",
        "  const made: http_err = net_err::refused\n",
        "  if made is refused {\n",
        "    println(say(made))\n",
        "  }\n",
        "  println(say(io_err::timed_out))\n",
        "  0\n",
        "}\n",
    );
    let (code, out, err) = bespoke_run_code(&work, &pkg_id, source);
    assert_eq!(code, Some(0), "the run answers its verdict: {err}");
    // the success side passes through the linked alias, the failure
    // side boxes into the ambient box, the ?-propagated union narrows
    // to the crossed case, and the producer's own match answers the
    // taxonomy's members from both directions
    assert_eq!(
        out, "port 80\nboxed fetch failed\ntimeout crossed\nrefused\ntimeout\n0\n",
        "the whole-enum error alias answers"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The same idiom over the qualified members: each side carries its
/// case's identity (the tail resolved scoped to the head's own case
/// rows), so the partial union crosses as the exact member set the
/// producer spelled — the consumer's match arms exhaust it without a
/// wildcard, the annotation holds a qualified constructor, and the
/// unservable-side refusal keeps its honest class at the alias's own
/// span.
#[test]
fn the_qualified_error_alias_crosses_and_runs() {
    let member = concat!(
        "pub type http_err = io_err::timed_out | net_err::refused\n",
        "pub fn fetch(port_text: string) -> int | http_err {\n",
        "  port_text.trim().parse_int().map_err((e: parse_err) => io_err::timed_out)?\n",
        "}\n",
        "pub fn pick(n: int) -> http_err {\n",
        "  if n < 0 {\n",
        "    io_err::timed_out\n",
        "  } else {\n",
        "    net_err::refused\n",
        "  }\n",
        "}\n",
    );
    let (work, pkg_id) = bespoke_pkg("err-alias-qualified", member);
    let source = concat!(
        "import @std/io\n",
        "import @lib (http_err, fetch, pick)\n",
        "\n",
        "fn widen(port_text: string) -> int | box_err {\n",
        "  fetch(port_text).map_err((e: http_err) => box_err.of(e, \"fetch failed\"))?\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const r = widen(\"80\")\n",
        "  const bad = widen(\"zz\")\n",
        "  if r is box_err {\n",
        "    println(\"boxed ${r.msg}\")\n",
        "  } else {\n",
        "    println(\"port ${r}\")\n",
        "  }\n",
        "  if bad is box_err {\n",
        "    println(\"boxed ${bad.msg}\")\n",
        "  } else {\n",
        "    println(\"port ${bad}\")\n",
        "  }\n",
        "  const made: http_err = pick(1)\n",
        "  match made {\n",
        "    timed_out => println(\"arm timeout\"),\n",
        "    refused => println(\"arm refused\"),\n",
        "  }\n",
        "  const annotated: http_err = io_err::timed_out\n",
        "  if annotated is timed_out {\n",
        "    println(\"narrow timeout\")\n",
        "  }\n",
        "  0\n",
        "}\n",
    );
    let (code, out, err) = bespoke_run_code(&work, &pkg_id, source);
    assert_eq!(code, Some(0), "the run answers its verdict: {err}");
    // the two-member union crosses as spelled: the box boundary, the
    // wildcard-free match exhausting it, and the is-narrow over the
    // consumer's own qualified construction
    assert_eq!(
        out, "port 80\nboxed fetch failed\narm refused\nnarrow timeout\n0\n",
        "the qualified error alias answers"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A side the producer does not serve keeps the alias fact home: the
/// generic sibling names no word any consumer resolves, so the alias
/// selection refuses DS4021 at its own span naming the alias's
/// declaration, while the servable selections of the same import row
/// still bind.
#[test]
fn an_unservable_error_alias_side_refuses_at_the_selection() {
    let member = concat!(
        "pub enum deep[t] {\n",
        "  just { v: t },\n",
        "}\n",
        "pub type bad = deep | io_err\n",
        "pub type http_err = io_err | net_err\n",
        "pub fn fetch(port_text: string) -> int | http_err {\n",
        "  port_text.trim().parse_int().map_err((e: parse_err) => io_err::timed_out)?\n",
        "}\n",
    );
    let (work, pkg_id) = bespoke_pkg("err-alias-refusal", member);
    let source = concat!(
        "import @std/io\n",
        "import @lib (http_err, fetch, bad)\n",
        "\n",
        "fn widen(port_text: string) -> int | box_err {\n",
        "  fetch(port_text).map_err((e: http_err) => box_err.of(e, \"fetch failed\"))?\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const r = widen(\"80\")\n",
        "  if r is box_err {\n",
        "    println(\"boxed ${r.msg}\")\n",
        "  } else {\n",
        "    println(\"port ${r}\")\n",
        "  }\n",
        "  0\n",
        "}\n",
    );
    let entry = bespoke_root(&work, &pkg_id, source);
    let (ok, _, err) = ds(&["run", entry.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the unservable side refuses the run");
    assert!(
        err.contains("DS4021") && err.contains("`bad` cannot bind across packages"),
        "the refusal names the alias at the selection: {err}"
    );
    assert!(
        err.contains("pub type bad = deep | io_err"),
        "the refusal points at the alias's own declaration: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The payloaded-tag crossing serves warm: the cold run compiles the
/// linked member in-process and writes its artifact, the warm run
/// serves the root and the member from disk — the debug markers
/// proving nothing compiled — and the served module answers the cold
/// run's bytes-behavior: the payloaded tag's fact and the producer's
/// own tag row riding the served artifact exactly as the fresh walk
/// laid them.
#[test]
fn the_payloaded_tag_crossing_serves_warm() {
    let member = concat!(
        "pub tag perr { pos: int }\n",
        "pub fn mk(n: int) -> int | perr {\n",
        "  if n < 0 {\n",
        "    perr(0 - n)\n",
        "  } else {\n",
        "    n\n",
        "  }\n",
        "}\n",
    );
    let manifest = "name = \"@lib\"\nversion = \"1.0.0\"\n";
    let work = temp_dir("ptag-warm");
    let lib = work.join("lib");
    write_pkg(&lib, manifest, &[("lib.ds", member)]);
    // the private cache root is the store too, so the fixture installs
    // into it ahead of the runs
    let cache = work.join("cache");
    let (ok, out, err) = ds_env(&cache, None, &[
        "save",
        lib.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the fixture installs (stderr: {err})");
    assert!(
        out.starts_with("saved "),
        "the install reports its identity: {out}"
    );
    let pkg_id = bundle_identity(manifest, &[("lib.ds", member)]).to_string();
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @lib (mk, perr)\n",
            "\n",
            "fn main() -> () {\n",
            "  const hit = match mk(-4) {\n",
            "    perr { pos } => pos,\n",
            "    n => n,\n",
            "  }\n",
            "  const made: int | perr = perr(2)\n",
            "  const said = match made {\n",
            "    perr { pos } => pos,\n",
            "    n => n,\n",
            "  }\n",
            "  println(\"${hit} ${said}\")\n",
            "  println(\"${hit + said}\")\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    // the cold run: the root misses and the linked member misses,
    // compiling in-process
    let (ok, cold, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the cold run succeeds (stderr: {err})");
    assert_eq!(cold, "4 2\n6\n");
    assert!(err.contains("ds run cache: miss"), "the root misses: {err}");
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        1,
        "the linked member misses cold: {err}"
    );

    // the warm run: the root serves and the member serves from disk,
    // nothing compiles, and the payloaded-tag crossing answers the
    // cold run's output byte for byte
    let (ok, warm, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm run succeeds (stderr: {err})");
    assert_eq!(warm, cold, "the warm run prints the cold output");
    assert!(err.contains("ds run cache: hit"), "the root serves: {err}");
    assert_eq!(
        err.matches("ds dep cache: hit").count(),
        1,
        "the linked member serves from disk: {err}"
    );
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        0,
        "no member recompiles on the warm run: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A deinit-carrying struct crosses the link seam: the crossed fact
/// carries the producer's `$deinit` body's table index, the consumer's
/// claim set admits the foreign def, and every claim site — a
/// re-store's displaced value, a return-transferred binding, a
/// tuple-element claim, and a value alive to the frame's exit — fires
/// the linked hook exactly once through the plain-CALL foreign FuncRef.
#[test]
fn the_deinit_bodies_cross_and_run() {
    let (work, pkg_id) = bespoke_pkg(
        "deinit-cross",
        concat!(
            "pub struct counter: ~Copyable {\n",
            "  id: int\n",
            "  deinit { println(\"dying ${self.id}\") }\n",
            "}\n",
            "impl counter {\n",
            "  fn make(id: int) -> counter {\n",
            "    counter { id: id }\n",
            "  }\n",
            "}\n",
        ),
    );
    let (ok, out, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @std/io\n",
            "import @lib (counter)\n",
            "\n",
            "fn pass() -> counter {\n",
            "  counter.make(4)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  var a = counter.make(1)\n",
            "  a = counter.make(2)\n",
            "  const b = pass()\n",
            "  var (c, n) = (counter.make(5), 7)\n",
            "  println(\"lived ${a.id + b.id + n}\")\n",
            "  0\n",
            "}\n",
        ),
    );
    assert!(ok, "the deinit crossing run exits 0 (stderr: {err})");
    // the re-store's displaced value fires in-body; the survivors (the
    // re-stored binding, the transferred one, the tuple's element) fire
    // at the frame's exit, once each
    // the declared int answer prints under the switch beside the fires
    assert_eq!(out, "dying 1\nlived 13\ndying 2\ndying 4\ndying 5\n0\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The deinit crossing serves warm: the cold run compiles the root and
/// the linked member, the warm run serves both from disk, and the
/// output answers the cold run byte for byte — the crossed hook index
/// riding the fact row the surface already carries, so the served
/// prefix replays the same mint.
#[test]
fn the_deinit_crossing_serves_warm() {
    let member = concat!(
        "pub struct counter: ~Copyable {\n",
        "  id: int\n",
        "  deinit { println(\"dying ${self.id}\") }\n",
        "}\n",
        "impl counter {\n",
        "  fn make(id: int) -> counter {\n",
        "    counter { id: id }\n",
        "  }\n",
        "}\n",
    );
    let manifest = "name = \"@lib\"\nversion = \"1.0.0\"\n";
    let work = temp_dir("deinit-warm");
    let lib = work.join("lib");
    write_pkg(&lib, manifest, &[("cnt.ds", member)]);
    let cache = work.join("cache");
    let (ok, _, err) = ds_env(&cache, None, &[
        "save",
        lib.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the fixture installs (stderr: {err})");
    let pkg_id = bundle_identity(manifest, &[("cnt.ds", member)]).to_string();
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @lib (counter)\n",
            "\n",
            "fn main() -> int {\n",
            "  var a = counter.make(7)\n",
            "  println(\"held ${a.id}\")\n",
            "  0\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, cold, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the cold run succeeds (stderr: {err})");
    // the declared int answer prints under the switch beside the fires
    assert_eq!(cold, "held 7\ndying 7\n0\n");
    assert!(err.contains("ds run cache: miss"), "the root misses: {err}");
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        1,
        "the linked member misses cold: {err}"
    );

    let (ok, warm, err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm run succeeds (stderr: {err})");
    assert_eq!(warm, cold, "the warm run prints the cold output");
    assert!(err.contains("ds run cache: hit"), "the root serves: {err}");
    assert_eq!(
        err.matches("ds dep cache: hit").count(),
        1,
        "the linked member serves from disk: {err}"
    );
    assert_eq!(
        err.matches("ds dep cache: miss").count(),
        0,
        "no member recompiles on the warm run: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The producer's own gate refuses a deinit body the death doors could
/// not drive: a trap row inside the hook would refuse at its driver on
/// every teardown door, so the member compile refuses naming the
/// struct at the member's own occurrence, before any consumer sees a
/// hook it cannot fire.
#[test]
fn a_trap_deinit_body_keeps_the_producer_refusal() {
    let manifest = "name = \"@lib\"\nversion = \"1.0.0\"\n";
    let work = temp_dir("deinit-trap");
    let pkg = work.join("lib");
    let member = concat!(
        "pub struct bad: ~Copyable {\n",
        "  id: int\n",
        "  deinit { panic(\"no\") }\n",
        "}\n",
    );
    write_pkg(&pkg, manifest, &[("bad.ds", member)]);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the trap-body save refuses");
    assert!(
        err.contains("struct `bad`'s deinit body cannot cross packages"),
        "the refusal names the struct's gate (stderr: {err})"
    );
    assert!(
        err.contains("a death door refuses at its driver"),
        "the refusal names the seam (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A generic deinit-carrying struct keeps its selection refusal: the
/// declaration's fact refuses whole (the vocabulary spells no generic
/// shape), so the consumer's import refuses naming the artifact tier
/// and the CALL_GENERIC seam stays the local generic carrier's own.
#[test]
fn the_generic_deinit_struct_keeps_its_selection_refusal() {
    let (work, pkg_id) = bespoke_pkg(
        "deinit-generic",
        concat!(
            "pub struct gcell[t]: ~Copyable {\n",
            "  v: t\n",
            "  deinit { () }\n",
            "}\n",
        ),
    );
    let (ok, out, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @lib (gcell)\n",
            "\n",
            "fn main() -> int {\n",
            "0\n",
            "}\n",
        ),
    );
    assert!(!ok, "the generic carrier's selection refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("DS4021") && err.contains("layout and tag rows are the artifact round"),
        "the refusal names the tier (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked deinit value crosses the container doors: the fact's index
/// word carries the producer's declaring module beside its table index,
/// so the channel delivery, the deadline loss, the channel death, the
/// box store's displaced value, the take-out, and the lambda capture
/// each fire the producer's hook exactly once — the same stamp a local
/// payload stages, resolved through the declaring module's own table.
#[test]
fn the_container_doors_fire_a_linked_deinit_once() {
    let (work, pkg_id) = bespoke_pkg(
        "deinit-doors",
        concat!(
            "pub struct counter: ~Copyable {\n",
            "  id: int\n",
            "  deinit { println(\"dying ${self.id}\") }\n",
            "}\n",
            "impl counter {\n",
            "  fn make(id: int) -> counter {\n",
            "    counter { id: id }\n",
            "  }\n",
            "}\n",
        ),
    );
    // the delivery, the box, and the capture doors over one root: the
    // sent value's hook fires at the receiver's end, the store's
    // displaced value at the set, the taken value at its scope end,
    // and the captured value at the child frame's end — the capture
    // moves the claim into the child, so the body's print reads the
    // live value and the hook fires when the child's frame dies
    let (ok, out, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @std/io\n",
            "import @lib (counter)\n",
            "\n",
            "fn main() -> int {\n",
            "  const ch = chan[counter](1)\n",
            "  const _ = nursery {\n",
            "    spawn {\n",
            "      const got = ch.recv()\n",
            "      match got {\n",
            "        none => {}\n",
            "        got => println(\"recv got ${got.id}\")\n",
            "      }\n",
            "    }\n",
            "    spawn {\n",
            "      ch.send(counter.make(2))\n",
            "    }\n",
            "  }\n",
            "  println(\"delivered\")\n",
            "  const b = box[counter](counter.make(3))\n",
            "  b.set(counter.make(4))\n",
            "  const taken = b.unbox()\n",
            "  println(\"held ${taken.id}\")\n",
            "  const f = counter.make(5)\n",
            "  const _ = nursery {\n",
            "    spawn {\n",
            "      const g = f\n",
            "      println(\"captured ${g.id}\")\n",
            "    }\n",
            "  }\n",
            "  println(\"captured\")\n",
            "  0\n",
            "}\n",
        ),
    );
    assert!(ok, "the container doors run clean (stderr: {err})");
    assert_eq!(
        out,
        concat!(
            "recv got 2\ndying 2\ndelivered\ndying 3\nheld 4\n",
            "captured 5\ndying 5\ncaptured\ndying 4\n0\n",
        ),
        "every door fires the producer's hook exactly once: {out}"
    );
    // the loss doors: the deadline send's refused payload fires at the
    // loss, the buffered value at the channel's own death
    let (ok, out, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @std/io\n",
            "import @lib (counter)\n",
            "\n",
            "fn main() -> int {\n",
            "  const ch = chan[counter](1)\n",
            "  ch.send(counter.make(1))\n",
            "  const _ = ch.send_deadline(1000, counter.make(2)).err((e) => 0)\n",
            "  println(\"after deadline\")\n",
            "  0\n",
            "}\n",
        ),
    );
    assert!(ok, "the loss doors run clean (stderr: {err})");
    assert_eq!(
        out, "dying 2\ndying 1\nafter deadline\n0\n",
        "the loss and death doors fire once each: {out}"
    );
    // the local faces keep their bytes: a root declaring the same
    // struct locally answers the delivery, box, and capture doors
    // byte for byte like the linked crossing
    let (ok, local, err) = bespoke_run(
        &work,
        &pkg_id,
        concat!(
            "import @std/io\n",
            "\n",
            "struct counter: ~Copyable {\n",
            "  id: int\n",
            "  deinit { println(\"dying ${self.id}\") }\n",
            "}\n",
            "\n",
            "fn make(id: int) -> counter {\n",
            "  counter { id: id }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const ch = chan[counter](1)\n",
            "  const _ = nursery {\n",
            "    spawn {\n",
            "      const got = ch.recv()\n",
            "      match got {\n",
            "        none => {}\n",
            "        got => println(\"recv got ${got.id}\")\n",
            "      }\n",
            "    }\n",
            "    spawn {\n",
            "      ch.send(make(2))\n",
            "    }\n",
            "  }\n",
            "  println(\"delivered\")\n",
            "  const b = box[counter](make(3))\n",
            "  b.set(make(4))\n",
            "  const taken = b.unbox()\n",
            "  println(\"held ${taken.id}\")\n",
            "  const f = make(5)\n",
            "  const _ = nursery {\n",
            "    spawn {\n",
            "      const g = f\n",
            "      println(\"captured ${g.id}\")\n",
            "    }\n",
            "  }\n",
            "  println(\"captured\")\n",
            "  0\n",
            "}\n",
        ),
    );
    assert!(ok, "the local doors run clean (stderr: {err})");
    assert_eq!(
        local,
        concat!(
            "recv got 2\ndying 2\ndelivered\ndying 3\nheld 4\n",
            "captured 5\ndying 5\ncaptured\ndying 4\n0\n",
        ),
        "the local faces keep their bytes: {local}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The json face binds at a std-declaring root: the reserved package's
/// entry and the root's own ambient declaration are one declaration by
/// construction, so the selection records the shared identity instead
/// of refusing (the shadowing DS4021 the gate kept for genuinely
/// different local declarations), the linked `parse_json` signature
/// spells the shared heads in the union position (`json | parse_err`),
/// the case labels and the qualified case spelling resolve over the
/// ambient's own case defs, and a warm run serves the cold bytes.
#[test]
fn the_json_face_binds_at_the_std_declaring_root() {
    let work = temp_dir("std-json-face");
    let cache = test_cache();
    let file = work.join("app.ds");
    fs::write(
        &file,
        concat!(
            "import @std (json, parse_json, to_json, json_as_string)\n",
            "\n",
            "fn dig(v: json | parse_err) -> string {\n",
            "  match v {\n",
            "    json_int { value } => \"i${value}\",\n",
            "    json_string { value } => value,\n",
            "    parse_err { pos, path } => \"e${pos}\",\n",
            "    json_null => \"null\",\n",
            "    _ => \"other\",\n",
            "  }\n",
            "}\n",
            "\n",
            "fn qual(v: json | parse_err) -> int {\n",
            "  match v {\n",
            "    json::json_int { value } => value,\n",
            "    _ => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  println(dig(parse_json(\"42\")))\n",
            "  println(dig(parse_json(\"[ oops\")))\n",
            "  println(dig(json_int(value: 3)))\n",
            "  println(json_null.to_json())\n",
            "  println(str(qual(parse_json(\"7\"))))\n",
            "  println(str(parse_json(\"{}\") is json))\n",
            "}\n",
        ),
    )
    .expect("the script writes");
    let entry = file.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the json face run exits 0 (stderr: {err})");
    assert!(
        !err.contains("DS4021") && !err.contains("shadows"),
        "the shared face binds without the shadowing refusal or warning: {err}"
    );
    // the linked parser's own signature crossing the shared union (42
    // the int case, 2 the parse position), the root's own construction
    // and serializer answering over the ambient's members, the
    // qualified case arm, and the `is json` narrowing
    assert_eq!(out, "i42\ne2\ni3\nnull\n7\ntrue\n", "the json face answers");
    let (warm_ok, warm_out, warm_err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(warm_ok, "the warm run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the warm run serves the cold artifact (stderr: {warm_err})"
    );
    assert_eq!(warm_out, out, "the served run answers the fresh bytes");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The derive pair's source the std-declaring readings run: the derive
/// over the root's own struct, the round trip through the driver's
/// typed readers and its serializer, the driver seed's static call, and
/// the free serializer's dot spelling over a shared-typed receiver.
const JSON_DERIVE_APP: &str = concat!(
    "import @std (json, parse_json, to_json)\n",
    "\n",
    "#[derive(to_json, from_json, show)]\n",
    "struct point {\n",
    "  x: int,\n",
    "  label: string,\n",
    "}\n",
    "\n",
    "fn roundtrip(text: string) -> string | parse_err {\n",
    "  const doc = parse_json(text)\n",
    "  match doc {\n",
    "    parse_err { pos, path } => parse_err(pos: pos, path: path),\n",
    "    j => {\n",
    "      const back = point.from_json(j)\n",
    "      match back {\n",
    "        parse_err { pos, path } => parse_err(pos: pos, path: path),\n",
    "        b => point.to_json(b).to_json(),\n",
    "      }\n",
    "    },\n",
    "  }\n",
    "}\n",
    "\n",
    "fn main() -> () {\n",
    "  const p = point { x: 3, label: \"hi\" }\n",
    "  println(point.to_json(p).to_json())\n",
    "  match roundtrip(\"{\\\"x\\\":7,\\\"label\\\":\\\"yo\\\"}\") {\n",
    "    parse_err { pos, path } => println(\"err ${pos}\"),\n",
    "    s => println(s),\n",
    "  }\n",
    "  println(json.default().to_json())\n",
    "  println(json_int(value: 3).to_json())\n",
    "}\n",
);

/// The derive pair reaches the json driver's synthesis at a
/// std-declaring root: `#[derive(to_json, from_json, show)]` over the
/// root's own struct synthesizes over the shared `json` head and the
/// ambient driver traits, the encode/decode round trip answers through
/// the type-keyed seam, and the ambient's own inherent json member
/// (the driver seed) serves the static call the linked row lost to.
#[test]
fn the_json_derive_synthesizes_at_the_std_declaring_root() {
    let work = temp_dir("std-json-derive");
    let file = work.join("app.ds");
    fs::write(&file, JSON_DERIVE_APP).expect("the script writes");
    let entry = file.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(ok, "the derive run exits 0 (stderr: {err})");
    // the derive's own encode, the round trip's re-encode, the driver
    // seed the ambient's own impl carries (json_null), and the free
    // serializer's dot spelling over the shared head
    assert_eq!(
        out, "{\"x\":3,\"label\":\"hi\"}\n{\"x\":7,\"label\":\"yo\"}\nnull\n3\n",
        "the derive pair answers over the shared face"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The same derive pair at a package root over the shrunk ambient core:
/// the ambient's own inherent seed row crosses onto the root's registry
/// over the shared owner (`json.default()` answers), the linked driver
/// traits serve the synthesize walk, the round trip re-encodes, and the
/// free serializer's dot spelling keeps its containment over the shared
/// head the linked signature spells.
#[test]
fn the_json_derive_synthesizes_at_the_std_declaring_package_root() {
    let work = temp_dir("std-json-derive-pkg");
    let (_package, std_id, ver) = std_package_facts();
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        JSON_DERIVE_APP,
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&work.join("cache"), None, &["run", "--print-result", entry]);
    assert!(ok, "the package-root derive run exits 0 (stderr: {err})");
    assert_eq!(
        out, "{\"x\":3,\"label\":\"hi\"}\n{\"x\":7,\"label\":\"yo\"}\nnull\n3\n",
        "the derive pair answers over the linked face"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A root's own inherent member over the shared driver head wins the
/// name under the root-over-deps layering, named like every other root
/// shadow: the linked seed row loses its row with the DS2052 warning
/// naming the action, the root's body serves the static call, and the
/// face's other rows keep crossing beside it.
#[test]
fn a_root_impl_member_over_the_shared_head_shadows_with_the_warning() {
    let work = temp_dir("std-json-shadow");
    let (_package, std_id, ver) = std_package_facts();
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        concat!(
            "import @std (json, to_json)\n",
            "\n",
            "impl json {\n",
            "  fn default() -> json { json_int(value: 9) }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  println(json.default().to_json())\n",
            "  println(json_int(value: 4).to_json())\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&work.join("cache"), None, &["run", "--print-result", entry]);
    assert!(ok, "the shadowing run exits 0 (stderr: {err})");
    assert!(
        err.contains("DS2052") && err.contains("shadows") && err.contains("@std"),
        "the root shadow is named with the linked row's package: {err}"
    );
    assert_eq!(out, "9\n4\n", "the root's body serves the static call");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The error-box face's source the std-declaring roots run: the
/// `any_err` alias in annotation and signature positions, the entering
/// `box_err.of` call, the box tag carrying the union in its payload
/// field (construction, the field match reading the class, the
/// is-narrow), and `?` routing the box member out to the boundary fn's
/// return union.
const BOX_FACE_APP: &str = concat!(
    "import @std (any_err, box_err, parse_json, to_json)\n",
    "\n",
    "fn render(e: any_err) -> string {\n",
    "  match e {\n",
    "    parse_err { pos, path } => \"parse ${pos}\",\n",
    "    io_other { msg } => \"io ${msg}\",\n",
    "    utf8_err => \"utf8\",\n",
    "    _ => \"other\",\n",
    "  }\n",
    "}\n",
    "\n",
    "fn boundary(text: string) -> string | box_err {\n",
    "  const doc = parse_json(text).map_err((e: parse_err) => box_err.of(e, \"bad doc\"))?\n",
    "  to_json(doc)\n",
    "}\n",
    "\n",
    "fn main() -> () {\n",
    "  match boundary(\"{ \\\"a\\\": 1 }\") {\n",
    "    box_err { payload, msg } => println(\"boxed ${msg}\"),\n",
    "    s => println(s),\n",
    "  }\n",
    "  println(render(parse_err(pos: 7, path: \"\")))\n",
    "  match boundary(\"{ broken\") {\n",
    "    box_err { payload, msg } => println(\"boxed ${msg} ${render(payload)}\"),\n",
    "    s => println(s),\n",
    "  }\n",
    "  const boxed = box_err(payload: parse_err(pos: 3, path: \"\"), msg: \"deep\")\n",
    "  if boxed.payload is parse_err {\n",
    "    println(\"is parse\")\n",
    "  }\n",
    "  const aliased: any_err = parse_err(pos: 0, path: \"\")\n",
    "  println(render(aliased))\n",
    "}\n",
);

/// The error box face binds at a std-declaring root: the surface
/// entries carry the facts at last (the alias composing over the
/// payloaded floor tags' own rows, the box tag's payload spelling the
/// union over them), the shared records answer the session ambient's
/// own declarations, the box's static inherent member enters the
/// boundary's box site, and the payload extracts per member. No
/// DS4021, no shadowing warning.
#[test]
fn the_error_box_face_binds_at_the_std_declaring_root() {
    let work = temp_dir("std-box-face");
    let cache = test_cache();
    let file = work.join("app.ds");
    fs::write(&file, BOX_FACE_APP).expect("the script writes");
    let entry = file.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the box face run exits 0 (stderr: {err})");
    assert!(
        !err.contains("DS4021") && !err.contains("shadows"),
        "the face binds without the refusal or warning: {err}"
    );
    assert_eq!(
        out,
        concat!(
            "{\"a\":1}\n",
            "parse 7\n",
            "boxed bad doc parse 2\n",
            "is parse\n",
            "parse 0\n",
        ),
        "the box face answers"
    );
    let (warm_ok, warm_out, warm_err) = ds_debug(&cache, &["run", "--print-result", entry]);
    assert!(warm_ok, "the warm run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the warm run serves the cold artifact (stderr: {warm_err})"
    );
    assert_eq!(warm_out, out, "the served run answers the fresh bytes");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The same face at a package root over the shrunk ambient core: the
/// floor tags the ambient owns bind as shared records while the face's
/// own declarations mint through the link, the Named words in their
/// facts resolving against the shared records' defs — and the linked
/// inherent row serves the entering call the minted owner's registry
/// keys.
#[test]
fn the_error_box_face_binds_at_the_std_declaring_package_root() {
    let work = temp_dir("std-box-pkg");
    let (_package, std_id, ver) = std_package_facts();
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        BOX_FACE_APP,
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&work.join("cache"), None, &["run", "--print-result", entry]);
    assert!(ok, "the package-root box face run exits 0 (stderr: {err})");
    assert!(
        !err.contains("DS4021") && !err.contains("shadows"),
        "the face mints without the refusal or warning: {err}"
    );
    assert_eq!(
        out,
        concat!(
            "{\"a\":1}\n",
            "parse 7\n",
            "boxed bad doc parse 2\n",
            "is parse\n",
            "parse 0\n",
        ),
        "the minted face answers"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The datetime face binds at a std-declaring root: the struct's own
/// selection joins the fns' (the shared record answering the session
/// ambient's own declaration), the constructor answers, and the field
/// reads spell the parts.
#[test]
fn the_datetime_face_binds_at_the_std_declaring_root() {
    let work = temp_dir("std-datetime-face");
    let cache = test_cache();
    let file = work.join("app.ds");
    fs::write(
        &file,
        concat!(
            "import @std (datetime, utc_datetime, datetime_str)\n",
            "\n",
            "fn main() -> () {\n",
            "  const t = utc_datetime(0)\n",
            "  println(datetime_str(t))\n",
            "  println(\"${t.year}-${t.month}-${t.day} wd ${t.weekday}\")\n",
            "  const zero: datetime = utc_datetime(0)\n",
            "  println(str(zero.weekday))\n",
            "}\n",
        ),
    )
    .expect("the script writes");
    let entry = file.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the datetime face run exits 0 (stderr: {err})");
    assert!(
        !err.contains("DS4021") && !err.contains("shadows"),
        "the face binds without the refusal or warning: {err}"
    );
    assert_eq!(
        out, "1970-01-01T00:00:00\n1970-1-1 wd 4\n4\n",
        "the datetime face answers"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A root's own inherent impl over a linked type wins each member name
/// it spells with the DS2052 shadowing warning (the root-over-deps
/// layering, untouched by the reserved package's shared records): the
/// linked member loses its row, the call sites keep the root's body,
/// and the linked producer's own bodies serve beside it.
#[test]
fn the_root_impl_member_shadows_the_linked_one_with_the_warning() {
    let member = concat!(
        "pub tag perr { pos: int }\n",
        "impl perr {\n",
        "  fn of(n: int) -> perr { perr(pos: n) }\n",
        "}\n",
        "pub fn mk(n: int) -> int | perr {\n",
        "  if n < 0 {\n",
        "    perr(pos: 0 - n)\n",
        "  } else {\n",
        "    n\n",
        "  }\n",
        "}\n",
    );
    let (work, pkg_id) = bespoke_pkg("shadow-of", member);
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io\n",
            "import @lib (perr, mk)\n",
            "\n",
            "impl perr {\n",
            "  fn of(n: int) -> perr { perr(pos: 0 - n) }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  const p = perr.of(5)\n",
            "  println(str(p.pos))\n",
            "  match mk(-2) {\n",
            "    perr { pos } => println(\"e${pos}\"),\n",
            "    n => println(\"${n}\"),\n",
            "  }\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(ok, "the shadowing run exits 0 (stderr: {err})");
    assert!(
        err.contains("DS2052") && err.contains("shadows") && err.contains("`of`"),
        "the warning names the winner and the loser: {err}"
    );
    // the primary span sits at the root's own member (the site the
    // action names), the linked member demoted to the secondary label
    assert!(
        err.contains("the winning local member") && err.contains("the shadowed linked member"),
        "the render labels both sides: {err}"
    );
    let warning = &err[err.find("warning[DS2052]").expect("the warning renders")..];
    let site = warning
        .lines()
        .find(|line| line.trim_start().starts_with("-->"))
        .expect("the warning names a primary site");
    assert!(
        site.contains("app.ds"),
        "the primary span sits at the root's own member, not the producer's: {err}"
    );
    // the root's own `of` answers (the negated position), the linked
    // producer's own `mk` body serving beside it
    assert_eq!(out, "-5\ne2\n", "the root's member wins the name");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// An empty linked enum binds its name and now solves it like the
/// local spelling (the empty case rows ride the fact, so the
/// name-solved head the local empty enum gained holds on the consumer
/// side too): uninhabited, no value crossing, an annotation boundary
/// naming it checking clean.
#[test]
fn an_empty_linked_enum_binds_its_name() {
    let (work, pkg_id) = shapes_fixtures("shapes-empty");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @shapes (hollow)\n",
            "\n",
            // the return annotation names the linked empty enum: the
            // name solves across the link, the diverging body never
            // hands it a value (a never-typed parameter refuses under
            // the bottom rule)
            "fn give_up() -> hollow { exit(1) }\n",
            "\n",
            "fn main() -> int {\n",
            "  7\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(7), "the empty-enum name solves: {err}");
    assert_eq!(out, "7\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The type shapes the vocabulary cannot spell and the names a local
/// declaration or the consumer itself owns keep their refusals at the
/// same walk: a generic enum, a generic
/// struct, and a struct with a field outside the word
/// vocabulary each carry no fact; a generic alias — a declaration
/// resolving through use-site arguments — carries none the same way;
/// a locally declared spelling of a linked type name refuses both at
/// the type's selection and at any linked signature naming it — the
/// local would mis-shape every spelling — and a case selection whose
/// enum refused the same way names its enum. A deinit-carrying struct
/// crosses beside its hook index (its own card), so its selection
/// binds.
#[test]
fn the_uncarried_type_shapes_refuse() {
    let (work, pkg_id) = shapes_fixtures("shapes-tiers");
    let root_manifest = shapes_root_manifest(&pkg_id);
    for (tag, source, refused) in [
        (
            "generic-enum",
            concat!(
                "import @shapes (mixed)\n",
                "\n",
                "fn main() -> int {\n",
                "7\n",
                "}\n",
            ),
            "layout and tag rows are the artifact round",
        ),
        (
            "generic-struct",
            concat!(
                "import @shapes (slot)\n",
                "\n",
                "fn main() -> int {\n",
                "7\n",
                "}\n",
            ),
            "layout and tag rows are the artifact round",
        ),
        (
            "generic-alias",
            concat!(
                "import @shapes (wide)\n",
                "\n",
                "fn main() -> int {\n",
                "7\n",
                "}\n",
            ),
            "layout and tag rows are the artifact round",
        ),
        (
            "local-collision",
            concat!(
                "import @shapes (cellrow)\n",
                "\n",
                "struct cellrow {\n",
                "  x: int,\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "7\n",
                "}\n",
            ),
            "this package already declares `cellrow`",
        ),
        (
            "case-of-colliding-enum",
            concat!(
                "import @shapes (red)\n",
                "\n",
                "enum shade {\n",
                "  red,\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "7\n",
                "}\n",
            ),
            "its enum `shade` did not bind",
        ),
        (
            "signature-over-collision",
            concat!(
                "import @shapes (make)\n",
                "\n",
                "struct cellrow {\n",
                "  x: int,\n",
                "}\n",
                "\n",
                "fn main() -> int {\n",
                "7\n",
                "}\n",
            ),
            "a linked type whose name this package or another linked package already owns",
        ),
    ] {
        let root = write_root(&work, &root_manifest, source);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8");
        let (ok, out, err) = ds(&["run", "--print-result", entry]);
        assert!(!ok, "the {tag} selection refuses");
        assert_eq!(out, "");
        assert!(
            err.contains(refused),
            "the {tag} refusal names its tier (stderr: {err})"
        );
        fs::remove_dir_all(&root).expect("the temp tree removes");
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// An inherent impl over a linked type binds and dispatches: the
/// minted def answers the layout seams, so the consumer's own impl
/// members register under the linked name and select against the
/// minted atom exactly like a local impl — the body compiling in this
/// package.
#[test]
fn an_impl_over_a_linked_type_dispatches() {
    let (work, pkg_id) = shapes_fixtures("shapes-impl");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (cellrow, make)\n",
            "\n",
            "impl cellrow {\n",
            "  fn bump(self) -> int {\n",
            "    self.n + 1\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const total = make(4).bump()\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(5), "the run answers its verdict: {err}");
    assert_eq!(out, "5\n5\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The richer alias and union words cross: a
/// linked alias whose body names a declared type of the same member
/// (`cells = list[cellrow]`), an alias chain expanding through another
/// alias (`chain = words`), a union-body alias (`either = int |
/// string`), and a linked struct whose field holds a partial
/// case-subset union (`partisan`'s `red | green`) — the consumer
/// annotates through the aliases, constructs and matches over the
/// subset, and passes its values through the producer's own
/// subset-taking functions, the signature naming the alias binding
/// the same way.
#[test]
fn the_alias_bodies_and_the_subset_union_cross() {
    let (work, pkg_id) = shapes_fixtures("shapes-richer");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (cellrow, shade, red, green, make, chain, either, cells, head_of)\n",
            "import @shapes (partisan, mk_partisan, tally)\n",
            "\n",
            "fn main() -> int {\n",
            "  const made = mk_partisan(1)\n",
            "  var total = tally(made)\n",
            "  const own = partisan { pick: green }\n",
            "  const sub = match own.pick {\n",
            "    red => 10,\n",
            "    green => 20,\n",
            "  }\n",
            "  total = total + sub\n",
            "  const xs: cells = [make(3)]\n",
            "  total = total + head_of(xs)\n",
            "  const words: chain = [\"one\", \"two\"]\n",
            "  total = total + words.len()\n",
            "  const e: either = \"hi\"\n",
            "  if e is string { total = total + e.len() } else { total = total + 1000 }\n",
            "  println(\"${total}\")\n",
            "  total\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(33), "the run answers its verdict: {err}");
    // tally(made) = 6 (green), the subset match adds 20, head_of adds
    // 3, the chain list's len 2, and the string-narrowed either adds
    // 2 — 33 in all, the run echoing the entry's return after the
    // println
    assert_eq!(out, "33\n33\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Comptime reflection reads a linked type: the mint's
/// declaration products are the consuming compile's own, so `fields`
/// and `type_name` answer over a linked struct and a linked enum's
/// cases — the reflection projection consulting the foreign name
/// index the install filled.
#[test]
fn comptime_reflection_reads_a_linked_type() {
    let (work, pkg_id) = shapes_fixtures("shapes-reflect");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @std/io\n",
            "import @shapes (cellrow, shade)\n",
            "\n",
            "fn width(comptime t: type) -> int {\n",
            "  var n = 0\n",
            "  for f in fields(t) {\n",
            "    n += 1\n",
            "  }\n",
            "  n\n",
            "}\n",
            "\n",
            "fn label(comptime t: type) -> string {\n",
            "  type_name(t)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const fields_of_cell = width(cellrow)\n",
            "  const cases_of_shade = width(shade)\n",
            "  const named = label(cellrow)\n",
            "  println(\"${named} ${fields_of_cell} ${cases_of_shade}\")\n",
            "  fields_of_cell + cases_of_shade\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(10), "the run answers its verdict: {err}");
    // cellrow carries seven fields; shade's entry carries one record per
    // case (red, green, blue)
    assert_eq!(out, "cellrow 7 3\n10\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The linked type's remaining receiver seam refuses at the check:
/// a bare linked type name as a dot-call receiver enters the type-keyed
/// tier, so a member the type does not carry answers the checker's own
/// refusal — the same wording the local spelling meets — instead of
/// sailing past the check into the lowering's catch-all.
#[test]
fn the_linked_type_receiver_seam_refuses_at_the_check() {
    let (work, pkg_id) = shapes_fixtures("shapes-seams");
    let root_manifest = shapes_root_manifest(&pkg_id);
    let (tag, source, refused) = (
        "linked-receiver-member",
        concat!(
            "import @shapes (cellrow)\n",
            "\n",
            "fn main() -> int {\n",
            "  cellrow.len()\n",
            "}\n",
        ),
        "type `cellrow` carries no member `len`",
    );
    let root = write_root(&work, &root_manifest, source);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "the {tag} seam refuses");
    assert_eq!(out, "");
    assert!(
        err.contains(refused),
        "the {tag} refusal names its seam (stderr: {err})"
    );
    fs::remove_dir_all(&root).expect("the temp tree removes");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// `ds save` refuses a root with no .ds source and a root with no
/// manifest, each with one clean line.
#[test]
fn save_refuses_empty_roots() {
    let work = temp_dir("save-empty");
    let bare = work.join("bare");
    fs::create_dir_all(&bare).expect("the bare dir creates");
    fs::write(
        bare.join("ds.pkg"),
        "name = \"bare\"\nversion = \"1.0.0\"\n",
    )
    .expect("the manifest writes");
    let (ok, out, err) = ds(&["save", bare.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "a root with no source exits nonzero");
    assert_eq!(out, "");
    assert!(err.contains("no .ds source member"), "stderr: {err}");

    let empty = work.join("empty");
    fs::create_dir_all(&empty).expect("the empty dir creates");
    let (ok, _, err) = ds(&["save", empty.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "a root with no manifest exits nonzero");
    assert!(err.contains("no .ds source member"), "stderr: {err}");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A source with no manifest beside it keeps the plain script path: the
/// run succeeds with the package machinery never engaging.
#[test]
fn a_plain_script_beside_no_manifest_runs_as_today() {
    let work = temp_dir("plain");
    let dir = work.join("plain");
    fs::create_dir_all(&dir).expect("the dir creates");
    let source = dir.join("main.ds");
    fs::write(&source, "fn main() -> int {\n7\n}\n").expect("the source writes");
    let (code, out, err) = ds_code(&[
        "run",
        "--print-result",
        source.to_str().expect("temp path is UTF-8"),
    ]);
    assert_eq!(
        code,
        Some(7),
        "the plain script runs and answers its verdict: {err}",
    );
    assert_eq!(out, "7\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The duplicate module alias a package run refuses cleanly: two
/// `import @std as a` keep the first binding and report one DS4022 —
/// the second import never mints a module id over an unpushed slot, so
/// the qualified use resolves instead of the resolver indexing out of
/// bounds.
#[test]
fn a_duplicate_module_alias_refuses_cleanly_at_a_run() {
    let work = temp_dir("dup-alias");
    let root = work.join("root");
    write_pkg(&root, "name = \"app\"\nversion = \"0.1.0\"\n", &[(
        "app.ds",
        concat!(
            "import @std as a\n",
            "import @std as a\n",
            "\n",
            "fn main() -> int {\n",
            "  a.println(\"hi\")\n",
            "  0\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("path is UTF-8"),
    ]);
    assert!(!ok, "the duplicate-alias run exits nonzero");
    assert_eq!(out, "");
    assert!(
        err.contains("DS4022"),
        "the refusal names the duplicate: {err}"
    );
    assert!(!err.contains("panicked"), "no resolver panic: {err}");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A package source-importing itself refuses with the cycle error: the
/// edge lives in the linked member's `import`, not the manifest
/// `[deps]` graph whose cycle refusal never sees it, so the link walk
/// itself must refuse instead of recursing without bound.
#[test]
fn a_self_importing_package_refuses_with_the_cycle_error() {
    let work = temp_dir("self-import");
    let manifest = "name = \"@loop\"\nversion = \"1.0.0\"\n";
    let member = concat!(
        "import @loop (twice)\n",
        "\n",
        "pub fn twice(v: int) -> int {\n",
        "  v + v\n",
        "}\n",
    );
    // the self-importing member refuses the save gate — a consumer's
    // link compile of it refuses — so the row lands in the store the
    // way a registry fetch leaves one, keeping the cycle refusal the
    // link walk raises on the consumer's walk under test
    let pkg_id = install_bundle(manifest, &[("loop.ds", member)]).to_string();
    let root = work.join("root");
    write_pkg(
        &root,
        &format!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@loop = {{ ver = \"1.0.0\", hash = \
             \"blake3:{pkg_id}\" }}\n",
        ),
        &[(
            "app.ds",
            concat!(
                "import @loop (twice)\n",
                "\n",
                "fn main() -> int {\n",
                "  twice(1)\n",
                "}\n",
            ),
        )],
    );
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("path is UTF-8"),
    ]);
    assert!(!ok, "the self-importing run exits nonzero");
    assert_eq!(out, "");
    assert!(
        err.contains("cross-package import cycle") && err.contains("`@loop`"),
        "the refusal names the cycle: {err}"
    );
    assert!(!err.contains("overflow"), "no stack overflow: {err}");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Two packages source-importing each other refuse with the same cycle
/// error: the link walk re-enters the first package's compile through
/// the second's import and refuses there.
#[test]
fn mutual_source_imports_refuse_with_the_cycle_error() {
    let work = temp_dir("mutual");
    let first_manifest = "name = \"@ma\"\nversion = \"1.0.0\"\n";
    let second_manifest = "name = \"@mb\"\nversion = \"1.0.0\"\n";
    let first_member = concat!(
        "import @mb (g)\n",
        "\n",
        "pub fn f(n: int) -> int {\n",
        "  g(n)\n",
        "}\n",
    );
    let second_member = concat!(
        "import @ma (f)\n",
        "\n",
        "pub fn g(n: int) -> int {\n",
        "  f(n)\n",
        "}\n",
    );
    // the mutual imports refuse the save gate — a consumer's link walk
    // of the pair refuses — so both rows land in the store the way a
    // registry fetch leaves them, keeping the cycle refusal the walk
    // raises under test
    let first_id = install_bundle(first_manifest, &[("a.ds", first_member)]).to_string();
    let second_id = install_bundle(second_manifest, &[("b.ds", second_member)]).to_string();
    let root = work.join("root");
    write_pkg(
        &root,
        &format!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@ma = {{ ver = \"1.0.0\", hash = \
             \"blake3:{first_id}\" }}\n@mb = {{ ver = \"1.0.0\", hash = \"blake3:{second_id}\" \
             }}\n",
        ),
        &[(
            "app.ds",
            concat!(
                "import @ma (f)\n",
                "\n",
                "fn main() -> int {\n",
                "  f(1)\n",
                "}\n",
            ),
        )],
    );
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("path is UTF-8"),
    ]);
    assert!(!ok, "the mutual-import run exits nonzero");
    assert_eq!(out, "");
    assert!(
        err.contains("cross-package import cycle") && err.contains("`@ma`"),
        "the refusal names the re-entered package: {err}"
    );
    assert!(!err.contains("overflow"), "no stack overflow: {err}");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Runs the binary against one cache directory with the run-cache debug
/// observable on: the `ds run cache:` line on stderr names the path a
/// package run took without timing it.
fn ds_cache_debug(cache: &Path, args: &[&str]) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command
        .env("DS_CACHE", cache)
        .env("DS_RUN_CACHE_DEBUG", "1")
        .env_remove("DS_REGISTRY");
    let output = command.args(args).output().expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Saves one package tree into the named cache root.
fn save_into(cache: &Path, dir: &Path) {
    let (ok, out, err) = ds_env(cache, None, &["save", dir.to_str().expect("path is UTF-8")]);
    assert!(ok, "ds save installs {} (stderr: {err})", dir.display());
    assert!(
        out.starts_with("saved "),
        "the install reports the identity"
    );
}

/// The root's script-cache artifact below a private cache root:
/// dep-member artifacts share the segment, so the root is the
/// artifact whose module names the package root.
fn the_cached_artifact(cache: &Path) -> PathBuf {
    let mut stack = vec![cache.join("ir")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "dsmod") {
                let module = ds_mod::read(&fs::read(&path).expect("the artifact reads"))
                    .expect("the artifact decodes");
                if module.name() == "app" {
                    return path;
                }
            }
        }
    }
    panic!("no cached root artifact below {}", cache.display());
}

/// The warm-serve fixtures saved into one private cache root the
/// spawned runs use for the store and the script cache alike, so the
/// warm-serve assertions share state with no other test: the `@deep`
/// and `@lib` pair [`fixtures`] installs into the shared store. Answers
/// the identity the root pins `@lib` at.
fn warm_fixtures(work: &Path, cache: &Path) -> Hash128 {
    let deep = work.join("deep");
    write_pkg(&deep, &deep_manifest(), &[("deep.ds", DEEP_MEMBER)]);
    let lib_manifest = lib_manifest(bundle_identity(&deep_manifest(), &[(
        "deep.ds",
        DEEP_MEMBER,
    )]));
    let lib = work.join("lib");
    write_pkg(&lib, &lib_manifest, &[("helper.ds", LIB_MEMBER)]);
    save_into(cache, &deep);
    save_into(cache, &lib);
    bundle_identity(&lib_manifest, &[("helper.ds", LIB_MEMBER)])
}

/// A package run serves the script cache across runs: the second run of
/// the same source over the same resolution hits — the key folds the
/// resolved graph's dep identities — and the artifact the first run
/// wrote records those identities, the ambient and the linked package
/// at the member identity resolution pinned, for the hit path's walk
/// to validate.
#[test]
fn a_package_run_serves_the_script_cache_across_runs() {
    let work = temp_dir("warm-serve");
    let cache = work.join("cache");
    let lib_id = warm_fixtures(&work, &cache);
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds_cache_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the cold package run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n42\n", "the call crosses two linked packages");
    assert!(
        err.contains("cache: miss"),
        "the first run compiles cold: {err}"
    );

    let (ok, warm_out, warm_err) = ds_cache_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm package run exits 0 (stderr: {warm_err})");
    assert_eq!(warm_out, out, "the warm run prints the cold output");
    assert!(
        warm_err.contains("cache: hit"),
        "the same source over the same resolution serves the cached root: {warm_err}"
    );

    // the artifact the run wrote records the graph's identities
    let artifact = the_cached_artifact(&cache);
    let module =
        ds_mod::read(&fs::read(&artifact).expect("the cached artifact reads")).expect("it decodes");
    assert_eq!(module.name(), "app");
    assert_eq!(
        module.deps(),
        &[
            Dep {
                name: "@std".to_owned(),
                content_hash: Hash128::compute(ds_stdlib::AMBIENT_SOURCE.as_bytes()),
            },
            Dep {
                name: "@lib".to_owned(),
                content_hash: lib_id,
            },
        ],
        "the run-path writer records the ambient and the package's bundle identity"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A dep's changed resolved content re-keys the served root: the
/// source text never changes while the store's bumped version answers
/// instead, so the miss that follows proves the dep identities in the
/// key, and the first artifact still serves the first pin.
#[test]
fn a_bumped_dep_rekeys_the_served_root() {
    let work = temp_dir("warm-bump");
    let cache = work.join("cache");
    let v1_manifest = "name = \"@wscale\"\nversion = \"1.0.0\"\n".to_owned();
    let v1_member = "pub fn scale(n: int) -> int {\n2 * n\n}\n";
    let v1 = work.join("v1");
    write_pkg(&v1, &v1_manifest, &[("scale.ds", v1_member)]);
    save_into(&cache, &v1);
    let v1_id = bundle_identity(&v1_manifest, &[("scale.ds", v1_member)]);
    let root = work.join("root");
    let manifest = |hash: Hash128, version: &str| {
        format!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@wscale = {{ ver = \"{version}\", \
             hash = \"blake3:{hash}\" }}\n"
        )
    };
    write_pkg(&root, &manifest(v1_id, "1.0.0"), &[(
        "app.ds",
        concat!(
            "import @wscale (scale)\n",
            "\n",
            "fn main() -> () {\n",
            "println(\"${scale(21)}\")\n",
            "}\n",
        ),
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds_cache_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the first pinned run exits 0 (stderr: {err})");
    assert_eq!(out, "42\n");
    assert!(
        err.contains("cache: miss"),
        "the first run compiles cold: {err}"
    );
    let (ok, out, err) = ds_cache_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the second pinned run exits 0 (stderr: {err})");
    assert_eq!(out, "42\n");
    assert!(err.contains("cache: hit"), "the same pin serves: {err}");

    // the bumped version in the store: the same source text, other content
    let v2_manifest = "name = \"@wscale\"\nversion = \"2.0.0\"\n".to_owned();
    let v2_member = "pub fn scale(n: int) -> int {\n3 * n\n}\n";
    let v2 = work.join("v2");
    write_pkg(&v2, &v2_manifest, &[("scale.ds", v2_member)]);
    save_into(&cache, &v2);
    let v2_id = bundle_identity(&v2_manifest, &[("scale.ds", v2_member)]);
    fs::write(root.join("ds.pkg"), manifest(v2_id, "2.0.0")).expect("the re-pin writes");

    let (ok, out, err) = ds_cache_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the re-pinned run exits 0 (stderr: {err})");
    assert_eq!(out, "63\n", "the bumped content answers");
    assert!(
        err.contains("cache: miss"),
        "a dep's changed resolved content re-keys, never serving the old artifact: {err}"
    );
    let (ok, out, err) = ds_cache_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the re-pinned warm run exits 0 (stderr: {err})");
    assert_eq!(out, "63\n");
    assert!(err.contains("cache: hit"), "the new pin serves: {err}");

    // the first artifact still serves the first pin
    fs::write(root.join("ds.pkg"), manifest(v1_id, "1.0.0")).expect("the reversion writes");
    let (ok, out, err) = ds_cache_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the reverted run exits 0 (stderr: {err})");
    assert_eq!(out, "42\n", "the old content answers");
    assert!(
        err.contains("cache: hit"),
        "the first artifact still serves: {err}"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Runs the binary with both cache observables on: the `ds run cache:`
/// and `ds prefix cache:` lines on stderr name the path a package run
/// took without timing it.
fn ds_both_debug(cache: &Path, args: &[&str]) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command
        .env("DS_CACHE", cache)
        .env("DS_RUN_CACHE_DEBUG", "1")
        .env("DS_PREFIX_CACHE_DEBUG", "1")
        .env_remove("DS_REGISTRY");
    let output = command.args(args).output().expect("the ds binary runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Every `.dsi` prefix artifact below the cache root's prefix tier: the
/// composed-prefix family under `dsi/` alone — each linked member's own
/// `.dsi` lands beside its dsmod under `ir/bytecode/` (its own family), not here.
fn dsi_artifacts(cache: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![cache.join("dsi")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "dsi") {
                found.push(path);
            }
        }
    }
    found
}

/// Evicts every run-cache dsmod below a cache root, so the run below
/// must take the front end and consult the prefix tier — a re-pinned
/// run leaves both pins' artifacts behind.
fn evict_dsmods(cache: &Path) {
    let mut stack = vec![cache.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "dsmod") {
                fs::remove_file(&path).expect("the dsmod evicts");
            }
        }
    }
}

/// A package run persists a checked prefix a later run of the same
/// source over the same resolution serves: the cold run writes one
/// `.dsi` keyed on the graph's dep identities, an evicted dsmod makes
/// the next run take the prefix hit — the serve re-registers the
/// import-bound defs the artifact never carries — and the hit run
/// rewrites a module byte-identical to the cold one.
#[test]
fn a_package_run_serves_the_prefix_across_runs() {
    let work = temp_dir("prefix-serve");
    let cache = work.join("cache");
    let lib_id = warm_fixtures(&work, &cache);
    let root = write_root(&work, &root_manifest(lib_id, false), ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, cold_out, cold_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the cold package run exits 0 (stderr: {cold_err})");
    assert_eq!(cold_out, "hi\n42\n", "the call crosses two linked packages");
    assert!(
        cold_err.contains("ds prefix cache: miss"),
        "the cold run misses the prefix: {cold_err}"
    );
    assert_eq!(dsi_artifacts(&cache).len(), 1, "one prefix persists");
    let cold_module = fs::read(the_cached_artifact(&cache)).expect("the dsmod persists");

    // the eviction: only the dsmod goes away, so the run below serves
    // the prefix and re-runs the body pass over it
    fs::remove_file(the_cached_artifact(&cache)).expect("the dsmod evicts");
    let (ok, warm_out, warm_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm package run exits 0 (stderr: {warm_err})");
    assert_eq!(warm_out, cold_out, "the warm run prints the cold output");
    assert!(
        warm_err.contains("ds run cache: miss") && warm_err.contains("ds prefix cache: hit"),
        "the persisted prefix serves: {warm_err}"
    );
    assert_eq!(
        fs::read(the_cached_artifact(&cache)).expect("the hit run rewrites"),
        cold_module,
        "the served prefix answers a module byte-identical to the cold one"
    );
    assert_eq!(
        dsi_artifacts(&cache).len(),
        1,
        "the hit run writes no second prefix"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A dep's changed resolved content re-keys the prefix with the dsmod:
/// the source text never changes while the store's bumped version
/// answers instead, so the prefix miss that follows proves the dep
/// identities in the prefix key, and the first prefix still serves the
/// first pin.
#[test]
fn a_bumped_dep_rekeys_the_served_prefix() {
    let work = temp_dir("prefix-bump");
    let cache = work.join("cache");
    let v1_manifest = "name = \"@wscale\"\nversion = \"1.0.0\"\n".to_owned();
    let v1_member = "pub fn scale(n: int) -> int {\n2 * n\n}\n";
    let v1 = work.join("v1");
    write_pkg(&v1, &v1_manifest, &[("scale.ds", v1_member)]);
    save_into(&cache, &v1);
    let v1_id = bundle_identity(&v1_manifest, &[("scale.ds", v1_member)]);
    let root = work.join("root");
    let manifest = |hash: Hash128, version: &str| {
        format!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@wscale = {{ ver = \"{version}\", \
             hash = \"blake3:{hash}\" }}\n"
        )
    };
    write_pkg(&root, &manifest(v1_id, "1.0.0"), &[(
        "app.ds",
        concat!(
            "import @wscale (scale)\n",
            "\n",
            "fn main() -> () {\n",
            "println(\"${scale(21)}\")\n",
            "}\n",
        ),
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the first pinned run exits 0 (stderr: {err})");
    assert_eq!(out, "42\n");
    assert!(
        err.contains("ds prefix cache: miss"),
        "the first run compiles cold: {err}"
    );
    evict_dsmods(&cache);
    let (ok, out, err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the first warm run exits 0 (stderr: {err})");
    assert_eq!(out, "42\n");
    assert!(
        err.contains("ds prefix cache: hit"),
        "the first pin's prefix serves: {err}"
    );

    // the bumped version in the store: the same source text, other content
    let v2_manifest = "name = \"@wscale\"\nversion = \"2.0.0\"\n".to_owned();
    let v2_member = "pub fn scale(n: int) -> int {\n3 * n\n}\n";
    let v2 = work.join("v2");
    write_pkg(&v2, &v2_manifest, &[("scale.ds", v2_member)]);
    save_into(&cache, &v2);
    let v2_id = bundle_identity(&v2_manifest, &[("scale.ds", v2_member)]);
    fs::write(root.join("ds.pkg"), manifest(v2_id, "2.0.0")).expect("the re-pin writes");

    let (ok, out, err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the re-pinned run exits 0 (stderr: {err})");
    assert_eq!(out, "63\n", "the bumped content answers");
    assert!(
        err.contains("ds prefix cache: miss"),
        "a dep's changed resolved content re-keys the prefix, never serving the old one: {err}"
    );
    evict_dsmods(&cache);
    let (ok, out, err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the re-pinned warm run exits 0 (stderr: {err})");
    assert_eq!(out, "63\n");
    assert!(
        err.contains("ds prefix cache: hit"),
        "the new pin's prefix serves: {err}"
    );

    // the first prefix still serves the first pin
    fs::write(root.join("ds.pkg"), manifest(v1_id, "1.0.0")).expect("the reversion writes");
    evict_dsmods(&cache);
    let (ok, out, err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the reverted run exits 0 (stderr: {err})");
    assert_eq!(out, "42\n", "the old content answers");
    assert!(
        err.contains("ds prefix cache: hit"),
        "the first prefix still serves: {err}"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A root binding every linked entry kind — a function, a literal
/// const, and a fact-carrying struct type — persists a prefix a warm
/// run serves byte-identically: the serve re-registers the import-bound
/// defs from the fresh graph and re-installs the linked type's
/// declaration products over the replayed atom.
#[test]
fn a_linked_facts_root_serves_the_prefix_across_runs() {
    let work = temp_dir("prefix-facts");
    let cache = work.join("cache");
    // the const-facts and struct-facts fixtures, installed into this
    // test's own cache root
    let facts = work.join("facts");
    let facts_manifest = "name = \"@facts\"\nversion = \"1.0.0\"\n".to_owned();
    let facts_member = "pub const limit = 100\n\npub fn bump(n: int) -> int {\n  n + 1\n}\n";
    write_pkg(&facts, &facts_manifest, &[("facts.ds", facts_member)]);
    save_into(&cache, &facts);
    let facts_id = bundle_identity(&facts_manifest, &[("facts.ds", facts_member)]);
    let shapes = work.join("shapes");
    let shapes_manifest = "name = \"@shapes\"\nversion = \"1.0.0\"\n".to_owned();
    let shapes_member = concat!(
        "pub struct cellrow {\n",
        "  n: int,\n",
        "  label: string,\n",
        "}\n",
        "pub fn make(n: int) -> cellrow {\n",
        "  cellrow { n: n, label: \"made\" }\n",
        "}\n",
        "pub fn area(c: cellrow) -> int {\n",
        "  c.n * 2\n",
        "}\n",
        "pub enum tone {\n",
        "  quiet,\n",
        "  loud { volume: int },\n",
        "}\n",
        "pub fn pick(n: int) -> tone {\n",
        "  if n > 0 {\n",
        "    loud(n)\n",
        "  } else {\n",
        "    quiet\n",
        "  }\n",
        "}\n",
        "pub fn score(t: tone) -> int {\n",
        "  match t {\n",
        "    quiet => 0,\n",
        "    loud(v) => v,\n",
        "  }\n",
        "}\n",
    );
    write_pkg(&shapes, &shapes_manifest, &[("shapes.ds", shapes_member)]);
    save_into(&cache, &shapes);
    let shapes_id = bundle_identity(&shapes_manifest, &[("shapes.ds", shapes_member)]);
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@facts = {{ ver = \"1.0.0\", hash = \
         \"blake3:{facts_id}\" }}\n@shapes = {{ ver = \"1.0.0\", hash = \"blake3:{shapes_id}\" \
         }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io\n",
            "import @facts (limit, bump)\n",
            "import @shapes (cellrow, make, area, tone, quiet, loud, pick, score)\n",
            "\n",
            "fn main() -> () {\n",
            "  const c = make(limit)\n",
            "  const d = bump(c.n)\n",
            "  const t: tone = loud(d)\n",
            "  const local = match t {\n",
            "    quiet => 1,\n",
            "    loud(v) => v,\n",
            "  }\n",
            "  println(\"${area(c)} ${d} ${score(pick(3)) + local}\")\n",
            "  println(\"${area(c) + d + local}\")\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (ok, cold_out, cold_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the cold facts run exits 0 (stderr: {cold_err})");
    assert_eq!(cold_out, "200 101 104\n402\n");
    assert!(
        cold_err.contains("ds prefix cache: miss"),
        "the cold run misses: {cold_err}"
    );
    let cold_module = fs::read(the_cached_artifact(&cache)).expect("the dsmod persists");

    fs::remove_file(the_cached_artifact(&cache)).expect("the dsmod evicts");
    let (ok, warm_out, warm_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm facts run exits 0 (stderr: {warm_err})");
    assert_eq!(
        warm_out, cold_out,
        "the warm run prints the cold output over every linked entry kind"
    );
    assert!(
        warm_err.contains("ds prefix cache: hit"),
        "the persisted prefix serves: {warm_err}"
    );
    assert_eq!(
        fs::read(the_cached_artifact(&cache)).expect("the hit run rewrites"),
        cold_module,
        "the served prefix answers a module byte-identical to the cold one"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The fixture artifact's library bytes: fake native-library content —
/// the slice installs and validates bytes, nothing in-tree loads them
/// yet, so any bytes serve.
const LIBRARY_BYTES: &[u8] = b"a prebuilt native library's bytes";

/// The fixture root declaring one artifact: dep-free, its source's own
/// declared extern (`str_int`, a native the ambient declares no spelling
/// for) exercising the externs seam over the installed graph.
const ARTIFACT_SOURCE: &str = concat!(
    "import @std/io (println)\n",
    "\n",
    "extern fn str_int (n: int) -> string\n",
    "\n",
    "fn main() -> () {\n",
    "println(str_int(42))\n",
    "}\n",
);

/// The arbitrary triple the artifact fixture declares; the runs name it
/// through `DS_TARGET`, the override the host selection reads.
const FIXTURE_TARGET: &str = "x86_64-pc-windows-msvc";

/// The root manifest declaring one per-target, content-hashed artifact.
fn artifact_manifest(identity: Hash128) -> String {
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts]\nnativelib = {{ ver = \"1.0.0\", \
         target = \"{FIXTURE_TARGET}\", hash = \"blake3:{identity}\" }}\n"
    )
}

/// One registry root whose artifact storage serves the fixture library.
fn artifact_registry(work: &Path, identity: Hash128) -> PathBuf {
    let root = work.join("registry");
    fs::create_dir_all(root.join("artifact")).expect("the artifact segment creates");
    fs::write(
        root.join("artifact").join(format!("{identity}.lib")),
        LIBRARY_BYTES,
    )
    .expect("the library lands");
    root
}

/// An artifact-declaring package resolves, installs its library from the
/// registry's artifact storage content-addressed, and runs its source's
/// declared extern; the store answers the second run without the
/// registry, and a missing artifact refuses before any compile, naming
/// the pin and the fill.
#[test]
fn an_artifact_declaring_package_installs_and_runs() {
    let work = temp_dir("artifact");
    let identity = ds_pkg::artifact_content_hash(LIBRARY_BYTES);
    let root = write_root(&work, &artifact_manifest(identity), ARTIFACT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    // no registry, nothing installed: the refusal names the artifact,
    // its pin, and where a fill comes from
    let cache = work.join("cache-a");
    let (ok, out, err) = ds_env_target(&cache, None, FIXTURE_TARGET, &[
        "run",
        "--print-result",
        entry,
    ]);
    assert!(!ok, "a missing artifact refuses the run");
    assert_eq!(out, "");
    assert!(
        err.contains("artifact `nativelib` 1.0.0 for x86_64-pc-windows-msvc"),
        "the refusal names the artifact: {err}"
    );
    assert!(err.contains("blake3:"), "the refusal names the pin: {err}");
    assert!(
        err.contains("$DS_REGISTRY"),
        "the refusal names the fill: {err}"
    );

    // a registry serving the library installs it under its pin and the
    // run's declared extern answers
    let registry = artifact_registry(&work, identity);
    let cache = work.join("cache-b");
    let (ok, out, err) = ds_env_target(&cache, Some(&registry), FIXTURE_TARGET, &[
        "run",
        "--print-result",
        entry,
    ]);
    assert!(ok, "the artifact-backed run exits 0 (stderr: {err})");
    assert_eq!(out, "42\n", "the declared extern runs over the graph");
    let installed = cache.join("artifact").join(format!("{identity}.lib"));
    assert_eq!(
        fs::read(&installed).expect("the installed library reads"),
        LIBRARY_BYTES,
        "the library installed content-addressed under its pin"
    );

    // the store answers the second run with no registry at all
    let (ok, out, err) = ds_env_target(&cache, None, FIXTURE_TARGET, &[
        "run",
        "--print-result",
        entry,
    ]);
    assert!(
        ok,
        "the installed library serves without a registry (stderr: {err})"
    );
    assert_eq!(out, "42\n");

    // a registry whose storage drifted refuses hard, never serving
    // wrong bytes — the installed copy already answers, so the drift
    // surfaces only over a cold cache
    let drifted = work.join("registry-drift");
    fs::create_dir_all(drifted.join("artifact")).expect("the drifted segment creates");
    fs::write(
        drifted.join("artifact").join(format!("{identity}.lib")),
        b"drifted bytes under a foreign identity",
    )
    .expect("the drift lands");
    let cold = work.join("cache-c");
    let (ok, _, err) = ds_env_target(&cold, Some(&drifted), FIXTURE_TARGET, &[
        "run",
        "--print-result",
        entry,
    ]);
    assert!(!ok, "drifted artifact storage refuses");
    assert!(
        err.contains("nativelib"),
        "the refusal names the artifact: {err}"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The `--target` fold on `ds build`: the same host override the run and
/// bind paths spells selects the build's `[artifacts]` rows — a manifest
/// declaring no row for the physical host refuses the build ahead of any
/// compile, the env spelling folds the declared row, and the flag's
/// spelling wins over a staged environment value.
#[test]
fn the_target_flag_folds_the_host_selection_on_build() {
    let work = temp_dir("build-target");
    let identity = ds_pkg::artifact_content_hash(LIBRARY_BYTES);
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts]\nnativelib = {{ ver = \"1.0.0\", \
         target = \"fake-one\", hash = \"blake3:{identity}\" }}\n"
    );
    let root = write_root(&work, &manifest, "fn main() -> int {\n0\n}\n");
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");
    Store::open(&cache)
        .install_artifact(identity, LIBRARY_BYTES)
        .expect("the fixture library installs");
    let out_path = work.join("app.dsmod");
    let out = out_path.to_str().expect("temp path is UTF-8");

    // no override: the manifest declares no row for the physical host
    let (ok, _, err) = ds_env(&cache, None, &["build", entry, "--out", out]);
    assert!(!ok, "a manifest without a host row refuses the build");
    assert!(
        err.contains("declares no build for host triple"),
        "the refusal names the host demand (stderr: {err})"
    );
    assert!(
        err.contains("declared: fake-one"),
        "the refusal lists the declared rows (stderr: {err})"
    );

    // the env spelling folds the same row the run path reads
    let (ok, _, err) = ds_env_target(&cache, None, "fake-one", &["build", entry, "--out", out]);
    assert!(ok, "the env override builds (stderr: {err})");
    assert!(out_path.is_file(), "the build wrote its artifact");

    // the flag's spelling wins over a staged environment value
    fs::remove_file(&out_path).expect("the built artifact removes");
    let (ok, _, err) = ds_env_target(&cache, None, "no-such-row", &[
        "build", entry, "--target", "fake-one", "--out", out,
    ]);
    assert!(ok, "the flag's spelling wins (stderr: {err})");
    assert!(out_path.is_file(), "the folded build wrote its artifact");

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

// ---- the reserved @std package (the library-boundary loading round) ----

/// The default @std package's facts the std-dep tests pin against: the
/// bundle identity the manifest's hash entry names and the toolchain
/// version the default install offers.
fn std_package_facts() -> (Package, Hash128, String) {
    let package = ds_stdlib::std_package();
    let identity = package.content_hash().expect("the fixture hashes");
    let version = package
        .manifest(FileId::new(0))
        .expect("the default bundle's manifest parses")
        .version
        .to_string();
    (package, identity, version)
}

/// A root manifest declaring the @std dep at the given version and pin.
fn std_root_manifest(ver: &str, hash: &str) -> String {
    format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@std = {{ ver = \"{ver}\", hash = \
         \"blake3:{hash}\" }}\n"
    )
}

/// A package declaring the @std dep resolves it through the default
/// install — no `ds save`, no registry, a cold store — and its imports
/// bind @std members through the linked surface: the selected spellings
/// check against the package's exported signatures and answer (an
/// extern's callee the compiler-wired native, a plain fact of the
/// reserved package's face), the run installs the compiled @std module
/// through the deps-first walk, and the built artifact pins `@std` at
/// the bundle's member identity — the composed fold over the ambient
/// core member and the migrated members' own source, the identity the
/// resolution installed and the walk validates.
#[test]
fn a_declared_std_dep_serves_the_default_install() {
    let work = temp_dir("std-default");
    let (_package, std_id, ver) = std_package_facts();
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        concat!(
            "import @std (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(\"hi!\".to_upper())\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");

    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the default-install run exits 0 (stderr: {err})");
    assert_eq!(
        out, "HI!\n",
        "the ambient band's members answer over the link"
    );

    // the default install landed in the content-addressed store
    assert!(
        cache.join("pkg").join(format!("{std_id}.pkg")).is_file(),
        "the tree's @std bundle installs under its own identity"
    );

    // the built artifact pins @std at the bundle's member identity — the
    // ambient's source hash differs from it, the members living in the
    // package's own source
    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds_env(&cache, None, &[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("path is UTF-8"),
    ]);
    assert!(ok, "the package build exits 0 (stderr: {err})");
    let bytes = fs::read(&out_path).expect("the artifact writes");
    let module = ds_mod::read(&bytes).expect("the built artifact reads");
    assert_eq!(
        module.deps(),
        &[Dep {
            name: "@std".to_owned(),
            content_hash: ds_stdlib::std_member_identity(),
        }],
        "the writer records @std at the bundle's member identity"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The un-merge's reading switch: a graph declaring the @std dep
/// compiles over the shrunk ambient core (the demo face's names gone
/// from every namespace since the face left the members file — a bare
/// use is an unknown name), the
/// extern face still binds through the linked surface, and the linked
/// shapes bind through the widened link vocabulary — the failure-taxonomy
/// alias annotates a taxonomy value, the datetime record constructs and
/// reads, the box tag constructs through its static member and narrows,
/// and a file-owned bodiless struct keeps the local spelling's own
/// contract refusal (no construction lowers, no witness exists).
#[test]
fn a_declared_std_dep_compiles_over_the_shrunk_core() {
    let work = temp_dir("std-migrated");
    let (_package, std_id, ver) = std_package_facts();
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        concat!(
            "import @std (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(\"core\".to_upper())\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");

    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the shrunk-core run exits 0 (stderr: {err})");
    assert_eq!(
        out, "CORE\n",
        "the ambient band's member answers over the core"
    );

    // the linked shapes bind through the linked surface: the taxonomy
    // alias annotates a taxonomy value, the datetime record constructs
    // and reads through its linked constructor, the box tag constructs
    // through its static member and narrows (the pre-widening vocabulary
    // refused the selection itself at the walk; the pin survives on the
    // faces the reserved package still carries)
    let residue = concat!(
        "import @std (any_err, datetime, box_err, utc_datetime)\n",
        "\n",
        "fn main() -> () {\n",
        "  var last: any_err = io_err::unexpected_eof\n",
        "  const t = utc_datetime(0)\n",
        "  println(\"year ${t.year}\")\n",
        "  const boxed = box_err.of(last, \"unreadable\")\n",
        "  if boxed is box_err {\n",
        "    println(\"boxed ${boxed.msg}\")\n",
        "  }\n",
        "  println(\"done\")\n",
        "}\n",
    );
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        residue,
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        ok,
        "the migrated residue binds through the link (stderr: {err})"
    );
    let expected = concat!("year 1970\nboxed unreadable\ndone\n", "");
    assert_eq!(out, expected, "the linked shapes answer end to end");

    // the warm run: the debug observable proves the warm serve — the
    // root and the @std member's dsmods read from disk — where
    // byte-identical stdout alone cannot (a fresh compile answers the
    // same bytes). The `.dsi` tiers have no line on this leg, and
    // honestly cannot: a fully-warm run serves the whole compile from
    // the run cache and runs no front end, so no path consults a
    // prefix (the composed prefix serves a dsmod miss's compile and
    // `ds info`'s file target, the dep `.dsi` only the `ds lsp` hover)
    let (ok, warm, warm_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm shapes run exits 0 (stderr: {warm_err})");
    assert_eq!(warm, expected, "the warm run answers the same bytes");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the root dsmod serves from disk: {warm_err}"
    );
    assert_eq!(
        warm_err.matches("ds dep cache: hit").count(),
        1,
        "the @std member's dsmod serves from disk: {warm_err}"
    );
    assert_eq!(
        warm_err.matches("ds run cache: miss").count()
            + warm_err.matches("ds dep cache: miss").count(),
        0,
        "the warm run compiles nothing in-process: {warm_err}"
    );

    // the bodiless shape's honest boundary: the file-owned record's
    // every value use keeps the local spelling's own contract refusal —
    // the parameter spelling here, the construction spelling below
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        concat!(
            "struct ticket\n",
            "\n",
            "fn pass(r: ticket) -> ticket {\n",
            "  r\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  0\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(!ok, "the opaque value use refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("outside the M3 lowering contract"),
        "the refusal is the local spelling's own (stderr: {err})"
    );

    // the construction spelling refuses at the check door: the
    // brace-less form carries no value layout, so no construction
    // lowers and no witness exists (the check/lower lift — the
    // lowering arm stays the backstop)
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        concat!(
            "struct ticket\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = ticket { }\n",
            "  0\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(!ok, "the opaque construction refuses at the check");
    assert_eq!(out, "");
    assert!(
        err.contains("carries no value layout"),
        "the construction refuses at its own door (stderr: {err})"
    );

    // the shrunk core really is the declaring graph's ambient: the
    // demo face's names are unknown bare (the face left the bundle, so
    // not even an @std selection binds them — a use never resolves)
    let root = write_root(
        &work,
        &std_root_manifest(&ver, &std_id.to_string()),
        concat!(
            "fn take(c: config, r: response) -> int {\n",
            "  1\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  0\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(!ok, "the bare demo-residue names refuse over the core");
    assert_eq!(out, "");
    assert!(
        err.contains("unknown type `config`"),
        "the refusal names the migrated-out record: {err}"
    );
    assert!(
        err.contains("unknown type `response`"),
        "the refusal names the migrated-out opaque value: {err}"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The bare-specifier switch: a manifest-free script's implicit
/// resolution composes the merged ambient — the default bundle resolves
/// ahead of the compile — so the migrated type shapes construct and read
/// end to end over a plain script (the alias annotating a map
/// construction, the optional-field record constructing and reading
/// through the presence tag), the ambient const `urls` keeps the honest
/// value-side boundary (the name resolves bare, a value use refusing at
/// lowering), the opaque name binds while its value uses keep the local
/// spelling's lowering refusal, an `@std` import's member segment names
/// a public module of the reserved package while its selection validates
/// against the compile's own namespace, the warm run serves root
/// and dep artifacts from the cache byte-identically, and the built
/// artifact records `@std` at the bundle's member identity — the
/// composed fold the declaring-graph writer records too.
#[test]
fn a_plain_script_resolves_std_through_the_implicit_graph() {
    let work = temp_dir("std-script");
    let script_dir = work.join("script");
    fs::create_dir_all(&script_dir).expect("the script dir creates");
    let script = script_dir.join("app.ds");
    fs::write(
        &script,
        concat!(
            "import @std (any_err, datetime, box_err, utc_datetime)\n",
            "\n",
            "fn main() -> () {\n",
            "  var last: any_err = io_err::unexpected_eof\n",
            "  const t = utc_datetime(0)\n",
            "  println(\"year ${t.year}\")\n",
            "  const boxed = box_err.of(last, \"unreadable\")\n",
            "  if boxed is box_err {\n",
            "    println(\"boxed ${boxed.msg}\")\n",
            "  }\n",
            "  println(\"done\")\n",
            "}\n",
        ),
    )
    .expect("the script writes");
    let entry = script.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");

    // the linked shapes bind the ambient's own defs over the implicit
    // resolution, answering exactly the declaring-graph bytes
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        ok,
        "the implicit-resolution script run exits 0 (stderr: {err})"
    );
    let expected = concat!("year 1970\nboxed unreadable\ndone\n", "");
    assert_eq!(out, expected, "the linked shapes answer end to end");

    // the warm run serves the root and the @std dep member from the
    // cached artifacts, answering byte-identically
    let (ok, warm, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the warm script run exits 0 (stderr: {err})");
    assert_eq!(warm, expected, "the warm run answers the same bytes");

    // the bodiless shape's honest boundary: the file-owned record's
    // every value use keeps the local spelling's contract refusal
    let opq = script_dir.join("opq.ds");
    fs::write(
        &opq,
        concat!(
            "struct ticket\n",
            "\n",
            "fn pass(r: ticket) -> ticket {\n",
            "  r\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  0\n",
            "}\n",
        ),
    )
    .expect("the opaque script writes");
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        opq.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(!ok, "the opaque value use refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("outside the M3 lowering contract"),
        "the refusal is the local spelling's own (stderr: {err})"
    );

    // the merged reading's member segment names a public module of the
    // reserved package: `@std/csv` names none, so the import row refuses
    // wholesale and its selections echo nothing — one diagnostic per
    // root cause
    let seg = script_dir.join("seg.ds");
    fs::write(
        &seg,
        "import @std/csv (split)\n\nfn main() -> int {\n  7\n}\n",
    )
    .expect("the segment script writes");
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        seg.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(!ok, "the unknown module refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("`csv` names no public module of the reserved `@std` package"),
        "the refusal names the module: {err}"
    );
    assert!(
        !err.contains("`split` names no definition the imported surface exports"),
        "the wholesale-refused row's selection stays silent: {err}"
    );

    // the built artifact records @std at the bundle's member identity —
    // the same composed fold the declaring-graph writer records
    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds_env(&cache, None, &[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("path is UTF-8"),
    ]);
    assert!(ok, "the script build exits 0 (stderr: {err})");
    let bytes = fs::read(&out_path).expect("the artifact writes");
    let module = ds_mod::read(&bytes).expect("the built artifact reads");
    assert_eq!(
        module.deps(),
        &[Dep {
            name: "@std".to_owned(),
            content_hash: ds_stdlib::std_member_identity(),
        }],
        "the script writer records @std at the bundle's member identity"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A graph that does not declare the @std dep keeps the merged-ambient
/// reading exactly as before the un-merge: the migrated members stay
/// bare (the datetime record constructing through its linked
/// constructor, the failure taxonomy beside it), and an `@std` import's
/// selections validate against the merged namespace (the datetime struct
/// names a merged declaration) — and the same source as a manifest-free
/// script answers identically, the one composition serving both readings.
#[test]
fn an_undeclaring_graph_keeps_the_merged_ambient_reading() {
    let work = temp_dir("std-merged");
    let source = concat!(
        "import @std (datetime, utc_datetime)\n",
        "\n",
        "fn main() -> () {\n",
        "  const t = utc_datetime(0)\n",
        "  println(\"epoch ${t.year}\")\n",
        "}\n",
    );
    let root = write_root(&work, "name = \"app\"\nversion = \"0.1.0\"\n", source);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let cache = work.join("cache");

    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(ok, "the merged-reading package run exits 0 (stderr: {err})");
    let expected = "epoch 1970\n";
    assert_eq!(
        out, expected,
        "the migrated members answer bare through the merged ambient"
    );

    // the same source as a plain script (no manifest beside it) takes
    // the implicit resolution: the one merged composition serves both
    // readings, so the answers agree byte for byte
    let script_dir = work.join("script");
    fs::create_dir_all(&script_dir).expect("the script dir creates");
    let script = script_dir.join("app.ds");
    fs::write(&script, source).expect("the script writes");
    let (ok, script_out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        script.to_str().expect("UTF-8"),
    ]);
    assert!(
        ok,
        "the script run composes the same merged ambient (stderr: {err})"
    );
    assert_eq!(
        script_out, expected,
        "the script answers the package's bytes"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The reserved name refuses at resolution and at install: a root
/// manifest naming `@std` never resolves, and `ds save` never installs a
/// user tree under the name the toolchain's default package owns.
#[test]
fn a_user_package_named_std_refuses() {
    let work = temp_dir("std-reserved");
    let root = write_root(
        &work,
        "name = \"@std\"\nversion = \"1.0.0\"\n",
        "fn main() -> int {\n7\n}\n",
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(!ok, "a root named @std exits nonzero");
    assert_eq!(out, "");
    assert!(
        err.contains("reserved standard-library package name"),
        "the refusal names the reservation: {err}"
    );
    let (ok, _, err) = ds(&["save", root.to_str().expect("path is UTF-8")]);
    assert!(!ok, "ds save of an @std tree exits nonzero");
    assert!(
        err.contains("reserved standard-library package name"),
        "the save refusal names the reservation: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A demand above the tree's offering refuses with the honest bound: the
/// default install serves exactly its own version, so a manifest
/// declaring a higher minimum names what the tree offers.
#[test]
fn a_std_demand_above_the_tree_s_offering_refuses() {
    let work = temp_dir("std-version");
    let (_package, std_id, ver) = std_package_facts();
    let root = write_root(
        &work,
        &std_root_manifest("9.9.9", &std_id.to_string()),
        "fn main() -> int {\n7\n}\n",
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(!ok, "an unsatisfiable @std bound exits nonzero");
    assert_eq!(out, "");
    assert!(
        err.contains("`@std` at 9.9.9, above every offered version"),
        "the refusal names the demanded bound: {err}"
    );
    assert!(
        err.contains(&format!("({ver})")),
        "the refusal names the tree's offering: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The @std linked surface keeps its tier refusals at the same walk as
/// every linked package: a generic member and a module segment the
/// reserved package's table does not carry. A carried module
/// (`@std/io`, `@std/json`) resolves through the table to the bundle
/// member carrying it and binds there. The ambient-shared faces
/// keep no refusal: a signature unioning over the shared
/// `json | parse_err` binds through the shared identity (the same
/// declaration by construction), a signature naming the ambient's own
/// `file_handle` bare binds the shared def (the handle's fact crossing
/// beside its close hook), and the linked surface's alias and record
/// shapes bind through the widened vocabulary (the shrunk-core test's
/// shapes leg).
#[test]
fn the_std_linked_surface_tiers_refuse() {
    let work = temp_dir("std-tiers");
    let (_package, std_id, ver) = std_package_facts();
    let manifest = std_root_manifest(&ver, &std_id.to_string());
    for (tag, source, refused) in [
        (
            "generic",
            concat!(
                "import @std (str)\n",
                "\n",
                "fn main() -> int {\n",
                "7\n",
                "}\n",
            ),
            "cannot bind across packages",
        ),
        (
            "module-segment",
            concat!(
                "import @std/csv (split)\n",
                "\n",
                "fn main() -> int {\n",
                "7\n",
                "}\n",
            ),
            "names no member of the linked package",
        ),
    ] {
        let root = write_root(&work, &manifest, source);
        let entry = root.join("app.ds");
        let (ok, out, err) = ds(&[
            "run",
            "--print-result",
            entry.to_str().expect("temp path is UTF-8"),
        ]);
        assert!(!ok, "the {tag} selection refuses");
        assert_eq!(out, "");
        assert!(
            err.contains(refused),
            "the {tag} refusal names its tier (stderr: {err})"
        );
        fs::remove_dir_all(&root).expect("the temp tree removes");
    }
    // the ambient-shared face binds: a linked signature unioning over
    // `json | parse_err` records the shared identity at the
    // registration gate, so the selection passes the sig walk
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std (parse_json)\n",
            "\n",
            "fn main() -> int {\n",
            "0\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (ok, _, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(
        ok,
        "the tag-union selection binds the shared face (stderr: {err})"
    );
    fs::remove_dir_all(&root).expect("the temp tree removes");
    // the handle head binds: open_file's signature names the ambient's
    // own file_handle, whose crossed fact carries the close hook — the
    // selection's sig walk passes the shared identity
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std (open_file)\n",
            "\n",
            "fn main() -> int {\n",
            "0\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (ok, _, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(
        ok,
        "the handle-head selection binds the shared handle (stderr: {err})"
    );
    fs::remove_dir_all(&root).expect("the temp tree removes");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The reserved package's public module spellings serve a declaring
/// graph: `@std/io` and `@std/json` translate through the module table
/// to the core member whose source carries both faces, and the selection
/// validates against that member's exported entries. The file resolution
/// narrows to the member, never to the module spelling (`@std/io
/// (to_json)` binds where the member carries the json face), the
/// whole-package spelling keeps its reading, and a segment the table
/// does not carry keeps the link's DS4019 naming it.
#[test]
fn the_std_module_selectors_bind_at_the_declaring_root() {
    let work = temp_dir("std-selectors");
    let (_package, std_id, ver) = std_package_facts();
    let manifest = std_root_manifest(&ver, &std_id.to_string());

    // both module spellings resolve to the core member and bind the
    // faces it carries
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io (println)\n",
            "import @std/json (json, to_json)\n",
            "\n",
            "fn main() -> () {\n",
            "  const doc: json = json_int(value: 7)\n",
            "  println(to_json(doc))\n",
            "  println(\"selectors\")\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the module selectors bind (stderr: {err})");
    assert_eq!(out, "7\nselectors\n", "both module faces answer");
    fs::remove_dir_all(&root).expect("the temp tree removes");

    // the member, not the spelling, is the selection's grain: `@std/io`
    // names the core member that also carries the json face
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io (to_json)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(to_json(json_int(value: 3)))\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(
        ok,
        "the module row resolves by member, not spelling (stderr: {err})"
    );
    assert_eq!(out, "3\n", "the member's shared face answers");
    fs::remove_dir_all(&root).expect("the temp tree removes");

    // the whole-package spelling keeps its reading beside the modules
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std (json, to_json, println)\n",
            "\n",
            "fn main() -> () {\n",
            "  const doc: json = json_int(value: 5)\n",
            "  println(to_json(doc))\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the whole-package link is unchanged (stderr: {err})");
    assert_eq!(out, "5\n", "the whole-package selection answers");
    fs::remove_dir_all(&root).expect("the temp tree removes");

    // a segment the table does not carry is the linked package's
    // missing member, named as spelled
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/csv (split)\n",
            "\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(!ok, "a non-module segment refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("DS4019") && err.contains("`csv` names no member of the linked package"),
        "the refusal names the segment (stderr: {err})"
    );
    fs::remove_dir_all(&root).expect("the temp tree removes");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The re-export fixture's deepest member: exported functions, a literal
/// const, and a flat struct, the middle package re-exporting the first
/// of each kind and privately importing the other function.
const REEXPORT_DEEP_MEMBER: &str = concat!(
    "pub fn base() -> int {\n",
    "21\n",
    "}\n",
    "\n",
    "pub fn secret() -> int {\n",
    "7\n",
    "}\n",
    "\n",
    "pub const step = 2\n",
    "\n",
    "pub struct unit {\n",
    "  n: int,\n",
    "}\n",
);

/// The re-export fixture's middle member: `pub import` re-exports the
/// deepest package's callable, const, and struct onto its own export
/// surface (the transitive surface closure), while the private row
/// binding `secret` stays out.
const REEXPORT_LIB_MEMBER: &str = concat!(
    "pub import @deep (base, step, unit)\n",
    "import @deep (secret)\n",
    "\n",
    "pub fn twice(n: int) -> int {\n",
    "base() + n\n",
    "}\n",
    "\n",
    "fn main() -> int {\n",
    "twice(21)\n",
    "}\n",
);

/// The re-export fixture's root: imports the middle package only, the
/// re-exported callable, const, and struct answering through one row
/// beside the middle package's own function.
const REEXPORT_ROOT_SOURCE: &str = concat!(
    "import @std/io\n",
    "import @lib (twice, base, step, unit)\n",
    "\n",
    "fn main() -> int {\n",
    "println(\"hi\")\n",
    "const one = unit { n: 1 }\n",
    "base() + twice(21) + step + one.n\n",
    "}\n",
);

/// The re-export fixture packages saved into the test store, and the
/// identity the root pins the middle package at.
fn reexport_fixtures(tag: &str) -> (PathBuf, Hash128) {
    let work = temp_dir(tag);
    let deep = work.join("deep");
    write_pkg(&deep, &deep_manifest(), &[(
        "deep.ds",
        REEXPORT_DEEP_MEMBER,
    )]);
    let deep_id = bundle_identity(&deep_manifest(), &[("deep.ds", REEXPORT_DEEP_MEMBER)]);
    let lib_manifest = lib_manifest(deep_id);
    let lib = work.join("lib");
    write_pkg(&lib, &lib_manifest, &[("helper.ds", REEXPORT_LIB_MEMBER)]);
    for dir in [&deep, &lib] {
        let (ok, out, err) = ds(&["save", dir.to_str().expect("temp path is UTF-8")]);
        assert!(ok, "ds save {} exits 0 (stderr: {err})", dir.display());
        assert!(
            out.starts_with("saved "),
            "the install reports the identity it pinned (stdout: {out})"
        );
    }
    let lib_id = bundle_identity(&lib_manifest, &[("helper.ds", REEXPORT_LIB_MEMBER)]);
    (work, lib_id)
}

/// A `pub import` re-export crosses the middle package: the middle package's `pub import` row
/// joins the deepest member onto its own export surface, so the root —
/// importing the middle package alone — selects and calls the re-exported
/// member through the ordinary linked surface; the call's FuncRef
/// addresses the ORIGIN package, so the root's own dep list records
/// `@deep` beside its declared imports and the load walk installs it.
/// The middle package's private import of `secret` keeps today's skip:
/// the name never joins the surface, so a root selecting it refuses
/// naming the missing export.
#[test]
fn a_pub_import_reexport_crosses_the_middle_package() {
    let (work, lib_id) = reexport_fixtures("reexport");
    let root = write_root(&work, &root_manifest(lib_id, false), REEXPORT_ROOT_SOURCE);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");

    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(66), "the run answers its verdict: {err}");
    assert_eq!(
        out, "hi\n66\n",
        "the re-exported callable, const, and struct answer beside the middle package's own"
    );

    // the built artifact's link table records the origin: the root's
    // FuncRef for the re-exported call addresses @deep's position, so
    // the dep list the walk validates names it beside the declared rows
    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds(&[
        "build",
        entry,
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the package build exits 0 (stderr: {err})");
    let bytes = fs::read(&out_path).expect("the artifact writes");
    let module = ds_mod::read(&bytes).expect("the built artifact reads");
    assert_eq!(
        module.deps(),
        &[
            Dep {
                name: "@std".to_owned(),
                content_hash: Hash128::compute(ds_stdlib::AMBIENT_SOURCE.as_bytes()),
            },
            Dep {
                name: "@lib".to_owned(),
                content_hash: lib_id,
            },
            Dep {
                name: "@deep".to_owned(),
                content_hash: bundle_identity(&deep_manifest(), &[(
                    "deep.ds",
                    REEXPORT_DEEP_MEMBER
                )]),
            },
        ],
        "the writer records the declared rows and the re-export's origin at their bundle \
         identities"
    );

    // the private import's binding never joins the surface: a root
    // selecting the privately-imported name refuses at the ordinary seam
    let refused = concat!(
        "import @std/io\n",
        "import @lib (secret)\n",
        "\n",
        "fn main() -> int {\n",
        "secret()\n",
        "}\n",
    );
    let root = write_root(&work, &root_manifest(lib_id, false), refused);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(!ok, "the privately-imported name refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("`secret` names no definition the imported member exports"),
        "the refusal names the missing export (stderr: {err})"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The Named-word re-export fixture's deepest member: a flat struct and
/// a unit-cased enum whose facts cross onto the middle package's own
/// struct fields through its `pub import` rows, beside the private seed
/// struct the negative leg names in a field.
const NAMED_DEEP_MEMBER: &str = concat!(
    "pub struct cellrow {\n",
    "  n: int,\n",
    "  label: string,\n",
    "}\n",
    "pub enum shade {\n",
    "  red,\n",
    "  green,\n",
    "}\n",
    "pub struct seed {\n",
    "  k: int,\n",
    "}\n",
    "pub fn make(n: int) -> cellrow {\n",
    "  cellrow { n: n, label: \"made\" }\n",
    "}\n",
    "pub fn area(c: cellrow) -> int {\n",
    "  c.n * 2\n",
    "}\n",
    "pub fn score(s: shade) -> int {\n",
    "  match s {\n",
    "    red => 1,\n",
    "    green => 2,\n",
    "  }\n",
    "}\n",
);

/// The Named-word re-export fixture's middle member: `pub import`
/// re-exports the deepest struct, enum, and both its cases (the enum
/// word's resolution needs the case rows the surface carries), while
/// its own `fleet` names the re-exported types in every Named-word
/// spelling — a nested struct field, a container over it, an optional
/// over it, an enum-typed field — and `sealed` names the PRIVATELY
/// imported `seed`, the boundary the widening must keep refused.
const NAMED_LIB_MEMBER: &str = concat!(
    "import @deep (make, area, score, seed)\n",
    "pub import @deep (cellrow, shade, red, green)\n",
    "\n",
    "pub struct fleet {\n",
    "  head: cellrow,\n",
    "  tail: list[cellrow],\n",
    "  pick: cellrow?,\n",
    "  tint: shade,\n",
    "}\n",
    "\n",
    "pub struct sealed {\n",
    "  s: seed,\n",
    "}\n",
    "\n",
    "pub fn fleet_of(n: int) -> fleet {\n",
    "  fleet { head: make(n), tail: [make(1)], pick: none, tint: green }\n",
    "}\n",
    "\n",
    "pub fn fleet_weight(f: fleet) -> int {\n",
    "  const picked = match f.pick {\n",
    "    none => 0,\n",
    "    other => other.n,\n",
    "  }\n",
    "  area(f.head) + f.tail.len() + picked + score(f.tint)\n",
    "}\n",
);

/// The `pub import`-re-exported Named-word fixture packages saved into
/// the test store: the root pins the middle package alone, the deepest
/// package entering its own dep closure through the re-export's origin.
fn named_reexport_fixtures(tag: &str) -> (PathBuf, Hash128) {
    let work = temp_dir(tag);
    let deep = work.join("deep");
    write_pkg(&deep, &deep_manifest(), &[("deep.ds", NAMED_DEEP_MEMBER)]);
    let deep_id = bundle_identity(&deep_manifest(), &[("deep.ds", NAMED_DEEP_MEMBER)]);
    let lib = work.join("lib");
    let lib_manifest = lib_manifest(deep_id);
    write_pkg(&lib, &lib_manifest, &[("helper.ds", NAMED_LIB_MEMBER)]);
    for dir in [&deep, &lib] {
        let (ok, _, err) = ds(&["save", dir.to_str().expect("temp path is UTF-8")]);
        assert!(ok, "ds save {} exits 0 (stderr: {err})", dir.display());
    }
    let lib_id = bundle_identity(&lib_manifest, &[("helper.ds", NAMED_LIB_MEMBER)]);
    (work, lib_id)
}

/// A `pub import`-re-exported type carries as the Named word (todo item
/// 58's richer encoding): the middle package's `fleet` names the
/// re-exported `cellrow` in every word spelling — a nested struct field, a
/// `list[cellrow]`, a `cellrow?`, and the enum-typed field over the re-exported
/// `shade` — so the fact crosses, and the consumer's mint resolves the
/// word through its link table onto its own def for the re-exported
/// entry, forcing the entry's install forward past def order; the
/// consumer then constructs and moves whole `fleet` values, builds its
/// own `cellrow` literals beside a local struct naming the re-exported
/// type, and reads every field back through the middle package's own
/// functions.
#[test]
fn a_reexported_named_type_field_crosses_the_middle_package() {
    let (work, lib_id) = named_reexport_fixtures("reexport-named");
    let root_manifest = root_manifest(lib_id, false);
    let source = concat!(
        "import @std/io\n",
        "import @lib/helper (cellrow, shade, green, fleet, fleet_of, fleet_weight)\n",
        "\n",
        "struct wrap {\n",
        "  c: cellrow,\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const made = fleet_of(3)\n",
        "  var total = fleet_weight(made)\n",
        "  const own = fleet {\n",
        "    head: cellrow { n: 5, label: \"x\" },\n",
        "    tail: [cellrow { n: 1, label: \"a\" }],\n",
        "    pick: none,\n",
        "    tint: green,\n",
        "  }\n",
        "  total = total + fleet_weight(own)\n",
        "  const picked = match own.pick {\n",
        "    none => 0,\n",
        "    other => other.n,\n",
        "  }\n",
        "  const held = wrap { c: cellrow { n: 3, label: \"held\" } }\n",
        "  total = total + own.head.n + own.tail.len() + picked + held.c.n\n",
        "  println(\"${total}\")\n",
        "  total\n",
        "}\n",
    );
    let root = write_root(&work, &root_manifest, source);
    let entry = root.join("app.ds");
    let (code, out, err) = ds_code(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert_eq!(code, Some(31), "the run answers its verdict: {err}");
    // fleet_weight(made) = area(make(3)) 6 + len([make(1)]) 1 + 0
    // + score(green) 2 = 9; fleet_weight(own) = area(5) 10 + len 1 + 0
    // + 2 = 13; the reads add 5 + 1 + 0 + the local wrap's 3 — 31 in
    // all, the run echoing the entry's return after the println
    assert_eq!(out, "31\n31\n");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The Named word's private-import boundary keeps its refusal: a field
/// naming a type the middle package imported WITHOUT a `pub import` row
/// carries no fact (the name joins no dependent's surface, so no link
/// table row would resolve the word), and the selection refuses at the
/// ordinary DS4021 seam.
#[test]
fn a_privately_imported_type_field_keeps_its_refusal() {
    let (work, lib_id) = named_reexport_fixtures("reexport-named-refused");
    let root_manifest = root_manifest(lib_id, false);
    let source = concat!(
        "import @lib/helper (sealed)\n",
        "\n",
        "fn main() -> int {\n",
        "7\n",
        "}\n",
    );
    let root = write_root(&work, &root_manifest, source);
    let entry = root.join("app.ds");
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(!ok, "the privately-imported type field refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("layout and tag rows are the artifact round"),
        "the refusal names its tier (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

// ---- the cross-module tail transfer over the linked surface ------------

/// The linked tail-loop package's member: the mutual pair (ping/pong)
/// inside one linked module — the deepest loop shape the acyclic package
/// graph permits the cross-module mirror, since a cycle between two
/// packages refuses at resolve, so the pair lives in the linked module
/// and the root's tail transfer crosses the boundary into it. The bases
/// differ so a direction bug cannot pass as the right parity.
const TAIL_LOOP_MEMBER: &str = concat!(
    "pub fn ping(n: int) -> int {\n",
    "  if n == 0 { 4242 } else { pong(n - 1) }\n",
    "}\n",
    "\n",
    "fn pong(n: int) -> int {\n",
    "  if n == 0 { 2424 } else { ping(n - 1) }\n",
    "}\n",
);

/// Installs the tail-loop package and answers the root manifest pinning
/// it plus the app tree for one source spelling. The root tree is one
/// shared directory: a later call overwrites the earlier source, so a
/// test writes, runs, and builds one spelling before writing the next.
fn tail_loop_tree(work: &Path, source: &str) -> PathBuf {
    let pkg = work.join("tloop");
    let manifest = "name = \"@tloop\"\nversion = \"1.0.0\"\n".to_owned();
    let members = [("loop.ds", TAIL_LOOP_MEMBER)];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the loop package installs (stderr: {err})");
    let pkg_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@tloop = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    write_root(work, &root_manifest, source)
}

/// The dep-keyed FuncRefs one built function's pool carries: the uop form
/// each Callt/Call site addressed, with its dependency position.
fn dep_funcrefs(function: &ds_mod::Function) -> Vec<(String, u32)> {
    function
        .code()
        .iter()
        .enumerate()
        .filter_map(|(pc, &word)| {
            let pc = u32::try_from(pc).expect("code length fits u32");
            let ds_vm::abi::Inst::Uop(uop) = ds_vm::abi::Inst::decode(pc, word).ok()? else {
                return None;
            };
            let (ds_vm::abi::uop::Uop::Callt { callee: index, .. }
            | ds_vm::abi::uop::Uop::Call { callee: index, .. }) = uop
            else {
                return None;
            };
            match function.constants().get(usize::from(index.0)) {
                Some(ds_mod::Constant::FuncRef {
                    key: ds_mod::FuncRefKey::Dep(position),
                    ..
                }) => Some((repr_op(uop), *position)),
                _ => None,
            }
        })
        .collect()
}

/// One uop's alphabetic kind, the call-site rows' own label.
fn repr_op(uop: ds_vm::abi::uop::Uop) -> String {
    let repr = format!("{uop:?}");
    repr.chars().take_while(char::is_ascii_alphabetic).collect()
}

/// The cross-module tail transfer's acceptance over the linked
/// surface: the root's tail call into the linked package's function
/// lowers to CALLT — the frame-reuse transfer across the dsmod seam —
/// and the ten-million-hop mutual loop it enters runs to completion on
/// the constant stack the transfer leaves (a stacked 10^7-deep chain
/// would need ~60M stack words against the VM's 1Mi-word limit and traps
/// instead of exiting). The built artifact pins the lowering: main's
/// body carries a Callt whose pool FuncRef addresses the dep position,
/// never the plain Call the stacked reference lowers to.
#[test]
fn a_cross_module_tail_transfer_runs_a_ten_million_hop_loop_over_a_linked_package() {
    let (work, _lib_id) = fixtures("tailloop");
    let source = concat!(
        "import @tloop/loop (ping)\n",
        "\n",
        "fn main() -> int {\n",
        "  ping(10000000)\n",
        "}\n",
    );
    let root = tail_loop_tree(&work, source);
    let entry = root.join("app.ds");
    let (code, out, err) = ds_code(&[
        "run",
        "--print-result",
        entry.to_str().expect("temp path is UTF-8"),
    ]);
    assert_eq!(
        code,
        Some(255),
        "the ten-million-hop run answers its clamped verdict: {err}",
    );
    assert_eq!(
        out, "4242\n",
        "the even-depth base answers across the boundary"
    );

    let out_path = work.join("tail.dsmod");
    let (ok, _, err) = ds(&[
        "build",
        entry.to_str().expect("temp path is UTF-8"),
        "--out",
        out_path.to_str().expect("temp path is UTF-8"),
    ]);
    assert!(ok, "the tail variant builds (stderr: {err})");
    let module = ds_mod::read(&fs::read(&out_path).expect("the artifact writes"))
        .expect("the artifact reads");
    assert_eq!(
        module.deps(),
        &[
            Dep {
                name: "@tloop".to_owned(),
                content_hash: bundle_identity("name = \"@tloop\"\nversion = \"1.0.0\"\n", &[(
                    "loop.ds",
                    TAIL_LOOP_MEMBER
                )],),
            },
            Dep {
                name: "@std".to_owned(),
                content_hash: ds_stdlib_hash(),
            },
        ],
        "the writer records the linked loop package at its bundle identity beside the composed \
         ambient's row"
    );
    let main = module
        .functions()
        .iter()
        .find(|f| f.name() == "main")
        .expect("main lowers");
    assert_eq!(
        dep_funcrefs(main),
        vec![("Callt".to_owned(), 1)],
        "the foreign tail lowers to the frame-reuse transfer over the first linked dep"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The differential: at small depth the frame-reuse path answers
/// byte-identically to the stacked reference — the same source with the
/// call as an arithmetic operand (a plain CALL, every hop a pushed
/// frame) — both parities of the loop's base and the built artifacts
/// pinning the two uop shapes apart.
#[test]
fn the_cross_module_frame_reuse_answers_like_the_stacked_reference() {
    let (work, _lib_id) = fixtures("taildiff");
    for (depth, base, verdict) in [(1001_usize, "2424", 255), (1000, "4242", 255)] {
        // one spelling at a time over the shared root tree: write, run,
        // and build the transfer source, then the stacked one
        let mut answers = Vec::new();
        let mut shapes = Vec::new();
        for (source, artifact) in [
            (
                format!("import @tloop/loop (ping)\n\nfn main() -> int {{\n  ping({depth})\n}}\n"),
                work.join(format!("tail-{depth}.dsmod")),
            ),
            (
                format!(
                    "import @tloop/loop (ping)\n\nfn main() -> int {{\n  ping({depth}) + 0\n}}\n"
                ),
                work.join(format!("stacked-{depth}.dsmod")),
            ),
        ] {
            let root = tail_loop_tree(&work, &source);
            let entry = root.join("app.ds");
            let (code, out, err) = ds_code(&[
                "run",
                "--print-result",
                entry.to_str().expect("temp path is UTF-8"),
            ]);
            assert_eq!(
                code,
                Some(verdict),
                "the variant at depth {depth} answers its verdict: {err}",
            );
            answers.push(out);
            let (ok, _, err) = ds(&[
                "build",
                entry.to_str().expect("temp path is UTF-8"),
                "--out",
                artifact.to_str().expect("temp path is UTF-8"),
            ]);
            assert!(ok, "the variant builds (stderr: {err})");
            let module = ds_mod::read(&fs::read(&artifact).expect("the artifact writes")).unwrap();
            let main = module
                .functions()
                .iter()
                .find(|f| f.name() == "main")
                .expect("main lowers");
            shapes.push(dep_funcrefs(main));
        }
        assert_eq!(
            answers[0], answers[1],
            "frame reuse and stacking answer byte-identically at depth {depth}"
        );
        assert_eq!(answers[0], format!("{base}\n"));
        assert_eq!(
            shapes[0],
            vec![("Callt".to_owned(), 1)],
            "the tail variant transfers through the dep FuncRef"
        );
        assert_eq!(
            shapes[1],
            vec![("Call".to_owned(), 1)],
            "the stacked variant keeps the plain call"
        );
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A fn word staged into a linked function's callable-defaulted parameter
/// splits exactly like a local site's: a non-capturing lambda mints the
/// count-free scalar FuncRef word, so the tail transfers through CALLT
/// across the boundary; a capturing lambda's closure word is a borrow the
/// callee reads during the call, so that tail lowers in place (CALL plus
/// return) — the count cannot ride a frame-reuse transfer.
#[test]
fn a_closure_word_into_a_linked_fn_parameter_keeps_the_in_place_tail() {
    let (work, _lib_id) = fixtures("tailclos");
    let pkg = work.join("fnlib");
    let manifest = "name = \"@fnlib\"\nversion = \"1.0.0\"\n".to_owned();
    let member = "pub fn apply(f: fn(int) -> int, n: int) -> int {\n  f(n)\n}\n";
    let members = [("fnlib.ds", member)];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the fn package installs (stderr: {err})");
    let pkg_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@fnlib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    // one spelling at a time over the shared root tree, the differential's
    // own discipline: the scalar word transfers, the closure word stays
    for (tag, body, expected) in [
        ("scalar", "  apply((x: int) => x + 1, 41)\n", "Callt"),
        (
            "closure",
            "  const bump = 1\n  apply((x: int) => x + bump, 41)\n",
            "Call",
        ),
    ] {
        let source = format!("import @fnlib/fnlib (apply)\n\nfn main() -> int {{\n{body}}}\n");
        let root = write_root(&work, &root_manifest, &source);
        let entry = root.join("app.ds");
        let (code, out, err) = ds_code(&[
            "run",
            "--print-result",
            entry.to_str().expect("temp path is UTF-8"),
        ]);
        assert_eq!(code, Some(42), "the {tag} run answers its verdict: {err}");
        assert_eq!(out, "42\n");
        let out_path = work.join(format!("{tag}.dsmod"));
        let (ok, _, err) = ds(&[
            "build",
            entry.to_str().expect("temp path is UTF-8"),
            "--out",
            out_path.to_str().expect("temp path is UTF-8"),
        ]);
        assert!(ok, "the {tag} variant builds (stderr: {err})");
        let module = ds_mod::read(&fs::read(&out_path).expect("the artifact writes"))
            .expect("the artifact reads");
        let main = module
            .functions()
            .iter()
            .find(|f| f.name() == "main")
            .expect("main lowers");
        assert_eq!(
            dep_funcrefs(main),
            vec![(expected.to_owned(), 1)],
            "the {tag} fn word takes its own tail shape"
        );
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The counted-word member: a string param rides the cross-module tail
/// transfer — the Ref word's claim hands to the linked callee like a
/// local's, its count riding the frame-reuse transfer and the callee's
/// own exit dropping it — and the mutual pair then carries the word
/// down its local hops, so the base's content test reads the word after
/// it survived the seam and every slide below it. The bases answer
/// through the string's content (the local analogue of the claim,
/// ds-lower's deinit tail exit, stages the string the same way), so a
/// slide that lands the Ref word one slot off — or a transfer that
/// drops it early — answers the miss branch instead.
const LEND_MEMBER: &str = concat!(
    "pub fn ping(s: string, n: int) -> int {\n",
    "  if n == 0 {\n",
    "    if s == \"alpha\" { 42 } else { 24 }\n",
    "  } else {\n",
    "    pong(s, n - 1)\n",
    "  }\n",
    "}\n",
    "\n",
    "fn pong(s: string, n: int) -> int {\n",
    "  if n == 0 {\n",
    "    if s == \"alpha\" { 12 } else { 21 }\n",
    "  } else {\n",
    "    ping(s, n - 1)\n",
    "  }\n",
    "}\n",
    "\n",
);

/// Installs the counted-word package and answers the root manifest
/// pinning it plus the app tree for one source spelling, over the
/// shared root tree like the loop package's own helper.
fn lend_tree(work: &Path, source: &str) -> PathBuf {
    let pkg = work.join("lend");
    let manifest = "name = \"@lend\"\nversion = \"1.0.0\"\n".to_owned();
    let members = [("loop.ds", LEND_MEMBER)];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the counted-word package installs (stderr: {err})");
    let pkg_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lend = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    write_root(work, &root_manifest, source)
}

/// The counted Ref word rides the cross-module tail transfer: the
/// root's tail call into the linked package's function hands a string
/// — its claim crossing the dsmod seam with the word, the callee owning
/// it like a local's — and the differential answers byte-identically to
/// the stacked reference at small depth both parities, the built
/// artifacts pinning Callt against Call over the dep-keyed FuncRef.
/// The content-decided bases keep the pin honest: a transfer that
/// lands the Ref word wrong answers the miss branch, not the base.
#[test]
fn a_cross_module_tail_transfer_hands_a_counted_ref_word() {
    let (work, _lib_id) = fixtures("tailref");
    for (depth, base, verdict) in [(1001_usize, "12", 12), (1000, "42", 42)] {
        // one spelling at a time over the shared root tree, the loop
        // package differential's own discipline
        let mut answers = Vec::new();
        let mut shapes = Vec::new();
        for (index, source) in [
            format!(
                "import @lend/loop (ping)\n\nfn main() -> int {{\n  ping(\"alpha\", {depth})\n}}\n"
            ),
            format!(
                "import @lend/loop (ping)\n\nfn main() -> int {{\n  ping(\"alpha\", {depth}) + \
                 0\n}}\n"
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let root = lend_tree(&work, &source);
            let entry = root.join("app.ds");
            let (code, out, err) = ds_code(&[
                "run",
                "--print-result",
                entry.to_str().expect("temp path is UTF-8"),
            ]);
            assert_eq!(
                code,
                Some(verdict),
                "the spelling {index} at depth {depth} answers its verdict: {err}",
            );
            answers.push(out);
            let out_path = work.join(format!("lend-{index}-{depth}.dsmod"));
            let (ok, _, err) = ds(&[
                "build",
                entry.to_str().expect("temp path is UTF-8"),
                "--out",
                out_path.to_str().expect("temp path is UTF-8"),
            ]);
            assert!(ok, "the spelling {index} builds (stderr: {err})");
            let module = ds_mod::read(&fs::read(&out_path).expect("the artifact writes"))
                .expect("the artifact reads");
            assert_eq!(
                module.deps(),
                &[
                    Dep {
                        name: "@lend".to_owned(),
                        content_hash: bundle_identity(
                            "name = \"@lend\"\nversion = \"1.0.0\"\n",
                            &[("loop.ds", LEND_MEMBER)],
                        ),
                    },
                    Dep {
                        name: "@std".to_owned(),
                        content_hash: ds_stdlib_hash(),
                    },
                ],
                "the writer records the counted-word package at its bundle identity beside the \
                 composed ambient's row"
            );
            let main = module
                .functions()
                .iter()
                .find(|f| f.name() == "main")
                .expect("main lowers");
            shapes.push(dep_funcrefs(main));
        }
        assert_eq!(
            answers[0], answers[1],
            "the handed Ref word answers byte-identically to the stacked reference at depth \
             {depth}"
        );
        assert_eq!(answers[0], format!("{base}\n"));
        assert_eq!(
            shapes[0],
            vec![("Callt".to_owned(), 1)],
            "the tail variant transfers the counted word through the dep FuncRef"
        );
        assert_eq!(
            shapes[1],
            vec![("Call".to_owned(), 1)],
            "the stacked variant keeps the plain call"
        );
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The path-shaped deep fixture: the same member the pinned deep
/// package serves.
const PATH_DEEP_MEMBER: &str = "pub fn base() -> int {\n7\n}\n";

/// A directory-shaped dep declaration serves a package run from source:
/// the root's `[deps.@lib]` names the sibling lib directory, resolution
/// reads the package from source (nothing installs it ahead of the run),
/// the content identity lands in the store as a cache fill, the dep's
/// own path dep nests transitively, and the built artifact's link table
/// records the dep at its transitive bundle identity — the nested
/// source-read edge included, so a deeper edit re-keys the row.
#[test]
fn a_local_path_dep_serves_a_package_run() {
    let work = temp_dir("pathdep");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let deep = work.join("deep");
    write_pkg(&deep, "name = \"@deep\"\nversion = \"1.0.0\"\n", &[(
        "deep.ds",
        PATH_DEEP_MEMBER,
    )]);
    let lib_manifest = "name = \"@lib\"\nversion = \"1.2.0\"\n\n[deps.@deep]\npath = \"../deep\"\n";
    let lib_member = "import @deep (base)\n\npub fn twice(n: int) -> int {\nbase() + n\n}\n";
    let lib = work.join("lib");
    write_pkg(&lib, lib_manifest, &[("helper.ds", lib_member)]);
    let root = write_root(
        &work,
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@lib]\npath = \"../lib\"\n",
        ROOT_SOURCE,
    );
    let entry = root.join("app.ds");
    let entry_str = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry_str]);
    assert!(ok, "the path-dep run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n28\n", "the call crosses two source-read packages");

    // the store holds the cache fills under the bundle identities the
    // canonical framing computes — the directory and its saved twin
    // share one identity by construction
    let deep_id = bundle_identity("name = \"@deep\"\nversion = \"1.0.0\"\n", &[(
        "deep.ds",
        PATH_DEEP_MEMBER,
    )]);
    let lib_id = bundle_identity(lib_manifest, &[("helper.ds", lib_member)]);
    let store = cache.join("pkg");
    assert!(
        store.join(format!("{deep_id}.pkg")).is_file(),
        "the deep directory's bundle cached under its identity"
    );
    assert!(
        store.join(format!("{lib_id}.pkg")).is_file(),
        "the lib directory's bundle cached under its identity"
    );

    // and the built artifact's link table records the deps at their
    // transitive bundle identities
    let out_path = work.join("app.dsmod");
    let (ok, _, err) = ds_env(&cache, None, &[
        "build",
        entry_str,
        "--out",
        out_path.to_str().expect("UTF-8"),
    ]);
    assert!(ok, "the path-dep build exits 0 (stderr: {err})");
    let bytes = fs::read(&out_path).expect("the artifact writes");
    let module = ds_mod::read(&bytes).expect("the built artifact reads");
    assert!(
        module
            .deps()
            .iter()
            .any(|dep| dep.name == "@lib" && dep.content_hash == lib_id),
        "the writer records the path dep at its transitive bundle identity"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The vendored layout: a path dep inside the declaring root's own tree
/// (`path = "vendor/util"` below the root). A directory carrying its
/// own `ds.pkg` closes the walk's package boundary, so the vendored
/// tree contributes members only to its own package id: a `pub fn`
/// shared between the root's own member and the vendored member
/// compiles clean (the double membership's DS2005 is gone), the dep
/// resolves from its own directory as its own package (the in-root
/// spelling stays legal), the root's compiled member identity folds
/// only the root's own members — a vendored edit re-keys the dep's
/// bundle and the dep tier's artifact, never the root's member identity
/// — and the save and info faces read the same one-package member set.
#[test]
fn a_vendored_package_root_answers_only_its_own_package() {
    let work = temp_dir("vendored");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let util_manifest = "name = \"@util\"\nversion = \"1.0.0\"\n";
    let util_member = "pub fn helper() -> int {\n6\n}\n";
    let vendored = root_dir(&work).join("vendor/util");
    write_pkg(&vendored, util_manifest, &[("util.ds", util_member)]);
    // the clash the double membership refused: the same `pub fn helper`
    // lives in the root's own member and the vendored member
    let root_manifest =
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@util]\npath = \"vendor/util\"\n";
    let root_member = concat!(
        "import @std/io\n",
        "import @util/util (helper as from_util)\n",
        "\n",
        "fn main() -> () {\n",
        "println(\"${helper()}\")\n",
        "println(\"${from_util()}\")\n",
        "}\n",
    );
    let lib_member = "pub fn helper() -> int {\n5\n}\n";
    let root = root_dir(&work);
    write_pkg(&root, root_manifest, &[
        ("app.ds", root_member),
        ("lib.ds", lib_member),
    ]);
    let entry = root.join("app.ds");
    let entry_str = entry.to_str().expect("temp path is UTF-8");

    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry_str]);
    assert!(
        ok,
        "the vendored clash compiles clean, no DS2005 (stderr: {err})"
    );
    assert!(
        !err.contains("already defined") && !err.contains("DS2005"),
        "the double membership's refusal is gone (stderr: {err})"
    );
    assert_eq!(
        out, "5\n6\n",
        "the root's own helper answers, the vendored dep's aliased import answers its own"
    );

    // the dep resolved from its own directory: its bundle cache-fills
    // the store under its own identity, distinct from the root's
    let util_id = bundle_identity(util_manifest, &[("util.ds", util_member)]);
    let root_id = bundle_identity(root_manifest, &[
        ("app.ds", root_member),
        ("lib.ds", lib_member),
    ]);
    assert_ne!(
        util_id, root_id,
        "the two packages frame distinct identities"
    );
    let store = cache.join("pkg");
    assert!(
        store.join(format!("{util_id}.pkg")).is_file(),
        "the vendored package cache-fills under its own identity"
    );

    // the root's compiled member identity folds only the root's own
    // members: the vendored member is no part of it
    let artifact = work.join("root.dsmod");
    let (ok, _, err) = ds_env(&cache, None, &[
        "build",
        entry_str,
        "--out",
        artifact.to_str().expect("UTF-8"),
    ]);
    assert!(ok, "the vendored-root build exits 0 (stderr: {err})");
    let module = ds_mod::read(&fs::read(&artifact).expect("the artifact writes"))
        .expect("the built artifact reads");
    let root_members = member_identity([
        ("app.ds", root_member.as_bytes()),
        ("lib.ds", lib_member.as_bytes()),
    ])
    .expect("the fixture folds");
    assert_eq!(
        module.source_hash(),
        root_members,
        "the root's member identity is a pure function of its own tree"
    );

    // a vendored-only edit re-keys the dep's bundle and the dep tier's
    // artifact; the root's member identity stays put
    let (ok, _, dep_err_cold) = ds_debug(&cache, &["run", "--print-result", entry_str]);
    assert!(ok, "the warm run succeeds (stderr: {dep_err_cold})");
    fs::write(vendored.join("util.ds"), "pub fn helper() -> int {\n9\n}\n")
        .expect("the vendored edit writes");
    let util_id_edited = bundle_identity(util_manifest, &[(
        "util.ds",
        "pub fn helper() -> int {\n9\n}\n",
    )]);
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry_str]);
    assert!(ok, "the run over the edited dep succeeds (stderr: {err})");
    assert_eq!(
        out, "5\n9\n",
        "the vendored edit answers through the dep import only"
    );
    assert!(
        store.join(format!("{util_id_edited}.pkg")).is_file(),
        "the edited dep re-keys its own bundle row"
    );
    let (_, _, dep_err_warm) = ds_debug(&cache, &["run", "--print-result", entry_str]);
    let cold_dep = dep_artifact_path(&dep_err_cold);
    let warm_dep = dep_artifact_path(&dep_err_warm);
    assert_ne!(
        cold_dep, warm_dep,
        "the dep tier's artifact re-keys with the vendored edit"
    );
    // rebuild over the edited dep: the root's member identity compares
    // against the same fold the first build answered
    let (ok, _, err) = ds_env(&cache, None, &[
        "build",
        entry_str,
        "--out",
        artifact.to_str().expect("UTF-8"),
    ]);
    assert!(ok, "the rebuild exits 0 (stderr: {err})");
    let module = ds_mod::read(&fs::read(&artifact).expect("the rebuilt artifact writes"))
        .expect("the rebuilt artifact reads");
    assert_eq!(
        module.source_hash(),
        root_members,
        "the vendored edit never moves the root's member identity"
    );

    // the info face reads the same one-package member set: the vendored
    // member renders no surface
    let (ok, out, err) = ds(&["info", root.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the info walk succeeds (stderr: {err})");
    assert_eq!(
        out, "pub fn helper() -> int\n",
        "only the root's own surface renders"
    );

    // the save face is unchanged: a path dep still refuses the install
    let (ok, _, err) = ds(&["save", root.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the path-dep save still refuses (stdout)");
    assert!(
        err.contains("`@util`") && err.contains("publishing converts"),
        "the refusal names the dep and the publish conversion (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The vendored fixture's root directory: the tree the run entry lives
/// in.
fn root_dir(work: &Path) -> PathBuf {
    work.join("root")
}

/// The artifact path the last `ds dep cache:` debug line names, the dep
/// tier's key observable.
fn dep_artifact_path(debug: &str) -> String {
    debug
        .lines()
        .rfind(|line| line.starts_with("ds dep cache: "))
        .expect("the dep tier reports a decision")
        .split_whitespace()
        .next_back()
        .expect("the debug line names its artifact")
        .to_owned()
}

/// One dep declared at both shapes in one manifest is parse-time drift:
/// the DS4014 names the shape mix, and the run refuses before any
/// resolution.
#[test]
fn a_dep_declared_at_both_shapes_refuses() {
    let work = temp_dir("pathdep-both");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let lib = work.join("lib");
    write_pkg(&lib, "name = \"@lib\"\nversion = \"1.0.0\"\n", &[(
        "helper.ds",
        "pub fn twice(n: int) -> int {\nn\n}\n",
    )]);
    let root = write_root(
        &work,
        concat!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n",
            "@lib = { ver = \"1.0.0\", hash = \"blake3:00000000000000000000000000000000\" }\n",
            "\n[deps.@lib]\npath = \"../lib\"\n",
        ),
        ROOT_SOURCE,
    );
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "the both-shape manifest refuses");
    assert!(
        err.contains("DS4014") && err.contains("both a registry pin and a local path"),
        "the drift names the shape mix: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A transitive path dep naming the root (a sibling spelling of the
/// package under development) refuses at the cycle check, both shapes'
/// edges reading the one final graph.
#[test]
fn a_transitive_path_dep_cycle_refuses() {
    let work = temp_dir("pathdep-cycle");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let side = work.join("side");
    write_pkg(
        &side,
        "name = \"side\"\nversion = \"1.0.0\"\n\n[deps.app]\npath = \"../root\"\n",
        &[("side.ds", "pub fn member() -> int {\n1\n}\n")],
    );
    let root = write_root(
        &work,
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.side]\npath = \"../side\"\n",
        "fn main() -> int {\n1\n}\n",
    );
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "the path cycle refuses");
    assert!(
        err.contains("cross-package dependency cycle"),
        "the refusal names the cycle: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A cross-package cycle refuses through the diagnostic writer with its
/// documented code: one rendered DS4005 names the whole cycle — the
/// repeated first-and-last package — and no per-edge cascade, the two
/// renderings answering the same single diagnostic.
#[test]
fn a_cycle_refusal_renders_its_documented_code() {
    let work = temp_dir("pathdep-cycle-code");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let x = work.join("pkg_x");
    write_pkg(
        &x,
        "name = \"@pkg_x\"\nversion = \"1.0.0\"\n\n[deps.@pkg_y]\npath = \"../pkg_y\"\n",
        &[("x.ds", "pub fn xv() -> int {\n1\n}\n")],
    );
    let y = work.join("pkg_y");
    write_pkg(
        &y,
        "name = \"@pkg_y\"\nversion = \"1.0.0\"\n\n[deps.@pkg_x]\npath = \"../pkg_x\"\n",
        &[("y.ds", "pub fn yv() -> int {\n2\n}\n")],
    );
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        x.join("x.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "the cycle refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("error[DS4005]: cross-package dependency cycle: "),
        "the refusal renders its documented code: {err}"
    );
    assert!(
        err.contains("@pkg_x -> @pkg_y -> @pkg_x"),
        "the message names the cycle first-and-last: {err}"
    );
    assert_eq!(
        err.matches("error[").count(),
        1,
        "the two-package graph answers one diagnostic, no per-edge cascade: {err}"
    );
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        "--error-format",
        "json",
        x.join("x.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "the json cycle refuses");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 1, "one object answers the cycle: {err}");
    assert!(
        lines[0].starts_with(r#"{"code":"DS4005","severity":"error","message":"cross-package dependency cycle: @pkg_x -> @pkg_y -> @pkg_x","spans":[],"notes":[],"suggestions":[]}"#),
        "the cycle renders one span-free diagnostic object: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A path dep the provider does not serve refuses through the
/// diagnostic writer with its documented code: one rendered DS4006
/// names the dep and the directory it would fill from, the same single
/// diagnostic in both renderings.
#[test]
fn a_missing_path_dep_renders_its_documented_code() {
    let work = temp_dir("pathdep-missing-code");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let root = write_root(
        &work,
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@ghost]\npath = \"../ghost\"\n",
        concat!(
            "import @std/io (println)\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"unreachable\")\n",
            "  0\n",
            "}\n",
        ),
    );
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "the missing path dep refuses");
    assert_eq!(out, "");
    assert!(
        err.contains("error[DS4006]: `@ghost` at "),
        "the refusal renders its documented code and the dep: {err}"
    );
    assert!(
        err.contains("ghost"),
        "the message names the demanded directory: {err}"
    );
    assert_eq!(
        err.matches("error[").count(),
        1,
        "the refused front answers one diagnostic: {err}"
    );
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        "--error-format",
        "json",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "the json missing dep refuses");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 1, "one object answers the missing dep: {err}");
    assert!(
        lines[0].starts_with(r#"{"code":"DS4006","severity":"error","message":"`@ghost` at "#),
        "the missing dep renders one diagnostic object: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

// ---- the link layering (the four layers over one trait's head) ----

/// The layering fixture's trait and type: one trait, one struct, one
/// head every impl of the face declares over.
const LAYER_CELL: &str = concat!(
    "pub trait greet {\n",
    "  fn greet(self) -> string\n",
    "}\n",
    "\n",
    "pub struct cellrow {\n",
    "  n: int\n",
    "}\n",
    "\n",
);

/// The layering root's manifest beside its entry: every layer face's
/// deps are sibling directories the resolution reads from source.
fn layer_root_manifest(deps: &[&str]) -> String {
    let mut manifest = "name = \"app\"\nversion = \"0.1.0\"\n".to_owned();
    for dep in deps {
        let _ = write!(
            manifest,
            "\n[deps.{dep}]\npath = \"../{}\"\n",
            dep.trim_start_matches('@')
        );
    }
    manifest
}

/// Writes one layering fixture package and answers its member text.
fn write_layer_pkg(work: &Path, name: &str, deps: &[&str], member: &str) {
    let mut manifest = format!("name = \"{name}\"\nversion = \"1.0.0\"\n");
    for dep in deps {
        let _ = write!(
            manifest,
            "\n[deps.{dep}]\npath = \"../{}\"\n",
            dep.trim_start_matches('@')
        );
    }
    let dir = work.join(name.trim_start_matches('@'));
    write_pkg(&dir, &manifest, &[(
        format!("{}.ds", name.trim_start_matches('@')).as_str(),
        member,
    )]);
}

/// The root package's own impl wins over every dependency's: the
/// linked impl of the dependency's own head shadowing is the warning
/// that names the winner, the loser, and the action, and the run's
/// dispatch answers the root's body.
#[test]
fn the_root_package_impl_shadows_a_dependency_impl_with_a_warning() {
    let work = temp_dir("layer-root");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@lib",
        &[],
        &format!(
            "{LAYER_CELL}impl greet for cellrow {{\n  fn greet(self) -> string {{\n    \"lib \
             ${{self.n}}\"\n  }}\n}}\n"
        ),
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@lib"]), &[(
        "app.ds",
        concat!(
            "import @lib (cellrow, greet)\n",
            "import @std/io (println)\n",
            "\n",
            "impl greet for cellrow {\n",
            "  fn greet(self) -> string {\n",
            "    \"root ${self.n}\"\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 3 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        ok,
        "the shadowing resolves and the run stands (stderr: {err})"
    );
    assert_eq!(out, "root 3\n", "the root's own impl takes the head");
    assert!(
        err.contains("DS2047"),
        "the shadowing warns, never silent (stderr: {err})"
    );
    assert!(
        err.contains("`@lib@1.0.0`'s impl is shadowed: the root package's own impl takes the head"),
        "the warning names the winner and the loser: {err}"
    );
    assert!(
        err.contains("drop @lib@1.0.0's impl to adopt it, or keep the current selection"),
        "the warning names the action: {err}"
    );
    // one pair, one warning; the primary span sits at the root's own
    // impl item (the site the action addresses), the producer's row
    // demoted to the secondary evidence
    assert_eq!(
        err.matches("warning[DS2047]").count(),
        1,
        "one warning per shadowing pair (stderr: {err})"
    );
    assert!(
        err.contains("the winning local impl") && err.contains("the shadowed impl"),
        "the render labels both sides: {err}"
    );
    let warning = &err[err.find("warning[DS2047]").expect("the warning renders")..];
    let site = warning
        .lines()
        .find(|line| line.trim_start().starts_with("-->"))
        .expect("the warning names a primary site");
    assert!(
        site.contains("app.ds"),
        "the primary span sits at the root's own impl, not the producer's: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The layered shadowing names each compile's own winner: one run
/// compiles the mid package beside the root, and each compile's own
/// root-over-deps pair warns once at its own consumer site — mid's
/// compile naming mid's impl the winner, the root's naming the root's
/// own — so no two DS2047 renders repeat byte-identically (the
/// unnamed-winner render used to print the two compiles' warnings
/// word for word the same).
#[test]
fn the_layered_shadow_warnings_name_each_compile_s_own_winner() {
    let work = temp_dir("layer-named");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@lib",
        &[],
        &format!(
            "{LAYER_CELL}impl greet for cellrow {{\n  fn greet(self) -> string {{\n    \"lib \
             ${{self.n}}\"\n  }}\n}}\n"
        ),
    );
    write_layer_pkg(
        &work,
        "@mid",
        &["@lib"],
        concat!(
            "import @lib (cellrow, greet)\n",
            "\n",
            "impl greet for cellrow {\n",
            "  fn greet(self) -> string {\n",
            "    \"mid ${self.n}\"\n",
            "  }\n",
            "}\n",
            "\n",
            "pub fn mid_mark() -> int {\n",
            "  7\n",
            "}\n",
        ),
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@lib", "@mid"]), &[(
        "app.ds",
        concat!(
            "import @lib (cellrow, greet)\n",
            "import @mid (mid_mark)\n",
            "import @std/io (println)\n",
            "\n",
            "impl greet for cellrow {\n",
            "  fn greet(self) -> string {\n",
            "    \"root ${self.n}\"\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 3 }.greet())\n",
            "  println(\"${mid_mark()}\")\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(ok, "the layered shadowing runs stand (stderr: {err})");
    assert_eq!(out, "root 3\n7\n", "the root's own impl takes the head");
    // one warning per shadowing pair per compile: mid's compile pairs
    // @lib's impl against mid's own, the root's pairs it against the
    // root's own and pairs @mid's impl against the root's own
    assert_eq!(
        err.matches("warning[DS2047]").count(),
        3,
        "each compile's pair warns once (stderr: {err})"
    );
    assert_eq!(
        err.matches("`@lib@1.0.0`'s impl is shadowed").count(),
        2,
        "@lib's impl warns once per compile beside it (stderr: {err})"
    );
    assert_eq!(
        err.matches("`@mid@1.0.0`'s impl is shadowed").count(),
        1,
        "@mid's impl warns once at the root compile (stderr: {err})"
    );
    let blocks: Vec<&str> = err.split("warning[DS2047]").skip(1).collect();
    for (at, a) in blocks.iter().enumerate() {
        for b in blocks.iter().skip(at + 1) {
            assert_ne!(a, b, "no two shadow warnings render byte-identical");
        }
    }
    // each render names its own consumer site the winner: mid's
    // compile points at its own member, the root's at the root's own
    assert!(
        blocks.iter().any(|block| block.contains(" --> mid.ds:")
            && block.contains("the winning local impl")),
        "mid's compile names its own impl the winner: {err}"
    );
    assert_eq!(
        blocks
            .iter()
            .filter(|block| block.contains("app.ds:") && block.contains("the winning local impl"))
            .count(),
        2,
        "the root's compile names its own impl the winner for both losers: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// An origin impl (the package declaring the type or the trait) wins
/// over a third party's: the third party impls the origin's trait over
/// the origin's type through its own `pub import`, the link resolves
/// the overlap to the origin's row, and the warning names both
/// packages while the run answers the origin's body.
#[test]
fn an_origin_impl_shadows_a_third_party_impl() {
    let work = temp_dir("layer-origin");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@base",
        &[],
        &format!(
            "{LAYER_CELL}impl greet for cellrow {{\n  fn greet(self) -> string {{\n    \"base \
             ${{self.n}}\"\n  }}\n}}\n"
        ),
    );
    write_layer_pkg(
        &work,
        "@ext",
        &["@base"],
        concat!(
            "pub import @base (cellrow, greet)\n",
            "\n",
            "impl greet for cellrow {\n",
            "  fn greet(self) -> string {\n",
            "    \"ext ${self.n}\"\n",
            "  }\n",
            "}\n",
        ),
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@base", "@ext"]), &[(
        "app.ds",
        concat!(
            "import @base (cellrow, greet)\n",
            "import @ext\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 3 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        ok,
        "the origin's row wins and the run stands (stderr: {err})"
    );
    assert_eq!(
        out, "base 3\n",
        "the origin impl takes the head over the third party's"
    );
    assert!(
        err.contains("`@ext@1.0.0`'s impl is shadowed: `@base@1.0.0`'s impl takes the head"),
        "the warning names the origin as the winner and the third party as the loser: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A middle package's trait impl over the origin's head serves a
/// dependent that imports it: the mid imports the origin's trait and
/// head privately (no re-export), its impl rides the third-party row
/// with the origin's position carried, and the dependent's dispatch
/// answers the mid's body. Two such rows of one head refuse DS2048
/// naming both `name@version`.
#[test]
fn a_mid_package_trait_impl_over_an_origin_head_serves_the_dependent() {
    let work = temp_dir("trait-mid-serve");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@origin",
        &[],
        concat!(
            "pub trait paint {\n",
            "  fn paint(self) -> int\n",
            "}\n",
            "\n",
            "pub struct bead {\n",
            "  n: int\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@mid1",
        &["@origin"],
        concat!(
            "import @origin (paint, bead)\n",
            "\n",
            "impl paint for bead {\n",
            "  fn paint(self) -> int {\n",
            "    100\n",
            "  }\n",
            "}\n",
        ),
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@mid1", "@origin"]), &[(
        "app.ds",
        concat!(
            "import @origin (paint, bead)\n",
            "import @mid1\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(\"${bead { n: 6 }.paint()}\")\n",
            "}\n",
        ),
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        ok,
        "the third-party row serves the dependent's dispatch (stderr: {err})"
    );
    assert_eq!(out, "100\n", "the mid package's impl answers the dispatch");
    assert!(
        !err.contains("DS2047") && !err.contains("DS2048"),
        "a lone third-party row serves with no layering diagnostic: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Two middle packages' trait impls of one origin head refuse the link
/// naming both `name@version`: no package-identity layer separates the
/// third-party rows, so the link takes neither — the DS2048 tie over
/// the trait seam, the rows having crossed through private imports.
#[test]
fn two_third_party_trait_impls_of_one_head_refuse_naming_both() {
    let work = temp_dir("trait-mid-tie");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@origin",
        &[],
        concat!(
            "pub trait paint {\n",
            "  fn paint(self) -> int\n",
            "}\n",
            "\n",
            "pub struct bead {\n",
            "  n: int\n",
            "}\n",
        ),
    );
    for (name, answer) in [("@mid1", "100"), ("@mid2", "200")] {
        let member = format!(
            "import @origin (paint, bead)\n\nimpl paint for bead {{\n  fn paint(self) -> int              {{\n    {answer}\n  }}\n}}\n"
        );
        write_layer_pkg(&work, name, &["@origin"], &member);
    }
    let root = work.join("root");
    write_pkg(
        &root,
        &layer_root_manifest(&["@mid1", "@mid2", "@origin"]),
        &[(
            "app.ds",
            concat!(
                "import @origin (paint, bead)\n",
                "import @mid1\n",
                "import @mid2\n",
                "import @std/io (println)\n",
                "\n",
                "fn main() -> () {\n",
                "  println(\"${bead { n: 6 }.paint()}\")\n",
                "}\n",
            ),
        )],
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        !ok,
        "two third-party trait rows refuse the link (stderr: {err})"
    );
    assert!(
        err.contains("DS2048"),
        "the refusal is the layer conflict's own code: {err}"
    );
    assert!(
        err.contains("@mid1@1.0.0") && err.contains("@mid2@1.0.0"),
        "the refusal names both packages' name@version: {err}"
    );
    assert!(
        err.contains("both declare impls of `paint` for `bead`"),
        "the refusal names the trait and the head: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The origin's own impl takes a third party's trait row over a head
/// the third party imported privately: the layering adjudicates the
/// crossing the same pub-import spelling answers, the run answers the
/// origin's body, and the shadowing warning names both packages.
#[test]
fn an_origin_impl_takes_a_third_party_trait_row_over_a_private_head() {
    let work = temp_dir("trait-mid-origin");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@origin",
        &[],
        concat!(
            "pub trait paint {\n",
            "  fn paint(self) -> int\n",
            "}\n",
            "\n",
            "pub struct bead {\n",
            "  n: int\n",
            "}\n",
            "\n",
            "impl paint for bead {\n",
            "  fn paint(self) -> int {\n",
            "    self.n\n",
            "  }\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@mid1",
        &["@origin"],
        concat!(
            "import @origin (paint, bead)\n",
            "\n",
            "impl paint for bead {\n",
            "  fn paint(self) -> int {\n",
            "    100\n",
            "  }\n",
            "}\n",
        ),
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@mid1", "@origin"]), &[(
        "app.ds",
        concat!(
            "import @origin (paint, bead)\n",
            "import @mid1\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(\"${bead { n: 6 }.paint()}\")\n",
            "}\n",
        ),
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        ok,
        "the origin's row wins and the run stands (stderr: {err})"
    );
    assert_eq!(
        out, "6\n",
        "the origin impl takes the head over the third party's"
    );
    assert!(
        err.contains("DS2047"),
        "the shadowing warns, never silent (stderr: {err})"
    );
    assert!(
        err.contains("`@mid1@1.0.0`'s impl is shadowed: `@origin@1.0.0`'s impl takes the head"),
        "the warning names the origin as the winner and the third party as the loser: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A facade re-exporting a mid's re-export folds the mid's own impl row
/// under the mid's own link position and `name@version` stamp: a
/// consumer importing only the facade dispatches the mid's body — the
/// facade's own compile never served the mid's rows, so the fold walks
/// the selected re-export chain, and the dep list carries every chain
/// package it folds.
#[test]
fn a_facade_only_consumer_serves_a_chained_re_exporter_impl_row() {
    let work = temp_dir("trait-facade-serve");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@origin",
        &[],
        concat!(
            "pub trait paint {\n",
            "  fn paint(self) -> int\n",
            "}\n",
            "\n",
            "pub struct bead {\n",
            "  n: int\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@mid",
        &["@origin"],
        concat!(
            "pub import @origin (paint, bead)\n",
            "\n",
            "impl paint for bead {\n",
            "  fn paint(self) -> int {\n",
            "    100\n",
            "  }\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@facade",
        &["@mid"],
        "pub import @mid (paint, bead)\n",
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@facade"]), &[(
        "app.ds",
        concat!(
            "import @facade (paint, bead)\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(\"${bead { n: 6 }.paint()}\")\n",
            "}\n",
        ),
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        ok,
        "the chained re-exporter's row serves the facade-only dispatch (stderr: {err})"
    );
    assert_eq!(out, "100\n", "the mid package's impl answers the dispatch");
    assert!(
        !err.contains("DS2013") && !err.contains("DS2047") && !err.contains("DS2048"),
        "a lone chained row serves with no layering diagnostic: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Two chained re-exporters' impls of one origin head refuse the link
/// naming both `name@version`: the mid re-exports the rival's
/// re-export and both declare their own impl over the origin's head,
/// the facade's own compile carries only the mid's row (its own root
/// over the rival's third-party rows), and the facade-only consumer's
/// fold carries both rows into one third-party layer — no
/// package-identity layer separates them, so the link takes neither.
#[test]
fn two_chained_re_exporter_impls_of_one_head_refuse_naming_both() {
    let work = temp_dir("trait-facade-tie");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@origin",
        &[],
        concat!(
            "pub trait paint {\n",
            "  fn paint(self) -> int\n",
            "}\n",
            "\n",
            "pub struct bead {\n",
            "  n: int\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@rival",
        &["@origin"],
        concat!(
            "pub import @origin (paint, bead)\n",
            "\n",
            "impl paint for bead {\n",
            "  fn paint(self) -> int {\n",
            "    300\n",
            "  }\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@mid",
        &["@rival"],
        concat!(
            "pub import @rival (paint, bead)\n",
            "\n",
            "impl paint for bead {\n",
            "  fn paint(self) -> int {\n",
            "    100\n",
            "  }\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@facade",
        &["@mid"],
        "pub import @mid (paint, bead)\n",
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@facade"]), &[(
        "app.ds",
        concat!(
            "import @facade (paint, bead)\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(\"${bead { n: 6 }.paint()}\")\n",
            "}\n",
        ),
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        !ok,
        "two chained re-exporter rows refuse the link (stderr: {err})"
    );
    assert!(
        err.contains("DS2048"),
        "the refusal is the layer conflict's own code: {err}"
    );
    assert!(
        err.contains("@mid@1.0.0") && err.contains("@rival@1.0.0"),
        "the refusal names both chain packages' name@version: {err}"
    );
    assert!(
        err.contains("both declare impls of `paint` for `bead`"),
        "the refusal names the trait and the head: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A dependent package's own inherent impl over a linked (non-ambient)
/// type serves that package's own call sites: the middle package's body
/// wins each member name it spells inside its own compile, the
/// root-over-deps layering warning DS2052 names the origin's shadowed
/// row, the origin's bodies keep their behavior in its own functions,
/// and the origin's rows cross to the consumer beside the middle
/// package's exported functions.
#[test]
fn a_dependent_package_impl_over_a_linked_type_serves_its_own_call_sites() {
    let work = temp_dir("layer-dependent");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@base",
        &[],
        concat!(
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "}\n",
            "pub fn base(p: pair) -> int {\n",
            "  p.size()\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@mid",
        &["@base"],
        concat!(
            "pub import @base (pair, base)\n",
            "\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a * self.b\n",
            "  }\n",
            "}\n",
            "\n",
            "pub fn mid(p: pair) -> int {\n",
            "  p.size()\n",
            "}\n",
        ),
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@base", "@mid"]), &[(
        "app.ds",
        concat!(
            "import @base (pair, base)\n",
            "import @mid (mid)\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  const p = pair { a: 3, b: 4 }\n",
            "  println(\"${base(p)} ${mid(p)} ${p.size()}\")\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        ok,
        "the dependent's own impl compiles and the run stands (stderr: {err})"
    );
    assert_eq!(
        out, "7 12 7\n",
        "the middle package's body serves its own call site and the origin's rows serve the \
         consumer"
    );
    assert!(
        err.contains("DS2052") && err.contains("shadows") && err.contains("`size`"),
        "the middle package's own impl wins the name with the layering warning: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Two third-party impls of one trait over one head refuse the link
/// naming both `name@version`: no package-identity layer separates
/// them, so the link takes neither and the run refuses.
#[test]
fn two_third_party_impls_refuse_the_link_naming_both() {
    let work = temp_dir("layer-tie");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    // the origin declares the trait and the type but impls neither:
    // both extending packages are third parties
    write_layer_pkg(&work, "@base", &[], LAYER_CELL);
    for ext in ["@exta", "@extb"] {
        let body = format!(
            "pub import @base (cellrow, greet)\n\nimpl greet for cellrow {{\n  fn greet(self) -> \
             string {{\n    \"{ext} ${{self.n}}\"\n  }}\n}}\n"
        );
        write_layer_pkg(&work, ext, &["@base"], &body);
    }
    let root = work.join("root");
    write_pkg(
        &root,
        &layer_root_manifest(&["@base", "@exta", "@extb"]),
        &[(
            "app.ds",
            concat!(
                "import @base (cellrow, greet)\n",
                "import @exta\n",
                "import @extb\n",
                "import @std/io (println)\n",
                "\n",
                "fn main() -> () {\n",
                "  println(cellrow { n: 3 }.greet())\n",
                "}\n",
            ),
        )],
    );
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "two third-party impls refuse the link (stderr: {err})");
    assert!(
        err.contains("DS2048"),
        "the refusal is the layer conflict's own code: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The lifted third-party inherent row answers at the consumer: the
/// declaring package's own member over a re-exported owner serves the
/// consumer's dot call, while the owner origin's folded row takes each
/// member both packages spell with the DS2052 warning naming the
/// loser's `name@version` and the action.
#[test]
fn the_declaring_package_row_answers_over_a_reexported_owner() {
    let work = temp_dir("inherent-reexport-owner");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@base",
        &[],
        concat!(
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@mid",
        &["@base"],
        concat!(
            "pub import @base (pair)\n",
            "\n",
            "impl pair {\n",
            "  fn flipped(self) -> int {\n",
            "    self.a * self.b\n",
            "  }\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a * self.b\n",
            "  }\n",
            "}\n",
        ),
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@base", "@mid"]), &[(
        "app.ds",
        concat!(
            "import @mid (pair)\n",
            "\n",
            "fn main() -> () {\n",
            "  const p = pair { a: 3, b: 4 }\n",
            "  println(\"${p.flipped()} ${p.size()}\")\n",
            "}\n",
        ),
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        ok,
        "the lifted row answers and the run stands (stderr: {err})"
    );
    assert_eq!(
        out, "12 7\n",
        "the declaring package's member serves and the origin's takes the shared name"
    );
    let origin_text =
        "@mid@1.0.0's impl member `size` of `pair` is shadowed: @base@1.0.0's impl takes the name";
    assert!(
        err.contains(origin_text),
        "the origin layer's warning names the loser and the winner: {err}"
    );
    assert!(
        err.contains("drop @mid@1.0.0's impl to adopt it, or keep the current selection"),
        "the warning names the action: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Two third-party inherent impls of one member name refuse the link
/// naming both `name@version`: an inherent call addresses the body
/// directly and carries no selection spelling, so no package-identity
/// layer separates the rows and the link takes neither.
#[test]
fn two_third_party_inherent_members_refuse_naming_both() {
    let work = temp_dir("inherent-tie");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@base",
        &[],
        concat!(
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "}\n",
        ),
    );
    for (name, factor) in [("@exta", "10"), ("@extb", "20")] {
        let body = format!(
            "pub import @base (pair)\n\nimpl pair {{\n  fn tie(self) -> int {{\n    self.a * \
             {factor}\n  }}\n}}\n"
        );
        write_layer_pkg(&work, name, &["@base"], &body);
    }
    let root = work.join("root");
    write_pkg(
        &root,
        &layer_root_manifest(&["@base", "@exta", "@extb"]),
        &[(
            "app.ds",
            concat!(
                "import @base (pair)\n",
                "import @exta\n",
                "import @extb\n",
                "\n",
                "fn main() -> () {\n",
                "  println(pair { a: 3, b: 4 }.tie())\n",
                "}\n",
            ),
        )],
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        !ok,
        "two third-party inherent rows refuse the link (stderr: {err})"
    );
    assert!(
        err.contains("DS2048"),
        "the refusal is the layer conflict's own code: {err}"
    );
    assert!(
        err.contains("@exta@1.0.0") && err.contains("@extb@1.0.0"),
        "the refusal names both packages' name@version: {err}"
    );
    assert!(
        err.contains("impl member `tie` of `pair`"),
        "the refusal names the member and the owner: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The lifted row answers identically at the two ambient readings: the
/// same app over a @std-declaring root (the shrunk core composing
/// first) and over an undeclaring root (the merged ambient) answers
/// byte for byte — the lifted gate reads only the consuming compile's
/// own imports, its registry, and the dep-stamped facts, so no reading
/// grows a row the other lacks.
#[test]
fn the_lifted_row_answers_identically_at_both_ambient_readings() {
    let work = temp_dir("inherent-dual");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@base",
        &[],
        concat!(
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "}\n",
        ),
    );
    write_layer_pkg(
        &work,
        "@mid",
        &["@base"],
        concat!(
            "pub import @base (pair)\n",
            "\n",
            "impl pair {\n",
            "  fn flipped(self) -> int {\n",
            "    self.a * self.b\n",
            "  }\n",
            "}\n",
            "\n",
            "pub fn mid(p: pair) -> int {\n",
            "  p.flipped()\n",
            "}\n",
        ),
    );
    let app = concat!(
        "import @base (pair)\n",
        "import @mid (mid)\n",
        "\n",
        "fn main() -> () {\n",
        "  const p = pair { a: 3, b: 4 }\n",
        "  println(\"${mid(p)} ${p.flipped()} ${p.size()}\")\n",
        "}\n",
    );
    let run = |root: PathBuf, manifest: String| {
        write_pkg(&root, &manifest, &[("app.ds", app)]);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8").to_owned();
        ds_env(&cache, None, &["run", "--print-result", &entry])
    };
    let (_package, std_id, ver) = std_package_facts();
    let std_hash = std_id.to_string();
    let mut declaring = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@std = {{ ver = \"{ver}\", hash = \
         \"blake3:{std_hash}\" }}\n"
    );
    for dep in ["@base", "@mid"] {
        let _ = write!(
            declaring,
            "\n[deps.{dep}]\npath = \"../{}\"\n",
            dep.trim_start_matches('@')
        );
    }
    let (declaring_ok, declaring_out, declaring_err) = run(work.join("root-declaring"), declaring);
    assert!(
        declaring_ok,
        "the declaring reading answers (stderr: {declaring_err})"
    );
    let (merged_ok, merged_out, merged_err) = run(
        work.join("root-merged"),
        layer_root_manifest(&["@base", "@mid"]),
    );
    assert!(
        merged_ok,
        "the merged reading answers (stderr: {merged_err})"
    );
    assert_eq!(
        declaring_out, "12 12 7\n",
        "the lifted row serves beside the origin's at the declaring reading"
    );
    assert_eq!(
        merged_out, declaring_out,
        "the two readings answer byte for byte"
    );
    assert!(
        !declaring_err.contains("DS2052") && !merged_err.contains("DS2052"),
        "no lifted row trips a shadow: {declaring_err} / {merged_err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The chan pool over the linked http face answers identically at
/// the two ambient readings: the app imports the @std/http module's
/// bindable rows (`percent_decode`, `status_text` — a struct face
/// refuses the cross-package bind, so the module's `http_req` shapes
/// stay the producer's own) and composes the fixture's worker-pool
/// stop over the ambient `chan` beside them, over a @std-declaring
/// root (the shrunk core composing first, http.ds a linked bundle
/// member whose chan shapes lower inside the producer's own compile,
/// the consumer never seeing a chan word off the link) and over an
/// undeclaring root (the merged ambient, the module row served
/// through the implicit @std graph). The two readings answer byte for
/// byte — the spelling key of the heap exemption and the
/// resolved-declaration key name the same ambient `chan`
/// constructor at every reachable spelling, so no reading grows a
/// shape the other lacks.
#[test]
fn the_chan_pool_over_the_linked_http_face_answers_at_both_ambient_readings() {
    let work = temp_dir("http-dual");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let app = concat!(
        "import @std/http (percent_decode, status_text)\n",
        "\n",
        "fn worker (conns: chan[net_handle]) -> () {\n",
        "  while true {\n",
        "    const h = conns.recv()\n",
        "    if h is net_handle {\n",
        "      const w = send(h, \"pool ok\\n\")\n",
        "      w\n",
        "    } else {\n",
        "      return\n",
        "    }\n",
        "  }\n",
        "}\n",
        "\n",
        "fn serve_loop (l: net_listener, conns: chan[net_handle]) -> () {\n",
        "  var serving = true\n",
        "  while serving {\n",
        "    const next = accept_deadline(l, 100000000)\n",
        "    if next is net_handle {\n",
        "      const sent = conns.send(next)\n",
        "      sent\n",
        "    } else {\n",
        "      serving = false\n",
        "    }\n",
        "  }\n",
        "  conns.close()\n",
        "}\n",
        "\n",
        "fn main () -> int {\n",
        "  const l = net_listen(\"127.0.0.1\", 0)\n",
        "  if l is net_err {\n",
        "    println(\"listen failed\")\n",
        "    2\n",
        "  } else {\n",
        "    const conns = chan[net_handle](0)\n",
        "    const _ = nursery {\n",
        "      spawn { worker(conns) }\n",
        "      serve_loop(l, conns)\n",
        "    }\n",
        "    const reason = status_text(413)\n",
        "    const target = percent_decode(\"/a%20b\")\n",
        "    println(\"stopped ${reason} ${target}\")\n",
        "    0\n",
        "  }\n",
        "}\n",
    );
    let run = |root: PathBuf, manifest: String| {
        write_pkg(&root, &manifest, &[("app.ds", app)]);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8").to_owned();
        ds_env(&cache, None, &["run", &entry])
    };
    let (_package, std_id, ver) = std_package_facts();
    let (declaring_ok, declaring_out, declaring_err) = run(
        work.join("root-declaring"),
        std_root_manifest(&ver, &std_id.to_string()),
    );
    assert!(
        declaring_ok,
        "the declaring reading answers (stderr: {declaring_err})"
    );
    let (merged_ok, merged_out, merged_err) =
        run(work.join("root-merged"), layer_root_manifest(&[]));
    assert!(
        merged_ok,
        "the merged reading answers (stderr: {merged_err})"
    );
    assert_eq!(
        declaring_out, "stopped Payload Too Large /a b\n",
        "the pool joins and the imported module's rows answer at the declaring reading"
    );
    assert_eq!(
        merged_out, declaring_out,
        "the two readings answer byte for byte"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A middle package's inherent row over an ambient-shared head answers
/// at its consumer: no import binds `string_view` (every compile
/// composes the ambient's own declaration), so the row keys on that
/// leading declaration rather than a foreign entry, and the consumer's
/// dot call dispatches the middle package's body exactly like a
/// link-bound owner's. Both ambient readings answer byte for byte, and
/// the same row serves the declaring package's own call sites.
#[test]
fn a_middle_package_row_over_a_shared_head_answers_at_the_consumer() {
    let work = temp_dir("inherent-shared-mid");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@mid",
        &[],
        concat!(
            "impl string_view {\n",
            "  fn label(self) -> string {\n",
            "    self.text()\n",
            "  }\n",
            "}\n",
            "\n",
            "pub fn mid(v: string_view) -> string {\n",
            "  v.label()\n",
            "}\n",
        ),
    );
    let app = concat!(
        "import @mid (mid)\n",
        "\n",
        "fn main() -> () {\n",
        "  const v = string_view { s: \"hey\", start: 0, end: 2 }\n",
        "  println(\"${mid(v)} ${v.label()}\")\n",
        "}\n",
    );
    let run = |root: PathBuf, manifest: String| {
        write_pkg(&root, &manifest, &[("app.ds", app)]);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8").to_owned();
        ds_env(&cache, None, &["run", "--print-result", &entry])
    };
    let (_package, std_id, ver) = std_package_facts();
    let mut declaring = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@std = {{ ver = \"{ver}\", hash = \
         \"blake3:{std_id}\" }}\n"
    );
    let _ = write!(declaring, "\n[deps.@mid]\npath = \"../mid\"\n");
    let (declaring_ok, declaring_out, declaring_err) = run(work.join("root-declaring"), declaring);
    assert!(
        declaring_ok,
        "the declaring reading answers (stderr: {declaring_err})"
    );
    let (merged_ok, merged_out, merged_err) =
        run(work.join("root-merged"), layer_root_manifest(&["@mid"]));
    assert!(
        merged_ok,
        "the merged reading answers (stderr: {merged_err})"
    );
    assert_eq!(
        declaring_out, "he he\n",
        "the middle package's row serves at the consumer and at its own body"
    );
    assert_eq!(
        merged_out, declaring_out,
        "the two readings answer byte for byte"
    );
    assert!(
        !declaring_err.contains("DS2052") && !merged_err.contains("DS2052"),
        "the shared head carries no owner row to shadow: {declaring_err} / {merged_err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A middle package's inherent row over an enum-shaped ambient-shared
/// head answers at its consumer: `json` names the union of its case
/// atoms, so the impl's receiver is that whole union rather than one
/// atom, and the row crosses on the same leading declaration the struct
/// head's does. The crossed body dispatches over the consumer's own
/// tagged value, and both ambient readings answer byte for byte.
#[test]
fn a_middle_package_row_over_an_enum_shared_head_answers_at_the_consumer() {
    let work = temp_dir("inherent-shared-enum");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@mid",
        &[],
        concat!(
            "impl json {\n",
            "  fn label(self) -> string {\n",
            "    \"json\"\n",
            "  }\n",
            "}\n",
            "\n",
            "pub fn mid(v: json) -> string {\n",
            "  v.label()\n",
            "}\n",
        ),
    );
    let app = concat!(
        "import @mid (mid)\n",
        "\n",
        "fn main() -> () {\n",
        "  const v: json = json::json_int(value: 1)\n",
        "  println(\"${mid(v)} ${v.label()}\")\n",
        "}\n",
    );
    let run = |root: PathBuf, manifest: String| {
        write_pkg(&root, &manifest, &[("app.ds", app)]);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8").to_owned();
        ds_env(&cache, None, &["run", "--print-result", &entry])
    };
    let (_package, std_id, ver) = std_package_facts();
    let mut declaring = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@std = {{ ver = \"{ver}\", hash = \
         \"blake3:{std_id}\" }}\n"
    );
    let _ = write!(declaring, "\n[deps.@mid]\npath = \"../mid\"\n");
    let (declaring_ok, declaring_out, declaring_err) = run(work.join("root-declaring"), declaring);
    assert!(
        declaring_ok,
        "the declaring reading answers (stderr: {declaring_err})"
    );
    let (merged_ok, merged_out, merged_err) =
        run(work.join("root-merged"), layer_root_manifest(&["@mid"]));
    assert!(
        merged_ok,
        "the merged reading answers (stderr: {merged_err})"
    );
    assert_eq!(
        declaring_out, "json json\n",
        "the middle package's row serves at the consumer and at its own body"
    );
    assert_eq!(
        merged_out, declaring_out,
        "the two readings answer byte for byte"
    );
    assert!(
        !declaring_err.contains("DS2052") && !merged_err.contains("DS2052"),
        "the shared head carries no owner row to shadow: {declaring_err} / {merged_err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The enum head's acceptance keeps refusing receivers the owner does
/// not name: a union carrying an atom beside the cases refuses at the
/// dot, exactly as a narrowed case value does — a case stages its
/// payload alone while the member's receiver region is the whole
/// tag-bearing enum.
#[test]
fn an_enum_shared_head_refuses_receivers_beside_the_owner() {
    let work = temp_dir("inherent-shared-enum-neg");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@mid",
        &[],
        concat!(
            "impl json {\n",
            "  fn label(self) -> string {\n",
            "    \"json\"\n",
            "  }\n",
            "}\n",
            "\n",
            "pub fn mid(v: json) -> string {\n",
            "  v.label()\n",
            "}\n",
        ),
    );
    let root = work.join("root");
    let manifest = layer_root_manifest(&["@mid"]);
    let run = |source: &str| {
        write_pkg(&root, &manifest, &[("app.ds", source)]);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8").to_owned();
        ds_env(&cache, None, &["run", "--print-result", &entry])
    };
    let (beside_ok, _, beside_err) = run(concat!(
        "import @mid (mid)\n",
        "\n",
        "fn beside(v: json | string) -> string {\n",
        "  v.label()\n",
        "}\n",
        "\n",
        "fn main() -> () {\n",
        "  const v: json = json::json_int(value: 1)\n",
        "  println(beside(v))\n",
        "}\n",
    ));
    assert!(
        !beside_ok,
        "a union carrying an atom beside the cases refuses (stderr: {beside_err})"
    );
    assert!(
        beside_err.contains("DS2013") && beside_err.contains("accepts receiver"),
        "the refusal is the no-accepting-owner class: {beside_err}"
    );
    let (narrow_ok, _, narrow_err) = run(concat!(
        "import @mid (mid)\n",
        "\n",
        "fn main() -> () {\n",
        "  const v = json::json_int(value: 1)\n",
        "  println(v.label())\n",
        "}\n",
    ));
    assert!(
        !narrow_ok,
        "a case-typed receiver refuses (stderr: {narrow_err})"
    );
    assert!(
        narrow_err.contains("DS2013") && narrow_err.contains("receiver `json_int`"),
        "the narrowed case is not the owner's whole receiver: {narrow_err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Two middle packages spelling one member of an ambient-shared head
/// refuse the link naming both `name@version`: no owner origin exists
/// to separate the rows, so the DS2048 tie answers exactly as it does
/// over a linked owner.
#[test]
fn two_middle_packages_over_a_shared_head_refuse_naming_both() {
    let work = temp_dir("inherent-shared-tie");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    for (name, body) in [("@exta", "\"a\""), ("@extb", "\"b\"")] {
        let member =
            format!("impl string_view {{\n  fn tie(self) -> string {{\n    {body}\n  }}\n}}\n");
        write_layer_pkg(&work, name, &[], &member);
    }
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@exta", "@extb"]), &[(
        "app.ds",
        concat!(
            "import @exta\n",
            "import @extb\n",
            "\n",
            "fn main() -> () {\n",
            "  const v = string_view { s: \"hey\", start: 0, end: 2 }\n",
            "  println(v.tie())\n",
            "}\n",
        ),
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds_env(&cache, None, &["run", "--print-result", entry]);
    assert!(
        !ok,
        "two middle rows over one shared member refuse the link (stderr: {err})"
    );
    assert!(
        err.contains("DS2048") && err.contains("@exta@1.0.0") && err.contains("@extb@1.0.0"),
        "the refusal is the layer conflict naming both packages: {err}"
    );
    assert!(
        err.contains("impl member `tie` of `string_view`"),
        "the refusal names the member and the shared owner: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The internal-exercise check: a shadowed impl whose declaring
/// package statically dispatches its own head (its linked artifact
/// baked a statically-resolved instance word naming it) refuses the
/// link naming the loser — the shadowed body would keep its own
/// behavior under the winner.
#[test]
fn an_exercised_impl_refuses_its_shadowing_naming_the_loser() {
    let work = temp_dir("layer-exercised");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let member = format!(
        "{LAYER_CELL}impl greet for cellrow {{\n  fn greet(self) -> string {{\n    \"lib \
         ${{self.n}}\"\n  }}\n}}\n\npub fn banner(c: cellrow) -> string {{\n  c.greet()\n}}\n"
    );
    write_layer_pkg(&work, "@lib", &[], &member);
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@lib"]), &[(
        "app.ds",
        concat!(
            "import @lib (banner, cellrow, greet)\n",
            "import @std/io (println)\n",
            "\n",
            "impl greet for cellrow {\n",
            "  fn greet(self) -> string {\n",
            "    \"root ${self.n}\"\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  println(banner(cellrow { n: 3 }))\n",
            "  println(cellrow { n: 4 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        !ok,
        "the exercised impl refuses its shadowing (stderr: {err})"
    );
    assert!(
        err.contains("DS2049"),
        "the refusal is the internal-exercise check's own code: {err}"
    );
    assert!(
        err.contains("`@lib@1.0.0`'s impl of `greet` for `cellrow` cannot be shadowed"),
        "the refusal names the loser: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The internal-exercise exemption: the declaring package's only
/// dispatch is runtime-resolved (a generic body's evidence slot, never
/// entered at a static site), so no instance word is baked and the
/// shadowing stands as the warning it is — the link's solved tables
/// carry the winner alone.
#[test]
fn a_runtime_resolved_impl_shadows_with_a_warning() {
    let work = temp_dir("layer-runtime");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let member = format!(
        "{LAYER_CELL}impl greet for cellrow {{\n  fn greet(self) -> string {{\n    \"lib \
         ${{self.n}}\"\n  }}\n}}\n\npub fn shout[t: greet](v: t) -> string {{\n  v.greet()\n}}\n"
    );
    write_layer_pkg(&work, "@lib", &[], &member);
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@lib"]), &[(
        "app.ds",
        concat!(
            "import @lib (cellrow, greet)\n",
            "import @std/io (println)\n",
            "\n",
            "impl greet for cellrow {\n",
            "  fn greet(self) -> string {\n",
            "    \"root ${self.n}\"\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 4 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        ok,
        "the runtime-resolved impl shadows with a warning (stderr: {err})"
    );
    assert_eq!(out, "root 4\n", "the winner serves every dispatch");
    assert!(err.contains("DS2047"), "the shadowing warns: {err}");
    assert!(
        !err.contains("DS2049"),
        "no static instance word is baked: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

// ---- the `#[sealed]` origin attribute ----

/// The sealed fixture's trait and type: the trait carries the origin
/// attribute, the origin package declares its own impl beside it, and
/// every face impls over the same head.
fn sealed_base_member() -> String {
    format!(
        "{}{}\n{}",
        "#[sealed]\npub trait greet {\n  fn greet(self) -> string\n}\n\n",
        "pub struct cellrow {\n  n: int\n}\n",
        "impl greet for cellrow {\n  fn greet(self) -> string {\n    \"base ${{self.n}}\"\n  \
         }\n}\n"
    )
}

/// The positive face: the origin's own impl over its sealed trait is
/// legal beside the declaration, and the origin's row crosses the link,
/// so the consumer's dispatch answers the origin's body.
#[test]
fn an_origin_impl_over_its_own_sealed_trait_serves_the_link() {
    let work = temp_dir("sealed-origin");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(&work, "@base", &[], &sealed_base_member());
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@base"]), &[(
        "app.ds",
        concat!(
            "import @base (cellrow, greet)\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 3 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        ok,
        "the sealed trait's origin compile stands (stderr: {err})"
    );
    assert_eq!(
        out, "base 3\n",
        "the origin's impl crosses and serves the consumer's dispatch"
    );
    assert!(
        !err.contains("DS2055"),
        "no seal refusal fires inside the origin (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The negative face over the link: the root consumer's own impl of the
/// dependency's sealed trait refuses at the root's own compile, though
/// the link layering would hand the root's impls the top layer — the
/// seal is stronger than the layering. The refusal names the trait and
/// the seal.
#[test]
fn a_consumer_impl_over_a_linked_sealed_trait_refuses() {
    let work = temp_dir("sealed-consumer");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(&work, "@base", &[], &sealed_base_member());
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@base"]), &[(
        "app.ds",
        concat!(
            "import @base (cellrow, greet)\n",
            "import @std/io (println)\n",
            "\n",
            "impl greet for cellrow {\n",
            "  fn greet(self) -> string {\n",
            "    \"root ${self.n}\"\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 3 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        !ok,
        "the root consumer's impl of a linked sealed trait refuses (stderr: {err})"
    );
    assert!(
        err.contains("DS2055"),
        "the refusal is the seal's own code: {err}"
    );
    assert!(
        err.contains("impl `greet` refuses"),
        "the refusal names the trait: {err}"
    );
    assert!(
        err.contains("declared sealed here"),
        "the refusal labels the seal: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The third-party face: an extending package's impl over the origin's
/// sealed trait refuses in the extending package's own compile, so no
/// row ever reaches a consumer's install.
#[test]
fn a_third_party_impl_over_a_sealed_trait_refuses_at_its_own_compile() {
    let work = temp_dir("sealed-third-party");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(&work, "@base", &[], &sealed_base_member());
    write_layer_pkg(
        &work,
        "@ext",
        &["@base"],
        concat!(
            "pub import @base (cellrow, greet)\n",
            "\n",
            "impl greet for cellrow {\n",
            "  fn greet(self) -> string {\n",
            "    \"ext ${self.n}\"\n",
            "  }\n",
            "}\n",
        ),
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@base", "@ext"]), &[(
        "app.ds",
        concat!(
            "import @base (cellrow, greet)\n",
            "import @ext\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 3 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        !ok,
        "the third party's compile refuses its own impl (stderr: {err})"
    );
    assert!(
        err.contains("DS2055"),
        "the refusal is the seal's own code: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The same-checkout face: a local trait carrying the seal and an impl
/// in another file of the same package refuse — the seal's origin is
/// the declaring file, so only impls beside the declaration are
/// admitted.
#[test]
fn a_foreign_file_impl_over_a_local_sealed_trait_refuses() {
    let work = temp_dir("sealed-local");
    let root = work.join("root");
    let manifest = "name = \"app\"\nversion = \"0.1.0\"\n".to_owned();
    write_pkg(&root, &manifest, &[
        (
            "defs.ds",
            concat!(
                "#[sealed]\n",
                "pub trait greet {\n",
                "  fn greet(self) -> string\n",
                "}\n",
                "\n",
                "pub struct cellrow {\n",
                "  n: int\n",
                "}\n",
            ),
        ),
        (
            "impls.ds",
            concat!(
                "impl greet for cellrow {\n",
                "  fn greet(self) -> string {\n",
                "    \"local ${self.n}\"\n",
                "  }\n",
                "}\n",
            ),
        ),
        (
            "app.ds",
            concat!(
                "import @std/io (println)\n",
                "\n",
                "fn main() -> () {\n",
                "  println(cellrow { n: 3 }.greet())\n",
                "}\n",
            ),
        ),
    ]);
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let (ok, _, err) = ds_env(&cache, None, &[
        "run",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        !ok,
        "the foreign-file impl over a local sealed trait refuses (stderr: {err})"
    );
    assert!(
        err.contains("DS2055"),
        "the refusal is the seal's own code: {err}"
    );
    assert!(
        err.contains("another file of the same package"),
        "the refusal names the same-package file seam: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The conditional import's vocabulary (the `os` and `arch` keys over
/// lowercase target-triple words, evaluated against the compiler's own
/// target): an import whose condition names the host's own words joins
/// the member set under both keys, and a false condition leaves the
/// import out entirely — its name binds nothing and the use refuses.
#[test]
fn a_conditional_import_holds_by_the_host_target_and_excludes_under_a_false_condition() {
    let work = temp_dir("cond-import");
    let pkg = work.join("cond");
    let manifest = "name = \"@cond\"\nversion = \"1.0.0\"\n".to_owned();
    let a_member = "pub fn a() -> int {\n1\n}\n";
    let b_member = "pub fn b() -> int {\n2\n}\n";
    let members = [("a.ds", a_member), ("b.ds", b_member)];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the bundle installs (stderr: {err})");
    let cond_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@cond = {{ ver = \"1.0.0\", hash = \
         \"blake3:{cond_id}\" }}\n"
    );

    let root = write_root(
        &work,
        &root_manifest,
        &format!(
            concat!(
                "import @cond/a (a) if os == \"{os}\"\n",
                "import @cond/b (b) if arch == \"{arch}\"\n",
                "\n",
                "fn main() -> int {{\n",
                "a() + b()\n",
                "}}\n",
            ),
            os = env::consts::OS,
            arch = env::consts::ARCH,
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(3), "the run answers its verdict: {err}");
    assert_eq!(out, "3\n", "both held imports bind their selections");

    let root = write_root(
        &work,
        &root_manifest,
        concat!(
            "import @cond/b (b) if os == \"nostros\"\n",
            "\n",
            "fn main() -> int {\n",
            "b()\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", entry]);
    assert!(!ok, "the false condition leaves the import out");
    assert_eq!(out, "");
    assert!(
        err.contains("unknown name `b`"),
        "the excluded name binds nothing (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A condition outside the vocabulary refuses typed: a key the
/// vocabulary does not name, a word with uppercase letters, and a
/// condition that is no key comparison each refuse DS4024.
#[test]
fn a_condition_outside_the_vocabulary_refuses() {
    let work = temp_dir("cond-vocab");
    let pkg = work.join("cond");
    let manifest = "name = \"@cond\"\nversion = \"1.0.0\"\n".to_owned();
    let members = [("a.ds", "pub fn a() -> int {\n1\n}\n")];
    write_pkg(&pkg, &manifest, &members);
    let (ok, _, err) = ds(&["save", pkg.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the bundle installs (stderr: {err})");
    let cond_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@cond = {{ ver = \"1.0.0\", hash = \
         \"blake3:{cond_id}\" }}\n"
    );
    for (tag, source, refused) in [
        (
            "key",
            "import @cond/a (a) if cpu == \"x86_64\"\n\nfn main() -> int {\n7\n}\n",
            "names no condition key",
        ),
        (
            "case",
            "import @cond/a (a) if os == \"Linux\"\n\nfn main() -> int {\n7\n}\n",
            "lowercase",
        ),
        (
            "shape",
            "import @cond/a (a) if os != \"linux\"\n\nfn main() -> int {\n7\n}\n",
            "not a key comparison",
        ),
    ] {
        let root = write_root(&work, &root_manifest, source);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8");
        let (ok, out, err) = ds(&["run", entry]);
        assert!(!ok, "the {tag} condition refuses");
        assert_eq!(out, "");
        assert!(
            err.contains("DS4024"),
            "the {tag} refusal types (stderr: {err})"
        );
        assert!(
            err.contains(refused),
            "the {tag} refusal names its fault (stderr: {err})"
        );
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A linked signature naming the checked reference refuses at the import:
/// the word names one store's own arena object, so no package link
/// translates it (DS2058).
#[test]
fn a_linked_signature_naming_a_reference_refuses_at_the_import() {
    let work = temp_dir("reference-signature");
    let dep = work.join("dep");
    let manifest = "name = \"@refdep\"\nversion = \"1.0.0\"\n".to_owned();
    let member = concat!(
        "pub fn take(r: ref[int]) -> int {\n",
        "  r.deref()\n",
        "}\n",
    );
    let members = [("helper.ds", member)];
    write_pkg(&dep, &manifest, &members);
    let (ok, _, err) = ds(&["save", dep.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the bundle installs (stderr: {err})");
    let dep_id = bundle_identity(&manifest, &members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@refdep = {{ ver = \"1.0.0\", hash = \
         \"blake3:{dep_id}\" }}\n"
    );
    let source = concat!(
        "import @refdep/helper (take)\n",
        "\n",
        "fn main() -> int {\n",
        "  0\n",
        "}\n",
    );
    let root = write_root(&work, &root_manifest, source);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds(&["run", "--print-result", entry]);
    assert!(!ok, "the linked signature refuses at the import");
    assert!(
        err.contains("DS2058") && err.contains("no package link carries it"),
        "the refusal names the uncarriable surface (stderr: {err})"
    );
}

/// The replay fixtures' producer members: the
/// refusal shapes sit one per member file, since a member import seeds
/// every generic body that member declares — the body calling a fn
/// of the producer's other member, the body carrying a comptime
/// per-instance expansion, and the body binding a struct of the
/// producer's other member. The simple replay producer sits in its own
/// member beside them.
const LOUD_MEMBER: &str = concat!(
    "pub fn loud[t] (x: t, y: t) -> t {\n",
    "  const n = hidden(1)\n",
    "  if n > 0 {\n",
    "    x\n",
    "  } else {\n",
    "    y\n",
    "  }\n",
    "}\n",
);

/// The unbound-declaration member's declaration site: the fn living in
/// the producer's other member, which no import of the loud member
/// alone binds.
const HIDDEN_MEMBER: &str = concat!("pub fn hidden(v: int) -> int {\n", "  v\n", "}\n",);

/// The comptime-expansion member: the generic body's `fields(t)` loop is
/// a per-instance expansion, its rows landing in the producer's own
/// instance tables through the entering site `seed` walks.
const SPREAD_MEMBER: &str = concat!(
    "pub struct cellrow {\n",
    "  a: int,\n",
    "}\n",
    "\n",
    "pub fn spread[t] (p: t) -> int {\n",
    "  var total = 0\n",
    "  for comptime f in fields(t) {\n",
    "    total += p.[f.name]\n",
    "  }\n",
    "  total\n",
    "}\n",
    "\n",
    "fn seed() -> int {\n",
    "  spread(cellrow { a: 5 })\n",
    "}\n",
);

/// The unresolvable-atom member: the generic body binds the producer's
/// own struct, an atom only the struct's import mints.
const PEEK_MEMBER: &str = concat!(
    "pub fn peek[t] (x: t, y: t) -> t {\n",
    "  const kept = holder { a: 1 }\n",
    "  if kept.a > 0 {\n",
    "    x\n",
    "  } else {\n",
    "    y\n",
    "  }\n",
    "}\n",
);

/// The unresolvable-atom member's declaration site: the struct living
/// in the producer's other member, whose atom no import of the peek
/// member alone mints.
const HOLDER_MEMBER: &str = concat!("pub struct holder {\n", "  a: int,\n", "}\n",);

/// The simple replay producer: the generic fn a dependent re-instantiates.
const GEN_MEMBER: &str = "pub fn pick[t] (x: t, y: t) -> t {\nx\n}\n";

/// Installs one producer package under its bundle identity and answers
/// the root manifest pinning it.
fn saved_producer(
    tag: &str,
    name: &str,
    members: &[(&'static str, &'static str)],
) -> (PathBuf, String) {
    let work = temp_dir(tag);
    let dir = work.join("producer");
    let manifest = format!("name = \"{name}\"\nversion = \"1.0.0\"\n");
    write_pkg(&dir, &manifest, members);
    let (ok, _, err) = ds(&["save", dir.to_str().expect("temp path is UTF-8")]);
    assert!(ok, "the producer installs (stderr: {err})");
    let identity = bundle_identity(&manifest, members);
    let root_manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n{name} = {{ ver = \"1.0.0\", hash = \
         \"blake3:{identity}\" }}\n"
    );
    (work, root_manifest)
}

/// The consumer's re-instantiation: the producer's
/// template row decodes onto this compile's universe and the consumer's
/// own call shapes re-instantiate the body through the same plan path
/// an own-package generic takes — the int instance answering `20`, the
/// list instance keeping its elements, both running end to end.
#[test]
fn a_linked_generic_fn_reinstantiates_over_the_consumers_shapes() {
    let (work, root_manifest) = saved_producer("replay-shapes", "@gen", &[("pick.ds", GEN_MEMBER)]);
    let source = concat!(
        "import @gen/pick (pick)\n",
        "\n",
        "fn main() -> int {\n",
        "  const n = pick(20, 3)\n",
        "  const xs = pick([4, 5], [1])\n",
        "  if n == 20 && xs == [4, 5] {\n",
        "    1\n",
        "  } else {\n",
        "    0\n",
        "  }\n",
        "}\n",
    );
    let root = write_root(&work, &root_manifest, source);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (code, out, err) = ds_code(&["run", "--print-result", entry]);
    assert_eq!(code, Some(1), "the run answers its verdict: {err}");
    assert_eq!(out, "1\n", "both shapes answer through the replay");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The replay's typed doors (the refusal classes): a
/// body naming a producer declaration no link binds (DS4025), a body
/// carrying a comptime per-instance expansion (DS4026), and a body
/// binding the producer's own struct the consumer did not import
/// (DS4027) each refuse naming the seam — the replay never lowers a
/// call onto an arbitrary def, an expansion whose facts never exist
/// here, or a type nothing answers.
#[test]
fn the_replay_refusal_classes_type_their_seams() {
    let (work, root_manifest) = saved_producer("replay-refusals", "@seam", &[
        ("loud.ds", LOUD_MEMBER),
        ("hidden.ds", HIDDEN_MEMBER),
        ("spread.ds", SPREAD_MEMBER),
        ("peek.ds", PEEK_MEMBER),
        ("holder.ds", HOLDER_MEMBER),
    ]);
    for (tag, source, code, named) in [
        (
            "unbound-declaration",
            concat!(
                "import @seam/loud (loud)\n",
                "\n",
                "fn main() -> int {\n",
                "  loud(20, 3)\n",
                "}\n",
            ),
            "DS4025",
            "hidden",
        ),
        (
            "comptime-expansion",
            concat!(
                "import @seam/spread (spread, cellrow)\n",
                "\n",
                "fn main() -> int {\n",
                "  spread(cellrow { a: 7 })\n",
                "}\n",
            ),
            "DS4026",
            "per-instance expansion",
        ),
        (
            "unresolvable-atom",
            concat!(
                "import @seam/peek (peek)\n",
                "\n",
                "fn main() -> int {\n",
                "  peek(20, 3)\n",
                "}\n",
            ),
            "DS4027",
            "holder",
        ),
    ] {
        let root = write_root(&work, &root_manifest, source);
        let entry = root.join("app.ds");
        let entry = entry.to_str().expect("temp path is UTF-8");
        let (ok, out, err) = ds(&["run", "--print-result", entry]);
        assert!(!ok, "the {tag} replay refuses");
        assert_eq!(out, "");
        assert!(
            err.contains(code),
            "the {tag} refusal carries its code (stderr: {err})"
        );
        assert!(
            err.contains(named),
            "the {tag} refusal names its seam (stderr: {err})"
        );
        // The refusal answers to the import row that pulled the body in:
        // the consumer program point is the only span the user wrote, and
        // the producer-side name stays in the message.
        assert!(
            err.contains("app.ds:1:1"),
            "the {tag} refusal points at its import row (stderr: {err})"
        );
        assert!(
            err.contains("the import replaying this body"),
            "the {tag} refusal labels its import row (stderr: {err})"
        );
        fs::remove_dir_all(&root).expect("the temp tree removes");
    }
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The card's root-built-producer recipe stays clean end to end: the
/// warm consumer build over a cache a root build of the producer shares
/// serves its own prefix, whose method table replays the link pass's
/// registrations beside no fact tables — the next link pass adopts the
/// replayed ids, so no false DS2052 lands and the payloaded-tag owner's
/// static member dispatches instead of tripping DS4009.
#[test]
fn the_warm_build_after_a_root_built_producer_stays_clean() {
    let member = concat!(
        "pub tag perr { pos: int }\n",
        "pub tag uerr\n",
        "pub type lib_err = perr | uerr\n",
        "impl perr {\n",
        "  fn say(e: perr) -> string {\n",
        "    match e {\n",
        "      perr { pos } => \"p${pos}\"\n",
        "    }\n",
        "  }\n",
        "}\n",
        "pub struct point { x: int, y: int }\n",
        "impl point {\n",
        "  fn zero() -> point {\n",
        "    point { x: 0, y: 0 }\n",
        "  }\n",
        "}\n",
    );
    let (work, pkg_id) = bespoke_pkg("cache-root-producer", member);
    // the producer's own directory package with a main: the root build
    // below compiles it as a root into the same cache the consumer uses
    let producer = work.join("producer");
    let producer_manifest = "name = \"@lib\"\nversion = \"1.0.0\"\n".to_owned();
    write_pkg(&producer, &producer_manifest, &[
        ("lib.ds", member),
        (
            "main.ds",
            "import @std/io\n\nfn main() -> int {\n  println(\"producer\")\n  0\n}\n",
        ),
    ]);
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io\n",
            "import @lib (perr, uerr, lib_err, point)\n",
            "\n",
            "fn said(e: lib_err) -> string {\n",
            "  match e {\n",
            "    perr { pos } => perr.say(perr(pos)),\n",
            "    uerr => \"u\",\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> () {\n",
            "  const p = point.zero()\n",
            "  println(\"${said(perr(3))} ${p.x}\")\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let artifact = work.join("app.dsmod");
    let artifact = artifact.to_str().expect("temp path is UTF-8");
    // the cold consumer build, then the producer's root build into the
    // same cache, then the warm consumer build — the served prefix in
    // play
    let (ok, _, err) = ds(&["build", entry, "--out", artifact]);
    assert!(ok, "the cold build exits 0 (stderr: {err})");
    let producer_main = producer.join("main.ds");
    let producer_main = producer_main.to_str().expect("temp path is UTF-8");
    let producer_out = work.join("producer.dsmod");
    let producer_out = producer_out.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds(&["build", producer_main, "--out", producer_out]);
    assert!(ok, "the producer's root build exits 0 (stderr: {err})");
    let (ok, _, err) = ds(&["build", entry, "--out", artifact]);
    assert!(ok, "the warm build exits 0 (stderr: {err})");
    assert!(
        !err.contains("DS2052") && !err.contains("warning"),
        "the warm build lands no shadowing warning (stderr: {err})"
    );
    assert!(
        !err.contains("DS4009"),
        "the warm build lowers the replayed members (stderr: {err})"
    );
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(ok, "the warm run exits 0 (stderr: {err})");
    assert_eq!(out, "p3 0\n", "the linked members answer");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// Build-after-run stays warning-free for a linked inherent member the
/// source never calls: the run's prefix replays the link pass's method
/// registrations, and a build that claimed them would warn DS2052 for
/// every owner though no root impl exists.
#[test]
fn the_build_after_a_run_lands_no_false_shadowing_warning() {
    let (work, pkg_id) = bespoke_pkg(
        "cache-build-after-run",
        concat!(
            "pub struct point { x: int, y: int }\n",
            "impl point {\n",
            "  fn zero() -> point {\n",
            "    point { x: 0, y: 0 }\n",
            "  }\n",
            "}\n",
        ),
    );
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io\n",
            "import @lib (point)\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"hi\")\n",
            "  0\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", entry]);
    assert!(ok, "the cold run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n");
    let artifact = work.join("app.dsmod");
    let artifact = artifact.to_str().expect("temp path is UTF-8");
    let (ok, _, err) = ds(&["build", entry, "--out", artifact]);
    assert!(ok, "the build after the run exits 0 (stderr: {err})");
    assert_eq!(
        err, "",
        "the build after the run lands no diagnostics (stderr: {err})"
    );
    let (ok, out, err) = ds(&["run", entry]);
    assert!(ok, "the warm run exits 0 (stderr: {err})");
    assert_eq!(out, "hi\n");
    assert!(
        !err.contains("DS2052"),
        "the warm run lands no shadowing warning (stderr: {err})"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// One package imported twice in one consumer — a selection list and a
/// module alias — registers its inherent facts once: the second
/// surface build rebases the producer's spans onto fresh file ids, and
/// the fact-identity dedup folds the two surface builds into one row,
/// cold and warm.
#[test]
fn the_double_imported_package_registers_its_inherent_facts_once() {
    let (work, pkg_id) = bespoke_pkg(
        "cache-double-import",
        concat!(
            "pub struct point { x: int, y: int }\n",
            "impl point {\n",
            "  fn zero() -> point {\n",
            "    point { x: 0, y: 0 }\n",
            "  }\n",
            "}\n",
        ),
    );
    let manifest = format!(
        "name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n@lib = {{ ver = \"1.0.0\", hash = \
         \"blake3:{pkg_id}\" }}\n"
    );
    let root = write_root(
        &work,
        &manifest,
        concat!(
            "import @std/io\n",
            "import @lib (point)\n",
            "import @lib as u\n",
            "\n",
            "fn main() -> () {\n",
            "  const p = point.zero()\n",
            "  println(\"${p.x}\")\n",
            "}\n",
        ),
    );
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(ok, "the cold double-import run exits 0 (stderr: {err})");
    assert_eq!(out, "0\n");
    assert_eq!(
        err, "",
        "the second import registers nothing and warns nothing: {err}"
    );
    let (ok, out, err) = ds(&["run", "--print-result", entry]);
    assert!(ok, "the warm double-import run exits 0 (stderr: {err})");
    assert_eq!(out, "0\n");
    assert_eq!(
        err, "",
        "the warm replay adopts the served rows and warns nothing: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

// ---- the origin impl fold (a facade consumer's dispatch) ----

/// The origin member carrying the impl a facade consumer's dispatch
/// needs, over the layering fixture's trait and type.
fn layer_impl_member(body: &str) -> String {
    format!(
        "{LAYER_CELL}impl greet for cellrow {{\n  fn greet(self) -> string {{\n    \"{body} \
         ${{self.n}}\"\n  }}\n}}\n"
    )
}

/// The facade root's entry: imports the middle package alone and
/// dispatches the re-exported pair.
const FOLD_ROOT_SOURCE: &str = concat!(
    "import @mid (cellrow, greet)\n",
    "import @std/io (println)\n",
    "\n",
    "fn main() -> () {\n",
    "  println(cellrow { n: 3 }.greet())\n",
    "}\n",
);

/// The three-package chain dispatches end to end: the origin declares
/// the trait, the type, and the impl; the middle package re-exports
/// the pair; the root imports the middle alone and the folded origin
/// impl answers the dispatch — the row rides the ORIGIN's link
/// position and `name@version`, so the dispatch compiles against the
/// origin's body, not the re-exporter's.
#[test]
fn a_facade_consumer_dispatches_the_folded_origin_impl() {
    let work = temp_dir("fold-chain");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(&work, "@deep", &[], &layer_impl_member("deep"));
    write_layer_pkg(
        &work,
        "@mid",
        &["@deep"],
        "pub import @deep (cellrow, greet)\n",
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@mid"]), &[(
        "app.ds",
        FOLD_ROOT_SOURCE,
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(ok, "the facade dispatch serves the run (stderr: {err})");
    assert_eq!(
        out, "deep 3\n",
        "the origin's impl body answers the dispatch"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The same leaf importing the origin beside the middle package
/// dedupes the impl row to one: the direct import's row and the
/// surface's folded row are the same fact — the origin's link, the
/// origin's `name@version` — so the link layers them together and the
/// run warns nothing.
#[test]
fn a_double_import_of_origin_and_middle_dedupes_the_impl_row() {
    let work = temp_dir("fold-dedup");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(&work, "@deep", &[], &layer_impl_member("deep"));
    write_layer_pkg(
        &work,
        "@mid",
        &["@deep"],
        "pub import @deep (cellrow, greet)\n",
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@deep", "@mid"]), &[(
        "app.ds",
        concat!(
            "import @deep (cellrow)\n",
            "import @mid (greet)\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 3 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        ok,
        "the double-import dispatch serves the run (stderr: {err})"
    );
    assert_eq!(out, "deep 3\n", "the deduped row still answers once");
    assert_eq!(err, "", "the same fact rides once and warns nothing: {err}");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A facade surface reaching one origin through two re-export rows
/// folds it once at the first occurrence's position: the facade
/// re-exports the type straight from the origin and the trait through
/// a middle re-exporter, both rows naming the same origin, and the
/// leaf dispatching through the facade alone still compiles against
/// the one folded impl row.
#[test]
fn a_surface_reaching_one_origin_twice_folds_it_once() {
    let work = temp_dir("fold-twice");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(&work, "@deep", &[], &layer_impl_member("deep"));
    write_layer_pkg(&work, "@mid", &["@deep"], "pub import @deep (greet)\n");
    write_layer_pkg(
        &work,
        "@facade",
        &["@deep", "@mid"],
        "pub import @deep (cellrow)\npub import @mid (greet)\n",
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@facade"]), &[(
        "app.ds",
        concat!(
            "import @facade (cellrow, greet)\n",
            "import @std/io (println)\n",
            "\n",
            "fn main() -> () {\n",
            "  println(cellrow { n: 3 }.greet())\n",
            "}\n",
        ),
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(
        ok,
        "the twice-reached origin serves the run (stderr: {err})"
    );
    assert_eq!(out, "deep 3\n", "the one folded row answers the dispatch");
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// An origin impl the origin's own compile did not serve — a generic
/// impl rides no member row — refuses the facade consumer's dispatch
/// with the re-export chain named: the DS2013 carries a note naming
/// the crossed declarations' origin package, instead of letting the
/// missing row vanish into a bare refusal.
#[test]
fn an_unserved_origin_impl_refuses_naming_the_reexport_chain() {
    let work = temp_dir("fold-refused");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    write_layer_pkg(
        &work,
        "@deep",
        &[],
        &format!(
            "{LAYER_CELL}impl[t] greet for cellrow {{\n  fn greet(self) -> string {{\n    \"deep \
             ${{self.n}}\"\n  }}\n}}\n"
        ),
    );
    write_layer_pkg(
        &work,
        "@mid",
        &["@deep"],
        "pub import @deep (cellrow, greet)\n",
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@mid"]), &[(
        "app.ds",
        FOLD_ROOT_SOURCE,
    )]);
    let (ok, out, err) = ds_env(&cache, None, &[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "the unserved impl refuses the facade dispatch");
    assert_eq!(out, "");
    assert!(
        err.contains("DS2013"),
        "the refusal is the unsatisfied constraint's own code: {err}"
    );
    assert!(
        err.contains("this dispatch crossed re-exports (`greet` of `@deep`, `cellrow` of `@deep`)"),
        "the note names the re-export chain's origin: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// A used top-level value refuses at the checker, never at the lowerer:
/// a plain `const` beside a manifest materializes no runtime value (only
/// functions and unit tags do), so the member's read answers DS2067 with
/// the boundary and the remedy, and no DS4009 backstop ever runs.
#[test]
fn a_used_top_level_value_refuses_at_the_check_with_the_boundary() {
    let work = temp_dir("toplevel-value");
    let root = work.join("root");
    write_pkg(&root, "name = \"app\"\nversion = \"0.1.0\"\n", &[
        ("lib.ds", "pub const SEVEN: int = 7\n"),
        ("app.ds", "fn main() -> int {\n  SEVEN\n}\n"),
    ]);
    let (ok, out, err) = ds(&[
        "run",
        "--print-result",
        root.join("app.ds").to_str().expect("UTF-8"),
    ]);
    assert!(!ok, "the used top-level value refuses the run");
    assert_eq!(out, "");
    assert!(err.contains("DS2067"), "the check-side code answers: {err}");
    assert!(
        err.contains("only functions and unit tags materialize at package scope"),
        "the message states the boundary: {err}"
    );
    assert!(
        err.contains("move the binding into the reading function's body"),
        "the note names the remedy: {err}"
    );
    assert!(
        !err.contains("error[DS4009]"),
        "no lower-side backstop runs: {err}"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
}

/// The folded origin impl serves warm: the cold facade run's module
/// persists to the run cache, the warm run serves it whole — the
/// folded row and the origin's body indexes replay from the recorded
/// bytes — and the served run answers the fresh compile's bytes.
#[test]
fn the_folded_origin_impl_serves_warm_bytes_identical() {
    let work = temp_dir("fold-warm");
    let cache = temp_dir("fold-warm-cache");
    write_layer_pkg(&work, "@deep", &[], &layer_impl_member("deep"));
    write_layer_pkg(
        &work,
        "@mid",
        &["@deep"],
        "pub import @deep (cellrow, greet)\n",
    );
    let root = work.join("root");
    write_pkg(&root, &layer_root_manifest(&["@mid"]), &[(
        "app.ds",
        FOLD_ROOT_SOURCE,
    )]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("UTF-8");
    let (ok, cold_out, cold_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the cold facade run exits 0 (stderr: {cold_err})");
    assert_eq!(cold_out, "deep 3\n", "the cold run answers the dispatch");
    let cold_module = fs::read(the_cached_artifact(&cache)).expect("the dsmod persists");

    let (ok, warm_out, warm_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(ok, "the warm facade run exits 0 (stderr: {warm_err})");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the warm run serves the cold module (stderr: {warm_err})"
    );
    assert_eq!(warm_out, cold_out, "the served run answers the fresh bytes");
    assert_eq!(
        fs::read(the_cached_artifact(&cache)).expect("the hit run rewrites"),
        cold_module,
        "the served module is byte-identical to the cold compile's"
    );
    fs::remove_dir_all(&work).expect("the temp tree removes");
    fs::remove_dir_all(&cache).expect("the cache tree removes");
}

/// A package member's `pub import` of `@std` refuses the facade at
/// both package boundaries: `ds save` refuses to install the facade
/// (the save gate compiles the member, and the re-export row refuses
/// naming the merged-ambient reading), and a consumer's link compile
/// over the path dep refuses the same way on the cold run, the warm
/// rerun, and `--no-cache` — the refusal owns the word even with
/// `@std` a declared linked dep of the facade, so no `@std` name joins
/// the export surface for a dependent to select. The private-import
/// control keeps the facade face honest: the same member importing
/// `@std` without the modifier serves the consumer's call of the
/// facade's own function cold, warm, and `--no-cache` — the `@std`
/// member answering through the facade's export, never on it.
#[test]
fn a_std_pub_import_facade_refuses_at_both_package_boundaries() {
    let work = temp_dir("std-facade");
    let cache = work.join("cache");
    fs::create_dir_all(&cache).expect("the private cache creates");
    let (_package, std_id, ver) = std_package_facts();
    let face_manifest = format!(
        "name = \"@face\"\nversion = \"1.0.0\"\n\n[deps]\n@std = {{ ver = \"{ver}\", hash = \
         \"blake3:{std_id}\" }}\n"
    );
    let reexporting_member = concat!(
        "pub import @std (println)\n",
        "\n",
        "pub fn shout(s: string) -> () {\n",
        "  println(s.to_upper())\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  0\n",
        "}\n",
    );
    let face = work.join("face");
    write_pkg(&face, &face_manifest, &[("face.ds", reexporting_member)]);

    // the save gate refuses: a facade whose re-export row does not
    // check clean never installs, so no consumer's link sees it stored
    let (ok, out, err) = ds(&["save", face.to_str().expect("temp path is UTF-8")]);
    assert!(!ok, "the save gate refuses the std facade");
    assert_eq!(out, "");
    assert!(
        err.contains("DS4020")
            && err.contains("`pub import` of `@std` re-exports nothing")
            && err.contains("the merged-ambient reading binds this compile's own names"),
        "the save refusal names the empty re-export target (stderr: {err})"
    );
    assert!(
        err.contains("the source does not check clean"),
        "the save refusal names the gate it refused at (stderr: {err})"
    );

    // the consumer's link compile refuses identically cold, warm, and
    // --no-cache: the re-export row never serves at any cache tier
    let root_manifest = "name = \"app\"\nversion = \"0.1.0\"\n\n[deps.@face]\npath = \"../face\"\n";
    let reexporting_root = concat!(
        "import @face (println)\n",
        "\n",
        "fn main() -> () {\n",
        "  println(\"hi\")\n",
        "}\n",
    );
    let root = work.join("root");
    write_pkg(&root, root_manifest, &[("app.ds", reexporting_root)]);
    let entry = root.join("app.ds");
    let entry = entry.to_str().expect("temp path is UTF-8");
    let mut refusals = Vec::new();
    for args in [
        vec!["run", "--print-result", entry],
        vec!["run", "--print-result", entry],
        vec!["run", "--no-cache", "--print-result", entry],
    ] {
        let (ok, out, err) = ds_env(&cache, None, &args);
        assert!(!ok, "the facade consumer refuses ({args:?})");
        assert_eq!(out, "", "no partial output escapes the refusal");
        assert!(
            err.contains("DS4020") && err.contains("`pub import` of `@std` re-exports nothing"),
            "the refusal names the empty re-export target (stderr: {err})"
        );
        refusals.push(err);
    }
    assert!(
        refusals[0] == refusals[1] && refusals[1] == refusals[2],
        "the cold, warm, and --no-cache refusals agree byte for byte: {refusals:?}"
    );

    // the private-import control: the same member wrapping the @std
    // member behind its own export serves the consumer cold, warm, and
    // --no-cache — the facade reaches @std through its own face alone
    let private_member = concat!(
        "import @std (println)\n",
        "\n",
        "pub fn shout(s: string) -> () {\n",
        "  println(s.to_upper())\n",
        "}\n",
        "\n",
        "fn main() -> () {\n",
        "}\n",
    );
    write_pkg(&face, &face_manifest, &[("face.ds", private_member)]);
    let wrapping_root = concat!(
        "import @face (shout)\n",
        "\n",
        "fn main() -> () {\n",
        "  shout(\"hi\")\n",
        "}\n",
    );
    write_pkg(&root, root_manifest, &[("app.ds", wrapping_root)]);
    let (ok, cold_out, cold_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(
        ok,
        "the wrapping facade serves the cold run (stderr: {cold_err})"
    );
    assert_eq!(
        cold_out, "HI\n",
        "the @std member answers through the facade's own export"
    );
    let (ok, warm_out, warm_err) = ds_both_debug(&cache, &["run", "--print-result", entry]);
    assert!(
        ok,
        "the wrapping facade serves the warm run (stderr: {warm_err})"
    );
    assert_eq!(warm_out, cold_out, "the warm run answers the cold bytes");
    assert!(
        warm_err.contains("ds run cache: hit"),
        "the warm run serves the cold module (stderr: {warm_err})"
    );
    let (ok, no_cache_out, no_cache_err) = ds_env(&cache, None, &[
        "run",
        "--no-cache",
        "--print-result",
        entry,
    ]);
    assert!(
        ok,
        "the wrapping facade serves the --no-cache run (stderr: {no_cache_err})"
    );
    assert_eq!(
        no_cache_out, cold_out,
        "the cache-off run answers the same bytes"
    );

    fs::remove_dir_all(&work).expect("the temp tree removes");
}
