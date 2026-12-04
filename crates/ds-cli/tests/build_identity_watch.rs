//! The build identity's watch contract: every input the digest folds
//! must be watched by a path cargo can actually resolve. A
//! rerun-if-changed spelling is package-root-relative, so a sibling
//! crate spelled from the crates dir (`ds-check/src`) watches a path
//! under ds-cli that never exists, cargo records the watch as absent,
//! and a warm target dir never reruns the build script when the
//! sibling changes — the identity silently goes stale, the dsmod drift
//! gate passes only in the checkout that regenerated the artifact, and
//! the script cache can share an artifact between builds whose
//! bytecode differs.

#[path = "../build_inputs.rs"]
mod build_inputs;

use std::{fs, path::Path};

/// Every watch spelling resolves, from the package root, to exactly
/// the file or tree its root folds: the spelling and the input share
/// one derivation, and this pins the join against the real disk.
#[test]
fn every_input_is_watched_where_it_folds() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    for root in build_inputs::input_roots(manifest) {
        let resolved = manifest.join(&root.watch);
        let watched = resolved
            .canonicalize()
            .unwrap_or_else(|error| panic!("resolving `{}`: {error}", root.watch));
        let folded = root
            .path
            .canonicalize()
            .unwrap_or_else(|error| panic!("resolving `{}`: {error}", root.path.display()));
        assert_eq!(
            watched, folded,
            "watch `{}` must point at the input it guards",
            root.watch
        );
    }
}

/// The fresh-fold gate: the baked `DS_BUILD_ID` must equal a fold run
/// over the working tree's current bytes, independently of the build
/// script's cached output. The drift gates stamp their fresh
/// generation with the same baked digest, so without this pin a build
/// script the watches never rerun (a watch spelling gone stale, an
/// mtime cargo's change detection cannot see, an input class added
/// without its watch) lets the drift gate and a stale-sealed artifact
/// agree — the seal only refusing in a checkout that rebuilds the
/// script from scratch. Byte-based, so mtime games cannot hide it.
#[test]
fn the_baked_identity_matches_a_fresh_fold_of_the_tree() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let baked = env!("DS_BUILD_ID");
    match build_inputs::fold_build_id(manifest) {
        Some(fresh) => assert_eq!(
            baked, fresh,
            "the baked build identity predates the working tree; rerun the build script (touch \
             build.rs) and reseat the ambient dsmod when the seal's header moved",
        ),
        // a fold that cannot complete bakes the empty identity, so the
        // packaged build answers green with both sides degraded
        None => assert_eq!(
            baked, "",
            "the fold cannot complete while the baked identity is set"
        ),
    }
}

/// The run-path set by name: every file whose bytes decide what a warm
/// entry answers folds into the identity, so a source file missing here
/// re-keys nothing when its own encoding moves. The verdict sidecar's
/// framing is the one a count could not catch on its own.
#[test]
fn the_run_path_fold_set_is_pinned_by_name() {
    assert_eq!(build_inputs::RUN_PATH_FILES, [
        "main.rs",
        "run.rs",
        "run_cache.rs",
        "verdict.rs",
        "dsi_cache.rs",
        "source.rs",
        "ambient_dsmod.rs",
        "package.rs",
    ]);
}

/// The spelling scheme itself: siblings and the lock escape the
/// package root through `..`, the run path stays inside it, and no
/// spelling carries a backslash (cargo takes forward slashes on every
/// platform). The digest keys and fold kinds are pinned alongside so
/// a refactor cannot silently re-key every checked-in artifact or
/// relax how a missing root lands.
#[test]
fn watch_spellings_and_keys_stay_pinned() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let roots = build_inputs::input_roots(manifest);
    assert_eq!(
        roots.len(),
        build_inputs::BYTECODE_CRATES.len() * 2 + 1 + build_inputs::RUN_PATH_FILES.len()
    );
    for crate_name in build_inputs::BYTECODE_CRATES {
        for tail in ["src", "Cargo.toml"] {
            let root = roots
                .iter()
                .find(|root| root.key == format!("{crate_name}/{tail}"))
                .unwrap_or_else(|| panic!("missing root {crate_name}/{tail}"));
            assert_eq!(root.watch, format!("../{crate_name}/{tail}"));
            assert!(
                matches!(
                    (&root.kind, tail),
                    (build_inputs::RootKind::Tree, "src")
                        | (build_inputs::RootKind::File, "Cargo.toml")
                ),
                "{crate_name}/{tail} must keep the fold kind its absence contract rides"
            );
        }
    }
    let lock = roots
        .iter()
        .find(|root| root.key == "Cargo.lock")
        .expect("the lock root");
    assert_eq!(lock.watch, "../../Cargo.lock");
    assert!(matches!(lock.kind, build_inputs::RootKind::File));
    for file in build_inputs::RUN_PATH_FILES {
        let root = roots
            .iter()
            .find(|root| root.key == format!("ds-cli/src/{file}"))
            .unwrap_or_else(|| panic!("missing root ds-cli/src/{file}"));
        assert_eq!(root.watch, format!("src/{file}"));
        assert!(
            matches!(root.kind, build_inputs::RootKind::Required),
            "a missing run-path source must panic, never thin the identity"
        );
    }
    assert!(
        roots
            .iter()
            .all(|root| !root.watch.contains('\\') && !root.watch.is_empty()),
        "watch spellings are forward-slash and non-empty"
    );
    // the generated dsmods ride inside the ds-stdlib tree the walk
    // folds and the fold removes their keys afterward, so the removal
    // only hits while each spelling stays the tree's key plus the
    // relative path — and no artifact becomes a root of its own, which
    // would chase the moving fixpoint directly
    let stdlib_tree = roots
        .iter()
        .find(|root| root.key == "ds-stdlib/src")
        .expect("the ds-stdlib src tree root");
    for artifact in build_inputs::GENERATED_ARTIFACTS {
        assert!(
            artifact.starts_with(&format!("{}/", stdlib_tree.key)),
            "the generated artifact's key must stay inside the tree the walk folds"
        );
        assert!(
            roots.iter().all(|root| root.key != artifact),
            "the generated artifact never becomes its own identity root"
        );
    }
    // the spelling derivation itself: a common prefix is skipped, the
    // climb out spells `..`, and forward slashes hold on every platform
    assert_eq!(
        build_inputs::relative(&manifest.join("src").join("main.rs"), manifest),
        "src/main.rs"
    );
    assert_eq!(
        build_inputs::relative(
            &manifest.parent().unwrap().join("ds-check").join("src"),
            manifest
        ),
        "../ds-check/src"
    );
}

