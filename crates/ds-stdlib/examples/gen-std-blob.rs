//! Regenerates the precompiled `@std` bundle AST artifact: parses the
//! bundle's six members, runs the ds-check derive expansion over the
//! trees, and writes `src/std.ast` — the 16-byte member-identity header
//! followed by the postcard-encoded expanded trees the `std_blob` cell
//! embeds. The header names [`STD_MEMBER_IDENTITY`], the same constant
//! the dep row records, so a bundle member edit re-keys the artifact
//! with it. Run it after any change to a bundle member, the grammar,
//! the AST shape, or the derive expansion; the drift gates fail until
//! this runs, and the bundle's own derives must expand clean for the
//! artifact to write. The regeneration order puts this beside
//! `gen-ambient` and ahead of the dsmod generators, whose build
//! identity folds the bytes this writes.

use std::sync::Arc;

use ds_stdlib::{STD_MEMBER_IDENTITY, std_member_texts};

fn main() {
    let members = std_member_texts();
    let mut files = ds_diag::Files::new();
    let mut parsed = Vec::new();
    for (path, text) in &members {
        let id = files.add_source(path.clone(), text);
        parsed.push(ds_parse::parse(&files, id).expect("the bundle member parses"));
    }
    let owned = parsed.into_iter().map(Arc::new).collect::<Vec<_>>();
    let (expanded, diags) = ds_meta::expand_owned(owned, &[]);
    assert!(
        diags.is_empty(),
        "the bundle's derives refuse to expand: {diags:?}"
    );
    let trees = expanded.iter().map(Arc::as_ref).collect::<Vec<_>>();
    let mut bytes = STD_MEMBER_IDENTITY.as_bytes().to_vec();
    bytes.extend(postcard::to_allocvec(&trees).expect("the expanded trees serialize"));
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/std.ast");
    std::fs::write(&out, &bytes).expect("writing the bundle AST artifact");
    println!(
        "wrote {} bytes to {} ({} trees)",
        bytes.len(),
        out.display(),
        expanded.len()
    );
}
