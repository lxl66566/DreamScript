//! The marshaling face's aggregate and bool shapes over a real C-ABI
//! shared object: the two-word aggregate return on both dispatch tiers,
//! the bool word's byte storage, and a signature whose pairs sit between
//! the scalar words past the fast-path envelope.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

use ds_ffi::{Answer, Arg, Library, Param, Ret, Sig};

mod support;

/// The fixture library's file name per platform: the loader-recognized
/// spelling rustc emits for a cdylib.
fn library_name() -> &'static str {
    if cfg!(windows) {
        "dsffi_fixture.dll"
    } else if cfg!(target_os = "macos") {
        "libdsffi_fixture.dylib"
    } else {
        "libdsffi_fixture.so"
    }
}

/// Compiles the fixtures cdylib with the host's rustc into `dir`. Cargo
/// sets `RUSTC` for the test binary, so a build failure is a test
/// failure carrying rustc's own stderr — never a silent pass.
fn build_fixture(dir: &Path) -> PathBuf {
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fixture_cdylib.rs");
    let out = dir.join(library_name());
    let built = Command::new(rustc)
        .arg("--edition=2024")
        .arg("--crate-type=cdylib")
        .arg("--crate-name=dsffi_fixture")
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap_or_else(|error| panic!("the fixture's rustc runs: {error}"));
    assert!(
        built.status.success(),
        "the fixture cdylib builds (rustc stderr: {})",
        String::from_utf8_lossy(&built.stderr)
    );
    out
}

/// The fixture bound once per probe: the guarded temp dir keeps the
/// library loaded through the probe and removes the tree afterwards.
fn bound(tag: &str) -> (Library, PathBuf) {
    let dir = support::guarded_dir(&format!("ds-ffi-shapes-{tag}-"));
    let dylib = build_fixture(&dir);
    let library = Library::open(&dylib).unwrap_or_else(|error| panic!("{error}"));
    (library, dylib)
}

/// The encodings spell with one helper so a probe reads as the
/// signature it calls.
fn sig(params: &[Param], ret: Ret) -> Sig {
    Sig {
        params: params.to_vec(),
        ret,
    }
}

/// The two-word aggregate answers its field pair on both dispatch tiers:
/// one staged word through the enumerated transmute, five through the
/// libffi CIF path. The fields ride the return, not a boxed word.
#[test]
fn a_wide_answer_answers_the_field_pair_on_both_tiers() {
    let (library, _dylib) = bound("wide");
    let narrow = library.symbol("ds_fields").expect("the fixture exports it");
    assert_eq!(
        narrow.call(&sig(&[Param::Int], Ret::Wide), &[Arg::Int(5)]),
        Ok(Answer::Wide([15, -2])),
        "the enumerated tier answers the aggregate's field words"
    );
    let wide = library
        .symbol("ds_fields_wide")
        .expect("the fixture exports it");
    assert_eq!(
        wide.call(&sig(&[Param::Int; 5], Ret::Wide), &[
            Arg::Int(2),
            Arg::Int(3),
            Arg::Int(4),
            Arg::Int(6),
            Arg::Int(7),
        ]),
        Ok(Answer::Wide([1, 42])),
        "the CIF tier answers the aggregate's field words"
    );
}

/// The bool word reads as one byte on both tiers: a `u8` parameter and
/// answer, the enumerated arm's GP word and the CIF path's byte storage
/// agreeing on the low-byte contract.
#[test]
fn the_bool_word_round_trips_on_both_tiers() {
    let (library, _dylib) = bound("bool");
    let flag = library.symbol("ds_flag").expect("the fixture exports it");
    assert_eq!(
        flag.call(&sig(&[Param::Bool], Ret::Bool), &[Arg::Bool(true)]),
        Ok(Answer::Bool(true)),
        "the enumerated tier's bool word"
    );
    assert_eq!(
        flag.call(&sig(&[Param::Bool], Ret::Bool), &[Arg::Bool(false)]),
        Ok(Answer::Bool(false)),
        "the enumerated tier's false word"
    );
    let flags = library.symbol("ds_flags").expect("the fixture exports it");
    assert_eq!(
        flags.call(&sig(&[Param::Bool; 6], Ret::Bool), &[
            Arg::Bool(false),
            Arg::Bool(false),
            Arg::Bool(false),
            Arg::Bool(false),
            Arg::Bool(false),
            Arg::Bool(true),
        ]),
        Ok(Answer::Bool(true)),
        "the CIF path's byte storage carries six bool words"
    );
}

/// Pairs between the scalar words past the envelope: eight C words with
/// both register files in play, staged in declaration order.
#[test]
fn pairs_between_scalar_words_stage_in_declaration_order() {
    let (library, _dylib) = bound("mixed");
    let mixed = library
        .symbol("ds_mixed_eight")
        .expect("the fixture exports it");
    assert_eq!(
        mixed.call(
            &sig(
                &[
                    Param::Int,
                    Param::Str,
                    Param::Float,
                    Param::Int,
                    Param::Bytes,
                    Param::Float,
                ],
                Ret::Float,
            ),
            &[
                Arg::Int(1),
                Arg::Str("ab"),
                Arg::Float(2.0),
                Arg::Int(3),
                Arg::Bytes(&[10]),
                Arg::Float(0.5),
            ]
        ),
        Ok(Answer::Float(209.0)),
        "each word reaches its own parameter position"
    );
}
