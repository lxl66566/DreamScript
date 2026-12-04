//! The content-addressed store pinned: an install lands atomically under
//! its own identity with no temp file surviving, a refused write removes
//! its temp file too, a model that frames no canonical bundle never
//! lands, validation recomputes from the installed file's own bytes, a
//! disagreement refuses naming the file, a refetch repairs disagreeing
//! bytes, and the store's rows self-describe while drifted files serve
//! nothing.

use std::path::Path;

use ds_diag::FileId;
use ds_mod::Hash128;
use ds_pkg::{
    BundleError, Manifest, Package, Store, StoreError, bundle_content_hash,
    store::{ARTIFACT_SEGMENT, InstalledRow, SEGMENT},
};

/// One fixture package: a manifest plus one source member.
fn package_of(name: &str, version: &str, source: &str) -> Package {
    let manifest = Manifest::parse(
        &format!("name = \"{name}\"\nversion = \"{version}\"\n"),
        FileId::new(0),
    )
    .expect("fixture manifest parses");
    Package::new(&manifest, [(
        format!("{name}.ds"),
        source.as_bytes().to_vec(),
    )])
    .expect("fixture package builds")
}

/// Every file name directly below `dir`, lossily.
fn entries_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("the directory exists")
        .map(|entry| {
            entry
                .expect("the directory lists")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

/// Every file name directly below the store's directory, lossily.
fn entries(store: &Store) -> Vec<String> {
    entries_in(store.dir())
}

#[test]
fn an_install_lands_atomically_under_its_own_identity() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let package = package_of("app", "1.0.0", "fn main() {}");
    let identity = store.install(&package).expect("the install lands");
    assert_eq!(
        identity,
        package.content_hash().expect("the fixture hashes")
    );
    // the file sits at its identity below the cache root's pkg segment
    let file = store.path_of(identity);
    assert_eq!(
        file,
        root.path().join(SEGMENT).join(format!("{identity}.pkg"))
    );
    // nothing else survives the successful install: no temp file, no
    // side table, exactly the one content-addressed file
    assert_eq!(entries(&store), [format!("{identity}.pkg")]);
    // and it validates by its own bytes alone, round-tripping the model
    assert_eq!(store.load(identity).unwrap(), Some(package.clone()));
    // a repeated install is the same identity, still exactly one file
    assert_eq!(store.install(&package).unwrap(), identity);
    assert_eq!(entries(&store), [format!("{identity}.pkg")]);
}

#[test]
fn a_refused_write_leaves_no_temp_beside_the_target() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let package = package_of("app", "1.0.0", "fn main() {}");
    let identity = package.content_hash().expect("the fixture hashes");
    // a directory under the identity's own path: the rename cannot land
    std::fs::create_dir_all(store.path_of(identity)).expect("the target directory creates");
    assert!(matches!(
        store.install(&package),
        Err(StoreError::Io { path, .. }) if path == store.path_of(identity)
    ));
    // the refused write removes its temp file: the segment holds the
    // target alone and nothing a later read could mistake for content
    assert_eq!(entries(&store), [format!("{identity}.pkg")]);
}

#[test]
fn a_model_without_the_reserved_member_never_installs() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    // the empty model frames no bundle: the bytes it would emit are the
    // bytes a load refuses, so the install refuses before any file lands
    assert!(matches!(
        store.install(&Package::default()),
        Err(StoreError::Framing {
            error: BundleError::MissingManifest
        })
    ));
    assert!(!store.dir().exists());
}

#[test]
fn an_absent_identity_or_directory_answers_empty() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    // the missing store directory materializes lazily: reads answer
    // empty without creating it
    assert!(store.load(Hash128::new([7; 16])).unwrap().is_none());
    assert!(store.rows().is_empty());
    assert!(!store.dir().exists());
    // and the first install creates the subtree
    store
        .install(&package_of("app", "1.0.0", "fn main() {}"))
        .expect("the install materializes the directory");
    assert!(store.dir().is_dir());
    assert!(store.load(Hash128::new([7; 16])).unwrap().is_none());
}

#[test]
fn a_disagreement_refuses_naming_the_file() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let package = package_of("app", "1.0.0", "fn main() {}");
    let identity = store.install(&package).expect("the install lands");
    // drift the installed bytes: the file's own hash does not answer
    // the identity its name claims
    let file = store.path_of(identity);
    let corrupt = b"not a bundle".to_vec();
    std::fs::write(&file, &corrupt).expect("the drift lands");
    assert!(matches!(
        store.load(identity),
        Err(StoreError::Disagreement {
            path,
            expected,
            found,
        }) if path == file && expected == identity && found == bundle_content_hash(&corrupt)
    ));
}

#[test]
fn a_refetch_repairs_disagreeing_bytes() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let package = package_of("app", "1.0.0", "fn main() {}");
    let identity = store.install(&package).expect("the install lands");
    std::fs::write(store.path_of(identity), b"corrupt bytes").expect("the corruption lands");
    // a refetched bundle installs over the disagreeing file: the write
    // is the repair
    assert_eq!(store.install(&package).unwrap(), identity);
    assert_eq!(store.load(identity).unwrap(), Some(package));
    assert_eq!(entries(&store), [format!("{identity}.pkg")]);
}

