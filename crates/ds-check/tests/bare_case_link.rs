//! The bare case labels across a linked import: a linked enum's own
//! case spelled without the head — the unit value, the payloaded call
//! form, the brace pattern arm, and the `is` test — resolves through
//! the registered case def when the import binds the enum head into
//! the file, the same reach the qualified spelling reads. A
//! consumer-local declaration wins by the ordinary priority, a label
//! the bound enum lacks keeps the unknown-name refusal, and a label
//! beside an unimported enum refuses at its own span; no did-you-mean
//! note names its own span.

use std::sync::Arc;

use ds_check::type_of;
use ds_diag::Files;

/// The producer's member surface: one enum (`tone`), its unit case
/// (`quiet`), its payloaded case (`loud`, an int field), a second enum
/// (`hint`) whose own case (`shrug`) answers the foreign-family probe,
/// and a plain fn (`tone_of`) the no-import row selects.
fn surface() -> ds_check::MemberSurface {
    let at = ds_diag::Span::new(ds_diag::FileId::new(9), 0, 0);
    let entry = |name: &str, kind: ds_check::ForeignKind, fact: Option<ds_check::TypeFact>| {
        ds_check::ForeignEntry {
            name: name.to_owned(),
            vis: ds_check::Vis::Pub,
            kind,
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
        }
    };
    let unit = ds_check::import::CasePayload::Unit;
    let loud_payload = ds_check::import::CasePayload::Struct(vec![ds_check::import::TypeField {
        name: "n".to_owned(),
        word: ds_check::import::TypeWord::Scalar(ds_check::import::ScalarWord::Int),
    }]);
    let case_fact = |enum_name: &str, payload: ds_check::import::CasePayload| {
        ds_check::TypeFact::Case(ds_check::import::CaseFact {
            enum_name: enum_name.to_owned(),
            payload,
        })
    };
    ds_check::MemberSurface {
        templates: Vec::new(),
        tags: Vec::new(),
        impls: Vec::new(),
        inherent: Vec::new(),
        entries: vec![
            entry("tone_of", ds_check::ForeignKind::Fn, None),
            entry(
                "tone",
                ds_check::ForeignKind::Type,
                Some(ds_check::TypeFact::Enum {
                    cases: vec![
                        ds_check::import::TypeCase {
                            name: "quiet".to_owned(),
                            payload: unit.clone(),
                        },
                        ds_check::import::TypeCase {
                            name: "loud".to_owned(),
                            payload: loud_payload.clone(),
                        },
                    ],
                    linear: false,
                }),
            ),
            entry(
                "quiet",
                ds_check::ForeignKind::Type,
                Some(case_fact("tone", unit)),
            ),
            entry(
                "loud",
                ds_check::ForeignKind::Type,
                Some(case_fact("tone", loud_payload)),
            ),
            entry(
                "hint",
                ds_check::ForeignKind::Type,
                Some(ds_check::TypeFact::Enum {
                    cases: vec![ds_check::import::TypeCase {
                        name: "shrug".to_owned(),
                        payload: ds_check::import::CasePayload::Unit,
                    }],
                    linear: false,
                }),
            ),
            entry(
                "shrug",
                ds_check::ForeignKind::Type,
                Some(case_fact("hint", ds_check::import::CasePayload::Unit)),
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
    let member_file = files.add_source("bare_case_link.ds", source);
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
        let file = diag.labels.iter().any(|l| l.span.file == member_file);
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

/// The bare spellings answer through the imported head: the unit
/// value, the payloaded call form, the brace pattern arm, the unit
/// arm, and the `is` test — every position the qualified form serves,
/// one diagnostic-free pass.
#[test]
fn the_bare_case_labels_answer_through_the_imported_head() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn unit_value() -> tone { quiet }\n",
            "\n",
            "fn made() -> tone { loud(n: 1) }\n",
            "\n",
            "fn narrow(t: tone) -> int {\n",
            "  if t is quiet { 0 } else { 1 }\n",
            "}\n",
            "\n",
            "fn pick(t: tone) -> int {\n",
            "  match t {\n",
            "    loud { n } => n\n",
            "    quiet => -1\n",
            "  }\n",
            "}\n",
        ),
        &surface(),
    );
    assert!(diags.is_empty(), "{diags:?}");
}

/// A consumer-local fn claims its own name before any linked case:
/// the call means the local fn, so an int body checks clean.
#[test]
fn a_consumer_local_fn_shadows_the_linked_case() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn quiet() -> int { 7 }\n",
            "\n",
            "fn mine() -> int { quiet() }\n",
        ),
        &surface(),
    );
    assert!(diags.is_empty(), "{diags:?}");
}

