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

/// The pooled pair's spelling resolves through the ambient in the
/// editor like the other surface members: the document checks clean.
#[test]
fn the_pooled_spelling_resolves_in_the_document() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "pooled.ds",
        "fn main() -> list[int] {\n  const xs = [1, 2]\n  xs.par_map((x: int) => x * 2)\n}\n",
    );
    let diags = session.diagnostics(file).expect("the pass runs");
    assert!(diags.is_empty(), "{diags:?}");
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

/// Eviction retires a document like a close does: the table's rows
/// leave and the content empties with them, so an evicted file stops
/// contributing declarations and a later document may reuse its names.
/// The registration that met the cap answers the evicted document's
/// URI, which is what the protocol layer drops its own entry with.
#[test]
fn an_evicted_document_retires_its_declarations() {
    let mut session = Session::new();
    let evicted_uri =
        lsp::Url::parse("file:///tmp/ds_lsp_evicted.ds").expect("the test URI parses");
    session
        .open(
            &doc_path("d0000.ds"),
            evicted_uri.clone(),
            "const zero = 0\n",
        )
        .expect("the document opens");
    for i in 1..DOCS_CAP {
        open(&mut session, &format!("d{i:04}.ds"), "const one = 1\n");
    }
    let uri = lsp::Url::parse("file:///tmp/ds_lsp_session.ds").expect("the test URI parses");
    let opened = session
        .open(
            &doc_path(&format!("d{DOCS_CAP:04}.ds")),
            uri,
            "const one = 1\n",
        )
        .expect("the document opens");
    assert_eq!(
        opened,
        Some(evicted_uri),
        "the open that met the cap names the retired document"
    );
    assert!(
        session.file(&doc_path("d0000.ds")).is_none(),
        "the oldest registration left the table"
    );
    let fresh = open(&mut session, "fresh.ds", "const zero = 9\n");
    let diags = session.diagnostics(fresh).expect("the pass runs");
    assert!(
        diags.is_empty(),
        "the evicted file's declarations stay retired: {diags:?}"
    );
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
    let decoded = spelled.to_file_path().expect("the spelling decodes");
    session
        .open(
            &decoded,
            spelled.clone(),
            "const one = 1\nconst two = one\n",
        )
        .expect("the document opens");
    let file = session
        .file(&decoded)
        .expect("the open registers the document");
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
    member_import_session(
        "fn take(v: file_handle) -> int\n",
        ds_check::EffectRow::PURE,
    )
}

/// Opens the `@lib`-importing document under one more staged library
/// root, the multi-root pins' other folder.
fn open_in_root(session: &mut Session, root: &Path, name: &str) -> FileId {
    let uri = lsp::Url::parse("file:///tmp/ds_lsp_session.ds").expect("the test URI parses");
    let full = root.join(name);
    session
        .open(&full, uri, "import @lib (take)\n")
        .expect("the other root's document opens");
    session
        .file(&full)
        .expect("the other root's open registers the document")
}

/// The linking cache holds the live roots, not one slot: a session
/// alternating two folders answers each root from its held pass, so
/// an unchanged root never re-links.
#[test]
fn alternating_roots_serve_held_linkings() {
    let mut session = world_import_session();
    let a = open(&mut session, "main.ds", "import @lib (take)\n");
    let other = staged_library_root();
    let b = open_in_root(&mut session, &other, "main.ds");
    session.diagnostics(a).expect("the first root's pass runs");
    assert_eq!(session.link_passes, 1, "the first root links once");
    session.diagnostics(b).expect("the second root's pass runs");
    assert_eq!(session.link_passes, 2, "the second root links once");
    session
        .diagnostics(a)
        .expect("the first root answers again");
    session
        .diagnostics(b)
        .expect("the second root answers again");
    assert_eq!(
        session.link_passes, 2,
        "the held roots serve the alternation without re-linking"
    );
}

/// The linking cache stays bounded: the least recently served root
/// leaves when the live roots meet the cap, so its next request
/// rebuilds it while the fresher ones stay held.
#[test]
fn the_linking_cache_stays_bounded() {
    let mut session = world_import_session();
    let mut files = vec![open(&mut session, "main.ds", "import @lib (take)\n")];
    for _ in 1..=LINKING_ROOTS_CAP {
        let root = staged_library_root();
        files.push(open_in_root(&mut session, &root, "main.ds"));
    }
    for &file in &files {
        session.diagnostics(file).expect("the pass runs");
    }
    assert_eq!(
        session.link_passes,
        files.len(),
        "each live root links exactly once"
    );
    session
        .diagnostics(files[0])
        .expect("the evicted root's pass runs");
    assert_eq!(
        session.link_passes,
        files.len() + 1,
        "the root past the cap rebuilt"
    );
    session
        .diagnostics(*files.last().unwrap())
        .expect("the freshest root answers");
    assert_eq!(
        session.link_passes,
        files.len() + 1,
        "the fresher roots stay held"
    );
}

