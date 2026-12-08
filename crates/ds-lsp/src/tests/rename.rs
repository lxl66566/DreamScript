use super::*;
use crate::worker::RenameAnswer;

/// Definition follows the resolution side table to the defining name
/// occurrence, as a location in the same document.
#[test]
fn definition_answers_the_defining_name() {
    let mut session = Session::new();
    // An absolute path: the client's file:// URIs always decode to
    // absolute on-disk paths, and the definition answer needs the
    // reverse mapping.
    let path = std::env::temp_dir().join(format!("ds_lsp_definition-{}.ds", std::process::id()));
    let uri = lsp::Url::from_file_path(&path).expect("an absolute path has a URI");
    session
        .open(
            &path,
            uri.clone(),
            "fn greet(name: string) -> string { name }\nconst shout = greet(\"hi\")\n",
        )
        .expect("the document opens");
    let file = session
        .file(&path)
        .expect("the open registers the document");
    // Position inside the `greet` use of the second line.
    let locations = session.definition(file, 1, 16).expect("the pass runs");
    assert_eq!(locations.len(), 1, "{locations:?}");
    // The defining `greet` sits on line 1 (0-based 0) at chars 3..9
    // of the same document.
    assert_eq!(locations[0].uri, uri);
    assert_eq!(locations[0].range.start.line, 0);
    assert_eq!(locations[0].range.start.character, 3);
    assert_eq!(locations[0].range.end.character, 8);
}

/// Definition answers the served declaring fact of an import-bound
/// use: the `.dsi` declaration's member location, the served span
/// verified against the member file's own text — and a name nothing
/// binds answers nothing, the session fabricates no location.
#[test]
fn definition_answers_a_linked_names_declaration() {
    // The declaring member lives on disk at the path the served fact
    // addresses: `pick` occupies chars 7..11 of its own line.
    let member =
        std::env::temp_dir().join(format!("ds_lsp_linked_decl-{}-lib.ds", std::process::id()));
    std::fs::write(&member, "pub fn pick(n: int) -> int { n }\n").expect("the member writes");
    let member_uri = lsp::Url::from_file_path(&member).expect("the member carries a URI");
    let surface = std::sync::Arc::new(LinkedSurface {
        signatures: std::collections::HashMap::from([(
            "pick".to_owned(),
            "pub fn pick(n: int) -> int".to_owned(),
        )]),
        docs: std::collections::HashMap::new(),
        declarations: std::collections::HashMap::from([("pick".to_owned(), LinkedDeclaration {
            path: member.clone(),
            start: 7,
            end: 11,
            kind: LinkedKind::Fn,
            uses: Vec::new(),
        })]),
    });
    let mut session = Session::with_linked(std::sync::Arc::new(move |_doc: &Path, link: &str| {
        (link == "@lib").then(|| surface.clone())
    }));
    let file = open(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nfn main() -> int {\n  pick(3)\n}\n",
    );
    // `pick` in the body sits at line 3 chars 2..6; the cursor lands
    // on its `i`.
    let locations = session.definition(file, 3, 4).expect("the pass runs");
    assert_eq!(locations.len(), 1, "{locations:?}");
    assert_eq!(locations[0].uri, member_uri);
    assert_eq!(locations[0].range.start.line, 0);
    assert_eq!(locations[0].range.start.character, 7);
    assert_eq!(locations[0].range.end.character, 11);
    // the selection in the import row answers the same declaration
    let locations = session.definition(file, 0, 14).expect("the pass runs");
    assert_eq!(locations.len(), 1, "{locations:?}");
    assert_eq!(locations[0].uri, member_uri);

    // a name no import row selects and the resolution cannot bind
    // answers nothing
    let other = open(&mut session, "other.ds", "const out = wander(1)\n");
    let locations = session.definition(other, 0, 12).expect("the pass runs");
    assert!(locations.is_empty(), "{locations:?}");
}

/// Opens one document under its own URI spelling, so answers
/// distinguish files: the staged library root's own path, so the
/// per-document URI names the one namespace the scenarios share.
fn open_uri(session: &mut Session, path: &str, text: &str) -> (FileId, lsp::Url) {
    let full = library_path(path);
    let uri = lsp::Url::from_file_path(&full).expect("the staged path carries a file URI");
    session
        .open(&full, uri.clone(), text)
        .expect("the document opens");
    let file = session
        .file(&full)
        .expect("the open registers the document");
    (file, uri)
}

