//! Regenerates the precompiled ambient AST artifacts: parses each
//! shipped composition, runs the ds-check derive expansion over the tree,
//! and writes `src/ambient.ast` and `src/ambient_session.ast` — the
//! 16-byte source-hash header followed by the postcard-encoded expanded
//! tree each `ambient_blob` cell embeds. Both artifacts are written by
//! one run, so the pair never straddles a source edit. Expansion at
//! artifact build time is what lets the run path move the served tree
//! through the expansion pass untouched. Run it after any change to an
//! ambient member, the grammar, the AST shape, or the derive expansion;
//! the drift gates fail until this runs, and the ambient's own derives
//! must expand clean for the artifacts to write.

use ds_diag::Files;
use ds_mod::Hash128;
use ds_stdlib::{AMBIENT_FILE, AmbientShape};

fn main() {
    write(AmbientShape::Merged, "src/ambient.ast");
    write(AmbientShape::Session, "src/ambient_session.ast");
}

/// Writes one shape's artifact under `src`.
fn write(shape: AmbientShape, name: &str) {
    let mut files = Files::new();
    let file = files.add_source(AMBIENT_FILE, shape.source());
    let ast = ds_parse::parse(&files, file).expect("the ambient parses");
    let (expanded, diags) = ds_meta::expand_derives(&[&ast]);
    assert!(
        diags.is_empty(),
        "the ambient's derives refuse to expand: {diags:?}"
    );
    let mut bytes = Hash128::compute(shape.source().as_bytes())
        .as_bytes()
        .to_vec();
    bytes.extend(postcard::to_allocvec(expanded[0].as_ref()).expect("the expanded AST serializes"));
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
    std::fs::write(&out, &bytes).expect("writing the ambient AST artifact");
    println!("wrote {} bytes to {}", bytes.len(), out.display());
}
