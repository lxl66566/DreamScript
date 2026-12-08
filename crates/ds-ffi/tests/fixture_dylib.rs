//! The bind round-trip over a real C-ABI shared object: the host's own
//! rustc compiles the fixture source as a cdylib (no C toolchain), the
//! loading layer binds it, and the export reader enumerates its symbols
//! — every enumerated name resolving through the bound handle. Cargo
//! sets `RUSTC` for the test binary, so a fixture build failure is a
//! test failure, never a silent pass; the loading-layer units stay
//! unconditional.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

use ds_ffi::{Answer, Arg, Library, MarshalError, Param, Ret, Sig};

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

/// Compiles the fixture cdylib with the host's rustc into `dir`. Cargo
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

/// One unique guarded temp dir per leg, removed at the test thread's
/// exit.
fn temp_dir(tag: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-ffi-{tag}-"))
}

/// A compiled cdylib binds: the host loader takes it, every exported
/// symbol the reader enumerates resolves through the handle, and a name
/// nothing exports answers `None`.
#[test]
fn a_compiled_cdylib_binds_and_enumerates() {
    let dir = temp_dir("fixture");
    let dylib = build_fixture(&dir);
    let library = Library::open(&dylib).unwrap_or_else(|error| panic!("{error}"));
    for name in ["ds_add", "ds_scale", "ds_answer"] {
        assert!(
            library.symbol(name).is_some(),
            "the fixture exports `{name}`: the bound handle resolves it"
        );
    }
    assert!(
        library.symbol("ds_not_exported").is_none(),
        "a name the fixture does not export answers None"
    );
    let bytes = std::fs::read(&dylib).expect("the fixture reads back");
    // every released platform's export table reads, the Mach-O trie
    // included: one enumeration leg over the whole matrix
    let symbols = ds_ffi::enumerate(&bytes).expect("the fixture's export table reads");
    for name in ["ds_add", "ds_answer", "ds_scale"] {
        assert!(
            symbols.iter().any(|symbol| symbol == name),
            "the enumeration reports `{name}` (found: {symbols:?})"
        );
    }
    assert!(
        symbols
            .iter()
            .all(|symbol| library.symbol(symbol).is_some()),
        "every enumerated name resolves through the bound handle ({symbols:?})"
    );
    // a data export enumerates beside the callables, and the reader
    // records the kind its object format carries: ELF's symbol type
    // reads back as an object, the kind-less PE directory and Mach-O
    // trie answer Unknown — the documented blind spot. The loader
    // resolves the data address exactly like a function either way;
    // the refusal is the bound tier's own (pinned in ds-vm's bound
    // dispatch suite, the one holder that meets bytes and loader).
    assert!(
        symbols.iter().any(|symbol| symbol == "DS_COUNTER"),
        "a data export enumerates like a callable (found: {symbols:?})"
    );
    assert!(
        library.symbol("DS_COUNTER").is_some(),
        "the loader resolves a data export exactly like a function"
    );
    let rows = ds_ffi::exports(&bytes).expect("the fixture's export table reads");
    let counter = rows
        .iter()
        .find(|export| export.name == "DS_COUNTER")
        .expect("the data export rides the kinded rows");
    let expected = if cfg!(target_os = "linux") {
        ds_ffi::ExportKind::Object
    } else {
        ds_ffi::ExportKind::Unknown
    };
    assert_eq!(
        counter.kind, expected,
        "the reader records the kind the object format carries"
    );
    // the enumeration is a stable report: sorted, deduplicated
    let mut sorted = symbols.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(
        symbols, sorted,
        "the enumeration is sorted and deduplicated"
    );
}

