//! The artifact's wire shape, pinned whole: one payload carrying a row of
//! every variant the DTOs spell, its framed bytes frozen as a golden, and
//! the encode/decode/encode fixpoint over the same rows.
//!
//! The version byte is the only gate a reshape has: a payload whose shape
//! moved under an unchanged [`PAYLOAD_VERSION`] decodes without a
//! complaint, and postcard reads the shifted bytes into wrong facts — the
//! serve then drifts and falls back to the fresh compute, which no gate
//! reports. The golden makes a reshape loud: the struct literal stops
//! compiling when a field joins or leaves, and this assertion fails when
//! any field's order or width moves. A reshape bumps [`PAYLOAD_VERSION`]
//! and re-pins the golden in the same commit, which re-keys the
//! checked-in `ambient.dsi`/`std.dsi` with it.

use ds_diag::{FileId, Span};
use ds_dsi::{
    AtomEntry, AtomRef, AtomShapeData, CaseData, CaseDeclData, DeclsData, DefData, DefRowData,
    DotResData, EnumCaseData, EnumShapeData, FieldData, FileRecord, FnSigData, GenericParamData,
    InherentBoundData, InstanceRowData, MethodDeclData, MethodOwnerData, MethodRowData, MintData,
    MintEntry, PAYLOAD_VERSION, PackageData, ParamSigData, PrefixDsi, PrefixDsiError, ResData,
    StructShapeData, TraitRef, TypeExprData, UniverseLog, UseData, artifact_bytes, decode_prefix,
    serve_prefix,
};
use ds_mod::Hash128;
use ds_parse::{EnumPayload, ParamMode};

/// The fixture's source identity: the header's first 16 bytes.
const SOURCE: &[u8] = b"payload-shape-pin";

/// The framing ahead of the body: the source hash and the payload digest.
const FRAMING: usize = 32;

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId::new(0), start, end)
}

fn atom(name: u32, id: u32) -> AtomRef {
    AtomRef { name, id }
}

fn trait_ref(name: u32, id: u32) -> TraitRef {
    TraitRef { name, id }
}

