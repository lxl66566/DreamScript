use std::path::Path;

use ds_diag::Span;

use super::*;

/// The ambient is the package's first member: stdlib names resolve
/// in every document, and its own diagnostics carry no label in the
/// documents, so nothing ambient publishes anywhere.
#[test]
fn ambient_resolves_and_stays_filtered() {
    let mut session = Session::new();
    // `hex` lives on the int's member tier; a document calling it
    // through the dot spelling checks clean through the ambient.
    let file = open(
        &mut session,
        "a.ds",
        "const n = 255\nconst text: string = n.hex()\n",
    );
    let diags = session.diagnostics(file).expect("the pass runs");
    assert!(diags.is_empty(), "{diags:?}");
}

/// The retired pooled spellings publish the unknown-dot refusal in
/// the editor like the other classes: the surface answers its
/// diagnostic in the document.
#[test]
fn a_retired_pooled_spelling_publishes_in_the_document() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "pooled.ds",
        "fn main() -> list[int] {\n  const xs = [1, 2]\n  xs.par_map((x: int) => x * 2)\n}\n",
    );
    let diags = session.diagnostics(file).expect("the pass runs");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].message.contains("no name"), "{}", diags[0].message);
}

/// The reserved package's module vocabulary publishes in the editor: an
/// unknown `@std/<module>` segment refuses at the import, the same
/// answer the CLI's merged sessions give.
#[test]
fn an_unknown_std_module_publishes_in_the_document() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "std_module.ds",
        "import @std/csv\n\nfn main() -> () {\n}\n",
    );
    let diags = session.diagnostics(file).expect("the pass runs");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].message.contains("`csv` names no public module"),
        "{}",
        diags[0].message
    );
}

/// Another package's member selection spells the same `@pkg/member` path
/// shape and is no `@std` module: the reserved package's vocabulary
/// refuses nothing there.
#[test]
fn another_packages_member_selection_publishes_no_module_refusal() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "dep_module.ds",
        "import @lib/helper (twice)\n\nfn main() -> () {\n}\n",
    );
    let diags = session.diagnostics(file).expect("the pass runs");
    assert!(diags.is_empty(), "{diags:?}");
}

/// Two open documents share one package namespace, so a duplicate
/// name is reported in both (correct package semantics, not a defect).
#[test]
fn duplicate_across_documents_reports_in_both() {
    let mut session = Session::new();
    let a = open(&mut session, "a.ds", "const one = 1\n");
    let b = open(&mut session, "b.ds", "const one = 2\n");
    let da = session.diagnostics(a).expect("the pass runs");
    let db = session.diagnostics(b).expect("the pass runs");
    assert_eq!(da.len(), 1, "the first file owns its duplicate: {da:?}");
    assert_eq!(db.len(), 1, "the second file owns its duplicate: {db:?}");
    assert!(da[0].message.contains("one"), "{}", da[0].message);
}

/// File ids are never reused: closing empties the content and
/// reopening restores the same id, so the package keeps its shape.
#[test]
fn close_and_reopen_keeps_the_file_id() {
    let mut session = Session::new();
    let a = open(&mut session, "a.ds", "const one = 1\n");
    session.set(&doc_path("a.ds"), "").expect("the close runs");
    let again = open(&mut session, "a.ds", "const one = 2\n");
    assert_eq!(a, again);
}

/// One ranged change splices into the held document and a rangeless
/// change replaces the whole text, so diagnostics track the edit.
#[test]
fn incremental_edits_move_the_diagnostics() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const one: string = \"hi\"\n");
    assert!(
        session.diagnostics(file).expect("the pass runs").is_empty(),
        "the source opens clean"
    );
    let edit = |line, start, end, text: &str| lsp::TextDocumentContentChangeEvent {
        range: Some(lsp::Range::new(
            lsp::Position::new(line, start),
            lsp::Position::new(line, end),
        )),
        range_length: None,
        text: text.to_owned(),
    };
    // `string` sits at columns 12..18: replacing it with `int`
    // mismatches the string initializer.
    session
        .edit(&doc_path("a.ds"), &[edit(0, 11, 17, "int")])
        .expect("the edit applies");
    let diags = session.diagnostics(file).expect("the pass runs");
    assert_eq!(diags.len(), 1, "{diags:?}");
    // An inverted range is refused instead of spliced.
    assert!(
        session
            .edit(&doc_path("a.ds"), &[edit(0, 5, 2, "x")])
            .is_err(),
        "an inverted range is refused"
    );
    // A rangeless change replaces the whole text (the full-text
    // client's path) and the mismatch clears.
    session
        .edit(&doc_path("a.ds"), &[lsp::TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: "const one: string = \"hi\"\n".to_owned(),
        }])
        .expect("the change applies");
    assert!(
        session.diagnostics(file).expect("the pass runs").is_empty(),
        "the rangeless change replaced the whole text"
    );
}