/// References answer every use resolving to the same target across
/// documents, plus the declaration when asked, and never another
/// scope's same-named target.
#[test]
fn references_answer_across_documents_and_skip_same_named_targets() {
    let mut session = Session::new();
    let (_a, uri_a) = open_uri(
        &mut session,
        "a.ds",
        "const base = 1\nfn uses() -> int { base }\n",
    );
    let (b, uri_b) = open_uri(
        &mut session,
        "b.ds",
        "const copy = base\nfn shadows(base: int) -> int { base }\n",
    );
    // The position sits on b's use of a's definition.
    let locations = session.references(b, 0, 14, true).expect("the pass runs");
    let got: Vec<(lsp::Url, lsp::Position)> = locations
        .iter()
        .map(|location| (location.uri.clone(), location.range.start))
        .collect();
    assert_eq!(
        got,
        vec![
            (uri_a.clone(), lsp::Position::new(0, 6)),
            (uri_a.clone(), lsp::Position::new(1, 19)),
            (uri_b.clone(), lsp::Position::new(0, 13)),
        ],
        "the declaration and both uses answer, sorted by file"
    );
    // Without the declaration only the uses answer.
    let locations = session.references(b, 0, 14, false).expect("the pass runs");
    assert_eq!(locations.len(), 2, "{locations:?}");
    // References on the parameter answer the binder and its body use
    // alone, both inside b, never the package definition's uses.
    let locations = session.references(b, 1, 13, true).expect("the pass runs");
    assert!(
        locations.iter().all(|location| location.uri == uri_b),
        "the parameter's references stay in its own file: {locations:?}"
    );
    let got: Vec<lsp::Position> = locations
        .iter()
        .map(|location| location.range.start)
        .collect();
    assert_eq!(
        got,
        vec![lsp::Position::new(1, 11), lsp::Position::new(1, 31)],
        "the binder and its own use only"
    );
}

/// Rename answers a plain identifier substitution over the
/// declaration and every use, across documents, from both the
/// declaration and a use.
#[test]
fn rename_edits_the_declaration_and_every_use() {
    let mut session = Session::new();
    let (a, uri_a) = open_uri(
        &mut session,
        "a.ds",
        "const base = 1\nfn uses() -> int { base }\n",
    );
    let (b, uri_b) = open_uri(&mut session, "b.ds", "const copy = base\n");
    // Prepare from the declaration answers its range and spelling.
    match session.prepare_rename(a, 0, 8).expect("the pass runs") {
        RenameAnswer::Prepare(range, name) => {
            assert_eq!(name, "base");
            assert_eq!(
                range,
                lsp::Range::new(lsp::Position::new(0, 6), lsp::Position::new(0, 10))
            );
        },
        other => panic!("the declaration prepares: {other:?}"),
    }
    // Rename from the use in b answers the same edit set.
    match session
        .rename(b, 0, 14, "foundation")
        .expect("the pass runs")
    {
        RenameAnswer::Edit(edit) => {
            let changes = edit.changes.expect("the edit carries changes");
            let a_edits = &changes[&uri_a];
            assert_eq!(a_edits.len(), 2, "{a_edits:?}");
            assert_eq!(
                a_edits[0].range,
                lsp::Range::new(lsp::Position::new(0, 6), lsp::Position::new(0, 10))
            );
            assert_eq!(
                a_edits[1].range,
                lsp::Range::new(lsp::Position::new(1, 19), lsp::Position::new(1, 23))
            );
            assert_eq!(a_edits[0].new_text, "foundation");
            let b_edits = &changes[&uri_b];
            assert_eq!(b_edits.len(), 1, "{b_edits:?}");
            assert_eq!(
                b_edits[0].range,
                lsp::Range::new(lsp::Position::new(0, 13), lsp::Position::new(0, 17))
            );
        },
        other => panic!("the use renames: {other:?}"),
    }
}

/// Rename of a local answers the binder and its uses, including
/// every or-pattern alternative of the binder's scope.
#[test]
fn rename_edits_a_local_binder_and_its_uses() {
    let mut session = Session::new();
    let (a, uri_a) = open_uri(
        &mut session,
        "a.ds",
        "fn pick(v: int) -> int {\n  match v { a | a => a }\n}\n",
    );
    for (line, character) in [(1, 12), (1, 21)] {
        match session
            .rename(a, line, character, "both")
            .expect("the pass runs")
        {
            RenameAnswer::Edit(edit) => {
                let edits = &edit.changes.expect("the edit carries changes")[&uri_a];
                // Both alternatives bind one name, so all three
                // occurrences edit from either the binder or the use:
                // the two binders and the body use.
                assert_eq!(edits.len(), 3, "{edits:?}");
                let starts: Vec<lsp::Position> =
                    edits.iter().map(|edit| edit.range.start).collect();
                assert_eq!(starts, vec![
                    lsp::Position::new(1, 12),
                    lsp::Position::new(1, 16),
                    lsp::Position::new(1, 21),
                ]);
            },
            other => panic!("the binder and the use rename alike: {other:?}"),
        }
    }
}

