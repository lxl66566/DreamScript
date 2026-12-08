//! The qualified case labels across a linked import: a producer enum's
//! case addressed through the imported enum head — the unit value, the
//! payloaded call form, the `is` test, and the match arm — resolves
//! through the link rows exactly like the in-package `enum::case`
//! escape hatch, the cross-spelling brace form keeps the call-form
//! refusal naming the qualified pair, and the membership verdicts stay
//! the checker's (unknown member, the pub(pkg) tier).

use std::sync::Arc;

use ds_check::type_of;
use ds_diag::Files;

/// The producer's member surface: one enum (`tone`), its unit case
/// (`quiet`), its payloaded case (`loud`, an int field), and a second
/// enum (`hint`) whose own case (`shrug`) answers the membership probe.
fn surface() -> ds_check::MemberSurface {
    let at = ds_diag::Span::new(ds_diag::FileId::new(9), 0, 0);
    let ty_entry = |name: &str, fact: Option<ds_check::TypeFact>| ds_check::ForeignEntry {
        name: name.to_owned(),
        vis: ds_check::Vis::Pub,
        kind: ds_check::ForeignKind::Type,
        generic: false,
        defaulted: false,
        decl_span: at,
        sig: None,
        row: ds_check::EffectRow::default(),
        caps: 0,
        value: None,
        ty: fact.map(Arc::new),
        link: 0,
        origin: None,
        via: None,
        func: None,
        std: false,
    };
    let case = |name: &str, payload: ds_check::import::CasePayload| {
        (
            ds_check::import::TypeCase {
                name: name.to_owned(),
                payload: payload.clone(),
            },
            ds_check::TypeFact::Case(ds_check::import::CaseFact {
                enum_name: "tone".to_owned(),
                payload,
            }),
        )
    };
    let unit = ds_check::import::CasePayload::Unit;
    let loud_payload = ds_check::import::CasePayload::Struct(vec![ds_check::import::TypeField {
        name: "n".to_owned(),
        word: ds_check::import::TypeWord::Scalar(ds_check::import::ScalarWord::Int),
    }]);
    let (quiet_row, quiet_fact) = case("quiet", unit.clone());
    let (loud_row, loud_fact) = case("loud", loud_payload.clone());
    ds_check::MemberSurface {
        templates: Vec::new(),
        tags: Vec::new(),
        impls: Vec::new(),
        inherent: Vec::new(),
        entries: vec![
            ty_entry(
                "tone",
                Some(ds_check::TypeFact::Enum {
                    cases: vec![quiet_row, loud_row],
                    linear: false,
                }),
            ),
            ty_entry("quiet", Some(quiet_fact)),
            ty_entry("loud", Some(loud_fact)),
            ty_entry(
                "hint",
                Some(ds_check::TypeFact::Enum {
                    cases: vec![ds_check::import::TypeCase {
                        name: "shrug".to_owned(),
                        payload: unit,
                    }],
                    linear: false,
                }),
            ),
            ty_entry(
                "shrug",
                Some(ds_check::TypeFact::Case(ds_check::import::CaseFact {
                    enum_name: "hint".to_owned(),
                    payload: ds_check::import::CasePayload::Unit,
                })),
            ),
        ],
    }
}

/// Checks the ambient core plus one consumer file against the linked
/// surface and returns every diagnostic, resolved and checked, as
/// human text marked by file.
fn check_consumer(source: &str, face: &ds_check::MemberSurface) -> Vec<String> {
    let mut files = Files::new();
    let ambient_file = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_CORE_SOURCE);
    let member_file = files.add_source("qualified_case_link.ds", source);
    let ambient = ds_parse::parse(&files, ambient_file).expect("the ambient parses");
    let member = match ds_parse::parse(&files, member_file) {
        Ok(ast) => ast,
        Err(diags) => panic!("the consumer does not parse: {diags:?}"),
    };
    let mut imports = ds_check::ImportGraph::new();
    for item in member.blocks.iter().flat_map(|block| block.items.iter()) {
        if let ds_parse::ItemKind::Import(import) = &item.kind {
            imports.add(import.span, ds_check::ImportSurface::Linked(face.clone()));
        }
    }
    let (package, resolutions, resolve_diags) =
        ds_check::resolve_package_linked(&[&ambient, &member], &imports);
    let analyzed = type_of::analyze_resolved(
        &files,
        vec![Arc::new(ambient), Arc::new(member)].into(),
        package.into(),
        resolutions.into(),
        resolve_diags,
        Arc::default(),
    );
    let render = |diag: &ds_diag::Diagnostic| {
        let file = diag
            .labels
            .iter()
            .find(|l| l.span.file == member_file)
            .is_some();
        format!(
            "{} {} {}",
            if file { "consumer" } else { "ambient" },
            diag.code.as_str(),
            diag.message
        )
    };
    let mut all: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(render)
        .filter(|diag| diag.starts_with("consumer"))
        .collect();
    all.sort();
    all
}