/// A session whose import tier answers every open document carrying an
/// import row: the composition pins' gate, where the row carrier and
/// the demanding document need not be the same file. The served member
/// is the plain `take`, whose name no fixture document uses.
fn nested_member_session() -> Session {
    member_import_session_where(
        "fn take(v: int) -> int\n",
        ds_check::EffectRow::PURE,
        |_doc| true,
    )
}

/// The linked composition admits every held document below the root,
/// not only the documents beside it: a nested member's import row keys
/// the root file's unit graph, so the root demand links once — the
/// same member set a run of the package walks — and references over
/// the nested member's `pub` name answer its declaring location.
#[test]
fn the_linked_composition_admits_nested_members() {
    let mut session = nested_member_session();
    open(
        &mut session,
        "sub/util.ds",
        "import @lib (take)\npub fn deep(x: int) -> int { take(x) }\n",
    );
    let root = open(&mut session, "main.ds", "const a = deep(3)\n");
    session.diagnostics(root).expect("the pass runs");
    assert_eq!(
        session.link_passes, 1,
        "the nested member's row keys the root file's unit graph"
    );
    // `deep`'s use sits at line 0 chars 10..14. The declaration rides
    // the answer, sorted ahead of the use by the nested document's
    // earlier registration: its `pub fn deep` sits at line 1
    // chars 7..11.
    let locations = session
        .references(root, 0, 12, true)
        .expect("the pass runs");
    assert_eq!(locations.len(), 2, "{locations:?}");
    assert_eq!(locations[0].range.start.line, 1);
    assert_eq!(locations[0].range.start.character, 7);
    assert_eq!(locations[1].range.start.line, 0);
}

/// Two package roots in one session hold separate package contexts: a
/// same-named declaration in each root is no duplicate (each root's
/// diagnostics stay its own), a use's definition in one root answers
/// that root's table and never the other root's member, a name only
/// the other root declares answers no definition here, and the other
/// root's hover serves its own signature line beside the same-named
/// pair.
#[test]
fn two_roots_answer_their_own_tables_and_never_each_others() {
    let mut session = Session::new();
    // Root A: the harness manifest root. `solo` names a member root A
    // never declares; `probe` names one both roots declare.
    let a = open(
        &mut session,
        "main.ds",
        "pub fn probe() -> int { 1 }\nconst pick = solo()\nconst own = probe()\n",
    );
    // Root B: the alternation's other folder, the same names beside
    // one only B declares.
    let other = staged_library_root();
    let b = open_under(
        &mut session,
        &other,
        "main.ds",
        concat!(
            "pub fn solo() -> int { 1 }\n",
            "pub fn probe() -> int { 2 }\n",
            "const pick = solo()\n",
            "const own = probe()\n",
        ),
    );
    // Each root's diagnostics stay its own: A reports exactly the
    // unknown `solo` (never a duplicate of B's `probe`), B reports
    // nothing at all.
    let da = session.diagnostics(a).expect("the first root's pass runs");
    let db_ = session.diagnostics(b).expect("the second root's pass runs");
    assert!(
        da.iter().any(|diag| diag.message.contains("solo")),
        "the unknown name refuses: {da:?}"
    );
    assert!(
        da.iter().all(|diag| diag.message.contains("solo")),
        "every refusal is A's own unknown name, never B's duplicate: {da:?}"
    );
    assert!(db_.is_empty(), "{db_:?}");
    // A definition of `solo` in root A answers nothing: B's member
    // never leaks in.
    let solo_in_a = session.definition(a, 1, 15).expect("the pass runs");
    assert!(solo_in_a.is_empty(), "{solo_in_a:?}");
    // A definition of `probe` in root A answers A's declaration (its
    // file's line 0); the same use in root B answers B's declaration
    // (its file's line 1) — neither root reads the other's table.
    let probe_in_a = session.definition(a, 2, 15).expect("the pass runs");
    assert_eq!(probe_in_a.len(), 1, "{probe_in_a:?}");
    assert_eq!(probe_in_a[0].range.start.line, 0);
    assert_eq!(probe_in_a[0].range.start.character, 7);
    let probe_in_b = session.definition(b, 3, 15).expect("the pass runs");
    assert_eq!(probe_in_b.len(), 1, "{probe_in_b:?}");
    assert_eq!(probe_in_b[0].range.start.line, 1);
    assert_eq!(probe_in_b[0].range.start.character, 7);
    // Root B's hover over its `solo` use serves B's own signature line.
    let answer = session
        .hover(&other.join("main.ds"), b, 2, 15)
        .expect("the pass runs")
        .expect("the declared name covers the position");
    assert!(
        answer.contents.contains("pub fn solo() -> int"),
        "{}",
        answer.contents
    );
    // Root A's hover over its `probe` use serves A's own signature
    // line, the checked answer riding the same root's tables.
    let own = session
        .hover(&doc_path("main.ds"), a, 2, 15)
        .expect("the pass runs")
        .expect("the declared name covers the position");
    assert!(
        own.contents.contains("pub fn probe() -> int"),
        "{}",
        own.contents
    );
}

