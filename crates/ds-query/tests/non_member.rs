//! The membership door of the file-grain and definition-grain fact queries:
//! a registered display file is no package member, so its scope frames and
//! per-definition facts refuse instead of answering an empty value. A
//! registered member file keeps answering, and an unregistered file keeps
//! its own refusal.

use ds_diag::FileId;
use ds_query::{
    BlockId, BlockIndex, Db, DefId, Grain, LinearityCheck, QueryError, ScopeIndex, TypeOf,
};

const MEMBER: &str = concat!(
    "tag int\n",
    "##\n",
    "fn add(n: int) -> int {\n",
    "  const m = n\n",
    "  m\n",
    "}\n",
    "##\n",
    "const top = 1\n",
);

/// A linked member's source: the editor's import surface carries its spans
/// but the package-grain passes never walk it.
const DISPLAY: &str = "pub fn linked(n: int) -> int {\n  n\n}\n";

/// The placeholder `DefId` packing of one block (see `DefId::from_block`).
fn def(file: FileId, block: u32) -> DefId {
    DefId::from_block(BlockId { file, index: block })
        .expect("fixture files stay under the packing bounds")
}

#[test]
fn a_display_file_refuses_the_fact_queries() {
    let mut db = Db::new();
    let _member = db.add_file("m.ds", MEMBER);
    let display = db.display_file("linked.ds", DISPLAY);

    // The display file is registered and parses: the engine holds its
    // blocks, so the refusal is about membership, not about the parse.
    assert_eq!(db.get::<BlockIndex>(display).unwrap().blocks.len(), 1);

    assert_eq!(
        db.get::<ScopeIndex>(display).unwrap_err(),
        QueryError::NonMember {
            file: display,
            grain: Grain::File,
        }
    );
    let linked = def(display, 0);
    assert_eq!(
        db.get::<TypeOf>(linked).unwrap_err(),
        QueryError::NonMember {
            file: display,
            grain: Grain::Definition,
        }
    );
    assert_eq!(
        db.get::<LinearityCheck>(linked).unwrap_err(),
        QueryError::NonMember {
            file: display,
            grain: Grain::Definition,
        }
    );
}

#[test]
fn a_member_file_keeps_answering() {
    let mut db = Db::new();
    let file = db.add_file("m.ds", MEMBER);

    let frames = db.get::<ScopeIndex>(file).unwrap();
    assert!(
        frames.frames.len() >= 2,
        "the parameter and block scopes frame: {:?}",
        frames.frames
    );

    let typed = db.get::<TypeOf>(def(file, 1)).unwrap();
    assert_eq!(typed.types.len(), 1);
    assert_eq!(typed.types[0].0, "add");
    assert_eq!(typed.types[0].1, "fn(int) -> int");

    // The type declaration's block tracks no affine fact.
    let linear = db.get::<LinearityCheck>(def(file, 0)).unwrap();
    assert!(linear.diags.is_empty());
    assert!(linear.moves.is_empty());
    assert!(linear.last_uses.is_empty());
}

#[test]
fn an_unregistered_file_keeps_its_refusal() {
    let mut db = Db::new();
    let _member = db.add_file("m.ds", MEMBER);
    let missing = FileId::new(9);

    assert_eq!(
        db.get::<ScopeIndex>(missing).unwrap_err(),
        QueryError::UnknownFile(missing)
    );
    assert_eq!(
        db.get::<TypeOf>(def(missing, 0)).unwrap_err(),
        QueryError::UnknownFile(missing)
    );
    assert_eq!(
        db.get::<LinearityCheck>(def(missing, 0)).unwrap_err(),
        QueryError::UnknownFile(missing)
    );
}
