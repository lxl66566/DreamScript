//! The package-grain memos: one whole-package pass serves every
//! definition, so the per-definition queries are slices of it rather than
//! whole-package passes of their own.

use std::sync::Arc;

use ds_diag::FileId;
use ds_query::{
    Analyzed, BlockId, BlockIndex, CheckedPackage, Db, DefId, DefIndex, EffectsOf, Expanded,
    LinearityCheck, PackageEffects, PackageId, PackageLinearity, PlatformCheck, PooledCheck,
    QueryError, QueryKey, Resolve, TypeOf,
};

/// A file with declarations and one consuming definition: the affine pass
/// and the bidirectional check both have facts here.
const A: &str = concat!(
    "trait Copyable { }\n",
    "struct handle: ~Copyable {\n  fd: int\n}\n",
    "extern fn open_handle (p: string) -> handle\n",
    "extern fn take_handle (move h: handle) -> int\n",
    "##\n",
    "fn good(p: string) -> int {\n  const h = open_handle(p)\n  take_handle(h)\n}\n",
);

/// A second file: a call into the first file's definition plus a binding,
/// so the package-grain values carry facts from both files.
const B: &str = concat!(
    "fn caller(p: string) -> int {\n  good(p)\n}\n",
    "##\n",
    "const answer = 42\n",
);

/// The placeholder `DefId` packing of one block (see `DefId::from_block`).
fn def(file: u32, block: u32) -> DefId {
    DefId::from_block(BlockId {
        file: FileId::new(file),
        index: block,
    })
    .expect("fixture files stay under the packing bounds")
}

fn package() -> QueryKey {
    QueryKey::CheckedPackage(PackageId::new(0))
}

fn effects() -> QueryKey {
    QueryKey::PackageEffects(PackageId::new(0))
}

fn linearity() -> QueryKey {
    QueryKey::PackageLinearity(PackageId::new(0))
}

/// Reads every per-definition query over the whole package.
fn read_every_definition(db: &mut Db, blocks: &[(FileId, u32)], def_count: usize) {
    for &(file, block) in blocks {
        let id = def(file.as_u32(), block);
        let _ = db.get::<TypeOf>(id).unwrap();
        let _ = db.get::<LinearityCheck>(id).unwrap();
    }
    for raw in 0..def_count {
        let raw = u32::try_from(raw).expect("def count fits u32");
        match db.get::<EffectsOf>(DefIndex::new(raw)) {
            Ok(_) | Err(QueryError::NoEffectRow(_)) => {},
            Err(err) => panic!("effect row of definition {raw}: {err}"),
        }
    }
    let _ = db.get::<PlatformCheck>(PackageId::new(0)).unwrap();
}

#[test]
fn one_package_pass_serves_every_definition() {
    let mut db = Db::new();
    let a = db.add_file("a.ds", A);
    let b = db.add_file("b.ds", B);
    let index_a = db.get::<BlockIndex>(a).unwrap();
    let index_b = db.get::<BlockIndex>(b).unwrap();
    let blocks: Vec<(FileId, u32)> = index_a
        .blocks
        .iter()
        .chain(index_b.blocks.iter())
        .map(|info| (info.id.file, info.id.index))
        .collect();

    let checked = db.get::<CheckedPackage>(PackageId::new(0)).unwrap();
    let def_count = checked.package.len();
    read_every_definition(&mut db, &blocks, def_count);

    // One pass per package, however many definitions or files it holds.
    assert_eq!(db.compute_count(&package()), 1);
    assert_eq!(db.compute_count(&effects()), 1);
    assert_eq!(db.compute_count(&linearity()), 1);
    assert_eq!(db.compute_count(&QueryKey::Resolve(PackageId::new(0))), 1);
    for &(file, block) in &blocks {
        let id = def(file.as_u32(), block);
        assert_eq!(db.compute_count(&QueryKey::TypeOf(id)), 1);
        assert_eq!(db.compute_count(&QueryKey::LinearityCheck(id)), 1);
    }

    // The slices answer the package's own facts: file a's block 1 consumes
    // its handle once, and the package value carries one row per
    // value-producing definition (the two externs and `good` in a, the
    // call and the binding in b).
    assert_eq!(db.get::<LinearityCheck>(def(0, 1)).unwrap().moves.len(), 1);
    assert_eq!(
        db.get::<PackageEffects>(PackageId::new(0))
            .unwrap()
            .effects
            .defs()
            .len(),
        5,
    );
}

