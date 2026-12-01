//! The import surface's fact vocabulary: the const, type, trait, and
//! impl link facts a linked member crosses the seam with, beside the
//! encoded-word vocabulary they spell in and the graph the link walk
//! reads. The layout: `word.rs` carries the encoded-word vocabulary and
//! its solver, `graph.rs` the linked surface graph, `const_fact.rs` the
//! const fact and its extraction, `type_fact.rs` the type fact and the
//! type-namespace export walk, `impl_fact.rs` the trait-impl fact and
//! its walk, `inherent_fact.rs` the inherent fact and its walk, and
//! `refused.rs` the producer-refusal rows and their walks.

use std::sync::Arc;

use ds_diag::Span;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{EffectRow, Vis, decls::FnSig};

mod const_fact;
mod graph;
mod impl_fact;
mod inherent_fact;
mod refused;
mod type_fact;
mod word;

pub use const_fact::ConstFact;
pub use graph::{
    ForeignEntry, ForeignKind, ImportGraph, ImportSurface, MemberSurface, TemplateRow,
};
pub use impl_fact::{ImplFact, ImplMemberFact};
pub use inherent_fact::{InherentFact, InherentMemberFact};
pub use refused::{RefusedDefault, RefusedDeinit, refused_default_bodies, refused_deinit_bodies};
pub use type_fact::{
    CaseFact, CasePayload, TraitFact, TraitMemberFact, TypeCase, TypeFact, TypeField,
};
use word::WordSolver;
pub use word::{
    HeapRefSlots, HeapRefWord, PrimitiveWord, ScalarWord, TypeWord, heap_ref, is_reference_word,
    primitive_word, render_word,
};

#[cfg(test)]
mod tests {
    use super::ConstFact;

