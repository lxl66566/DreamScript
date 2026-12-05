//! The ds.pkg line-file parser leg, shared by the cargo-fuzz target
//! `fuzz_pkg` and its nextest mirror (`crates/ds-pkg/tests/fuzz_pkg.rs`):
//! fuzz bytes drive the two hand-written parsers the review names. The
//! manifest face: arbitrary bytes parse through [`Manifest::parse`]
//! without panicking, and every manifest it accepts is the fixed point
//! of its own canonical serialization (the lock's bytes are a pure
//! function of the model). The bundle face: every accepted manifest
//! beside one member frames the canonical bundle the decoder answers back
//! equal, byte for byte, while a model carrying no reserved member frames
//! nothing. The registry-row face: a row file of
//! arbitrary bytes read through [`Registry::fetch`] answers the
//! structured taxonomy and never a found bundle (the bundle segment is
//! never written, so a found answer would mean a malformed row parsed),
//! and every known-malformed class the manifest and row grammars' own
//! tests pin — reordered inline fields, duplicate rows and keys, both
//! dep shapes for one name, a colon in a dep path segment, uppercase
//! hex, zero-prefixed components, non-canonical row versions, missing
//! trailing newline, descending rows — refuses with its diagnostic
//! instead of accepting.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use ds_diag::Files;
use ds_pkg::{
    BundleError, bundle_content_hash, manifest::Manifest, package::Package, provider::Remote,
    registry::Registry, version::Version,
};

/// The per-run counts, for the mirror's census.
#[derive(Default)]
pub struct PkgDrawn {
    /// Arbitrary inputs the manifest parser accepted.
    pub manifest_accepted: u32,
    /// Accepted manifests that re-parsed their canonical serialization
    /// to an equal model.
    pub manifest_identities: u32,
    /// Accepted manifests that framed a bundle the decoder answered back
    /// to the same model.
    pub bundles_framed: u32,
    /// Known-malformed row files that refused at fetch.
    pub rows_refused: u32,
    /// Structured row answers over noise and the valid listing.
    pub rows_structured: u32,
}

/// The canonical spelling the mutation table mutates: head keys, one
/// inline dep pin, one flat artifact row.
pub const VALID_MANIFEST: &str = concat!(
    "name = \"acme/pipeline\"\n",
    "version = \"0.4.0\"\n",
    "\n",
    "[deps]\n",
    "acme/core = { ver = \"0.9.0\", hash = \"blake3:00000000000000000000000000000000\" }\n",
    "\n",
    "[artifacts]\n",
    "mymath = { ver = \"1.0.0\", target = \"x86_64-unknown-linux-gnu\", hash = \
     \"blake3:11111111111111111111111111111111\" }\n",
);

/// The canonical row listing the row mutations mutate: two ascending
/// rows, LF ends, one trailing newline.
pub const VALID_ROWS: &str = "0.1.0 blake3:00000000000000000000000000000000\n0.2.0 \
                              blake3:11111111111111111111111111111111\n";

/// The demand every row face answers: the valid listing's first row.
fn demand() -> Version {
    Version::parse("0.1.0").expect("the demand version parses")
}

