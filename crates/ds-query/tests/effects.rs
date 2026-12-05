//! The effects-of query: the ds-check compute registered by
//! [`Db::new`] over the real parse — memoization, package-grain
//! invalidation, graceful degradation on broken files, the out-of-range
//! id error, and the declared-rows table the database carries.

use ds_check::{DeclaredRows, EffectRow};
use ds_query::{
    BlockIndex, Db, DefId, DefIndex, Effect, EffectsOf, PackageEffects, PackageId, QueryError,
    QueryKey,
};

#[test]
fn rows_compute_over_registered_files() {
    let mut db = Db::new();
    let a = db.add_file("a.ds", "fn f(x: int) -> int { x }\n");
    db.add_file("b.ds", "fn g(x: int) -> int { f(x) + 1 }\n");
    let _ = a;

    // DefIndex values are package indices: declaration order across the files.
    let f_row = db.get::<EffectsOf>(DefIndex::new(0)).expect("f's row");
    assert!(f_row.is_pure());
    let g_row = db.get::<EffectsOf>(DefIndex::new(1)).expect("g's row");
    assert!(g_row.contains(Effect::Trap));

    // memoized across repeat reads.
    let key = QueryKey::EffectsOf(DefIndex::new(0));
    assert_eq!(db.compute_count(&key), 1);
    let _ = db.get::<EffectsOf>(DefIndex::new(0)).unwrap();
    assert_eq!(db.compute_count(&key), 1);
}

#[test]
fn edits_recompute_the_row() {
    let mut db = Db::new();
    let a = db.add_file("a.ds", "fn f(x: int) -> int { x }\n");
    db.add_file("b.ds", "fn g(x: int) -> int { f(x) }\n");
    assert!(db.get::<EffectsOf>(DefIndex::new(1)).unwrap().is_pure());

    // package grain: an edit of the first file re-derives the second
    // file's definition's row through the callee edge.
    db.set_file_content(a, "fn f(x: int) -> int { x + 1 }\n")
        .unwrap();
    let row = db.get::<EffectsOf>(DefIndex::new(1)).unwrap();
    assert!(row.contains(Effect::Trap));
    assert_eq!(db.compute_count(&QueryKey::EffectsOf(DefIndex::new(1))), 2);
}

#[test]
fn propagation_contributes_error_through_the_query() {
    let mut db = Db::new();
    db.add_file(
        "a.ds",
        concat!(
            "extern fn read (x: int) -> int | io_err\n",
            "fn f(x: int) -> int { read(x)? }\n",
        ),
    );
    let row = db.get::<EffectsOf>(DefIndex::new(1)).expect("f's row");
    assert!(row.contains(Effect::Error));
    assert_eq!(row.render(), "error");
}

/// The database's declared-row table is a lower bound on the computed
/// row: a world-touching ambient name carries its row into every caller.
#[test]
fn declared_rows_flow_through_the_database() {
    let rows = DeclaredRows::new().with(
        "read",
        EffectRow::of(Effect::World) | EffectRow::of(Effect::Error),
    );
    let mut db = Db::with_declared_rows(rows);
    db.add_file(
        "a.ds",
        concat!(
            "extern fn read (x: int) -> int\n",
            "fn g(x: int) -> int { read(x) }\n",
        ),
    );
    let row = db.get::<EffectsOf>(DefIndex::new(1)).expect("g's row");
    assert_eq!(row.render(), "error | world");

    // The default database declares nothing: every ambient name is pure.
    let mut plain = Db::new();
    plain.add_file(
        "a.ds",
        concat!(
            "extern fn read (x: int) -> int\n",
            "fn g(x: int) -> int { read(x) }\n",
        ),
    );
    assert!(plain.get::<EffectsOf>(DefIndex::new(1)).unwrap().is_pure());
}

#[test]
fn unknown_definition_ids_error() {
    let mut db = Db::new();
    db.add_file("a.ds", "fn f(x: int) -> int { x }\n");
    assert_eq!(
        db.get::<EffectsOf>(DefIndex::new(9)),
        Err(QueryError::NoEffectRow(DefIndex::new(9)))
    );
}

#[test]
fn type_level_definitions_carry_no_row() {
    let mut db = Db::new();
    db.add_file("a.ds", "tag io_err\nfn g(x: int) -> int { x + 1 }\n");
    assert_eq!(
        db.get::<EffectsOf>(DefIndex::new(0)),
        Err(QueryError::NoEffectRow(DefIndex::new(0)))
    );
    assert!(
        db.get::<EffectsOf>(DefIndex::new(1))
            .unwrap()
            .contains(Effect::Trap)
    );
}

#[test]
fn broken_files_degrade_to_the_rest() {
    let mut db = Db::new();
    db.add_file("broken.ds", "fn f(x: int) -> {\n");
    db.add_file("good.ds", "fn g(x: int) -> int { x + 1 }\n");

    // the broken file's parse carries no tree: it contributes no
    // definitions, and the good file's definition takes index 0.
    let row = db.get::<EffectsOf>(DefIndex::new(0)).expect("g's row");
    assert!(row.contains(Effect::Trap));
}

/// The two definition grains name different numbers: the block loop's second
/// block packs to 1, which is the second file's `g` at the package grain. A
/// single key type served `g`'s row for a block that names no definition, so
/// the row query accepts the package index alone.
#[test]
fn a_blocks_packing_is_not_a_package_index() {
    let mut db = Db::new();
    let a = db.add_file("a.ds", "fn f(x: int) -> int { x }\n##\n// tail\n");
    db.add_file("b.ds", "fn g(x: int) -> int { x + 1 }\n");

    let index = db.get::<BlockIndex>(a).unwrap();
    assert_eq!(index.blocks.len(), 2, "the comment block indexes");
    let block = DefId::from_block(index.blocks[1].id).expect("block 1 fits the packing");
    assert_eq!(block.as_u64(), 1);

    let g = db
        .get::<EffectsOf>(DefIndex::new(
            u32::try_from(block.as_u64()).expect("the packing reads as a package index here"),
        ))
        .expect("g's row");
    assert!(g.contains(Effect::Trap));
}

/// The package-effects renewal identity is the pass's whole product, not
/// the def rows alone: two fresh computes over one source answer equal
/// (distinct arcs, so the compare really walks definitions, the DefId
/// index, and the expression rows), and sources whose product differs
/// refuse — the identity a dependent's renewal compare reads.
#[test]
fn the_package_effects_identity_covers_the_whole_product() {
    let source = "fn g(x: int) -> int { x + 1 }\n";
    let mut left = Db::new();
    left.add_file("a.ds", source);
    let mut right = Db::new();
    right.add_file("a.ds", source);
    let left = left.get::<PackageEffects>(PackageId::new(0)).unwrap();
    let right = right.get::<PackageEffects>(PackageId::new(0)).unwrap();
    assert!(
        !std::sync::Arc::ptr_eq(&left.effects, &right.effects),
        "separate computes, distinct arcs"
    );
    assert_eq!(left, right);

    let mut trapless = Db::new();
    trapless.add_file("a.ds", "fn g(x: int) -> int { x }\n");
    let trapless = trapless.get::<PackageEffects>(PackageId::new(0)).unwrap();
    assert_ne!(left, trapless, "a moved def row refuses");
}