/// The content array applies in order: an insertion shifts what a
/// later change's range addresses.
#[test]
fn the_change_array_applies_in_order() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const one: string = \"hi\"\n");
    let edit = |line, start, end, text: &str| lsp::TextDocumentContentChangeEvent {
        range: Some(lsp::Range::new(
            lsp::Position::new(line, start),
            lsp::Position::new(line, end),
        )),
        range_length: None,
        text: text.to_owned(),
    };
    // First the annotation breaks on line 0, then a leading comment
    // line shifts the mismatch down: each range addresses the text
    // as it stands when its change applies.
    session
        .edit(&doc_path("a.ds"), &[
            edit(0, 11, 17, "int"),
            edit(0, 0, 0, "// lead\n"),
        ])
        .expect("the edits apply");
    let diags = session.diagnostics(file).expect("the pass runs");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].range.start.line, 1);
}

/// A multibyte document edits through UTF-16 columns: an insert
/// before an astral character never lands inside its bytes, and the
/// character's own two-column range deletes it whole.
#[test]
fn incremental_edits_count_utf16_columns() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const flag: string = \"\u{1f680}\"\n");
    let edit = |line, start, end, text: &str| lsp::TextDocumentContentChangeEvent {
        range: Some(lsp::Range::new(
            lsp::Position::new(line, start),
            lsp::Position::new(line, end),
        )),
        range_length: None,
        text: text.to_owned(),
    };
    // The literal opens at column 21, so the rocket occupies UTF-16
    // columns 22..24: an insert at 22 lands before it, and slicing
    // inside its bytes would fail the parse outright.
    session
        .edit(&doc_path("a.ds"), &[edit(0, 22, 22, "x")])
        .expect("the insert applies");
    assert!(
        session.diagnostics(file).expect("the pass runs").is_empty(),
        "the string literal stays whole"
    );
    // The insert moved the rocket to columns 23..25, so its own
    // two-column range deletes it whole and leaves a clean literal.
    session
        .edit(&doc_path("a.ds"), &[edit(0, 23, 25, "")])
        .expect("the delete applies");
    assert!(
        session.diagnostics(file).expect("the pass runs").is_empty(),
        "the rocket deleted whole leaves a clean literal"
    );
}

/// A change for a document never opened syncs nothing (the protocol
/// orders `didOpen` first).
#[test]
fn edits_for_never_opened_documents_sync_nothing() {
    let mut session = Session::new();
    session
        .edit(&doc_path("b.ds"), &[lsp::TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: "const one = 1\n".to_owned(),
        }])
        .expect("a change before any open syncs nothing");
}

/// A duplicate within one document publishes both the primary range
/// and the earlier definition as a related location under the
/// document's own URI.
#[test]
fn a_same_file_duplicate_publishes_both_ranges() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const one = 1\nconst one = 2\n");
    let diags = session.diagnostics(file).expect("the pass runs");
    assert_eq!(diags.len(), 1, "{diags:?}");
    let related = diags[0]
        .related_information
        .as_ref()
        .expect("the first definition rides as a related location");
    assert_eq!(related.len(), 1, "{related:?}");
    assert_eq!(related[0].location.range.start.line, 0);
    assert_eq!(related[0].location.range.start.character, 6);
    assert_eq!(related[0].location.range.end.character, 9);
}

/// Answers echo the client's own URI spelling: a spelling the decoded
/// path cannot reproduce (explicit percent-encoding the path
/// round-trip never emits) still comes back verbatim.
#[test]
fn answers_echo_the_client_uri_verbatim() {
    let mut session = Session::new();
    let path = std::env::temp_dir().join(format!("ds+lsp-{}.ds", std::process::id()));
    let uri = lsp::Url::from_file_path(&path).expect("an absolute path has a URI");
    let spelled = lsp::Url::parse(&uri.as_str().replace('+', "%2B"))
        .expect("the percent-encoded spelling parses");
    assert_ne!(
        spelled.as_str(),
        uri.as_str(),
        "the test needs a spelling the path round-trip cannot reproduce"
    );
    let file = session
        .open(
            &spelled.to_file_path().expect("the spelling decodes"),
            spelled.clone(),
            "const one = 1\nconst two = one\n",
        )
        .expect("the document opens");
    let locations = session.definition(file, 1, 13).expect("the pass runs");
    assert_eq!(locations.len(), 1, "{locations:?}");
    assert_eq!(locations[0].uri, spelled);
}