/// Rename of a registered member covers its own declaration, every
/// impl of its trait, its qualified `Trait::f` use, and the dot-call
/// sites the checker's type-directed selection names — across
/// documents, from the declaration and the call site alike.
#[test]
fn rename_edits_a_member_declaration_impls_and_call_sites() {
    let mut session = Session::new();
    let (a, uri_a) = open_uri(
        &mut session,
        "a.ds",
        concat!(
            "trait pretty {\n",
            "  fn show(self) -> string { \"pretty\" }\n",
            "}\n",
            "struct dot { v: int }\n",
        ),
    );
    let (b, uri_b) = open_uri(
        &mut session,
        "b.ds",
        concat!(
            "impl pretty for dot {\n",
            "  fn show(self) -> string { \"dot\" }\n",
            "}\n",
            "fn render(d: dot) -> string {\n",
            "  pretty::show(d)\n",
            "}\n",
            "fn call(d: dot) -> string {\n",
            "  d.show()\n",
            "}\n",
        ),
    );
    // Prepare at the dot-call names the callee and its spelling.
    match session.prepare_rename(b, 7, 6).expect("the pass runs") {
        RenameAnswer::Prepare(range, name) => {
            assert_eq!(name, "show");
            assert_eq!(
                range,
                lsp::Range::new(lsp::Position::new(7, 4), lsp::Position::new(7, 8))
            );
        },
        other => panic!("a selected dot-call prepares: {other:?}"),
    }
    for (file, line, character) in [(b, 7, 6), (b, 4, 10), (a, 1, 6), (b, 1, 6)] {
        match session
            .rename(file, line, character, "display")
            .expect("the pass runs")
        {
            RenameAnswer::Edit(edit) => {
                let changes = edit.changes.expect("the edit carries changes");
                let a_edits = &changes[&uri_a];
                assert_eq!(a_edits.len(), 1, "{a_edits:?}");
                assert_eq!(
                    a_edits[0].range,
                    lsp::Range::new(lsp::Position::new(1, 5), lsp::Position::new(1, 9)),
                    "the trait member declaration renames"
                );
                let b_edits = &changes[&uri_b];
                assert_eq!(b_edits.len(), 3, "{b_edits:?}");
                assert_eq!(
                    b_edits[0].range,
                    lsp::Range::new(lsp::Position::new(1, 5), lsp::Position::new(1, 9)),
                    "the impl's member renames"
                );
                assert_eq!(
                    b_edits[1].range,
                    lsp::Range::new(lsp::Position::new(4, 10), lsp::Position::new(4, 14)),
                    "the qualified use renames"
                );
                assert_eq!(
                    b_edits[2].range,
                    lsp::Range::new(lsp::Position::new(7, 4), lsp::Position::new(7, 8)),
                    "the dot-call renames"
                );
                assert_eq!(a_edits[0].new_text, "display");
            },
            other => panic!("every member occurrence renames from {other:?}"),
        }
    }
    // References at the dot-call answer the same set, the declaration
    // side included when asked: the trait member, the impl member, the
    // qualified use, and the call site.
    let locations = session.references(b, 7, 6, true).expect("the pass runs");
    let got: Vec<(lsp::Url, lsp::Position)> = locations
        .iter()
        .map(|location| (location.uri.clone(), location.range.start))
        .collect();
    assert_eq!(
        got,
        vec![
            (uri_a.clone(), lsp::Position::new(1, 5)),
            (uri_b.clone(), lsp::Position::new(1, 5)),
            (uri_b.clone(), lsp::Position::new(4, 10)),
            (uri_b.clone(), lsp::Position::new(7, 4)),
        ],
        "the declaration side, the qualified use, and the call site answer"
    );
    let locations = session.references(b, 7, 6, false).expect("the pass runs");
    assert_eq!(locations.len(), 2, "{locations:?}");
}

