//! The file load path over on-disk artifacts: fabricated headers,
//! truncations, and appends.

use std::{io, path::Path};

use ds_diag::FileId;
use ds_mod::{
    BODY_AT, BODY_DIGEST_LEN, FORMAT_VERSION, Hash128, LoadError, MAGIC, Module, ReadError,
    TargetClass, read_file, read_file_expecting, write,
};

fn load_expecting(dir: &Path, bytes: &[u8], expected: &TargetClass) -> Result<Module, LoadError> {
    let path = dir.join("artifact.dsmod");
    std::fs::write(&path, bytes).expect("artifact write");
    read_file_expecting(&path, expected)
}

fn fixture() -> Vec<u8> {
    write(&Module::new(
        "loaded",
        TargetClass::Bytecode,
        Hash128::compute(b"fn main() -> () { }"),
    ))
}

/// Writes `bytes` beside the temp dir and loads them through the loader: the
/// one entry a run's cache hit takes, so every refusal below is the verdict
/// that hit answers.
fn load(dir: &Path, bytes: &[u8]) -> Result<Module, LoadError> {
    let path = dir.join("artifact.dsmod");
    std::fs::write(&path, bytes).expect("artifact write");
    read_file(&path)
}

fn format(error: LoadError) -> ReadError {
    match error {
        LoadError::Format(read) => read,
        LoadError::Io(io) => panic!("expected a format refusal, got an io error: {io}"),
    }
}

#[test]
fn an_empty_artifact_refuses_as_format() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert_eq!(
        format(load(dir.path(), b"").expect_err("empty")),
        ReadError::BadMagic
    );
}

/// The checked-in artifacts carry a 16-byte build-identity header ahead of
/// the dsmod payload: the loader must refuse those bytes at the magic and
/// never read the payload behind the header.
#[test]
fn a_build_identity_prefixed_artifact_refuses_at_the_magic() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut prefixed = Hash128::compute(b"build identity").as_bytes().to_vec();
    prefixed.extend(fixture());
    assert_eq!(
        format(load(dir.path(), &prefixed).expect_err("prefixed")),
        ReadError::BadMagic
    );
}

#[test]
fn an_appended_artifact_refuses_at_the_first_trailing_byte() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bytes = fixture();
    let mut appended = bytes.clone();
    appended.push(0);
    // The appended byte is body: restamping the digest over it lets the
    // test pin the trailing-byte door instead of the digest door that
    // would otherwise fire first.
    let digest = Hash128::compute(&appended[BODY_AT..]);
    let at = BODY_AT - BODY_DIGEST_LEN;
    appended[at..BODY_AT].copy_from_slice(digest.as_bytes());
    assert_eq!(
        format(load(dir.path(), &appended).expect_err("appended")),
        ReadError::Malformed {
            at: bytes.len(),
            reason: "trailing bytes after the last section",
        }
    );
}

/// Every cut answers the reader's typed refusal, never a panic or a
/// successful load.
#[test]
fn every_truncation_on_disk_refuses_as_format() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bytes = fixture();
    for cut in 0..bytes.len() {
        let error = format(load(dir.path(), &bytes[..cut]).expect_err("a truncated artifact"));
        assert!(
            error.offset().is_some(),
            "a truncated artifact names the byte it ran out at: {error:?}"
        );
    }
    load(dir.path(), &bytes).expect("the whole artifact loads");
}

/// The parsed module owns every section, so the artifact may be removed
/// before the module is used again.
#[test]
fn the_module_outlives_the_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bytes = fixture();
    let module = load(dir.path(), &bytes).expect("the artifact loads");
    std::fs::remove_dir_all(dir.path()).expect("the artifact's directory is removable");
    assert_eq!(write(&module), bytes);
}

#[test]
fn a_missing_artifact_answers_the_io_class() {
    let dir = tempfile::tempdir().expect("temp dir");
    let error = read_file(&dir.path().join("absent.dsmod")).expect_err("missing");
    let LoadError::Io(error) = error else {
        panic!("expected an io error, got {error:?}");
    };
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

/// The version byte is the first structural refusal after the magic: a file
/// from another format generation never reaches the header behind it.
#[test]
fn a_foreign_version_refuses_before_its_header() {
    let dir = tempfile::tempdir().expect("temp dir");
    let prefix = [MAGIC.as_slice(), &[FORMAT_VERSION + 1]].concat();
    assert_eq!(
        format(load(dir.path(), &prefix).expect_err("foreign version")),
        ReadError::UnsupportedVersion {
            found: FORMAT_VERSION + 1
        }
    );
}

/// A foreign-class artifact under the tier's segment refuses at the load
/// door (DS4031): the tier spells its expected class, the refusal names
/// both classes, and the artifact never installs as if it were the tier's
/// own — the stored source hash pins content, never the class.
#[test]
fn a_foreign_class_artifact_refuses_naming_both_classes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bytes = write(&Module::new(
        "loaded",
        TargetClass::Wasm,
        Hash128::compute(b"fn main() -> () { }"),
    ));
    let error = format(
        load_expecting(dir.path(), &bytes, &TargetClass::Bytecode).expect_err("foreign class"),
    );
    assert_eq!(error, ReadError::TargetClassMismatch {
        stored: TargetClass::Wasm,
        expected: TargetClass::Bytecode,
    });
    // both classes are named, and the refusal points at the class byte
    let message = error.to_string();
    assert!(
        message.contains("wasm"),
        "the stored class is named: {message}"
    );
    assert!(
        message.contains("bytecode"),
        "the expected class is named: {message}"
    );
    assert_eq!(error.code().as_str(), "DS4031");
    let diagnostic = error.diagnostic(FileId::new(0));
    assert_eq!(diagnostic.code.as_str(), "DS4031");
}

/// A triple-class artifact answers the same refusal with the stored
/// triple spelled, so the naming covers every class the format carries.
#[test]
fn a_triple_class_artifact_names_the_stored_triple() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bytes = write(&Module::new(
        "loaded",
        TargetClass::Triple("x86_64-unknown-linux-gnu".to_owned()),
        Hash128::compute(b"fn main() -> () { }"),
    ));
    let error = format(
        load_expecting(dir.path(), &bytes, &TargetClass::Bytecode).expect_err("triple class"),
    );
    let ReadError::TargetClassMismatch { stored, .. } = &error else {
        panic!("expected a class mismatch, got {error:?}");
    };
    assert_eq!(
        stored,
        &TargetClass::Triple("x86_64-unknown-linux-gnu".to_owned())
    );
    assert!(
        error.to_string().contains("x86_64-unknown-linux-gnu"),
        "the stored triple is named: {error}"
    );
}

/// The matching class stays green: the tier's door loads the artifact it
/// asked for, byte for byte the plain loader's answer.
#[test]
fn the_matching_class_loads_as_the_plain_door_did() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bytes = fixture();
    let module = load_expecting(dir.path(), &bytes, &TargetClass::Bytecode)
        .expect("the bytecode artifact loads for the bytecode tier");
    assert_eq!(module.target(), &TargetClass::Bytecode);
    assert_eq!(write(&module), bytes);
}