/// The linked publish answers every class over one resolution: a
/// linked member's consume-mode parameter moves the caller's binding,
/// so the affine class refuses the second use — a refusal the
/// package-free query values cannot see (the name is unknown there),
/// the seam the publish once split across.
#[test]
fn the_linked_publish_answers_the_affine_class_over_one_resolution() {
    let mut session = world_import_session();
    let file = open(
        &mut session,
        "main.ds",
        concat!(
            "import @lib (take)\n",
            "fn probe() -> int {\n",
            "  const s = file_handle { fd: 1 }\n",
            "  const a = take(s)\n",
            "  const b = take(s)\n",
            "  a + b\n",
            "}\n",
        ),
    );
    let diags = session.diagnostics(file).expect("the pass runs");
    let moved = diags
        .iter()
        .find(|diag| diag.message.contains("no longer usable"))
        .expect("the second use refuses: the linked consume moved the binding");
    assert!(moved.message.contains("`s`"), "{}", moved.message);
}

/// A session whose import tier serves one `@lib` member: `take`, a
/// consume-parameter function the link pass binds through the
/// document's own import row. The declaring member is not an open
/// document, so its span is a placeholder the class filters drop.
fn world_import_session() -> Session {
    let imports: ImportProvider = std::sync::Arc::new(
        |doc: &Path,
         asts: &[std::sync::Arc<ds_parse::Ast>],
         _files: &mut dyn ds_diag::LinkFiles| {
            if doc.file_name().is_none_or(|name| name != "main.ds") {
                return None;
            }
            // The written signature types the linked call and carries
            // the affine layer's pass mode: the consume parameter moves
            // the caller's binding. The fixture's own spans never render
            // (the declaring member is not an open document).
            let mut fixture = ds_diag::Files::new();
            // `file_handle` is the ambient's own non-copyable struct, so
            // the consumer's resolution knows the parameter's type and
            // the affine layer tracks its moves.
            let fixture_file = fixture.add_source("lib.ds", "fn take(v: file_handle) -> int\n");
            let fixture_ast = ds_parse::parse(&fixture, fixture_file).expect("the fixture parses");
            let Some(take) = fixture_ast
                .blocks
                .iter()
                .flat_map(|block| block.items.iter())
                .find_map(|item| match &item.kind {
                    ds_parse::ItemKind::Fn(decl) => Some(decl),
                    _ => None,
                })
            else {
                panic!("the fixture declares a fn");
            };
            let params = take
                .params
                .iter()
                .map(|param| ds_check::ParamSig {
                    name: param.name.name.clone(),
                    span: param.name.span,
                    mode: ds_parse::ParamMode::Consume(param.span),
                    ty: param.ty.clone(),
                    default: None,
                })
                .collect();
            let generics = take
                .generics
                .iter()
                .map(|param| ds_check::GenericParam {
                    name: param.name.name.clone(),
                    span: param.name.span,
                    bound: param.bound.clone(),
                })
                .collect();
            let sig = std::sync::Arc::new(ds_check::FnSig {
                generics,
                params,
                ret: take.ret.clone(),
                bind: None,
            });
            let entry = ds_check::ForeignEntry {
                name: "take".to_owned(),
                vis: ds_check::Vis::Pub,
                kind: ds_check::ForeignKind::Fn,
                generic: false,
                defaulted: false,
                decl_span: Span::new(FileId::new(u32::MAX), 0, 5),
                sig: Some(sig),
                row: ds_check::EffectRow::PURE,
                caps: 0,
                value: None,
                ty: None,
                link: 0,
                origin: None,
                func: None,
                std: false,
            };
            let surface = ds_check::ImportSurface::Linked(ds_check::MemberSurface {
                templates: Vec::new(),
                entries: vec![entry],
                impls: Vec::new(),
                inherent: Vec::new(),
                tags: Vec::new(),
            });
            let mut imports = ImportGraph::new();
            for ast in asts {
                for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
                    if let ds_parse::ItemKind::Import(import) = &item.kind {
                        imports.add(import.span, surface.clone());
                    }
                }
            }
            (!imports.is_empty()).then_some(imports)
        },
    );
    Session::with_providers(Providers {
        surfaces: no_surface(),
        imports,
        link_names: no_link_names(),
    })
}