/// Rename of a receiverless inherent member covers its declaration
/// and its type-keyed call site (the bare type name as the
/// receiver), from either side.
#[test]
fn rename_edits_a_receiverless_member_and_its_type_keyed_call() {
    let mut session = Session::new();
    let (a, uri_a) = open_uri(
        &mut session,
        "a.ds",
        concat!(
            "struct point { x: int }\n",
            "impl point {\n",
            "  fn origin_x() -> int { 0 }\n",
            "}\n",
            "const fixed = point.origin_x()\n",
        ),
    );
    for (line, character) in [(2, 6), (4, 22)] {
        match session
            .rename(a, line, character, "x0")
            .expect("the pass runs")
        {
            RenameAnswer::Edit(edit) => {
                let edits = &edit.changes.expect("the edit carries changes")[&uri_a];
                assert_eq!(edits.len(), 2, "{edits:?}");
                let starts: Vec<lsp::Position> =
                    edits.iter().map(|edit| edit.range.start).collect();
                assert_eq!(
                    starts,
                    vec![lsp::Position::new(2, 5), lsp::Position::new(4, 20)],
                    "the declaration and the type-keyed call edit alike"
                );
            },
            other => panic!("the receiverless member renames: {other:?}"),
        }
    }
}

/// Rename over a `#[derive(show)]` type edits only the written
/// occurrences: the derive's synthesized impl mints its name uses
/// inside the attributed declaration's own bytes, and every recorded
/// position carrying none of the declaration's written spans drops —
/// the attribute's bytes stay, and every emitted edit slices the old
/// name whole.
#[test]
fn rename_over_a_derived_type_never_edits_the_attribute() {
    let mut session = Session::new();
    let src = concat!(
        "#[derive(show)]\n",
        "struct pt { v: int }\n",
        "\n",
        "fn main() -> string {\n",
        "  const p: pt = pt { v: 1 }\n",
        "  p.show()\n",
        "}\n",
    );
    let (a, uri_a) = open_uri(&mut session, "a.ds", src);
    match session.rename(a, 1, 8, "point").expect("the pass runs") {
        RenameAnswer::Edit(edit) => {
            let edits = &edit.changes.expect("the edit carries changes")[&uri_a];
            assert_eq!(edits.len(), 3, "{edits:?}");
            let starts: Vec<lsp::Position> = edits.iter().map(|edit| edit.range.start).collect();
            assert_eq!(
                starts,
                vec![
                    lsp::Position::new(1, 7),
                    lsp::Position::new(4, 11),
                    lsp::Position::new(4, 16),
                ],
                "the declaration and the two written uses edit, the attribute's bytes never"
            );
            // every edit slices the old name out of the very source
            // the client applies it to
            let lines: Vec<&str> = src.split('\n').collect();
            for edit in edits {
                assert_eq!(edit.range.start.line, edit.range.end.line, "{edits:?}");
                let line = lines[edit.range.start.line as usize];
                assert_eq!(
                    &line[edit.range.start.character as usize..edit.range.end.character as usize],
                    "pt",
                    "{edits:?}"
                );
            }
            // applying the set bottom-up renames the written
            // occurrences and leaves `#[derive(show)]` alone
            let line_start = |text: &str, line: u32| -> usize {
                text.split('\n')
                    .take(line as usize)
                    .map(|l| l.len() + 1)
                    .sum()
            };
            let mut applied = src.to_owned();
            for edit in edits.iter().rev() {
                let start = line_start(&applied, edit.range.start.line)
                    + edit.range.start.character as usize;
                let end =
                    line_start(&applied, edit.range.end.line) + edit.range.end.character as usize;
                applied.replace_range(start..end, &edit.new_text);
            }
            assert_eq!(
                applied,
                concat!(
                    "#[derive(show)]\n",
                    "struct point { v: int }\n",
                    "\n",
                    "fn main() -> string {\n",
                    "  const p: point = point { v: 1 }\n",
                    "  p.show()\n",
                    "}\n",
                )
            );
        },
        other => panic!("the derived type renames: {other:?}"),
    }
    // references answer the same written set, and a cursor inside the
    // attribute names nothing: the minted use at those bytes is
    // synthesized source
    let locations = session.references(a, 1, 8, true).expect("the pass runs");
    assert_eq!(locations.len(), 3, "{locations:?}");
    assert!(
        locations
            .iter()
            .all(|location| location.range.start.line != 0),
        "no reference lands in the attribute: {locations:?}"
    );
    match session.prepare_rename(a, 0, 7).expect("the pass runs") {
        RenameAnswer::Refused(_) => {},
        other => panic!("the attribute's bytes name nothing: {other:?}"),
    }
}