/// One payload carrying every DTO and every variant once: the tables the
/// extraction fills when a package declares a trait with a member, a
/// struct, an enum with a case, a linked struct, and solved rows.
fn fixture() -> PrefixDsi {
    PrefixDsi {
        names: vec!["probe".to_owned(), "tells".to_owned()],
        package: PackageData {
            files: vec![FileRecord {
                id: FileId::new(0),
                name: "lib.ds".to_owned(),
            }],
            defs: vec![
                DefData {
                    name: "probe".to_owned(),
                    kind: 0,
                    vis: 2,
                    span: span(0, 5),
                    is_extern: true,
                },
                DefData {
                    name: "tells".to_owned(),
                    kind: 7,
                    vis: 2,
                    span: span(6, 11),
                    is_extern: false,
                },
            ],
            type_names: vec![("tells".to_owned(), 1)],
            value_names: vec![("probe".to_owned(), 0)],
            case_names: vec![("tells".to_owned(), 1)],
            methods: vec![
                MethodDeclData {
                    name: "show".to_owned(),
                    owner: MethodOwnerData::Trait(1),
                    span: span(12, 16),
                    linked: false,
                },
                MethodDeclData {
                    name: "count".to_owned(),
                    owner: MethodOwnerData::Inherent("probe".to_owned()),
                    span: span(17, 22),
                    linked: true,
                },
            ],
            method_index: vec![("show".to_owned(), vec![0]), ("count".to_owned(), vec![1])],
        },
        uses: vec![vec![UseData {
            span: span(23, 28),
            res: ResData::Dot(DotResData::Free {
                func: 0,
                fed_param: 1,
            }),
        }]],
        universe: UniverseLog {
            atoms: vec![
                AtomEntry {
                    name: atom(0, 2),
                    shape: AtomShapeData::Unit,
                },
                AtomEntry {
                    name: atom(1, 3),
                    shape: AtomShapeData::Reserved,
                },
                AtomEntry {
                    name: atom(1, 4),
                    shape: AtomShapeData::Struct(vec![FieldData {
                        name: Some("n".to_owned()),
                        ty: TypeExprData::Atom(atom(0, 2)),
                    }]),
                },
                AtomEntry {
                    name: atom(1, 5),
                    shape: AtomShapeData::Enum(vec![CaseData {
                        name: "quiet".to_owned(),
                        fields: Vec::new(),
                    }]),
                },
            ],
            traits: vec![trait_ref(1, 0)],
            memberships: vec![(trait_ref(1, 0), atom(0, 2))],
            mints: vec![
                MintEntry {
                    id: 6,
                    data: MintData::Var(atom(0, 6)),
                },
                MintEntry {
                    id: 7,
                    data: MintData::Tuple(vec![atom(0, 2), atom(1, 4)]),
                },
                MintEntry {
                    id: 8,
                    data: MintData::Apply {
                        ctor: atom(1, 5),
                        args: vec![7],
                    },
                },
                MintEntry {
                    id: 9,
                    data: MintData::Struct {
                        name: atom(1, 9),
                        fields: vec![FieldData {
                            name: None,
                            ty: TypeExprData::Tuple(vec![TypeExprData::Empty]),
                        }],
                    },
                },
                MintEntry {
                    id: 10,
                    data: MintData::Reserved(atom(1, 10)),
                },
                MintEntry {
                    id: 11,
                    data: MintData::FnSig {
                        params: vec![7],
                        ret: 7,
                    },
                },
            ],
            sets: vec![vec![atom(0, 2)], vec![atom(1, 4), atom(1, 5)]],
            impl_args: vec![(span(29, 34), vec![0, 1])],
            inherent_bounds: vec![(span(35, 40), InherentBoundData {
                head: 1,
                conditions: vec![(trait_ref(1, 0), 0)],
            })],
            var_counter: 12,
        },
        decls: DeclsData {
            atoms: vec![(0, atom(0, 2))],
            defs_of_atoms: vec![(atom(0, 2), 0)],
            structs: vec![(1, StructShapeData {
                params: vec![GenericParamData {
                    name: "t".to_owned(),
                    span: span(41, 42),
                    bound: None,
                }],
                fields: Vec::new(),
                linear: true,
            })],
            enums: vec![(2, EnumShapeData {
                params: Vec::new(),
                cases: vec![EnumCaseData {
                    name: "quiet".to_owned(),
                    span: span(43, 48),
                    payload: EnumPayload::None,
                }],
                linear: false,
            })],
            cases: vec![(2, CaseDeclData {
                enum_def: 1,
                payload: EnumPayload::None,
            })],
            fns: vec![(0, FnSigData {
                generics: vec![GenericParamData {
                    name: "t".to_owned(),
                    span: span(49, 50),
                    bound: None,
                }],
                params: vec![ParamSigData {
                    name: "x".to_owned(),
                    span: span(51, 52),
                    mode: ParamMode::Consume(span(51, 52)),
                    ty: None,
                    default: None,
                }],
                ret: None,
                bind: Some("probe".to_owned()),
            })],
            members: vec![(0, FnSigData {
                generics: Vec::new(),
                params: Vec::new(),
                ret: None,
                bind: None,
            })],
            inherent: vec![(1, FnSigData {
                generics: Vec::new(),
                params: Vec::new(),
                ret: None,
                bind: None,
            })],
            trait_members: vec![(1, vec!["show".to_owned()])],
            trait_member_defaults: vec![(1, Vec::new())],
            trait_generics: vec![(1, vec!["t".to_owned()])],
            instance_impls: vec![(0, span(53, 58))],
            inherent_impls: vec![(1, span(59, 64))],
        },
        instances: vec![InstanceRowData {
            trait_id: trait_ref(1, 0),
            name: Some("named".to_owned()),
            head_expr: TypeExprData::Union(
                Box::new(TypeExprData::Trait(trait_ref(1, 0))),
                Box::new(TypeExprData::Not(trait_ref(1, 0))),
            ),
            head: 0,
            written: 1,
            condition_exprs: vec![(
                trait_ref(1, 0),
                TypeExprData::Inter(
                    Box::new(TypeExprData::Atom(atom(0, 2))),
                    Box::new(TypeExprData::Diff(
                        Box::new(TypeExprData::Empty),
                        Box::new(TypeExprData::Tuple(Vec::new())),
                    )),
                ),
            )],
            conditions: vec![(trait_ref(1, 0), 0)],
            trait_args: vec![1],
        }],
        effects: vec![DefRowData {
            def: 0,
            name: "probe".to_owned(),
            kind: 0,
            span: span(65, 70),
            row: 1,
            caps: 2,
        }],
        method_rows: vec![MethodRowData {
            method: 0,
            row: 3,
            caps: 4,
        }],
        docs: vec![(0, vec!["The probe seam.".to_owned()])],
        lines: vec![(0, "pub const probe = 1".to_owned())],
    }
}