/// The fold's content sensitivity: the emitted identity is this digest,
/// so a lock-only or manifest-only byte edit must flip a fresh fold —
/// a lock edit that left the fold standing would leave every baked
/// dsmod header standing with it — while a generated dsmod's own bytes
/// must not move it (derived data the drift gates pin, never a fold
/// input). Staged in a temp workspace because the working tree's own
/// fold moves with every edit the gates themselves make.
#[test]
fn a_lock_only_edit_flips_the_fresh_fold() {
    let workspace = staged_workspace();
    let manifest_dir = workspace.path().join("crates").join("ds-cli");
    let fold = |manifest_dir: &Path| {
        build_inputs::fold_build_id(manifest_dir).expect("the staged workspace folds")
    };
    let standing = fold(&manifest_dir);

    let lock = workspace.path().join("Cargo.lock");
    let lock_bytes = grew(&lock);
    assert_ne!(
        fold(&manifest_dir),
        standing,
        "a lock-only byte edit must flip a fresh fold; the identity tracks dependency bytes"
    );
    fs::write(&lock, lock_bytes).expect("restoring the staged lock");

    let manifest = workspace
        .path()
        .join("crates")
        .join("ds-parse")
        .join("Cargo.toml");
    let manifest_bytes = grew(&manifest);
    assert_ne!(
        fold(&manifest_dir),
        standing,
        "a manifest-only byte edit must flip a fresh fold; a feature flip recompiles different \
         code with no source file touched"
    );
    fs::write(&manifest, manifest_bytes).expect("restoring the staged manifest");

    let dsmod = workspace
        .path()
        .join("crates")
        .join("ds-stdlib")
        .join("src")
        .join("std.dsmod");
    let dsmod_bytes = grew(&dsmod);
    assert_eq!(
        fold(&manifest_dir),
        standing,
        "a generated dsmod's bytes must not fold the identity; the drift gates pin them"
    );
    fs::write(&dsmod, dsmod_bytes).expect("restoring the staged dsmod");
}

/// A minimal workspace the fold completes over: every Tree and File
/// root present with one tiny file, every Required run-path source
/// staged, the generated dsmods inside the ds-stdlib tree they ride.
fn staged_workspace() -> tempfile::TempDir {
    let workspace = tempfile::tempdir().expect("a temp dir");
    let root = workspace.path();
    fs::write(root.join("Cargo.lock"), "").expect("staging the lock");
    for crate_name in build_inputs::BYTECODE_CRATES {
        let package = root.join("crates").join(crate_name);
        fs::create_dir_all(package.join("src")).expect("staging a crate tree");
        fs::write(package.join("Cargo.toml"), "").expect("staging a manifest");
        fs::write(package.join("src").join("lib.rs"), "").expect("staging a source");
    }
    let ds_cli = root.join("crates").join("ds-cli");
    fs::create_dir_all(ds_cli.join("src")).expect("staging the run path");
    for file in build_inputs::RUN_PATH_FILES {
        fs::write(ds_cli.join("src").join(file), "").expect("staging a run-path source");
    }
    for artifact in build_inputs::GENERATED_ARTIFACTS {
        let path = root.join("crates").join(artifact);
        fs::create_dir_all(path.parent().expect("the artifact has a parent"))
            .expect("staging an artifact dir");
        fs::write(&path, "").expect("staging an artifact");
    }
    workspace
}

/// Appends one byte to the staged file and returns the bytes to
/// restore it with, so the next leg starts from the standing fold.
fn grew(path: &Path) -> Vec<u8> {
    let bytes = fs::read(path).expect("reading a staged input");
    let mut grown = bytes.clone();
    grown.push(b'#');
    fs::write(path, &grown).expect("writing a staged input");
    bytes
}