/// A consumer-local case label colliding with the linked enum's own
/// case governs at the registration gate: the linked enum refuses its
/// bind at the import row instead of one label silently claiming both
/// families — the one-label rule the namespace tables already keep.
#[test]
fn a_consumer_local_case_label_refuses_the_linked_enums_bind() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "enum own { quiet }\n",
            "\n",
            "fn mine() -> own { quiet }\n",
        ),
        &surface(),
    );
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].contains("DS4028"), "{diags:?}");
    assert!(
        diags[0].contains("`tone` cannot bind across packages"),
        "{diags:?}"
    );
}

/// A bare label the bound enum lacks keeps the unknown-name refusal
/// at the label's own span, and the note never suggests the label
/// itself.
#[test]
fn a_label_the_bound_enum_lacks_keeps_the_unknown_name_refusal() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn missing() -> tone { absent }\n",
        ),
        &surface(),
    );
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(
        diags
            .iter()
            .any(|diag| diag.contains("DS2004") && diag.contains("unknown name `absent`")),
        "{diags:?}"
    );
    assert!(
        diags.iter().any(|diag| diag.contains("DS2002")),
        "{diags:?}"
    );
    assert!(
        diags
            .iter()
            .all(|diag| !diag.contains("did you mean `absent`")),
        "{diags:?}"
    );
}

/// Without the enum head in the file's imports, the bare label
/// refuses at its own span: the route's reach is the import's own.
#[test]
fn a_bare_label_beside_an_unimported_enum_refuses_at_its_span() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone_of)\n",
            "\n",
            "fn missing() -> int { quiet }\n",
        ),
        &surface(),
    );
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(
        diags
            .iter()
            .any(|diag| diag.contains("DS2004") && diag.contains("unknown name `quiet`")),
        "{diags:?}"
    );
    assert!(
        diags.iter().any(|diag| diag.contains("DS2002")),
        "{diags:?}"
    );
    assert!(
        diags
            .iter()
            .all(|diag| !diag.contains("did you mean `quiet`")),
        "{diags:?}"
    );
}

/// A `pub(pkg)` case behind the imported head does not resolve bare:
/// the route's vis gate reads the same tier the qualified route does.
#[test]
fn a_pub_pkg_case_does_not_resolve_bare() {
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
            "fn unit_value() -> tone { quiet }\n",
        ),
        &face,
    );
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(
        diags
            .iter()
            .any(|diag| diag.contains("DS2004") && diag.contains("unknown name `quiet`")),
        "{diags:?}"
    );
    assert!(
        diags.iter().any(|diag| diag.contains("DS2002")),
        "{diags:?}"
    );
}

/// A foreign family's label spelled bare keeps the unknown-name
/// refusal: only the bound head's own cases cross.
#[test]
fn a_foreign_enum_label_keeps_the_bare_refusal() {
    let diags = check_consumer(
        concat!(
            "import @lib (tone)\n",
            "\n",
            "fn stray() -> tone { shrug }\n",
        ),
        &surface(),
    );
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(
        diags
            .iter()
            .any(|diag| diag.contains("DS2004") && diag.contains("unknown name `shrug`")),
        "{diags:?}"
    );
    assert!(
        diags.iter().any(|diag| diag.contains("DS2002")),
        "{diags:?}"
    );
}