/// The artifact's bytes over the fixture: framing, version byte, payload.
fn bytes() -> Vec<u8> {
    artifact_bytes(Hash128::compute(SOURCE), &fixture())
}

/// Every field and every variant of the payload rides the frozen bytes: a
/// reshape fails here until it bumps [`PAYLOAD_VERSION`] and re-pins the
/// golden.
#[test]
fn the_payloads_wire_shape_is_pinned() {
    let bytes = bytes();
    assert_eq!(
        bytes[FRAMING], PAYLOAD_VERSION,
        "the body leads with its version"
    );
    let payload = &bytes[FRAMING + 1..];
    // the shape golden: the payload's digest and length over the fixture
    // above. Re-pin both beside the version bump (the length moves on a
    // field that adds bytes, the digest on every move).
    assert_eq!(
        (payload.len(), Hash128::compute(payload)),
        (GOLDEN_LEN, GOLDEN_DIGEST),
        "the payload's wire shape moved: bump PAYLOAD_VERSION and re-pin this golden"
    );
}

/// The fixture's payload length.
const GOLDEN_LEN: usize = 423;

/// The fixture's payload digest.
const GOLDEN_DIGEST: Hash128 = Hash128::new([
    118, 11, 247, 89, 217, 37, 216, 67, 41, 159, 14, 55, 59, 224, 29, 43,
]);

/// The fixture decodes back to the payload that wrote it, and re-encodes
/// to the identical bytes: the wire is a fixpoint over every row.
#[test]
fn the_payload_round_trips_through_its_own_bytes() {
    let bytes = bytes();
    let hash = Hash128::compute(SOURCE);
    let decoded = decode_prefix(&bytes, hash).expect("the fixture decodes");
    assert_eq!(
        artifact_bytes(hash, &decoded),
        bytes,
        "encode/decode/encode answers the same artifact"
    );
}

/// A decl row keyed past the artifact's own id space refuses at the
/// boundary: the dense conversion grows a table to its row's raw id, so a
/// row the package records never minted would answer arbitrary bytes with
/// a growth their payload never paid for. The fuzz serve leg found the
/// class; the boundary refuses it instead.
#[test]
fn a_row_keyed_past_the_id_space_refuses() {
    let hash = Hash128::compute(SOURCE);
    let mut fixture = fixture();
    fixture.decls.structs[0].0 = 1 << 30;
    let bytes = artifact_bytes(hash, &fixture);
    let decoded = decode_prefix(&bytes, hash).expect("the framing and the payload decode");
    let files: Vec<FileId> = decoded.package.files.iter().map(|file| file.id).collect();
    let served = serve_prefix(&decoded, &files);
    assert!(
        matches!(&served, Err(PrefixDsiError::Decode(_))),
        "the out-of-space row refuses instead of growing the table"
    );
}