/// Rename refuses honestly: positions on no name, ambient names,
/// extern names, ambient members, ambiguous dot-calls, and
/// non-identifiers.
#[test]
fn rename_refusals_answer_honestly() {
    let mut session = Session::new();
    let (a, _uri) = open_uri(
        &mut session,
        "a.ds",
        concat!(
            "const big = max(1, 2)\n",
            "extern fn foreign(x: int) -> int\n",
            "const text: string = \"hi\"\n",
            "const shown = text.show()\n",
            "trait a { fn f(self) -> int { 1 } }\n",
            "trait b { fn f(self) -> int { 2 } }\n",
            "tag unit\n",
            "impl a for unit { fn f(self) -> int { 1 } }\n",
            "impl b for unit { fn f(self) -> int { 2 } }\n",
            "const v = unit\n",
            "const n = v.f()\n",
        ),
    );
    // A position on the `const` keyword names nothing.
    match session.prepare_rename(a, 0, 2).expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("names no definition or use"), "{message}");
        },
        other => panic!("a keyword position refuses: {other:?}"),
    }
    // The ambient's `max` names a stdlib definition: no open
    // document can edit it, and both rename requests refuse with
    // the same message.
    match session.prepare_rename(a, 0, 12).expect("the pass runs") {
        RenameAnswer::Refused(message) => assert!(message.contains("ambient"), "{message}"),
        other => panic!("an ambient name refuses: {other:?}"),
    }
    match session.rename(a, 0, 12, "renamed").expect("the pass runs") {
        RenameAnswer::Refused(message) => assert!(message.contains("ambient"), "{message}"),
        other => panic!("an ambient name refuses the rename: {other:?}"),
    }
    // An extern's own declaration position refuses: extern names are
    // platform link spellings.
    match session.rename(a, 1, 12, "renamed").expect("the pass runs") {
        RenameAnswer::Refused(message) => assert!(message.contains("extern"), "{message}"),
        other => panic!("an extern name refuses: {other:?}"),
    }
    // A trait member of the ambient (selected at the dot-call
    // through the checker's own instance solve) lives in the stdlib
    // source: no open document can edit it, and both requests refuse.
    match session.prepare_rename(a, 3, 20).expect("the pass runs") {
        RenameAnswer::Refused(message) => assert!(message.contains("ambient"), "{message}"),
        other => panic!("an ambient member refuses: {other:?}"),
    }
    match session.rename(a, 3, 20, "renamed").expect("the pass runs") {
        RenameAnswer::Refused(message) => assert!(message.contains("ambient"), "{message}"),
        other => panic!("an ambient member refuses the rename: {other:?}"),
    }
    // A dot-call whose candidate set even type-direction cannot
    // settle (two traits claiming the same member name for one
    // receiver) failed its own check, so it names no member.
    match session.rename(a, 10, 12, "renamed").expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("did not settle"), "{message}");
        },
        other => panic!("an ambiguous dot-call refuses: {other:?}"),
    }
    // A fresh name must be a fresh identifier.
    match session.rename(a, 0, 8, "bad name").expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("not a fresh identifier"), "{message}");
        },
        other => panic!("a malformed name refuses: {other:?}"),
    }
    match session.rename(a, 0, 8, "match").expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("not a fresh identifier"), "{message}");
        },
        other => panic!("a keyword name refuses: {other:?}"),
    }
}

/// A name a dependency package exports refuses the rename, naming
/// the declaring package: that package's own files are no open
/// documents and the dependents referencing the name carry no loaded
/// analysis, so the cross-package edit set is not derivable.
#[test]
fn rename_refuses_a_dependency_export_naming_its_package() {
    let mut session = linking_session();
    let (file, uri) = open_uri(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nconst base = 1\nfn uses() -> int {\n  base + pick(3)\n}\n",
    );
    // The selection, the use, and the position just past the name
    // refuse alike, both requests carrying the same message.
    for (line, character) in [(0, 15), (4, 10), (4, 13)] {
        match session
            .prepare_rename(file, line, character)
            .expect("the pass runs")
        {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("@lib"), "{message}");
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("the dependency's export refuses: {other:?}"),
        }
        match session
            .rename(file, line, character, "take")
            .expect("the pass runs")
        {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("@lib"), "{message}");
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("the dependency's export refuses the rename: {other:?}"),
        }
    }
    // A name the session resolves beside the import keeps the
    // single-package answer: the local binding and its own use edit
    // alone.
    match session
        .rename(file, 2, 8, "foundation")
        .expect("the pass runs")
    {
        RenameAnswer::Edit(edit) => {
            let changes = edit.changes.expect("the edit carries changes");
            assert_eq!(changes.len(), 1, "{changes:?}");
            let edits = &changes[&uri];
            assert_eq!(edits.len(), 2, "{edits:?}");
            assert_eq!(edits[0].range.start, lsp::Position::new(2, 6));
            assert_eq!(edits[1].range.start, lsp::Position::new(4, 2));
        },
        other => panic!("a local name renames: {other:?}"),
    }
}