/// One malformed-class table row: a label naming the break and the
/// transform that writes it into a valid source text.
type Mutation = (&'static str, fn(&str) -> String);

/// The known-malformed manifest classes, each a transform of
/// [`VALID_MANIFEST`] that the parser must refuse: a label naming the
/// break and the transform writing it.
const MANIFEST_MUTATIONS: &[Mutation] = &[
    ("the artifact's target moves ahead of ver", |t| {
        t.replace(
            "mymath = { ver = \"1.0.0\", target = \"x86_64-unknown-linux-gnu\", ",
            "mymath = { target = \"x86_64-unknown-linux-gnu\", ver = \"1.0.0\", ",
        )
    }),
    ("the artifact's hash moves ahead of target", |t| {
        t.replace(
            "target = \"x86_64-unknown-linux-gnu\", hash = \
             \"blake3:11111111111111111111111111111111\" }",
            "hash = \"blake3:11111111111111111111111111111111\", target = \
             \"x86_64-unknown-linux-gnu\" }",
        )
    }),
    ("the artifact row duplicates", |t| {
        let row = "mymath = { ver = \"1.0.0\", target = \"x86_64-unknown-linux-gnu\", hash = \
                   \"blake3:11111111111111111111111111111111\" }\n";
        t.replace(row, &row.repeat(2))
    }),
    ("the triple is not lowercase segments", |t| {
        t.replace("x86_64-unknown-linux-gnu", "Windows")
    }),
    ("the triple runs five dash segments", |t| {
        t.replace("x86_64-unknown-linux-gnu", "a-b-c-d-e")
    }),
    ("a second artifacts section opens", |t| {
        let mut t = t.to_owned();
        t.push_str("[artifacts]\n");
        t
    }),
    ("the deferred build section opens", |t| {
        let mut t = t.to_owned();
        t.push_str("[build]\n");
        t
    }),
    ("the dep hash spells an uppercase digit", |t| {
        t.replace(
            "blake3:00000000000000000000000000000000",
            "blake3:0000000000000000000000000000000A",
        )
    }),
    ("the artifact version zero-prefixes its major", |t| {
        t.replace("{ ver = \"1.0.0\"", "{ ver = \"01.0.0\"")
    }),
    ("an unknown head key appears", |t| {
        format!("licence = \"mit\"\n{t}")
    }),
    ("the name key duplicates", |t| {
        t.replace(
            "version = \"0.4.0\"\n",
            "version = \"0.4.0\"\nname = \"acme/pipeline\"\n",
        )
    }),
    ("one dep declares both shapes", |t| {
        let mut t = t.to_owned();
        t.push_str("[deps.acme/core]\npath = \"../acme-core\"\n");
        t
    }),
    ("the dep path spells a colon segment", |t| {
        let mut t = t.to_owned();
        t.push_str("[deps.acme/extra]\npath = \"C:/shared/lib\"\n");
        t
    }),
];

/// The known-malformed row classes, each a transform of [`VALID_ROWS`]
/// that `parse_rows` must refuse.
const ROW_MUTATIONS: &[Mutation] = &[
    ("the row version spells non-canonically", |t| {
        t.replace("0.1.0 blake3:", "1.0 blake3:")
    }),
    ("the last row carries no trailing newline", |t| {
        t.strip_suffix('\n')
            .map_or_else(|| t.to_owned(), str::to_owned)
    }),
    ("the rows descend by version", |t| {
        let mut lines: Vec<&str> = t.split_inclusive('\n').collect();
        lines.reverse();
        lines.concat()
    }),
    ("the hash spells an uppercase digit", |t| {
        t.replace(
            "blake3:00000000000000000000000000000000",
            "blake3:0000000000000000000000000000000A",
        )
    }),
    ("the row separator is a tab", |t| t.replacen(' ', "\t", 1)),
    ("the hash loses a hex digit", |t| {
        t.replace(
            "blake3:00000000000000000000000000000000",
            "blake3:0000000000000000000000000000000",
        )
    }),
];

/// One process-unique scratch root for the row face's registry.
fn scratch_root() -> PathBuf {
    static SERIAL: AtomicU32 = AtomicU32::new(0);
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("ds-pkg-fuzz-{}-{serial}", std::process::id()))
}

