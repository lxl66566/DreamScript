//! The mmap load path over on-disk artifacts: fabricated headers,
//! truncations, appends, and the mapping's lifetime.

use std::{io, path::Path};

use ds_mod::{
    FORMAT_VERSION, Hash128, LoadError, MAGIC, Module, ReadError, TargetClass, read_mmap, write,
};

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
fn load(dir: &Path, bytes: &[u8]) -> Result<ds_mod::MappedModule, LoadError> {
    let path = dir.join("artifact.dsmod");
    std::fs::write(&path, bytes).expect("artifact write");
    // SAFETY: the write above completed and the test holds no writer while
    // the mapping lives.
    unsafe { read_mmap(&path) }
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
    assert_eq!(
        format(load(dir.path(), &appended).expect_err("appended")),
        ReadError::Malformed {
            at: bytes.len(),
            reason: "trailing bytes after the last section",
        }
    );
}

/// Every cut answers the reader's typed refusal, never a panic or a
/// successful load: the mapping is exactly as long as the file it opened.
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

/// The parsed module owns every section: a mapping taken over by `into_module`
/// leaves nothing borrowed, so the artifact may be removed before the module
/// is used again.
#[test]
fn the_module_outlives_the_mapping() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bytes = fixture();
    let module = load(dir.path(), &bytes)
        .expect("the artifact loads")
        .into_module();
    std::fs::remove_dir_all(dir.path()).expect("the artifact's directory is removable");
    assert_eq!(write(&module), bytes);
}

#[test]
fn a_missing_artifact_answers_the_io_class() {
    let dir = tempfile::tempdir().expect("temp dir");
    // SAFETY: no file exists at the path, so no mapping is created.
    let error = unsafe { read_mmap(&dir.path().join("absent.dsmod")) }.expect_err("missing");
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