/// A word only another open member's import selects serves hover
/// through the cross-document fallback, and rename answers the same
/// resolution: the cross-package refusal naming the declaring package,
/// never the "names no definition or use" refusal.
#[test]
fn rename_refuses_a_name_bound_by_another_members_import() {
    let mut session = linking_session();
    // The selection sits in the other member alone: the hovered
    // document's own import rows select nothing.
    let _ = open(&mut session, "other.ds", "import @lib (pick)\n");
    let (file, _uri) = open_uri(
        &mut session,
        "main.ds",
        "fn uses() -> int {\n  pick(3)\n}\n",
    );
    // The use sits at line 1 chars 2..6; the cursor lands on its `i`.
    match session.prepare_rename(file, 1, 4).expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("@lib"), "{message}");
            assert!(message.contains("cross-package"), "{message}");
        },
        other => panic!("the other member's import names the package: {other:?}"),
    }
    match session.rename(file, 1, 4, "take").expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("@lib"), "{message}");
            assert!(message.contains("cross-package"), "{message}");
        },
        other => panic!("the cross-package edit refuses: {other:?}"),
    }
}

/// One session over a provider serving `pick`'s declaring fact: the
/// declaring member at `path` with the served uses beside it.
fn declared_session(path: PathBuf, uses: Vec<LinkedUse>) -> Session {
    Session::with_linked(std::sync::Arc::new(move |_doc: &Path, link: &str| {
        let path = path.clone();
        let uses = uses.clone();
        (link == "@lib").then(move || {
            std::sync::Arc::new(LinkedSurface {
                signatures: std::collections::HashMap::from([(
                    "pick".to_owned(),
                    "pub fn pick(n: int) -> int".to_owned(),
                )]),
                docs: std::collections::HashMap::new(),
                declarations: std::collections::HashMap::from([(
                    "pick".to_owned(),
                    LinkedDeclaration {
                        path,
                        start: 7,
                        end: 11,
                        kind: LinkedKind::Fn,
                        uses,
                    },
                )]),
            })
        })
    }))
}