/// The marshaling face answers real calls over its widened encodings:
/// the call-scoped string/bytes pair (alone, mixed with an FP word, and
/// two pairs filling the word envelope) and the unit return (over a
/// pair and over no words), the unit call's effect read back through a
/// word-returning call. A pair answer's bytes come back copied out of
/// the callee's buffer on both dispatch tiers.
#[test]
fn marshaled_calls_carry_pairs_and_unit_returns() {
    let dir = temp_dir("marshal");
    let dylib = build_fixture(&dir);
    let library = Library::open(&dylib).unwrap_or_else(|error| panic!("{error}"));
    let symbol = |name: &str| library.symbol(name).expect("the fixture exports the name");
    let sig = |params: &[Param], ret: Ret| Sig {
        params: params.to_vec(),
        ret,
    };
    // the pair alone: the pointer is dereferenced, so the tally proves
    // the staged borrow reached the callee
    assert_eq!(
        symbol("ds_tally").call(&sig(&[Param::Str], Ret::Int), &[Arg::Str("abc")]),
        Ok(Answer::Int(294)),
        "the string pair marshals its bytes"
    );
    assert_eq!(
        symbol("ds_tally").call(&sig(&[Param::Bytes], Ret::Int), &[Arg::Bytes(&[
            0, 1, 0xff
        ])]),
        Ok(Answer::Int(256)),
        "the bytes pair marshals its buffer, zero and 0xFF included"
    );
    // the pair followed by an FP word: the mixed placement
    assert_eq!(
        symbol("ds_weighed").call(&sig(&[Param::Str, Param::Float], Ret::Float), &[
            Arg::Str("abc"),
            Arg::Float(0.5)
        ],),
        Ok(Answer::Float(147.0)),
        "the pair plus float word marshals"
    );
    // two pairs: the four-GP-word envelope
    assert_eq!(
        symbol("ds_total").call(&sig(&[Param::Str, Param::Bytes], Ret::Int), &[
            Arg::Str("ab"),
            Arg::Bytes(&[1, 2])
        ],),
        Ok(Answer::Int(198)),
        "two pairs fill the word envelope"
    );
    // the unit return over a pair, its effect read back through a
    // word-returning call
    assert_eq!(
        symbol("ds_record").call(&sig(&[Param::Str], Ret::Unit), &[Arg::Str("hello")]),
        Ok(Answer::Unit),
        "the unit return answers the absent word"
    );
    assert_eq!(
        symbol("ds_recorded").call(&sig(&[], Ret::Int), &[]),
        Ok(Answer::Int(5)),
        "the unit call ran: the recorded length answers back"
    );
    // the unit return over no words at all
    assert_eq!(
        symbol("ds_clear").call(&sig(&[], Ret::Unit), &[]),
        Ok(Answer::Unit),
        "the empty unit call marshals"
    );
    assert_eq!(
        symbol("ds_recorded").call(&sig(&[], Ret::Int), &[]),
        Ok(Answer::Int(0)),
        "the empty unit call ran: the record cleared"
    );
}

/// The returning direction over both dispatch tiers: the callee answers a
/// (pointer, length) pair and the face copies its bytes out — the string
/// answer with no staged word (the enumerated transmute), the bytes
/// answer beside one word, and the string answer past the envelope (five
/// staged C words through the libffi CIF path). A repeated answer reuses
/// the callee's one buffer, so each answer's copy is already independent
/// of the next.
#[test]
fn marshaled_pair_answers_copy_out_of_the_callee_buffer() {
    let dir = temp_dir("answer");
    let dylib = build_fixture(&dir);
    let library = Library::open(&dylib).unwrap_or_else(|error| panic!("{error}"));
    let symbol = |name: &str| library.symbol(name).expect("the fixture exports the name");
    let sig = |params: &[Param], ret: Ret| Sig {
        params: params.to_vec(),
        ret,
    };
    assert_eq!(
        symbol("ds_answer_text").call(&sig(&[], Ret::Str), &[]),
        Ok(Answer::Str("dream".to_owned())),
        "the string answer's bytes copy out of the callee's buffer"
    );
    let earlier = symbol("ds_answer_bytes")
        .call(&sig(&[Param::Int], Ret::Bytes), &[Arg::Int(7)])
        .expect("the bytes answer copies out");
    assert_eq!(
        earlier,
        Answer::Bytes(vec![7, 0xff]),
        "the bytes answer copies out whole, zero and 0xFF included"
    );
    assert_eq!(
        symbol("ds_answer_sum").call(&sig(&[Param::Int; 5], Ret::Str), &[
            Arg::Int(1),
            Arg::Int(2),
            Arg::Int(3),
            Arg::Int(4),
            Arg::Int(5),
        ],),
        Ok(Answer::Str("15".to_owned())),
        "a pair answer past the envelope rides the CIF path"
    );
    // the two answers above filled the callee's one buffer: the earlier
    // answer's copy still reads its own bytes
    assert_eq!(
        earlier,
        Answer::Bytes(vec![7, 0xff]),
        "a repeated answer reuses the callee's buffer, the copy staying per call"
    );
}

/// A pair answer the callee spells unreadably refuses: a null pointer
/// with a length, a length past the copy-out cap, and a `string` answer
/// that is not UTF-8.
#[test]
fn marshaled_pair_answers_outside_the_contract_refuse() {
    let dir = temp_dir("bad-answer");
    let dylib = build_fixture(&dir);
    let library = Library::open(&dylib).unwrap_or_else(|error| panic!("{error}"));
    let symbol = |name: &str| library.symbol(name).expect("the fixture exports the name");
    let sig = |ret: Ret| Sig {
        params: Vec::new(),
        ret,
    };
    assert_eq!(
        symbol("ds_answer_null").call(&sig(Ret::Str), &[]),
        Err(MarshalError::Pair { len: 4 }),
        "a null pointer with a length names the pair"
    );
    assert_eq!(
        symbol("ds_answer_long").call(&sig(Ret::Bytes), &[]),
        Err(MarshalError::Pair {
            len: ds_ffi::MAX_ANSWER_BYTES + 1
        }),
        "a length past the copy-out cap refuses rather than reading past the buffer"
    );
    assert_eq!(
        symbol("ds_answer_invalid").call(&sig(Ret::Str), &[]),
        Err(MarshalError::Text),
        "a string answer's bytes must be UTF-8"
    );
}