/// The clean spellings: the unit case value, the payloaded call form,
/// the `is` test, and the match arm all resolve through the imported
/// head — the same doors the in-package qualified escape hatch takes.
#[test]
fn the_qualified_case_labels_answer_through_the_imported_head() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn unit_value() -> tone { tone::quiet }\n",
            "\n",
            "fn made() -> tone { tone::loud(n: 1) }\n",
            "\n",
            "fn narrow(t: tone) -> int {\n",
            "  if t is tone::quiet { 0 } else { 1 }\n",
            "}\n",
            "\n",
            "fn pick(t: tone) -> int {\n",
            "  match t {\n",
            "    tone::loud { n } => n,\n",
            "    other => 0,\n",
            "  }\n",
            "}\n",
        ),
        &surface(),
    );
    assert!(diags.is_empty(), "{diags:?}");
}

/// The bare unit arm over the same value stays clean too: the
/// undirected arm reads the case's selected label.
#[test]
fn the_bare_unit_arm_stays_clean_beside_the_qualified_one() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn pick(t: tone) -> int {\n",
            "  match t {\n",
            "    quiet => 1,\n",
            "    rest => 0,\n",
            "  }\n",
            "}\n",
        ),
        &surface(),
    );
    assert!(diags.is_empty(), "{diags:?}");
}

/// The brace form on the payloaded case is the cross-spelling: one
/// refusal naming the call form over the qualified pair.
#[test]
fn the_brace_form_on_a_qualified_case_keeps_the_call_form_refusal() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn braced() -> tone { tone::loud { n: 1 } }\n",
        ),
        &surface(),
    );
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].contains("DS2001"), "{diags:?}");
    assert!(
        diags[0]
            .contains("`tone::loud` is an enum case; construct it by call form: `tone::loud`(...)"),
        "{diags:?}"
    );
}

/// A qualified label the linked surface registers nowhere stays the
/// resolver's unknown-name refusal.
#[test]
fn a_qualified_label_the_imported_enum_lacks_refuses_unknown_member() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn missing() -> tone { tone::absent }\n",
        ),
        &surface(),
    );
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].contains("DS2004"), "{diags:?}");
    assert!(diags[0].contains("unknown name `absent`"), "{diags:?}");
}

/// A `pub(pkg)` case behind the imported head does not resolve through
/// the label route: the registered case def carries the tier, so the
/// route's vis gate keeps the label unknown to a dependent.
#[test]
fn a_pub_pkg_case_does_not_resolve_through_the_imported_head() {
    let mut face = surface();
    for entry in &mut face.entries {
        if entry.name == "quiet" {
            entry.vis = ds_check::Vis::Pkg;
        }
    }
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn unit_value() -> tone { tone::quiet }\n",
        ),
        &face,
    );
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].contains("DS2004"), "{diags:?}");
    assert!(diags[0].contains("unknown name `quiet`"), "{diags:?}");
}

/// A registered case of another linked enum behind the imported head
/// keeps the membership refusal: the route records the label's own
/// def, and the checker's universe work refuses the pair.
#[test]
fn a_foreign_enum_label_keeps_the_unknown_member_refusal() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn borrowed() -> tone { tone::shrug }\n",
        ),
        &surface(),
    );
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].contains("DS2045"), "{diags:?}");
    assert!(
        diags[0].contains("the qualified `tone::shrug` names no member"),
        "{diags:?}"
    );
}

/// The linked tag family's qualified labels: a linked alias head over
/// two linked tags picks its own declaration through the qualified
/// spelling, the linked mirror of the in-package escape hatch.
#[test]
fn the_linked_tag_family_picks_its_own_declaration_qualified() {
    let at = ds_diag::Span::new(ds_diag::FileId::new(9), 0, 0);
    let ty_entry = |name: &str, fact: ds_check::TypeFact| ds_check::ForeignEntry {
        name: name.to_owned(),
        vis: ds_check::Vis::Pub,
        kind: ds_check::ForeignKind::Type,
        generic: false,
        defaulted: false,
        decl_span: at,
        sig: None,
        row: ds_check::EffectRow::default(),
        caps: 0,
        value: None,
        ty: Some(Arc::new(fact)),
        link: 0,
        origin: None,
        via: None,
        func: None,
        std: false,
    };
    let named = |name: &str| ds_check::import::TypeWord::Named(name.to_owned());
    let face = ds_check::MemberSurface {
        templates: Vec::new(),
        tags: Vec::new(),
        impls: Vec::new(),
        inherent: Vec::new(),
        entries: vec![
            ty_entry("wired", ds_check::TypeFact::Tag),
            ty_entry("severed", ds_check::TypeFact::Tag),
            ty_entry(
                "wire_err",
                ds_check::TypeFact::Alias(Box::new(ds_check::import::TypeWord::Union(vec![
                    named("wired"),
                    named("severed"),
                ]))),
            ),
        ],
    };
    let diags = check_consumer(
        concat!(
            "import @lib (wired, severed, wire_err)\n",
            "\n",
            "fn mine() -> wire_err { wire_err::wired }\n",
            "\n",
            "fn theirs() -> severed { severed }\n",
        ),
        &face,
    );
    assert!(diags.is_empty(), "{diags:?}");
}