/// A nested member opened directly composes every held document below
/// its own directory — the sibling beside it and the member one level
/// deeper — never the package above it: the deeper sibling's import
/// row keys the nested document's unit graph, and the beside sibling's
/// `pub` name answers the nested use's declaration.
#[test]
fn a_nested_member_composes_its_siblings() {
    let mut session = nested_member_session();
    open(
        &mut session,
        "sub/peer.ds",
        "pub fn deep(x: int) -> int { x }\n",
    );
    open(
        &mut session,
        "sub/inner/row.ds",
        "import @lib (take)\nconst r = take(1)\n",
    );
    let nested = open(&mut session, "sub/user.ds", "const v = deep(2)\n");
    session.diagnostics(nested).expect("the pass runs");
    assert_eq!(
        session.link_passes, 1,
        "the deeper sibling's row keys the nested document's unit graph"
    );
    // `deep`'s use sits at line 0 chars 10..14. The declaration is the
    // beside sibling's `pub fn deep` at line 0 chars 7..11.
    let locations = session
        .references(nested, 0, 12, true)
        .expect("the pass runs");
    assert_eq!(locations.len(), 2, "{locations:?}");
    assert_eq!(locations[0].range.start.line, 0);
    assert_eq!(locations[0].range.start.character, 7);
    assert_eq!(locations[1].range.start.line, 0);
}

/// A cancel on the script entry's chain publishes in the member whose
/// own span carries it: the entry `main` in one document follows a
/// plain same-package callee into the member document, and the
/// placement refusal's primary label answers that document's publish —
/// the same gate the check verb reports (the DS2064 class).
#[test]
fn an_entry_chain_cancel_publishes_in_the_declaring_member() {
    let mut session = Session::new();
    open(&mut session, "main.ds", "fn main() {\n  helper()\n}\n");
    let member = open(
        &mut session,
        "helper.ds",
        "pub fn helper() {\n  cancel(net_err::timeout)\n}\n",
    );
    let diags = session.diagnostics(member).expect("the pass runs");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0]
            .message
            .contains("runs on the script entry's own fiber"),
        "{}",
        diags[0].message
    );
    assert_eq!(diags[0].range.start.line, 1, "{diags:?}");
    // the entry document publishes the same refusal: the reach's
    // secondary label names the entry itself
    let entry = session.file(&doc_path("main.ds")).expect("the doc holds");
    let entry_diags = session.diagnostics(entry).expect("the pass runs");
    assert_eq!(entry_diags.len(), 1, "{entry_diags:?}");
    assert!(
        entry_diags[0]
            .message
            .contains("runs on the script entry's own fiber"),
        "{}",
        entry_diags[0].message
    );
}

/// A cancel inside a nursery's spawned body answers its own boundary in
/// the linked member too: the entry reaches the plain callee, the site
/// sits under a `spawn` inside a `nursery` block, and neither document
/// publishes the placement refusal.
#[test]
fn a_nursery_spawned_cancel_publishes_nothing() {
    let mut session = Session::new();
    let entry = open(&mut session, "main.ds", "fn main() {\n  run_child()\n}\n");
    let member = open(
        &mut session,
        "child.ds",
        "pub fn run_child() -> net_err | none {\n  nursery {\n    spawn { child() }\n  }\n  \
         none\n}\n\nfn child() -> net_err | none {\n  cancel(net_err::timeout)\n  none\n}\n",
    );
    let entry_diags = session.diagnostics(entry).expect("the pass runs");
    assert!(
        entry_diags.is_empty(),
        "the entry publishes nothing: {entry_diags:?}"
    );
    let member_diags = session.diagnostics(member).expect("the pass runs");
    assert!(
        member_diags.is_empty(),
        "the spawned site's member publishes nothing: {member_diags:?}"
    );
}

/// The linked pass answers the placement gate over its own bundle: the
/// import row keys the link pass, the entry chain crosses the held
/// documents' plain callee, and the refusal publishes at the site's own
/// document — never from the query values' second resolution.
#[test]
fn the_linked_pass_publishes_the_entry_chain_cancel() {
    let mut session = member_import_session("fn pick(n: int) -> int\n", ds_check::EffectRow::PURE);
    let file = open(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nfn helper() {\n  cancel(net_err::timeout)\n}\n\nfn main() {\n  \
         helper()\n}\n",
    );
    let diags = session.diagnostics(file).expect("the pass runs");
    assert_eq!(session.link_passes, 1, "the import row keys the link pass");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0]
            .message
            .contains("runs on the script entry's own fiber"),
        "{}",
        diags[0].message
    );
}