#[test]
fn rows_self_describe_while_drifted_files_serve_nothing() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let app = package_of("app", "1.0.0", "fn main() {}");
    let lib = package_of("lib", "2.3.0", "fn answer() {}");
    let app_identity = store.install(&app).expect("the app installs");
    let lib_identity = store.install(&lib).expect("the lib installs");
    // three drifted files: corrupt bytes under a real identity, a valid
    // bundle sitting at another identity's path, and a non-pkg stray
    std::fs::write(store.path_of(app_identity), b"corrupt bytes").expect("the corruption lands");
    std::fs::write(
        store.path_of(Hash128::new([9; 16])),
        lib.to_bytes().expect("the fixture frames"),
    )
    .expect("the misplacement lands");
    std::fs::write(store.dir().join("README"), b"stray").expect("the stray lands");
    // only lib's intact file self-describes a row
    let rows: Vec<(String, Hash128)> = store
        .rows()
        .iter()
        .map(|row| (row.manifest.name.clone(), row.identity))
        .collect();
    assert_eq!(rows, [("lib".to_owned(), lib_identity)]);
    // the intact row still loads by its identity, and it carries the
    // member identity the provider seam serves for it
    let row: &InstalledRow = &store.rows()[0];
    assert_eq!(store.load(row.identity).unwrap(), Some(lib.clone()));
    assert_eq!(row.member_identity, lib.member_identity().unwrap());
}

#[test]
fn a_bundle_whose_member_fold_refuses_serves_no_row() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let manifest = Manifest::parse("name = \"app\"\nversion = \"1.0.0\"\n", FileId::new(0))
        .expect("fixture manifest parses");
    // the bundle frames and installs over raw bytes, but a member the
    // compile cannot read never folds an identity, so its row cannot
    // serve the seam's answer
    let unservable = Package::new(&manifest, [("app.ds".to_owned(), vec![0xff, 0xfe])])
        .expect("the bundle builds over raw bytes");
    store.install(&unservable).expect("the install lands");
    let servable = package_of("lib", "1.0.0", "fn f() {}");
    store.install(&servable).expect("the servable installs");
    let rows: Vec<String> = store
        .rows()
        .iter()
        .map(|row| row.manifest.name.clone())
        .collect();
    assert_eq!(rows, ["lib".to_owned()]);
}

/// One fixture artifact: raw library bytes and the content identity the
/// artifact hash domain computes over them.
fn artifact_of(bytes: &[u8]) -> (Vec<u8>, Hash128) {
    (bytes.to_vec(), ds_pkg::artifact_content_hash(bytes))
}

#[test]
fn an_artifact_installs_content_addressed_under_its_own_segment() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let (bytes, identity) = artifact_of(b"ELF-ish library bytes");
    store
        .install_artifact(identity, &bytes)
        .expect("the library installs");
    // the file sits at its identity below the cache root's artifact
    // segment, never the pkg segment
    let file = store.artifact_path(identity);
    assert_eq!(
        file,
        root.path()
            .join(ARTIFACT_SEGMENT)
            .join(format!("{identity}.lib"))
    );
    assert_eq!(store.load_artifact(identity).unwrap(), Some(bytes.clone()));
    // a repeated install is the file, and the pkg segment never creates
    store
        .install_artifact(identity, &bytes)
        .expect("the repeat installs");
    assert!(!store.dir().exists());
    // the artifact and bundle identity spaces stay separate: a bundle's
    // bytes do not answer an artifact demand
    let package = package_of("app", "1.0.0", "fn main() {}");
    let bundle = package.to_bytes().expect("the fixture frames");
    assert_ne!(
        ds_pkg::artifact_content_hash(&bundle),
        bundle_content_hash(&bundle)
    );
}

#[test]
fn parallel_installers_of_one_artifact_converge_on_one_file() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let (bytes, identity) = artifact_of(b"shared library bytes");
    store
        .install_artifact(identity, &bytes)
        .expect("the first install lands");
    // drifted bytes under the identity: every writer below lands as a
    // repair, so the write path's replace carries the race
    let file = store.artifact_path(identity);
    std::fs::write(&file, b"drifted").expect("the drift lands");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            let store = &store;
            let bytes = bytes.as_slice();
            scope.spawn(move || {
                store
                    .install_artifact(identity, bytes)
                    .expect("every writer lands");
            });
        }
    });
    // exactly the one content-addressed file stands and it serves
    assert_eq!(entries_in(&store.artifact_dir()), [format!(
        "{identity}.lib"
    )]);
    assert_eq!(store.load_artifact(identity).unwrap(), Some(bytes));
}

#[test]
fn an_artifact_install_validates_the_pin_before_it_lands() {
    let root = tempfile::tempdir().expect("temp root");
    let store = Store::open(root.path());
    let (bytes, identity) = artifact_of(b"library bytes");
    let other = Hash128::new([0x33; 16]);
    // bytes that do not hash to the demanded pin refuse, nothing lands
    assert!(matches!(
        store.install_artifact(other, &bytes),
        Err(StoreError::Disagreement {
            expected,
            found,
            ..
        }) if expected == other && found == identity
    ));
    assert!(!store.artifact_dir().exists());
    // and drifted installed bytes never answer a demand
    store
        .install_artifact(identity, &bytes)
        .expect("the install lands");
    std::fs::write(store.artifact_path(identity), b"drifted").expect("the drift lands");
    assert!(matches!(
        store.load_artifact(identity),
        Err(StoreError::Disagreement { .. })
    ));
    // a refetch repairs: the write over disagreeing bytes is the repair
    store
        .install_artifact(identity, &bytes)
        .expect("the repair lands");
    assert_eq!(store.load_artifact(identity).unwrap(), Some(bytes));
}