    fn literal(source: &str) -> Option<ConstFact> {
        let mut files = ds_diag::Files::new();
        let file = files.add_source("const_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let Some(ds_parse::ItemKind::Local(local)) = ast
            .blocks
            .iter()
            .flat_map(|block| block.items.iter())
            .next()
            .map(|item| &item.kind)
        else {
            panic!("the fixture declares a binding");
        };
        ConstFact::of_expr(&local.init)
    }

    /// The literal vocabulary carries: every scalar atom's plain literal,
    /// parenthesized or unary-negated numerics, radix-prefixed ints in
    /// either prefix case, and the two string spellings; everything
    /// computed, interpolated, suffixed, or list-shaped carries nothing.
    /// The negated int-min magnitude folds to the word's minimum, the
    /// same fold the type checker's own literal walk answers, so a
    /// linked binding over it and a local one carry identical words.
    #[test]
    fn the_fact_is_the_plain_literal() {
        assert_eq!(literal("const a = 100"), Some(ConstFact::Int(100)));
        assert_eq!(literal("const a = 0xff"), Some(ConstFact::Int(255)));
        assert_eq!(literal("const a = 0XFF"), Some(ConstFact::Int(255)));
        assert_eq!(literal("const a = 0B101"), Some(ConstFact::Int(5)));
        assert_eq!(literal("const a = 0O17"), Some(ConstFact::Int(15)));
        assert_eq!(literal("const a = (7)"), Some(ConstFact::Int(7)));
        assert_eq!(literal("const a = -5"), Some(ConstFact::Int(-5)));
        assert_eq!(literal("const a = -0X10"), Some(ConstFact::Int(-16)));
        assert_eq!(
            literal("const a = -9223372036854775808"),
            Some(ConstFact::Int(i64::MIN))
        );
        assert_eq!(literal("const a = 1.5"), Some(ConstFact::Float(1.5)));
        assert_eq!(literal("const a = -0.25"), Some(ConstFact::Float(-0.25)));
        assert_eq!(literal("const a = true"), Some(ConstFact::Bool(true)));
        assert_eq!(literal("const a = 'x'"), Some(ConstFact::Char('x')));
        assert_eq!(literal("const a = b'x'"), Some(ConstFact::Byte(b'x')));
        assert_eq!(
            literal("const a = \"hi\""),
            Some(ConstFact::Str("hi".to_owned()))
        );
        assert_eq!(
            literal("const a = r\"raw\""),
            Some(ConstFact::Str("raw".to_owned()))
        );
        // a list of one scalar word's plain literals carries, elements
        // verbatim in order
        assert_eq!(
            literal("const a = [1, 2]"),
            Some(ConstFact::List(vec![ConstFact::Int(1), ConstFact::Int(2)]))
        );
        assert_eq!(
            literal("const a = [\"x\", \"y\"]"),
            Some(ConstFact::List(vec![
                ConstFact::Str("x".to_owned()),
                ConstFact::Str("y".to_owned())
            ]))
        );
        // the refusals: computed, interpolated, suffixed, an empty or
        // nested or mixed list, and the wrapping negation (a different
        // operation than the literal's own)
        assert_eq!(literal("const a = 2 * 3"), None);
        assert_eq!(literal("const a = \"n = ${n}\""), None);
        assert_eq!(literal("const a = 1i64"), None);
        assert_eq!(literal("const a = []"), None);
        assert_eq!(literal("const a = [1, \"a\"]"), None);
        assert_eq!(literal("const a = [[1]]"), None);
        assert_eq!(literal("const a = -%5"), None);
        assert_eq!(literal("const a = -other"), None);
    }

    /// The structural vocabulary carries: a flat struct's named fields
    /// over every scalar word, `bytes`, and the container constructors
    /// closed over the vocabulary itself — a list of any word (a nested
    /// list included), a map of any two words, an optional over any word
    /// (an optional list included) — and the part-less struct, a linear
    /// declaration carrying its move-discipline bit beside the fields,
    /// a tag's unit identity, the Named word's identity reference, and
    /// a tuple field's one word per positional member; a generic struct
    /// carries nothing — it keeps its selection refusal.
    #[test]
    fn the_fact_is_the_flat_struct_s_word_layout() {
        let source = concat!(
            "pub trait Copyable {\n",
            "}\n",
            "pub tag int\n",
            "pub tag string\n",
            "pub tag byte\n",
            "pub tag u32\n",
            "pub tag bytes\n",
            "pub struct list[t] {\n",
            "}\n",
            "pub struct map[k, v] {\n",
            "}\n",
            "pub struct cell {\n",
            "  n: int,\n",
            "  label: string,\n",
            "  tags: list[string],\n",
            "  code: byte,\n",
            "  w: u32,\n",
            "  data: bytes,\n",
            "}\n",
            "pub struct keyed {\n",
            "  index: map[string, int],\n",
            "  seen: map[byte, byte],\n",
            "}\n",
            "pub struct opt {\n",
            "  n: int?,\n",
            "}\n",
            "pub struct bare {\n",
            "}\n",
            "pub struct boxed[t] {\n",
            "  v: t,\n",
            "}\n",
            "pub enum shade {\n",
            "  red,\n",
            "}\n",
            "pub struct holder {\n",
            "  c: cell,\n",
            "  maybe: cell?,\n",
            "}\n",
            "pub struct opt_list {\n",
            "  xs: list[int]?,\n",
            "}\n",
            "pub struct grid {\n",
            "  rows: list[list[byte]],\n",
            "}\n",
            "pub struct twin {\n",
            "  p: (int, int),\n",
            "}\n",
            "pub struct guard: ~Copyable {\n",
            "  n: int,\n",
            "}\n",
            "pub struct keyed_wide {\n",
            "  index: map[string, cell],\n",
            "}\n",
            "pub struct over_pair {\n",
            "  v: (int, twin),\n",
            "}\n",
            "pub struct unit_field {\n",
            "  u: (),\n",
            "}\n",
            "pub tag mark\n",
            "pub struct marked_pair {\n",
            "  m: (int, mark),\n",
            "}\n",
            "pub tag point\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("type_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let fact = |name: &str| {
            let def = analyzed
                .package
                .lookup_type(name)
                .unwrap_or_else(|| panic!("{name} declares"));
            facts.get(&def).map(|fact| (**fact).clone())
        };
        let fields = |fields| {
            Some(super::TypeFact::Struct {
                fields,
                linear: false,
                deinit: None,
            })
        };
        assert_eq!(
            fact("cell"),
            fields(vec![
                super::TypeField {
                    name: "n".to_owned(),
                    word: super::TypeWord::Scalar(super::ScalarWord::Int),
                },
                super::TypeField {
                    name: "label".to_owned(),
                    word: super::TypeWord::Scalar(super::ScalarWord::Str),
                },
                super::TypeField {
                    name: "tags".to_owned(),
                    word: super::TypeWord::List(Box::new(super::TypeWord::Scalar(
                        super::ScalarWord::Str,
                    ))),
                },
                super::TypeField {
                    name: "code".to_owned(),
                    word: super::TypeWord::Scalar(super::ScalarWord::Byte),
                },
                // the widened width rides the shared word table's row,
                // crossing the walk the same edit the shape layer maps
                // its slot in
                super::TypeField {
                    name: "w".to_owned(),
                    word: super::TypeWord::Scalar(super::ScalarWord::U32),
                },
                super::TypeField {
                    name: "data".to_owned(),
                    word: super::TypeWord::Bytes,
                },
            ])
        );
        assert_eq!(fact("bare"), fields(Vec::new()));
        assert_eq!(
            fact("keyed"),
            fields(vec![
                super::TypeField {
                    name: "index".to_owned(),
                    word: super::TypeWord::Map(
                        Box::new(super::TypeWord::Scalar(super::ScalarWord::Str)),
                        Box::new(super::TypeWord::Scalar(super::ScalarWord::Int)),
                    ),
                },
                super::TypeField {
                    name: "seen".to_owned(),
                    word: super::TypeWord::Map(
                        Box::new(super::TypeWord::Scalar(super::ScalarWord::Byte)),
                        Box::new(super::TypeWord::Scalar(super::ScalarWord::Byte)),
                    ),
                },
            ])
        );
        assert_eq!(
            fact("opt"),
            fields(vec![super::TypeField {
                name: "n".to_owned(),
                word: super::TypeWord::Optional(Box::new(super::TypeWord::Scalar(
                    super::ScalarWord::Int,
                ))),
            }])
        );
        // the container constructors close over the vocabulary itself: an
        // optional over a list, a list over a list
        assert_eq!(
            fact("opt_list"),
            fields(vec![super::TypeField {
                name: "xs".to_owned(),
                word: super::TypeWord::Optional(Box::new(super::TypeWord::List(Box::new(
                    super::TypeWord::Scalar(super::ScalarWord::Int),
                )))),
            }])
        );
        assert_eq!(
            fact("grid"),
            fields(vec![super::TypeField {
                name: "rows".to_owned(),
                word: super::TypeWord::List(Box::new(super::TypeWord::List(Box::new(
                    super::TypeWord::Scalar(super::ScalarWord::Byte),
                )))),
            }])
        );
        assert_eq!(
            fact("guard"),
            Some(super::TypeFact::Struct {
                fields: vec![super::TypeField {
                    name: "n".to_owned(),
                    word: super::TypeWord::Scalar(super::ScalarWord::Int),
                }],
                linear: true,
                deinit: None,
            }),
            "a linear declaration carries its move-discipline bit"
        );
        // the Named word: a field naming the member's own declared
        // types — a nested struct, an optional over it, a container
        // over it — carries as the identity reference
        assert_eq!(
            fact("holder"),
            fields(vec![
                super::TypeField {
                    name: "c".to_owned(),
                    word: super::TypeWord::Named("cell".to_owned()),
                },
                super::TypeField {
                    name: "maybe".to_owned(),
                    word: super::TypeWord::Optional(Box::new(super::TypeWord::Named(
                        "cell".to_owned(),
                    ))),
                },
            ])
        );
        assert_eq!(
            fact("keyed_wide"),
            fields(vec![super::TypeField {
                name: "index".to_owned(),
                word: super::TypeWord::Map(
                    Box::new(super::TypeWord::Scalar(super::ScalarWord::Str)),
                    Box::new(super::TypeWord::Named("cell".to_owned())),
                ),
            }])
        );
        assert_eq!(fact("point"), Some(super::TypeFact::Tag));
        // a tuple field carries one word per positional member
        assert_eq!(
            fact("twin"),
            fields(vec![super::TypeField {
                name: "p".to_owned(),
                word: super::TypeWord::Tuple(vec![
                    super::TypeWord::Scalar(super::ScalarWord::Int),
                    super::TypeWord::Scalar(super::ScalarWord::Int),
                ]),
            }])
        );
        for refused in ["boxed", "list"] {
            assert_eq!(fact(refused), None, "{refused} carries no fact");
        }
        // a Named tuple member rides like any word — the consumer's own
        // lowering owns the multi-word element refusal, exactly like the
        // local spelling's
        assert_eq!(
            fact("over_pair"),
            fields(vec![super::TypeField {
                name: "v".to_owned(),
                word: super::TypeWord::Tuple(vec![
                    super::TypeWord::Scalar(super::ScalarWord::Int),
                    super::TypeWord::Named("twin".to_owned()),
                ]),
            }])
        );
        // the empty tuple (the arity-0 atom, the lone unit-typed word's
        // own seam) and a unit-typed tuple member keep their refusals
        for refused in ["unit_field", "marked_pair"] {
            assert_eq!(fact(refused), None, "{refused} carries no fact");
        }
    }

    /// The Named word's own gates: a reference naming a def outside the
    /// member (here every def is one member, so the gate rides on the
    /// eligible set instead) and a type whose own fact refuses — a
    /// generic struct, or a deinit carrier whose hook body the passed
    /// function table does not carry (empty here, so the carrier keeps
    /// its refusal) — spell no word: the referencing fact refuses with
    /// them, while a reference to a tuple-carrying struct rides like
    /// any Named word. A lone case field keeps its refusal (a unit word
    /// spells only inside a union), while a multi-atom case subset
    /// carries the union word.
    #[test]
    fn the_named_word_gates_on_the_referenced_fact() {
        let source = concat!(
            "pub trait Copyable {\n",
            "}\n",
            "pub tag int\n",
            "pub tag string\n",
            "pub struct list[t] {\n",
            "}\n",
            "pub struct cell {\n",
            "  n: int,\n",
            "}\n",
            "pub struct boxed[t] {\n",
            "  v: t,\n",
            "}\n",
            "pub struct owned: ~Copyable {\n",
            "  n: int,\n",
            "  deinit { }\n",
            "}\n",
            "pub struct twin {\n",
            "  p: (int, int),\n",
            "}\n",
            "pub enum shade {\n",
            "  red,\n",
            "  green,\n",
            "  blue,\n",
            "}\n",
            "pub enum pick[t] {\n",
            "  one { v: t },\n",
            "}\n",
            "pub struct over_boxed {\n",
            "  v: boxed[int],\n",
            "}\n",
            "pub struct over_owned {\n",
            "  v: owned,\n",
            "}\n",
            "pub struct over_twin {\n",
            "  v: twin,\n",
            "}\n",
            "pub struct over_pick {\n",
            "  v: pick[int],\n",
            "}\n",
            "pub struct subset {\n",
            "  v: red,\n",
            "}\n",
            "pub struct partial {\n",
            "  pick: red | green,\n",
            "  mixed: red | int,\n",
            "}\n",
            "pub struct tinted {\n",
            "  shade: shade,\n",
            "  all: list[shade],\n",
            "  maybe: shade?,\n",
            "}\n",
            "pub struct wrap {\n",
            "  inner: cell,\n",
            "}\n",
            "pub struct nest {\n",
            "  w: wrap,\n",
            "}\n",
            "pub struct pair {\n",
            "  a: nest,\n",
            "  b: cell,\n",
            "}\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("named_gate.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let fact = |name: &str| {
            let def = analyzed
                .package
                .lookup_type(name)
                .unwrap_or_else(|| panic!("{name} declares"));
            facts.get(&def).map(|fact| (**fact).clone())
        };
        let named = |name: &str| super::TypeWord::Named(name.to_owned());
        let fields = |fields| {
            Some(super::TypeFact::Struct {
                fields,
                linear: false,
                deinit: None,
            })
        };
        // the referenced facts that refuse take the referencing fact
        // with them; a lone case field keeps its refusal
        for refused in ["over_boxed", "over_owned", "over_pick", "subset"] {
            assert_eq!(fact(refused), None, "{refused} carries no fact");
        }
        // a tuple field carries its positional words, so a reference to
        // the tuple-carrying struct rides like any Named word
        assert_eq!(
            fact("twin"),
            fields(vec![super::TypeField {
                name: "p".to_owned(),
                word: super::TypeWord::Tuple(vec![
                    super::TypeWord::Scalar(super::ScalarWord::Int),
                    super::TypeWord::Scalar(super::ScalarWord::Int),
                ]),
            }])
        );
        assert_eq!(
            fact("over_twin"),
            fields(vec![super::TypeField {
                name: "v".to_owned(),
                word: named("twin"),
            }])
        );
        // a partial case-subset union and a mixed case-scalar set carry
        // the union word, one word per member
        assert_eq!(
            fact("partial"),
            fields(vec![
                super::TypeField {
                    name: "pick".to_owned(),
                    word: super::TypeWord::Union(vec![named("red"), named("green"),]),
                },
                super::TypeField {
                    name: "mixed".to_owned(),
                    word: super::TypeWord::Union(vec![
                        named("red"),
                        super::TypeWord::Scalar(super::ScalarWord::Int),
                    ]),
                },
            ])
        );
        // a chain of Named references co-derives: nest names wrap names
        // cell, pair names both
        assert_eq!(
            fact("wrap"),
            fields(vec![super::TypeField {
                name: "inner".to_owned(),
                word: named("cell"),
            }])
        );
        assert_eq!(
            fact("nest"),
            fields(vec![super::TypeField {
                name: "w".to_owned(),
                word: named("wrap"),
            }])
        );
        assert_eq!(
            fact("pair"),
            fields(vec![
                super::TypeField {
                    name: "a".to_owned(),
                    word: named("nest"),
                },
                super::TypeField {
                    name: "b".to_owned(),
                    word: named("cell"),
                },
            ])
        );
        // an enum-typed field and its containers name the enum
        assert_eq!(
            fact("tinted"),
            fields(vec![
                super::TypeField {
                    name: "shade".to_owned(),
                    word: named("shade"),
                },
                super::TypeField {
                    name: "all".to_owned(),
                    word: super::TypeWord::List(Box::new(named("shade"))),
                },
                super::TypeField {
                    name: "maybe".to_owned(),
                    word: super::TypeWord::Optional(Box::new(named("shade"))),
                },
            ])
        );
    }

    /// The struct fact carries its declared deinit's hook body index:
    /// the `$deinit` naming over the module's own function table,
    /// carried only while the plan carried the body — so the consumer
    /// binds a hook it can fire, and an uncarried body keeps the whole
    /// fact home.
    #[test]
    fn the_struct_fact_carries_its_deinit_hook_index() {
        let source = concat!(
            "pub trait Copyable {\n",
            "}\n",
            "\n",
            "pub tag int\n",
            "\n",
            "pub struct counter: ~Copyable {\n",
            "  id: int,\n",
            "  deinit { }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("deinit_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let functions = vec!["main".to_owned(), "counter$deinit".to_owned()];
        let carried: std::collections::HashMap<String, u32> =
            [("counter$deinit".to_owned(), 1_u32)].into_iter().collect();
        let facts = super::TypeFact::member_facts(&analyzed, 0, &carried, &functions);
        let counter = analyzed
            .package
            .lookup_type("counter")
            .expect("counter declares");
        assert_eq!(
            facts.get(&counter).map(|fact| (**fact).clone()),
            Some(super::TypeFact::Struct {
                fields: vec![super::TypeField {
                    name: "id".to_owned(),
                    word: super::TypeWord::Scalar(super::ScalarWord::Int),
                }],
                linear: true,
                deinit: Some(1),
            }),
            "the fact carries the hook body's table index beside its fields"
        );
        // the plan never carried the body: the whole fact stays home —
        // exactly the fact a stage-evidence body refuses behind
        let refused = super::TypeFact::member_facts(
            &analyzed,
            0,
            &std::collections::HashMap::default(),
            &functions,
        );
        assert!(
            !refused.contains_key(&counter),
            "an uncarried deinit body keeps the whole fact home"
        );
    }

    /// The producer's deinit-body gate: a body the plan never carried
    /// names its seam — a body planned into the module's function
    /// table but left uncarried stages runtime evidence, a body never
    /// planned names its own seam — so the member compile refuses at
    /// the `deinit` occurrence before any consumer binds the hook.
    #[test]
    fn the_uncarried_deinit_body_keeps_the_producer_refusal() {
        let source = concat!(
            "pub trait Copyable {\n",
            "}\n",
            "\n",
            "pub tag int\n",
            "\n",
            "pub struct staged: ~Copyable {\n",
            "  id: int,\n",
            "  deinit { }\n",
            "}\n",
            "\n",
            "pub struct unplanned: ~Copyable {\n",
            "  id: int,\n",
            "  deinit { }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("deinit_refusal.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let effects = crate::effects::effects_of(
            std::slice::from_ref(&ast),
            &crate::DeclaredRows::new(),
            &crate::WorldCaps::new(),
        );
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        // the plan carried neither body: `staged` names a body the
        // function table holds (the stage-evidence shape), `unplanned`
        // a body no pass planned
        let functions = vec!["main".to_owned(), "staged$deinit".to_owned()];
        let refused = super::refused_deinit_bodies(
            &analyzed,
            0,
            &effects,
            &functions,
            &std::collections::HashMap::default(),
        );
        assert_eq!(refused.len(), 2, "both uncarried bodies refuse");
        let seam = |name: &str| {
            refused
                .iter()
                .find(|row| row.struct_name == name)
                .unwrap_or_else(|| panic!("{name} refuses"))
                .seam
        };
        assert_eq!(
            seam("staged"),
            "the body stages runtime evidence a consumer cannot build over the producer's bodies"
        );
        assert_eq!(seam("unplanned"), "the body did not plan in this module");
    }

    /// The Named word's re-export gate: a field naming an import-bound
    /// type carries the word only when a `pub import` row of the same
    /// member re-exports the name — the surface row the consuming
    /// compile resolves the word through, the entry's own fact the
    /// origin package already derived — while a privately imported
    /// type names no row and keeps its refusal. The shape pass forces
    /// the referenced installs forward either way, so the referencing
    /// struct's universe fields carry the name instead of dropping it
    /// silently.
    #[test]
    fn the_named_word_gates_on_the_re_export_row() {
        let source = concat!(
            "pub tag int\n",
            "\n",
            "pub import @lib (cell)\n",
            "import @lib (seed)\n",
            "\n",
            "pub struct fleet {\n",
            "  head: cell,\n",
            "}\n",
            "\n",
            "pub struct sealed {\n",
            "  s: seed,\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("reexport_gate.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let at = ds_diag::Span::new(file, 1, 1);
        let entry = |name: &str| crate::ForeignEntry {
            name: name.to_owned(),
            vis: crate::Vis::Pub,
            kind: crate::ForeignKind::Type,
            generic: false,
            defaulted: false,
            decl_span: at,
            sig: None,
            row: crate::EffectRow::default(),
            caps: 0,
            value: None,
            ty: Some(std::sync::Arc::new(super::TypeFact::Struct {
                fields: vec![super::TypeField {
                    name: "n".to_owned(),
                    word: super::TypeWord::Scalar(super::ScalarWord::Int),
                }],
                linear: false,
                deinit: None,
            })),
            link: 0,
            origin: None,
            func: None,
            std: false,
        };
        let surface = crate::MemberSurface {
            templates: Vec::new(),
            tags: Vec::new(),
            impls: Vec::new(),
            inherent: Vec::new(),
            entries: vec![entry("cell"), entry("seed")],
        };
        let mut imports = crate::ImportGraph::new();
        for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
            if let ds_parse::ItemKind::Import(import) = &item.kind {
                imports.add(import.span, crate::ImportSurface::Linked(surface.clone()));
            }
        }
        let (package, resolutions, diags) = crate::resolve_package_linked(&[&ast], &imports);
        assert!(diags.is_empty(), "the rows bind clean: {diags:?}");
        let analyzed = crate::type_of::analyze_resolved(
            &files,
            vec![std::sync::Arc::new(ast)].into(),
            package.into(),
            resolutions.into(),
            Vec::new(),
            std::sync::Arc::default(),
        );
        assert!(
            analyzed.checked.diags.is_empty(),
            "the probe checks clean: {:?}",
            analyzed.checked.diags
        );
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let fact = |name: &str| {
            let def = analyzed
                .package
                .lookup_type(name)
                .unwrap_or_else(|| panic!("{name} declares"));
            facts.get(&def).map(|fact| (**fact).clone())
        };
        // the re-exported entry's name carries; the privately imported
        // one keeps the refusal
        assert_eq!(
            fact("fleet"),
            Some(super::TypeFact::Struct {
                fields: vec![super::TypeField {
                    name: "head".to_owned(),
                    word: super::TypeWord::Named("cell".to_owned()),
                }],
                linear: false,
                deinit: None,
            })
        );
        assert_eq!(fact("sealed"), None, "a private import names no row");
        // the forced installs shaped both structs' universe fields, so
        // the re-exported type's atom answers under its entry name
        let cell = analyzed
            .package
            .foreign()
            .iter()
            .find(|(_, entry)| entry.name == "cell")
            .map(|(def, _)| *def)
            .expect("cell registers");
        assert!(
            analyzed.decls.atoms.contains_key(&cell),
            "the re-exported type's install forced forward"
        );
        let fleet = analyzed
            .package
            .lookup_type("fleet")
            .expect("fleet declares");
        let fleet_atom = analyzed
            .decls
            .atoms
            .get(&fleet)
            .copied()
            .expect("fleet's atom declares");
        let crate::AtomKind::Struct(ref fields) = analyzed
            .decls
            .universe
            .atom_decl(fleet_atom)
            .expect("shapes")
            .kind
        else {
            panic!("fleet's atom carries its fields");
        };
        assert_eq!(fields.len(), 1, "the linked-typed field never drops");
    }

    /// The enum vocabulary carries: a non-generic enum's tag rows — unit
    /// cases, struct payloads of word-shaped fields (`bytes` included,
    /// two payloaded cases too since each row names its case, a nested
    /// container word included), and tuple payloads of word-shaped
    /// positional members — and each minted case its own fact naming its
    /// enum; a linear enum carries its move-discipline bit; a generic
    /// enum and an empty enum's refusal set carry nothing — those keep
    /// their selection refusals.
    #[test]
    fn the_fact_is_the_enum_s_tag_rows() {
        let source = concat!(
            "pub trait Copyable {\n",
            "}\n",
            "pub tag int\n",
            "pub tag string\n",
            "pub tag byte\n",
            "pub tag bytes\n",
            "pub struct list[t] {\n",
            "}\n",
            "pub enum shade {\n",
            "  red,\n",
            "  green { n: int, label: string },\n",
            "  blue { tags: list[byte], data: bytes },\n",
            "}\n",
            "pub enum pair[t] {\n",
            "  one { v: t },\n",
            "}\n",
            "pub enum bare {\n",
            "}\n",
            "pub enum guard: ~Copyable {\n",
            "  red,\n",
            "}\n",
            "pub enum trip {\n",
            "  first(int, int),\n",
            "  second(string, byte),\n",
            "}\n",
            "pub enum wide {\n",
            "  lone { v: list[list[byte]] },\n",
            "}\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("enum_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let word = |name: &str, word: super::ScalarWord| super::TypeField {
            name: name.to_owned(),
            word: super::TypeWord::Scalar(word),
        };
        let green = vec![
            word("n", super::ScalarWord::Int),
            word("label", super::ScalarWord::Str),
        ];
        let blue = vec![
            super::TypeField {
                name: "tags".to_owned(),
                word: super::TypeWord::List(Box::new(super::TypeWord::Scalar(
                    super::ScalarWord::Byte,
                ))),
            },
            super::TypeField {
                name: "data".to_owned(),
                word: super::TypeWord::Bytes,
            },
        ];
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let enum_fact = |name: &str| {
            let def = analyzed
                .package
                .lookup_type(name)
                .unwrap_or_else(|| panic!("{name} declares"));
            facts.get(&def).map(|fact| (**fact).clone())
        };
        let case_fact = |name: &str, enum_name: &str| {
            let enum_def = analyzed
                .package
                .lookup_type(enum_name)
                .unwrap_or_else(|| panic!("{enum_name} declares"));
            let def = analyzed
                .decls
                .cases
                .iter()
                .find_map(|(case, info)| {
                    (info.enum_def == enum_def && analyzed.package.def(*case).name == name)
                        .then_some(*case)
                })
                .unwrap_or_else(|| panic!("{enum_name}::{name} declares"));
            facts.get(&def).map(|fact| (**fact).clone())
        };
        let rows = |cases, linear| Some(super::TypeFact::Enum { cases, linear });
        assert_eq!(
            enum_fact("shade"),
            rows(
                vec![
                    super::TypeCase {
                        name: "red".to_owned(),
                        payload: super::CasePayload::Unit,
                    },
                    super::TypeCase {
                        name: "green".to_owned(),
                        payload: super::CasePayload::Struct(green.clone()),
                    },
                    super::TypeCase {
                        name: "blue".to_owned(),
                        payload: super::CasePayload::Struct(blue.clone()),
                    },
                ],
                false
            )
        );
        assert_eq!(
            case_fact("red", "shade"),
            Some(super::TypeFact::Case(super::CaseFact {
                enum_name: "shade".to_owned(),
                payload: super::CasePayload::Unit,
            }))
        );
        assert_eq!(
            case_fact("green", "shade"),
            Some(super::TypeFact::Case(super::CaseFact {
                enum_name: "shade".to_owned(),
                payload: super::CasePayload::Struct(green),
            }))
        );
        assert_eq!(
            case_fact("blue", "shade"),
            Some(super::TypeFact::Case(super::CaseFact {
                enum_name: "shade".to_owned(),
                payload: super::CasePayload::Struct(blue),
            }))
        );
        // an empty enum rides its empty rows; a tuple payload carries
        // its positional words; a linear enum carries its bit
        assert_eq!(enum_fact("bare"), rows(Vec::new(), false));
        assert_eq!(
            enum_fact("trip"),
            rows(
                vec![
                    super::TypeCase {
                        name: "first".to_owned(),
                        payload: super::CasePayload::Tuple(vec![
                            super::TypeWord::Scalar(super::ScalarWord::Int),
                            super::TypeWord::Scalar(super::ScalarWord::Int),
                        ]),
                    },
                    super::TypeCase {
                        name: "second".to_owned(),
                        payload: super::CasePayload::Tuple(vec![
                            super::TypeWord::Scalar(super::ScalarWord::Str),
                            super::TypeWord::Scalar(super::ScalarWord::Byte),
                        ]),
                    },
                ],
                false,
            )
        );
        assert_eq!(
            case_fact("first", "trip"),
            Some(super::TypeFact::Case(super::CaseFact {
                enum_name: "trip".to_owned(),
                payload: super::CasePayload::Tuple(vec![
                    super::TypeWord::Scalar(super::ScalarWord::Int),
                    super::TypeWord::Scalar(super::ScalarWord::Int),
                ]),
            })),
            "a tuple payload carries its positional words"
        );
        assert_eq!(
            enum_fact("guard"),
            rows(
                vec![super::TypeCase {
                    name: "red".to_owned(),
                    payload: super::CasePayload::Unit,
                }],
                true,
            ),
            "a linear enum carries its move-discipline bit"
        );
        assert_eq!(enum_fact("pair"), None, "pair carries no fact");
        // a payload field over the containers' own closure carries: a
        // nested list word rides like any other
        assert_eq!(
            case_fact("lone", "wide"),
            Some(super::TypeFact::Case(super::CaseFact {
                enum_name: "wide".to_owned(),
                payload: super::CasePayload::Struct(vec![super::TypeField {
                    name: "v".to_owned(),
                    word: super::TypeWord::List(Box::new(super::TypeWord::List(Box::new(
                        super::TypeWord::Scalar(super::ScalarWord::Byte),
                    )))),
                }]),
            }))
        );
    }

    /// A lone tag's fact is its unit atom's identity; a tag restating
    /// the predeclared `none` carries none.
    #[test]
    fn the_fact_is_the_tag_s_unit_atom() {
        let source = concat!(
            "pub tag mark\n",
            "pub tag none\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("tag_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let tag_fact = |name: &str| {
            let def = analyzed
                .package
                .lookup_type(name)
                .unwrap_or_else(|| panic!("{name} declares"));
            facts.get(&def).map(|fact| (**fact).clone())
        };
        assert_eq!(tag_fact("mark"), Some(super::TypeFact::Tag));
        assert_eq!(
            tag_fact("none"),
            None,
            "a tag restating the predeclared none carries no fact"
        );
    }

    /// A payloaded tag's fact is its field signature over the word
    /// vocabulary — the struct fact's own row set under a `tag`
    /// declaration — a field naming a same-member declared type riding
    /// the Named word; a tuple payload refuses (the shape gate minted
    /// no atom for the spelling) and the payloaded restatement of
    /// `none` refuses with it.
    #[test]
    fn the_fact_is_the_payloaded_tag_s_field_signature() {
        let source = concat!(
            "pub tag int\n",
            "pub tag string\n",
            "pub struct cell {\n",
            "  n: int,\n",
            "}\n",
            "pub tag perr { pos: int, label: string, host: cell }\n",
            "pub tag terr(int, int)\n",
            "pub tag none { pos: int }\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("payloaded_tag_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let tag_fact = |name: &str| {
            let def = analyzed
                .package
                .lookup_type(name)
                .unwrap_or_else(|| panic!("{name} declares"));
            facts.get(&def).map(|fact| (**fact).clone())
        };
        assert_eq!(
            tag_fact("perr"),
            Some(super::TypeFact::PayloadedTag {
                fields: vec![
                    super::TypeField {
                        name: "pos".to_owned(),
                        word: super::TypeWord::Scalar(super::ScalarWord::Int),
                    },
                    super::TypeField {
                        name: "label".to_owned(),
                        word: super::TypeWord::Scalar(super::ScalarWord::Str),
                    },
                    super::TypeField {
                        name: "host".to_owned(),
                        word: super::TypeWord::Named("cell".to_owned()),
                    },
                ],
                linear: false,
            })
        );
        assert_eq!(
            tag_fact("terr"),
            None,
            "a tuple payload refuses: the shape gate minted no atom"
        );
        assert_eq!(
            tag_fact("none"),
            None,
            "a payloaded restatement of the predeclared none carries no fact"
        );
    }

    /// The alias vocabulary carries: a non-generic alias whose body
    /// spells in the member's own linkable vocabulary rides as its
    /// resolved word — the ambient spellings, the container spellings
    /// over any words (parentheses peeling), an alias chain expanding
    /// transparently, a declared type of the same member as the Named
    /// word, and a union body carrying one word per member — the same
    /// closure the structural fact spells; a generic alias and a body
    /// naming anything else (a tuple, an applied alias) carry nothing.
    /// A bodiless struct carries the opaque identity (its atom stays
    /// shape-pending), distinct from the part-less struct's empty
    /// field list.
    #[test]
    fn the_fact_is_the_alias_s_word_and_the_bodiless_struct_s_identity() {
        let source = concat!(
            "pub tag int\n",
            "pub tag string\n",
            "pub tag byte\n",
            "pub tag bytes\n",
            "pub struct list[t] {\n",
            "}\n",
            "pub struct map[k, v] {\n",
            "}\n",
            "pub struct cell {\n",
            "  n: int,\n",
            "}\n",
            "pub type row = map[string, string]\n",
            "pub type words = list[string]\n",
            "pub type port = int?\n",
            "pub type grid = list[list[byte]]\n",
            "pub type sparse = list[int]?\n",
            "pub type name = string\n",
            "pub type raw = bytes\n",
            "pub type paren = (int)\n",
            "pub type pair[k, v] = map[k, v]\n",
            "pub enum shade {\n",
            "  red,\n",
            "  green,\n",
            "  blue,\n",
            "}\n",
            "pub type chain = row\n",
            "pub type local = cell\n",
            "pub type held = list[cell]\n",
            "pub type either = int | string\n",
            "pub type tint = red | green\n",
            "pub type maybeset = red | green | none\n",
            "pub type applied = pair[string, string]\n",
            "pub type lone = red\n",
            "pub type loop = cycle\n",
            "pub type cycle = loop\n",
            "pub type two = (int, int)\n",
            "pub struct opaque\n",
            "pub struct empty {\n",
            "}\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("alias_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let alias = |name: &str| {
            let def = analyzed
                .package
                .lookup_type(name)
                .unwrap_or_else(|| panic!("{name} declares"));
            facts.get(&def).map(|fact| (**fact).clone())
        };
        assert_eq!(
            alias("row"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Map(
                Box::new(super::TypeWord::Scalar(super::ScalarWord::Str)),
                Box::new(super::TypeWord::Scalar(super::ScalarWord::Str))
            ))))
        );
        assert_eq!(
            alias("words"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::List(
                Box::new(super::TypeWord::Scalar(super::ScalarWord::Str))
            ))))
        );
        assert_eq!(
            alias("port"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Optional(
                Box::new(super::TypeWord::Scalar(super::ScalarWord::Int))
            ))))
        );
        // the written side recurses through the containers too: a nested
        // list body, an optional list body
        assert_eq!(
            alias("grid"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::List(
                Box::new(super::TypeWord::List(Box::new(super::TypeWord::Scalar(
                    super::ScalarWord::Byte
                ))))
            ))))
        );
        assert_eq!(
            alias("sparse"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Optional(
                Box::new(super::TypeWord::List(Box::new(super::TypeWord::Scalar(
                    super::ScalarWord::Int
                ))))
            ))))
        );
        assert_eq!(
            alias("name"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Scalar(
                super::ScalarWord::Str
            ))))
        );
        assert_eq!(
            alias("raw"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Bytes)))
        );
        assert_eq!(
            alias("paren"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Scalar(
                super::ScalarWord::Int
            ))))
        );
        // an alias chain expands through the referenced alias's own
        // body, and a body naming a declared type of the same member
        // carries the Named word
        assert_eq!(
            alias("chain"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Map(
                Box::new(super::TypeWord::Scalar(super::ScalarWord::Str)),
                Box::new(super::TypeWord::Scalar(super::ScalarWord::Str))
            ))))
        );
        assert_eq!(
            alias("local"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Named(
                "cell".to_owned()
            ))))
        );
        assert_eq!(
            alias("held"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::List(
                Box::new(super::TypeWord::Named("cell".to_owned()))
            ))))
        );
        // a union body carries one word per member — a scalar pair, a
        // partial case-subset union, and the `t | none` optional rule
        // wrapping the subset
        let subset = |words| {
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Union(
                words,
            ))))
        };
        assert_eq!(
            alias("either"),
            subset(vec![
                super::TypeWord::Scalar(super::ScalarWord::Int),
                super::TypeWord::Scalar(super::ScalarWord::Str),
            ])
        );
        assert_eq!(
            alias("tint"),
            subset(vec![
                super::TypeWord::Named("red".to_owned()),
                super::TypeWord::Named("green".to_owned()),
            ])
        );
        assert_eq!(
            alias("maybeset"),
            Some(super::TypeFact::Alias(Box::new(super::TypeWord::Optional(
                Box::new(super::TypeWord::Union(vec![
                    super::TypeWord::Named("red".to_owned()),
                    super::TypeWord::Named("green".to_owned()),
                ]))
            ))))
        );
        // the refusals: generic parameters, an applied alias, a lone
        // case (a unit word spells only inside a union), an inline
        // alias cycle, and a tuple body
        for refused in ["pair", "applied", "lone", "loop", "cycle", "two"] {
            assert_eq!(alias(refused), None, "{refused} carries no fact");
        }
        let struct_fact = alias;
        assert_eq!(struct_fact("opaque"), Some(super::TypeFact::Opaque));
        assert_eq!(
            struct_fact("empty"),
            Some(super::TypeFact::Struct {
                fields: Vec::new(),
                linear: false,
                deinit: None,
            })
        );
    }

    /// The consumer-side mint of the richer alias and union words: a
    /// linked struct field over a partial case-subset
    /// union and linked aliases whose bodies name a linked type and a
    /// union mint exactly the products a local declaration would — the
    /// field's solved signature the union of the minted case atoms, the
    /// aliases' written bodies expanding in this compile's own universe
    /// through the link table — so the consumer constructs over the
    /// subset, matches its members, and annotates through the aliases
    /// checking clean.
    #[test]
    fn the_union_word_and_the_alias_body_mint_on_the_consumer() {
        let source = concat!(
            "pub tag int\n",
            "pub tag string\n",
            "pub struct list[t] {\n",
            "}\n",
            "import @lib (cell, shade, red, green, blue, partisan, cells, either)\n",
            "\n",
            "fn probe(p: partisan) -> int {\n",
            "  match p.pick {\n",
            "    red => 1,\n",
            "    green => 2,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const held = partisan { pick: green }\n",
            "  const xs: cells = [cell { n: 1 }]\n",
            "  const e: either = \"hi\"\n",
            "  var total = probe(held)\n",
            "  match e {\n",
            "    other => total = total + 1,\n",
            "  }\n",
            "  match held.pick {\n",
            "    red => total = total + 10,\n",
            "    green => total = total + 100,\n",
            "  }\n",
            "  total\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("union_mint.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let at = ds_diag::Span::new(file, 1, 1);
        let ty_entry = |name: &str, ty: super::TypeFact| crate::ForeignEntry {
            name: name.to_owned(),
            vis: crate::Vis::Pub,
            kind: crate::ForeignKind::Type,
            generic: false,
            defaulted: false,
            decl_span: at,
            sig: None,
            row: crate::EffectRow::default(),
            caps: 0,
            value: None,
            ty: Some(std::sync::Arc::new(ty)),
            link: 0,
            origin: None,
            func: None,
            std: false,
        };
        let named = |name: &str| super::TypeWord::Named(name.to_owned());
        let unit = |name: &str| super::TypeCase {
            name: name.to_owned(),
            payload: super::CasePayload::Unit,
        };
        let surface = crate::MemberSurface {
            templates: Vec::new(),
            tags: Vec::new(),
            impls: Vec::new(),
            inherent: Vec::new(),
            entries: vec![
                ty_entry("cell", super::TypeFact::Struct {
                    fields: vec![super::TypeField {
                        name: "n".to_owned(),
                        word: super::TypeWord::Scalar(super::ScalarWord::Int),
                    }],
                    linear: false,
                    deinit: None,
                }),
                ty_entry("shade", super::TypeFact::Enum {
                    cases: vec![unit("red"), unit("green"), unit("blue")],
                    linear: false,
                }),
                ty_entry(
                    "red",
                    super::TypeFact::Case(super::CaseFact {
                        enum_name: "shade".to_owned(),
                        payload: super::CasePayload::Unit,
                    }),
                ),
                ty_entry(
                    "green",
                    super::TypeFact::Case(super::CaseFact {
                        enum_name: "shade".to_owned(),
                        payload: super::CasePayload::Unit,
                    }),
                ),
                ty_entry(
                    "blue",
                    super::TypeFact::Case(super::CaseFact {
                        enum_name: "shade".to_owned(),
                        payload: super::CasePayload::Unit,
                    }),
                ),
                ty_entry("partisan", super::TypeFact::Struct {
                    fields: vec![super::TypeField {
                        name: "pick".to_owned(),
                        word: super::TypeWord::Union(vec![named("red"), named("green")]),
                    }],
                    linear: false,
                    deinit: None,
                }),
                ty_entry(
                    "cells",
                    super::TypeFact::Alias(Box::new(super::TypeWord::List(Box::new(named(
                        "cell",
                    ))))),
                ),
                ty_entry(
                    "either",
                    super::TypeFact::Alias(Box::new(super::TypeWord::Union(vec![
                        super::TypeWord::Scalar(super::ScalarWord::Int),
                        super::TypeWord::Scalar(super::ScalarWord::Str),
                    ]))),
                ),
            ],
        };
        let mut imports = crate::ImportGraph::new();
        for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
            if let ds_parse::ItemKind::Import(import) = &item.kind {
                imports.add(import.span, crate::ImportSurface::Linked(surface.clone()));
            }
        }
        let (package, resolutions, diags) = crate::resolve_package_linked(&[&ast], &imports);
        assert!(diags.is_empty(), "the rows bind clean: {diags:?}");
        let analyzed = crate::type_of::analyze_resolved(
            &files,
            vec![std::sync::Arc::new(ast)].into(),
            package.into(),
            resolutions.into(),
            Vec::new(),
            std::sync::Arc::default(),
        );
        assert!(
            analyzed.checked.diags.is_empty(),
            "the probe checks clean: {:?}",
            analyzed.checked.diags
        );
        // the subset field's minted signature solves to the union of
        // the minted case atoms — exactly the local spelling's set
        let partisan = analyzed
            .decls
            .foreign_type("partisan")
            .expect("partisan registers");
        let atom = analyzed
            .decls
            .atoms
            .get(&partisan)
            .copied()
            .expect("partisan's atom mints");
        let crate::AtomKind::Struct(ref fields) = analyzed
            .decls
            .universe
            .atom_decl(atom)
            .expect("shapes")
            .kind
        else {
            panic!("partisan's atom carries its fields");
        };
        // the subset field's minted signature is the union of the
        // minted case atoms — exactly the local spelling's tree
        let member_names = |expr: &crate::TypeExpr| match expr {
            crate::TypeExpr::Atom(id) => Some(
                analyzed
                    .decls
                    .universe
                    .atom_decl(*id)
                    .expect("a declared atom")
                    .name
                    .clone(),
            ),
            _ => None,
        };
        let crate::TypeExpr::Union(left, right) = &fields[0].ty else {
            panic!("the subset field's signature spells the union");
        };
        for member in [left, right] {
            let name = member_names(member).expect("a bare atom per member");
            assert!(
                name == "red" || name == "green",
                "the subset holds the minted cases alone: {name}"
            );
        }
        // the aliases' minted bodies carry the written spellings a local
        // alias would: a container over the linked name, a union tree
        // over the scalars
        let cells = analyzed
            .decls
            .foreign_type("cells")
            .expect("the alias registers");
        let (params, body) = analyzed
            .decls
            .aliases
            .get(&cells)
            .expect("the alias's written body mints");
        assert!(params.is_empty(), "the linked alias is non-generic");
        let ds_parse::Type::Path { path, args, .. } = body else {
            panic!("the alias body spells the container");
        };
        assert_eq!(path.segments.len(), 1, "a single-segment path");
        assert_eq!(path.segments[0].name, "list", "the list constructor");
        let [ds_parse::Type::Path { path: arg, .. }] = &args[..] else {
            panic!("one constructor argument");
        };
        assert_eq!(arg.segments[0].name, "cell", "the linked cell name");
        let either = analyzed
            .decls
            .foreign_type("either")
            .expect("the union alias registers");
        let (_, body) = analyzed
            .decls
            .aliases
            .get(&either)
            .expect("the union alias's written body mints");
        assert!(
            matches!(body, ds_parse::Type::Union { .. }),
            "the union alias's body spells the union tree"
        );
    }

    /// The consumer-side mint of the tuple word: a linked struct whose
    /// field holds a tuple of scalar members, and one whose list
    /// element is a tuple, mint exactly the products a local
    /// declaration would — the field's solved signature the product
    /// expr the universe solves into the structural atom, the written
    /// body the tuple spelling — so the consumer constructs,
    /// destructures, and lists over them checking clean.
    #[test]
    fn the_tuple_word_mints_on_the_consumer() {
        let source = concat!(
            "pub tag int\n",
            "pub tag string\n",
            "pub struct list[t] {\n",
            "}\n",
            "import @lib (twin, ledger)\n",
            "\n",
            "fn main() -> int {\n",
            "  const own = twin { p: (3, 4) }\n",
            "  const (a, b) = own.p\n",
            "  const book = ledger { rows: [(1, 2)] }\n",
            "  a + b\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("tuple_mint.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let at = ds_diag::Span::new(file, 1, 1);
        let ty_entry = |name: &str, ty: super::TypeFact| crate::ForeignEntry {
            name: name.to_owned(),
            vis: crate::Vis::Pub,
            kind: crate::ForeignKind::Type,
            generic: false,
            defaulted: false,
            decl_span: at,
            sig: None,
            row: crate::EffectRow::default(),
            caps: 0,
            value: None,
            ty: Some(std::sync::Arc::new(ty)),
            link: 0,
            origin: None,
            func: None,
            std: false,
        };
        let pair = || {
            super::TypeWord::Tuple(vec![
                super::TypeWord::Scalar(super::ScalarWord::Int),
                super::TypeWord::Scalar(super::ScalarWord::Int),
            ])
        };
        let surface = crate::MemberSurface {
            templates: Vec::new(),
            tags: Vec::new(),
            impls: Vec::new(),
            inherent: Vec::new(),
            entries: vec![
                ty_entry("twin", super::TypeFact::Struct {
                    fields: vec![super::TypeField {
                        name: "p".to_owned(),
                        word: pair(),
                    }],
                    linear: false,
                    deinit: None,
                }),
                ty_entry("ledger", super::TypeFact::Struct {
                    fields: vec![super::TypeField {
                        name: "rows".to_owned(),
                        word: super::TypeWord::List(Box::new(pair())),
                    }],
                    linear: false,
                    deinit: None,
                }),
            ],
        };
        let mut imports = crate::ImportGraph::new();
        for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
            if let ds_parse::ItemKind::Import(import) = &item.kind {
                imports.add(import.span, crate::ImportSurface::Linked(surface.clone()));
            }
        }
        let (package, resolutions, diags) = crate::resolve_package_linked(&[&ast], &imports);
        assert!(diags.is_empty(), "the rows bind clean: {diags:?}");
        let analyzed = crate::type_of::analyze_resolved(
            &files,
            vec![std::sync::Arc::new(ast)].into(),
            package.into(),
            resolutions.into(),
            Vec::new(),
            std::sync::Arc::default(),
        );
        assert!(
            analyzed.checked.diags.is_empty(),
            "the probe checks clean: {:?}",
            analyzed.checked.diags
        );
        let atom_name = |expr: &crate::TypeExpr| match expr {
            crate::TypeExpr::Atom(id) => Some(
                analyzed
                    .decls
                    .universe
                    .atom_decl(*id)
                    .expect("a declared atom")
                    .name
                    .clone(),
            ),
            _ => None,
        };
        let struct_fields = |name: &str| {
            let def = analyzed
                .decls
                .foreign_type(name)
                .unwrap_or_else(|| panic!("{name} registers"));
            let atom = analyzed
                .decls
                .atoms
                .get(&def)
                .copied()
                .unwrap_or_else(|| panic!("{name}'s atom mints"));
            let crate::AtomKind::Struct(ref fields) = analyzed
                .decls
                .universe
                .atom_decl(atom)
                .expect("shapes")
                .kind
            else {
                panic!("{name}'s atom carries its fields");
            };
            fields.clone()
        };
        // the tuple field's minted signature is the product expr over
        // the scalar atoms — exactly the local spelling's tree
        let twin_fields = struct_fields("twin");
        let crate::TypeExpr::Tuple(ref members) = twin_fields[0].ty else {
            panic!("the tuple field's signature spells the product");
        };
        assert_eq!(
            members.iter().map(atom_name).collect::<Vec<_>>(),
            vec![Some("int".to_owned()), Some("int".to_owned())],
            "the product holds the scalar atoms in order"
        );
        // the written body spells the tuple a local field would
        let twin = analyzed.decls.foreign_type("twin").expect("twin registers");
        let shape = analyzed
            .decls
            .structs
            .get(&twin)
            .expect("the struct row mints");
        let ds_parse::Type::Tuple { items, .. } = &shape.fields[0].ty else {
            panic!("the written body spells the tuple");
        };
        assert_eq!(items.len(), 2, "one written member per word");
        // the list-over-tuple field's element set holds the one
        // structural tuple atom, its elements the scalar atoms
        let ledger_fields = struct_fields("ledger");
        let crate::TypeExpr::Atom(list_atom) = ledger_fields[0].ty else {
            panic!("the field's signature names the list");
        };
        let crate::AtomKind::Apply(_, args) = &analyzed
            .decls
            .universe
            .atom_decl(list_atom)
            .expect("shapes")
            .kind
        else {
            panic!("the list application mints");
        };
        let [arg, ..] = args.as_ref() else {
            panic!("one constructor argument");
        };
        let elements: Vec<String> = analyzed
            .decls
            .universe
            .members(*arg)
            .iter()
            .filter_map(
                |&id| match &analyzed.decls.universe.atom_decl(id).ok()?.kind {
                    crate::AtomKind::Tuple(words) => Some(words.clone()),
                    _ => None,
                },
            )
            .flatten()
            .filter_map(|id| {
                analyzed
                    .decls
                    .universe
                    .atom_decl(id)
                    .ok()
                    .map(|decl| decl.name.clone())
            })
            .collect();
        assert_eq!(
            elements,
            vec!["int".to_owned(), "int".to_owned()],
            "the element set holds the one structural tuple atom"
        );
    }

    /// The trait vocabulary carries: a plain trait's member rows in
    /// declaration order, each with its written signature, a
    /// supertrait's supers riding name-keyed beside them; a member
    /// carrying a default body and a generic trait refuse the crossing
    /// whole. The impl walk keys each plain impl's member rows by the
    /// mangled table names the plan owns — the head one word of the
    /// same vocabulary a struct field spells — refusing an impl of a
    /// trait that refused and an impl whose members did not all plan.
    #[test]
    fn the_fact_is_the_trait_s_member_rows() {
        let source = concat!(
            "pub tag int\n",
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "pub struct hidden {\n",
            "  v: int,\n",
            "}\n",
            "pub trait sizing {\n",
            "  fn size(self) -> int\n",
            "  fn label(self) -> int\n",
            "}\n",
            "pub trait defaulted {\n",
            "  fn answer(self) -> int {\n",
            "    7\n",
            "  }\n",
            "}\n",
            "pub trait wide[t] {\n",
            "  fn pick(self) -> t\n",
            "}\n",
            "pub trait sub: sizing {\n",
            "}\n",
            "impl sizing for pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "  fn label(self) -> int {\n",
            "    1\n",
            "  }\n",
            "}\n",
            "impl sizing for int {\n",
            "  fn size(self) -> int {\n",
            "    2\n",
            "  }\n",
            "  fn label(self) -> int {\n",
            "    3\n",
            "  }\n",
            "}\n",
            "impl defaulted for pair {\n",
            "  fn answer(self) -> int {\n",
            "    9\n",
            "  }\n",
            "}\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("trait_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let fact = |name: &str| {
            analyzed
                .package
                .lookup_type(name)
                .and_then(|def| facts.get(&def).map(|fact| (**fact).clone()))
        };
        // a plain trait's rows carry, names in declaration order
        let Some(super::TypeFact::Trait(trait_fact)) = fact("sizing") else {
            panic!("sizing carries its rows");
        };
        assert_eq!(
            trait_fact
                .members
                .iter()
                .map(|member| member.name.as_str())
                .collect::<Vec<_>>(),
            vec!["size", "label"]
        );
        assert_eq!(
            trait_fact.members[0].sig.params.len(),
            1,
            "the written signature rides the row"
        );
        assert_eq!(fact("wide"), None, "wide carries no fact");
        // a supertrait's rows ride beside its supers, name-keyed
        let Some(super::TypeFact::Trait(sub)) = fact("sub") else {
            panic!("sub carries its rows and supers");
        };
        assert_eq!(
            sub.members.len(),
            0,
            "the bare supertrait spells no members"
        );
        assert_eq!(sub.supers, vec!["sizing".to_owned()]);
        // a defaulted member's row crosses bodiless over an empty
        // carried table, and its body's own link rides when the table
        // names the mangled row the plan holds
        let Some(super::TypeFact::Trait(defaulted)) = fact("defaulted") else {
            panic!("defaulted carries its rows");
        };
        assert_eq!(defaulted.members[0].default_func, None);
        let carried = [("defaulted#answer".to_owned(), 4u32)]
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>();
        let with_defaults = super::TypeFact::member_facts(&analyzed, 0, &carried, &[]);
        let Some(super::TypeFact::Trait(linked)) = analyzed
            .package
            .lookup_type("defaulted")
            .and_then(|def| with_defaults.get(&def).map(|fact| (**fact).clone()))
        else {
            panic!("defaulted carries its rows over the carried table");
        };
        assert_eq!(linked.members[0].default_func, Some(4));
        // the impl rows key over the plan's mangled table names: both
        // heads cross (a Named word, a scalar word), members in order
        let eligible: std::collections::HashSet<crate::DefId> = facts.keys().copied().collect();
        let functions = vec![
            "sizing#pair#size".to_owned(),
            "sizing#pair#label".to_owned(),
            "sizing#int#size".to_owned(),
            "sizing#int#label".to_owned(),
            "defaulted#pair#answer".to_owned(),
        ];
        let rows = super::ImplFact::member_facts(
            &analyzed,
            0,
            &functions,
            &eligible,
            &facts,
            &std::collections::HashSet::new(),
        );
        let row = |trait_name: &str, rendered: &str| {
            rows.iter()
                .find(|row| {
                    row.trait_name == trait_name && super::render_word(&row.head) == rendered
                })
                .cloned()
        };
        let pair_row = row("sizing", "pair").expect("the pair impl carries its row");
        assert_eq!(
            pair_row
                .members
                .iter()
                .map(|member| (member.name.as_str(), member.func))
                .collect::<Vec<_>>(),
            vec![("size", 0), ("label", 1)]
        );
        let int_row = row("sizing", "int").expect("the scalar-headed impl carries its row");
        assert_eq!(int_row.members[0].func, 2);
        // the defaulted trait crosses now, so its spelled impl rides
        // its row too — the omission door lives with the consumer's
        // mint, not the walk
        let defaulted_row =
            row("defaulted", "pair").expect("the defaulted trait's impl carries its row");
        assert_eq!(defaulted_row.members[0].func, 4);
        // a member the plan never tabled (the mangle misses) refuses
        // the whole impl
        let short = ["sizing#pair#size".to_owned()];
        let none = super::ImplFact::member_facts(
            &analyzed,
            0,
            &short,
            &eligible,
            &facts,
            &std::collections::HashSet::new(),
        );
        assert!(
            none.iter()
                .all(|row| super::render_word(&row.head) != "pair"),
            "an unplanned member refuses the impl"
        );
    }

    /// The inherent walk keys each plain impl's member rows by the
    /// mangled table names the plan owns, the owner the type's own
    /// declaration: a `pub` type's impl carries its planned members in
    /// order, while a generic member, a defaulted member, a member the
    /// plan never tabled, a private owner, and an impl over an applied
    /// target keep their refusals — the row does not cross and the
    /// consumer's call site refuses at resolution.
    #[test]
    fn the_inherent_rows_key_over_the_owner_and_the_plan() {
        let source = concat!(
            "pub struct pair {\n",
            "  a: int,\n",
            "  b: int,\n",
            "}\n",
            "struct hidden {\n",
            "  v: int,\n",
            "}\n",
            "pub struct box[t] {\n",
            "  v: t,\n",
            "}\n",
            "impl pair {\n",
            "  fn size(self) -> int {\n",
            "    self.a + self.b\n",
            "  }\n",
            "  fn make(a: int, b: int) -> pair {\n",
            "    pair { a: a, b: b }\n",
            "  }\n",
            "  fn defaulted(self, scale: int = 2) -> int {\n",
            "    self.a * scale\n",
            "  }\n",
            "  fn generic[t](self) -> int {\n",
            "    self.a\n",
            "  }\n",
            "}\n",
            "impl hidden {\n",
            "  fn size(self) -> int {\n",
            "    self.v\n",
            "  }\n",
            "}\n",
            "impl box[int] {\n",
            "  fn get(self) -> int {\n",
            "    self.v\n",
            "  }\n",
            "}\n",
            "fn main() -> int {\n",
            "7\n",
            "}\n",
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("inherent_fact.ds", source);
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let analyzed = crate::type_of::analyze(&files, &[ast]);
        let facts =
            super::TypeFact::member_facts(&analyzed, 0, &std::collections::HashMap::default(), &[]);
        let functions = vec!["pair#size".to_owned(), "pair#make".to_owned()];
        let rows = super::InherentFact::member_facts(&analyzed, 0, &functions, &facts);
        assert_eq!(rows.len(), 1, "one row crosses: the pub pair impl alone");
        let row = &rows[0];
        assert_eq!(row.target, "pair");
        assert_eq!(
            row.members
                .iter()
                .map(|member| (member.name.as_str(), member.func))
                .collect::<Vec<_>>(),
            vec![("size", 0), ("make", 1)],
            "the planned members cross in order; the defaulted and generic members keep their \
             refusals"
        );
        assert_eq!(
            row.members[0].sig.params.len(),
            1,
            "the written signature rides the row"
        );
        // a member the plan never tabled keeps its own refusal: the
        // member's row stays home while its sibling crosses alone
        let short = ["pair#size".to_owned()];
        let unplanned = super::InherentFact::member_facts(&analyzed, 0, &short, &facts);
        let [only] = &unplanned[..] else {
            panic!("the pair row crosses over its planned member alone");
        };
        assert_eq!(
            only.members
                .iter()
                .map(|member| member.name.as_str())
                .collect::<Vec<_>>(),
            vec!["size"],
            "an unplanned member keeps its refusal without refusing the impl"
        );
    }
}