/// The full cross-package edit set: the declaring declaration's
/// member (a path no open document carries), the declaring package's
/// own use in a second member, the import row's selection, and the
/// import-bound use in the open document — one substitution over all
/// of them, the declaring members read from disk and every served
/// span verified against its text. Prepare answers the word's own
/// range and spelling at the same position.
#[test]
fn rename_serves_a_dependency_exports_full_edit_set() {
    let dir = std::env::temp_dir().join(format!("ds_lsp_rename_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the fixture directory creates");
    let lib = dir.join("lib.ds");
    let util = dir.join("util.ds");
    std::fs::write(&lib, "pub fn pick(n: int) -> int { n }\n")
        .expect("the declaring member writes");
    std::fs::write(&util, "pub fn use_pick() -> int {\n  pick(1)\n}\n")
        .expect("the using member writes");
    let mut session = declared_session(lib.clone(), vec![LinkedUse {
        path: util.clone(),
        start: 29,
        end: 33,
    }]);
    let (file, uri) = open_uri(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nconst base = 1\nfn uses() -> int {\n  base + pick(3)\n}\n",
    );
    match session.prepare_rename(file, 4, 10).expect("the pass runs") {
        RenameAnswer::Prepare(range, name) => {
            assert_eq!(range.start, lsp::Position::new(4, 9));
            assert_eq!(range.end, lsp::Position::new(4, 13));
            assert_eq!(name, "pick");
        },
        other => panic!("the served name prepares: {other:?}"),
    }
    match session.rename(file, 4, 10, "take").expect("the pass runs") {
        RenameAnswer::Edit(edit) => {
            let changes = edit.changes.expect("the edit carries changes");
            assert_eq!(changes.len(), 3, "{changes:?}");
            let lib_uri = lsp::Url::from_file_path(&lib).expect("the member URI parses");
            let lib_edits = &changes[&lib_uri];
            assert_eq!(lib_edits.len(), 1, "{lib_edits:?}");
            assert_eq!(lib_edits[0].range.start, lsp::Position::new(0, 7));
            assert_eq!(lib_edits[0].range.end, lsp::Position::new(0, 11));
            let util_uri = lsp::Url::from_file_path(&util).expect("the member URI parses");
            let util_edits = &changes[&util_uri];
            assert_eq!(util_edits.len(), 1, "{util_edits:?}");
            assert_eq!(util_edits[0].range.start, lsp::Position::new(1, 2));
            assert_eq!(util_edits[0].range.end, lsp::Position::new(1, 6));
            let main_edits = &changes[&uri];
            assert_eq!(main_edits.len(), 2, "{main_edits:?}");
            assert_eq!(main_edits[0].range.start, lsp::Position::new(0, 13));
            assert_eq!(main_edits[1].range.start, lsp::Position::new(4, 9));
        },
        other => panic!("the full set renames: {other:?}"),
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// The declaring member open as its own document: the declaration
/// binds through the package namespace, so the use position renames
/// through the ordinary single-package set, while the selection
/// position — which no session resolution names — rides the
/// cross-package pass and edits the selection row beside the
/// declaration and the use.
#[test]
fn rename_serves_the_selection_when_the_declaring_member_is_open() {
    let dir = std::env::temp_dir().join(format!("ds_lsp_rename_sel_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the fixture directory creates");
    let lib = dir.join("lib.ds");
    std::fs::write(&lib, "pub fn pick(n: int) -> int { n }\n")
        .expect("the declaring member writes");
    let mut session = declared_session(lib.clone(), Vec::new());
    let lib_uri = lsp::Url::from_file_path(&lib).expect("the member URI parses");
    session
        .open(&lib, lib_uri.clone(), "pub fn pick(n: int) -> int { n }\n")
        .expect("the declaring member opens");
    // The importing document sits beside the declaring member: one
    // root, one package namespace, the ordinary flow the pin protects
    // (a declaring member of another root binds through the import row
    // instead, and both positions ride the cross-package pass).
    let main = dir.join("main.ds");
    let uri = lsp::Url::from_file_path(&main).expect("the document URI parses");
    session
        .open(
            &main,
            uri.clone(),
            "import @lib (pick)\n\nconst base = 1\nfn uses() -> int {\n  base + pick(3)\n}\n",
        )
        .expect("the document opens");
    let file = session
        .file(&main)
        .expect("the open registers the document");
    // the use renames through the ordinary flow: the declaration and
    // the use alone, the selection row untouched
    match session.rename(file, 4, 10, "take").expect("the pass runs") {
        RenameAnswer::Edit(edit) => {
            let changes = edit.changes.expect("the edit carries changes");
            assert_eq!(changes.len(), 2, "{changes:?}");
            assert_eq!(changes[&lib_uri].len(), 1, "{changes:?}");
            assert_eq!(changes[&uri].len(), 1, "{changes:?}");
        },
        other => panic!("the open declaration renames in place: {other:?}"),
    }
    // the selection rides the cross-package pass: the declaration,
    // the selection, and the use the link pass proves
    match session.rename(file, 0, 14, "take").expect("the pass runs") {
        RenameAnswer::Edit(edit) => {
            let changes = edit.changes.expect("the edit carries changes");
            assert_eq!(changes.len(), 2, "{changes:?}");
            assert_eq!(changes[&lib_uri].len(), 1, "{changes:?}");
            let main_edits = &changes[&uri];
            assert_eq!(main_edits.len(), 2, "{main_edits:?}");
            assert_eq!(main_edits[0].range.start, lsp::Position::new(0, 13));
            assert_eq!(main_edits[1].range.start, lsp::Position::new(4, 9));
        },
        other => panic!("the selection renames across: {other:?}"),
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// Two packages binding the same spelling across the open documents:
/// the rows name different declarations, and the rename keeps its
/// refusal naming the position's own binding rather than guessing.
#[test]
fn rename_refuses_when_two_packages_bind_the_same_spelling() {
    let mut session = Session::with_linked(std::sync::Arc::new(|_doc: &Path, link: &str| {
        let line = match link {
            "@lib" => "pub fn pick(n: int) -> int",
            "@other" => "pub fn pick(s: string) -> string",
            _ => return None,
        };
        Some(std::sync::Arc::new(LinkedSurface {
            signatures: std::collections::HashMap::from([("pick".to_owned(), line.to_owned())]),
            docs: std::collections::HashMap::new(),
            declarations: std::collections::HashMap::from([(
                "pick".to_owned(),
                LinkedDeclaration {
                    path: PathBuf::from("/tmp/ds_lsp_ambiguous.ds"),
                    start: 7,
                    end: 11,
                    kind: LinkedKind::Fn,
                    uses: Vec::new(),
                },
            )]),
        }))
    }));
    let _ = open(&mut session, "other.ds", "import @other (pick)\n");
    let (file, _uri) = open_uri(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
    );
    match session.rename(file, 3, 4, "take").expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("@lib"), "{message}");
            assert!(message.contains("cross-package"), "{message}");
        },
        other => panic!("two bindings refuse: {other:?}"),
    }
}

/// A served declaration whose tier the session's analysis does not
/// record keeps the refusal — the type and binding tiers' occurrences
/// ride no value use table — and an extern declaration refuses with
/// the extern reason, both requests alike.
#[test]
fn rename_keeps_the_refusal_for_unserved_declaration_tiers() {
    let make = |kind| {
        Session::with_linked(std::sync::Arc::new(move |_doc: &Path, link: &str| {
            (link == "@lib").then(move || {
                std::sync::Arc::new(LinkedSurface {
                    signatures: std::collections::HashMap::from([(
                        "pick".to_owned(),
                        "pub fn pick(n: int) -> int".to_owned(),
                    )]),
                    docs: std::collections::HashMap::new(),
                    declarations: std::collections::HashMap::from([(
                        "pick".to_owned(),
                        LinkedDeclaration {
                            path: PathBuf::from("/tmp/ds_lsp_unserved.ds"),
                            start: 7,
                            end: 11,
                            kind,
                            uses: Vec::new(),
                        },
                    )]),
                })
            })
        }))
    };
    for kind in [LinkedKind::Type, LinkedKind::Binding] {
        let mut session = make(kind);
        let (file, _uri) = open_uri(
            &mut session,
            "main.ds",
            "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
        );
        match session.rename(file, 3, 4, "take").expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("tier {kind:?} keeps the refusal: {other:?}"),
        }
        match session.prepare_rename(file, 3, 4).expect("the pass runs") {
            RenameAnswer::Refused(message) => {
                assert!(message.contains("cross-package"), "{message}");
            },
            other => panic!("tier {kind:?} keeps the prepare refusal: {other:?}"),
        }
    }
    let mut session = make(LinkedKind::Extern);
    let (file, _uri) = open_uri(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
    );
    match session.rename(file, 3, 4, "take").expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("extern"), "{message}");
        },
        other => panic!("an extern declaration refuses: {other:?}"),
    }
}