#[test]
fn an_edit_elsewhere_re_derives_the_pass_and_renews_a_slice() {
    // The grain story the crate docs state: the checker passes read the
    // package expansion, so one edit anywhere re-derives them, and a
    // definition's slice renews off the re-derived-but-equal pass value
    // instead of recomputing.
    let mut db = Db::new();
    let a = db.add_file("a.ds", A);
    let b = db.add_file("b.ds", B);
    let _ = db.get::<BlockIndex>(a).unwrap();
    let before = db.get::<TypeOf>(def(0, 1)).unwrap();
    db.set_file_content(b, &B.replace("const answer = 42", "const answer = 43"))
        .unwrap();
    let after = db.get::<TypeOf>(def(0, 1)).unwrap();
    assert_eq!(db.compute_count(&package()), 2, "the pass re-derives");
    assert_eq!(
        db.compute_count(&QueryKey::TypeOf(def(0, 1))),
        1,
        "the slice renews instead of recomputing"
    );
    assert_eq!(before.types, after.types);
    assert_eq!(before.diags, after.diags);
}

#[test]
fn memo_hits_share_their_payloads() {
    // A slice value carries arcs, so answering a read from the memo clones
    // pointers instead of the facts: the second read observes the same
    // allocations.
    let mut db = Db::new();
    let a = db.add_file("a.ds", A);
    let _ = db.add_file("b.ds", B);
    let _ = db.get::<BlockIndex>(a).unwrap();

    let first = db.get::<TypeOf>(def(0, 1)).unwrap();
    let second = db.get::<TypeOf>(def(0, 1)).unwrap();
    assert!(Arc::ptr_eq(&first.diags, &second.diags));
    assert!(Arc::ptr_eq(&first.types, &second.types));

    let first = db.get::<LinearityCheck>(def(0, 1)).unwrap();
    let second = db.get::<LinearityCheck>(def(0, 1)).unwrap();
    assert!(Arc::ptr_eq(&first.diags, &second.diags));
    assert!(Arc::ptr_eq(&first.moves, &second.moves));
    assert!(Arc::ptr_eq(&first.drops, &second.drops));
    assert!(Arc::ptr_eq(&first.last_uses, &second.last_uses));

    let first = db.get::<CheckedPackage>(PackageId::new(0)).unwrap();
    let second = db.get::<CheckedPackage>(PackageId::new(0)).unwrap();
    assert!(Arc::ptr_eq(&first.package, &second.package));
    assert!(Arc::ptr_eq(&first.diags, &second.diags));
    assert!(Arc::ptr_eq(&first.type_names, &second.type_names));

    let first = db.get::<BlockIndex>(a).unwrap();
    let second = db.get::<BlockIndex>(a).unwrap();
    assert!(Arc::ptr_eq(&first.blocks, &second.blocks));
}

#[test]
fn an_edit_recomputes_each_package_pass_once() {
    let mut db = Db::new();
    let a = db.add_file("a.ds", A);
    let b = db.add_file("b.ds", B);
    let index_a = db.get::<BlockIndex>(a).unwrap();
    let index_b = db.get::<BlockIndex>(b).unwrap();
    let blocks: Vec<(FileId, u32)> = index_a
        .blocks
        .iter()
        .chain(index_b.blocks.iter())
        .map(|info| (info.id.file, info.id.index))
        .collect();
    let def_count = db
        .get::<CheckedPackage>(PackageId::new(0))
        .unwrap()
        .package
        .len();
    read_every_definition(&mut db, &blocks, def_count);

    // Break file a's consuming body: the package's diagnostics, rows, and
    // affine facts all move, so each of the three passes runs a second
    // time — once, not once per definition.
    db.set_file_content(a, &A.replace("take_handle(h)\n}", "take_handle(h)\n  h\n}"))
        .unwrap();
    read_every_definition(&mut db, &blocks, def_count);

    assert_eq!(db.compute_count(&package()), 2);
    assert_eq!(db.compute_count(&effects()), 2);
    // The affine pass re-derives once for the whole package, like the
    // other two: its grain is the expansion, not the edited file.
    assert_eq!(db.compute_count(&linearity()), 2);
    // The resolve value re-derives (the edited block is one of its parse
    // dependencies) and renews: the edited block declares the same
    // definition it did before, so nothing above it moves.
    assert_eq!(db.compute_count(&QueryKey::Resolve(PackageId::new(0))), 2);
}