/// Drives both faces over one input. Panics name the face and the exact
/// mutation, so a crash minimizes itself.
pub fn exercise(data: &[u8]) -> PkgDrawn {
    let mut drawn = PkgDrawn::default();
    let noise = String::from_utf8_lossy(data).into_owned();
    let mut files = Files::new();
    let file = files.add_source("fuzz.pkg", &noise);

    // the valid text is the control: it parses, and its model is the
    // fixed point of its own canonical serialization
    let control = Manifest::parse(VALID_MANIFEST, file)
        .unwrap_or_else(|diags| panic!("the valid manifest parses: {:?}", diags[0].message));
    let control_back =
        Manifest::parse(&control.to_text(), file).expect("the canonical serialization re-parses");
    assert_eq!(
        control_back, control,
        "the canonical serialization is a fixed point"
    );

    // arbitrary bytes: the manifest parser never panics, and an accepted
    // manifest re-parses its canonical serialization to an equal model
    if let Ok(model) = Manifest::parse(&noise, file) {
        drawn.manifest_accepted += 1;
        let canonical = model.to_text();
        let reparsed =
            Manifest::parse(&canonical, file).expect("the canonical serialization re-parses");
        assert_eq!(
            reparsed, model,
            "the canonical serialization is a fixed point\n--- canonical:\n{canonical}"
        );
        drawn.manifest_identities += 1;
        // the bundle face: the accepted manifest beside one member is
        // the saved twin's bytes, its identity is that framing's hash,
        // and the decoder answers the model back byte for byte
        let package = Package::new(&model, [("fuzz.ds".to_owned(), noise.as_bytes().to_vec())])
            .unwrap_or_else(|error| panic!("an accepted manifest frames a bundle: {error}"));
        let bytes = package
            .to_bytes()
            .unwrap_or_else(|error| panic!("the framed bundle answers: {error}"));
        assert_eq!(
            Package::from_bytes(&bytes).expect("the framed bytes decode"),
            package,
            "the framed bytes decode to the model they framed"
        );
        assert_eq!(
            Package::from_bytes(&bytes)
                .expect("the framed bytes decode")
                .to_bytes()
                .expect("a decoded bundle re-frames"),
            bytes,
            "the framing is a fixed point"
        );
        assert_eq!(
            package.content_hash().expect("the fixture hashes"),
            bundle_content_hash(&bytes),
            "the content identity is the framed bytes' hash"
        );
        drawn.bundles_framed += 1;
    }

    // a model carrying no reserved member frames nothing: the bytes it
    // would emit are the bytes a load refuses, so no store may land them
    assert_eq!(
        Package::default().to_bytes(),
        Err(BundleError::MissingManifest),
        "a bundle without its reserved member frames nothing"
    );

    // the grammar's own malformed classes refuse, never accept
    for (name, transform) in MANIFEST_MUTATIONS {
        let text = transform(VALID_MANIFEST);
        let Ok(_) = Manifest::parse(&text, file) else {
            continue;
        };
        panic!("{name}: the mutated manifest must refuse\n--- text:\n{text}");
    }

    // the row face: one scratch registry, one row file rewritten per class
    let root = scratch_root();
    std::fs::create_dir_all(&root).expect("the scratch root creates");
    let registry = Registry::open(&root);
    let row_path = registry
        .row_path("acme/pipeline")
        .expect("the fuzz name is grammar-valid");
    std::fs::create_dir_all(row_path.parent().expect("the row path has a parent"))
        .expect("the scratch index creates");
    let version = demand();

    // a noise row file answers the taxonomy, never a found bundle (the
    // bundle segment stays empty, so a found answer means a malformed
    // row parsed)
    std::fs::write(&row_path, noise.as_bytes()).expect("the scratch row writes");
    let remote = registry.fetch("acme/pipeline", &version);
    assert!(
        !matches!(remote, Remote::Found(_)),
        "noise rows never serve a bundle, got {remote:?}"
    );
    drawn.rows_structured += 1;

    // the known-malformed row classes refuse at fetch
    for (name, transform) in ROW_MUTATIONS {
        let text = transform(VALID_ROWS);
        std::fs::write(&row_path, text.as_bytes()).expect("the scratch row writes");
        match registry.fetch("acme/pipeline", &version) {
            Remote::Refused(_) => drawn.rows_refused += 1,
            remote => panic!("{name}: the mutated row file must refuse, got {remote:?}"),
        }
    }

    // the valid listing answers the taxonomy too: the rows parse, the
    // bundle segment is absent, so the refusal names the bundle
    std::fs::write(&row_path, VALID_ROWS).expect("the scratch row writes");
    let remote = registry.fetch("acme/pipeline", &version);
    assert!(
        !matches!(remote, Remote::Found(_)),
        "an absent bundle never serves, got {remote:?}"
    );
    drawn.rows_structured += 1;

    let _ = std::fs::remove_dir_all(&root);
    drawn
}
