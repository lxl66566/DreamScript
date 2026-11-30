//! The expansion's renewal identity drives the package family's memo
//! discipline: a parse move whose trees recomputed identically renews
//! the expansion, and every package-grain reader stands on its memo;
//! a parse move that minted a different tree renews changed and the
//! family re-derives once.

use ds_diag::FileId;
use ds_query::{
    Analyzed, BlockId, BlockIndex, CheckedPackage, Db, DefId, LinearityCheck, PackageId,
    PackageLinearity, ParseFile, QueryKey, Resolve,
};

/// One tiny package: a constant beside a comment.
const SOURCE: &str = "const first = 1\n// alpha\n";

/// The same package with the comment's bytes moved inside its own span:
/// same length, so every span holds, and comments carry no text into
/// the tree — the recompute mints the identical tree.
const COMMENT_SIBLING: &str = "const first = 1\n// bravo\n";

/// The same package with the constant's literal moved: same length, so
/// every span holds, but the literal's text rides the tree — the
/// recompute mints a different tree.
const VALUE_SIBLING: &str = "const first = 2\n// alpha\n";

fn expanded_key() -> QueryKey {
    QueryKey::Expanded(PackageId::new(0))
}

fn resolve_key() -> QueryKey {
    QueryKey::Resolve(PackageId::new(0))
}

fn checked_key() -> QueryKey {
    QueryKey::CheckedPackage(PackageId::new(0))
}

fn linear_key() -> QueryKey {
    QueryKey::PackageLinearity(PackageId::new(0))
}

fn analyzed_key() -> QueryKey {
    QueryKey::Analyzed(PackageId::new(0))
}

/// Drives the whole package family once, the editor's diagnostics round.
fn drive(db: &mut Db) {
    let _ = db.get::<Resolve>(PackageId::new(0)).unwrap();
    let _ = db.get::<CheckedPackage>(PackageId::new(0)).unwrap();
    let _ = db.get::<PackageLinearity>(PackageId::new(0)).unwrap();
    let _ = db.get::<Analyzed>(PackageId::new(0)).unwrap();
}

#[test]
fn a_comment_text_edit_renews_the_package_family_without_a_recompute() {
    let mut db = Db::new();
    let file = db.add_file("pkg.ds", SOURCE);
    drive(&mut db);
    assert_eq!(db.compute_count(&expanded_key()), 1);

    db.set_file_content(file, COMMENT_SIBLING).unwrap();

    // the parse value moved (its text did): one recompute there
    let parsed = db.get::<ParseFile>(file).unwrap();
    assert_eq!(&*parsed.source, COMMENT_SIBLING);

    // the expansion recomputed into the identical tree and renewed; the
    // resolve, check, and analyzed memos verify against the unmoved
    // change-revisions and answer without recomputing
    drive(&mut db);
    assert_eq!(
        db.compute_count(&expanded_key()),
        2,
        "the expansion recomputed once behind the renewal"
    );
    assert_eq!(
        db.compute_count(&resolve_key()),
        1,
        "the resolve memo renewed without a recompute"
    );
    assert_eq!(
        db.compute_count(&checked_key()),
        1,
        "the checked package memo renewed without a recompute"
    );
    assert_eq!(
        db.compute_count(&analyzed_key()),
        1,
        "the analyzed memo renewed without a recompute"
    );

    // the linearity pass re-derives by design (its ambient-shape probe
    // reads the file content, so the edit moved one of its recorded
    // inputs) and renews through its own fact lists; the renewal is
    // observable downstream, where the definition's slice memo verifies
    // against the unmoved change-revision and answers without a recompute
    let def = DefId::from_block(BlockId {
        file: FileId::new(0),
        index: 0,
    })
    .expect("the fixture's files stay under the packing bounds");
    let _ = db.get::<LinearityCheck>(def).unwrap();
    assert_eq!(db.compute_count(&linear_key()), 2);
    let slice_key = QueryKey::LinearityCheck(def);
    let _ = db.get::<LinearityCheck>(def).unwrap();
    assert_eq!(
        db.compute_count(&slice_key),
        1,
        "the renewed linearity value kept the slice memo standing"
    );

    // the file's own block index renewed on the parse move alone: its
    // spans held, so the memo renews without a recompute
    let index_key = QueryKey::BlockIndex(file);
    let blocks = db.get::<BlockIndex>(file).unwrap();
    assert_eq!(blocks.blocks.len(), 1);
    assert_eq!(
        db.compute_count(&index_key),
        1,
        "the identical block spans kept the index memo standing"
    );
}

#[test]
fn a_value_edit_moves_the_expansion_and_its_readers_recompute_once() {
    let mut db = Db::new();
    let file = db.add_file("pkg.ds", SOURCE);
    drive(&mut db);
    assert_eq!(db.compute_count(&resolve_key()), 1);

    db.set_file_content(file, VALUE_SIBLING).unwrap();

    // the literal's text rides the tree: the expansion renews changed
    // and the whole family re-derives, one recompute each
    drive(&mut db);
    assert_eq!(db.compute_count(&expanded_key()), 2);
    assert_eq!(
        db.compute_count(&resolve_key()),
        2,
        "the moved tree recomputed the resolution"
    );
    assert_eq!(db.compute_count(&checked_key()), 2);
    assert_eq!(db.compute_count(&linear_key()), 2);
    assert_eq!(db.compute_count(&analyzed_key()), 2);

    // and the recomputed value is live: the constant's declared row
    // carries the edited initializer's shape through resolve's package
    let resolved = db.get::<Resolve>(PackageId::new(0)).unwrap();
    assert!(resolved.diags.is_empty(), "{:?}", resolved.diags);
}