/// One package holds every registered file, so a package-grain key naming
/// another id must refuse: answering it would serve this package's value
/// under the caller's key, and the value itself never says which package
/// it came from.
#[test]
fn a_package_id_the_engine_does_not_hold_refuses() {
    let mut db = Db::new();
    let a = db.add_file("a.ds", A);
    let _ = db.add_file("b.ds", B);
    let _ = db.get::<BlockIndex>(a).unwrap();
    let _ = db.get::<Expanded>(PackageId::new(0)).unwrap();
    let _ = db.get::<Resolve>(PackageId::new(0)).unwrap();
    let _ = db.get::<CheckedPackage>(PackageId::new(0)).unwrap();
    let _ = db.get::<Analyzed>(PackageId::new(0)).unwrap();
    let _ = db.get::<PackageLinearity>(PackageId::new(0)).unwrap();
    let _ = db.get::<PackageEffects>(PackageId::new(0)).unwrap();
    let _ = db.get::<PlatformCheck>(PackageId::new(0)).unwrap();
    let _ = db.get::<PooledCheck>(PackageId::new(0)).unwrap();

    let ghost = PackageId::new(1);
    assert_eq!(
        db.get::<Expanded>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
    assert_eq!(
        db.get::<Resolve>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
    assert_eq!(
        db.get::<CheckedPackage>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
    assert_eq!(
        db.get::<Analyzed>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
    assert_eq!(
        db.get::<PackageLinearity>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
    assert_eq!(
        db.get::<PackageEffects>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
    assert_eq!(
        db.get::<PlatformCheck>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
    assert_eq!(
        db.get::<PooledCheck>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );

    // Errors are not memoized, and a refusal pays no pass: the held
    // package's memos stand at their first compute however often a wrong
    // grain asks.
    assert_eq!(
        db.get::<Resolve>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
    for key in [
        QueryKey::Expanded(PackageId::new(0)),
        QueryKey::Resolve(PackageId::new(0)),
        QueryKey::CheckedPackage(PackageId::new(0)),
        QueryKey::Analyzed(PackageId::new(0)),
        QueryKey::PackageLinearity(PackageId::new(0)),
        QueryKey::PackageEffects(PackageId::new(0)),
        QueryKey::PlatformCheck(PackageId::new(0)),
        QueryKey::PooledCheck(PackageId::new(0)),
    ] {
        assert_eq!(db.compute_count(&key), 1, "{key:?}");
    }

    // The per-definition slices carry no package id, so they keep
    // answering over the one package.
    assert!(db.get::<TypeOf>(def(0, 1)).is_ok());
    assert!(db.get::<Resolve>(PackageId::new(0)).is_ok());
}

/// A host serving several packages keeps the namespaces apart: the same
/// name declared in each package's own member is no duplicate inside
/// either id, a use in one package never resolves into another's
/// member, a member join seats the file in the joining package's set,
/// and an id no registration minted still refuses.
#[test]
fn two_minted_packages_answer_their_own_tables() {
    let mut db = Db::new();
    let _a = db.add_file_in(
        PackageId::new(1),
        "a.ds",
        "const probe = 1\nconst missing = solo()\n",
    );
    let _b = db.add_file_in(
        PackageId::new(2),
        "b.ds",
        "const probe = 2\nconst solo = 3\n",
    );
    let ra = db.get::<Resolve>(PackageId::new(1)).unwrap();
    let rb = db.get::<Resolve>(PackageId::new(2)).unwrap();
    // Each id walks its own member set: the same-named `probe` pair is
    // no duplicate inside either package, and a's use of b's `solo` is
    // an unknown name there — the member never leaks across the ids.
    assert!(
        ra.diags.iter().any(|diag| diag.message.contains("solo")),
        "{:?}",
        ra.diags
    );
    assert!(
        ra.diags.iter().all(|diag| !diag.message.contains("probe")),
        "{:?}",
        ra.diags
    );
    assert!(rb.diags.is_empty(), "{:?}", rb.diags);
    // The per-package check family answers per id beside the resolve.
    assert!(db.get::<Analyzed>(PackageId::new(1)).is_ok());
    assert!(db.get::<Analyzed>(PackageId::new(2)).is_ok());
    // A member join seats the file in the joining package's set, so the
    // joined namespace grows by the joined member's declarations while
    // the home package stays as it was.
    let c = db.add_file_in(PackageId::new(1), "c.ds", "const only_c = 4\n");
    db.add_member_in(PackageId::new(2), c);
    assert_eq!(rb.package.len(), 2, "the join invalidates the held value");
    let joined = db.get::<Resolve>(PackageId::new(2)).unwrap();
    assert_eq!(
        joined.package.len(),
        3,
        "b's two declarations plus c's joined one"
    );
    assert!(
        joined.diags.is_empty(),
        "the joined member's name is no duplicate: {:?}",
        joined.diags
    );
    // An id no registration ever minted still refuses.
    let ghost = PackageId::new(3);
    assert_eq!(
        db.get::<Resolve>(ghost).unwrap_err(),
        QueryError::UnknownPackage(ghost)
    );
}