/// A served span the member's own text refuses — a drifted declaring
/// member, or an unreadable one carrying a served use — keeps the
/// refusal: the session edits only what it proved.
#[test]
fn rename_keeps_the_refusal_when_a_served_span_refuses_its_text() {
    let dir = std::env::temp_dir().join(format!("ds_lsp_drift_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the fixture directory creates");
    let drifted = dir.join("lib.ds");
    std::fs::write(&drifted, "pub fn grab(n: int) -> int { n }\n")
        .expect("the drifted member writes");
    // the served span 7..11 names `grab` in the drifted text
    let mut session = declared_session(drifted, Vec::new());
    let (file, _uri) = open_uri(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
    );
    match session.rename(file, 3, 4, "take").expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("cross-package"), "{message}");
        },
        other => panic!("a drifted member refuses: {other:?}"),
    }
    drop(session);
    // the unreadable member: a served use whose path reads nothing
    // refuses the whole set, its declaring member proved and served
    let good = dir.join("good.ds");
    std::fs::write(&good, "pub fn pick(n: int) -> int { n }\n").expect("the proving member writes");
    let mut session = declared_session(good, vec![LinkedUse {
        path: dir.join("absent.ds"),
        start: 7,
        end: 11,
    }]);
    let (file, _uri) = open_uri(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nfn uses() -> int {\n  pick(3)\n}\n",
    );
    match session.rename(file, 3, 4, "take").expect("the pass runs") {
        RenameAnswer::Refused(message) => {
            assert!(message.contains("cross-package"), "{message}");
        },
        other => panic!("an unreadable member refuses: {other:?}"),
    }
    std::fs::remove_dir_all(&dir).ok();
}
