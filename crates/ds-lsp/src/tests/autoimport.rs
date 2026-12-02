use super::*;

/// The auto-import tier offers the exported ambient members behind an
/// unresolved typed prefix: each prefix-matching item carries the edit
/// that opens the document with the `@std` import row, and accepting
/// the offer leaves a document that checks clean. A private ambient
/// name — the scope answer still lists it — never carries an edit.
#[test]
fn auto_import_offers_the_exported_ambient_members() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "fn probe() -> json | parse_err {\n  parse\n}\n",
    );
    // The cursor sits right after the typed prefix `parse` on line 1.
    let items = session.completion(file, 1, 7).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "parse_json")
        .expect("the exported ambient member answers");
    let edits = item
        .additional_text_edits
        .as_ref()
        .expect("the offer imports");
    assert_eq!(edits.len(), 1, "{edits:?}");
    assert_eq!(
        edits[0].range,
        lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 0))
    );
    assert_eq!(edits[0].new_text, "import @std (parse_json)\n\n");
    // Accepting the offer — the client inserts the name and applies
    // the edit — parses and validates clean: the row selects a `pub`
    // ambient member.
    let accepted =
        "import @std (parse_json)\n\nfn probe() -> json | parse_err {\n  parse_json(\"{}\")\n}\n";
    session
        .set(Path::new("a.ds"), accepted)
        .expect("the accept applies");
    assert!(
        session.diagnostics(file).expect("the pass runs").is_empty(),
        "the imported document checks clean"
    );
    // The private ambient helper never carries an edit: the tier's
    // gate is the checker's own export predicate.
    let file = open(&mut session, "b.ds", "fn probe() -> int {\n  json_w\n}\n");
    let items = session.completion(file, 1, 8).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "json_ws")
        .expect("the scope answer still lists the private name");
    assert!(
        item.additional_text_edits.is_none(),
        "a private name never imports: {item:?}"
    );
}

/// The offer merges into a plain existing `@std` row instead of
/// duplicating it: the edit appends the name to the row's selection,
/// and the accepted document validates clean.
#[test]
fn auto_import_merges_into_a_plain_std_row() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "import @std/io (println)\nconst j = parse\n",
    );
    // The cursor sits right after the typed prefix on line 1.
    let items = session.completion(file, 1, 15).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "parse_json")
        .expect("the exported ambient member answers");
    let edits = item
        .additional_text_edits
        .as_ref()
        .expect("the offer imports");
    assert_eq!(
        edits[0].range,
        lsp::Range::new(lsp::Position::new(0, 23), lsp::Position::new(0, 23)),
        "the edit anchors after the row's last selection"
    );
    assert_eq!(edits[0].new_text, ", parse_json");
    let accepted = "import @std/io (println, parse_json)\nconst j = parse_json(\"{}\")\n";
    session
        .set(Path::new("a.ds"), accepted)
        .expect("the accept applies");
    assert!(
        session.diagnostics(file).expect("the pass runs").is_empty(),
        "the merged row checks clean"
    );
}

/// The tier stays off behind a resolved prefix (the typed prefix
/// names a visible name), an empty prefix, a member position, and a
/// row that already selects the name: the offers serve unknown bare
/// names alone.
#[test]
fn auto_import_stays_off_behind_resolved_positions() {
    let mut session = Session::new();
    // The file's row already selects `parse_json`: the item answers
    // plain, nothing to import.
    let file = open(
        &mut session,
        "a.ds",
        "import @std (parse_json)\n\nfn probe() -> string {\n  parse\n}\n",
    );
    let items = session.completion(file, 3, 7).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "parse_json")
        .expect("the name answers");
    assert!(
        item.additional_text_edits.is_none(),
        "an already-imported name carries no edit: {item:?}"
    );
    // A resolved prefix: the typed prefix spells the visible
    // `parse_json` itself.
    let file = open(&mut session, "b.ds", "const j = parse_json\n");
    let items = session.completion(file, 0, 20).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "parse_json")
        .expect("the name answers");
    assert!(
        item.additional_text_edits.is_none(),
        "a resolved prefix carries no edit: {item:?}"
    );
    // An empty prefix (the cursor before the word) attaches nothing.
    let file = open(&mut session, "c.ds", "const text: string = nope\n");
    let items = session.completion(file, 0, 21).expect("the pass runs");
    assert!(
        items
            .iter()
            .all(|item| item.additional_text_edits.is_none()),
        "{items:?}"
    );
    // A member position never takes the tier — the unchecked-dot
    // fallback included: importing a name serves no dot.
    let file = open(&mut session, "d.ds", "const broken = missing.par\n");
    let items = session.completion(file, 0, 24).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "parse_json")
        .expect("the scope answer serves the fallback");
    assert!(
        item.additional_text_edits.is_none(),
        "a member position carries no edit: {item:?}"
    );
}

/// A type position takes the tier over the type namespace alone: the
/// prefix-matching exported type carries the import edit, and no
/// value-namespace item does.
#[test]
fn auto_import_serves_type_positions() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "fn probe(x: file_han) -> int {\n  1\n}\n",
    );
    // The cursor sits right after `file_han` in the parameter's type.
    let items = session.completion(file, 0, 20).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "file_handle")
        .expect("the ambient type answers");
    let edits = item
        .additional_text_edits
        .as_ref()
        .expect("the offer imports");
    assert_eq!(edits[0].new_text, "import @std (file_handle)\n\n");
    assert!(
        items
            .iter()
            .all(|item| { item.additional_text_edits.is_none() || item.label == "file_handle" }),
        "only the type's own item carries the edit: {items:?}"
    );
}

/// The session registration (the production shape, the run path's
/// implicit resolution) resolves the migrated faces bare: a prefix
/// spelling a face names a visible name, so nothing imports, and a
/// hover over the bare use answers the ambient's own line. The
/// data-shaped members stay link-bound — the tier's members' table
/// serves their offers as their own items, and the session runs no
/// link pass, so an accepted row's validation stays in the graph's
/// compile (never asserted clean here). A row selecting a face
/// validates against the session namespace all the same.
#[test]
fn auto_import_serves_the_session_registration_like_the_run_path() {
    let mut session = Session::new();
    // A bare face use resolves with no import row: the implicit
    // resolution `ds run` serves, answered at the hover position.
    let file = open(
        &mut session,
        "a.ds",
        "fn label(s: string) -> string {\n  s.trim().to_upper()\n}\n",
    );
    // The cursor sits over the `s.trim()` call (line 1), whose
    // checked type the face's own composition answers.
    let hover = session
        .hover(Path::new("a.ds"), file, 1, 5)
        .expect("the hover pass runs")
        .expect("the bare face use answers");
    assert!(
        hover.contents.contains("string"),
        "the hover answers the face-composed type"
    );
    // A prefix spelling a face exactly names a visible name: the
    // scope answer lists it and nothing imports (the tier fires
    // behind an unresolved prefix alone).
    let file = open(
        &mut session,
        "b.ds",
        "fn shout() -> string {\n  str(1)\n}\n",
    );
    // The cursor sits right after the exact spelling `str`.
    let items = session.completion(file, 1, 5).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "str")
        .expect("the face is visible under the session registration");
    assert!(
        item.additional_text_edits.is_none(),
        "a resolved prefix carries no edit: {item:?}"
    );
    // A row selecting a face still validates: the session namespace
    // carries the face, so the forward-compatible spelling checks
    // clean exactly as the run path's graph-linked row would.
    let file = open(
        &mut session,
        "c.ds",
        "import @std (parse_json)\n\nfn port(t: string) -> int | parse_err {\n               \
         json_as_int(parse_json(t)?)\n}\n",
    );
    assert!(
        session.diagnostics(file).expect("the pass runs").is_empty(),
        "the face's row validates against the session namespace"
    );
    // The data-shaped members stay link-bound: the tier offers them
    // as their own items behind a typed prefix, the edit the import
    // row a declaring graph's link pass binds.
    let file = open(
        &mut session,
        "d.ds",
        "fn probe_urls() -> list[string] {\n  url\n}\n",
    );
    let items = session.completion(file, 1, 5).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "urls")
        .expect("the members' table offers the link-bound name");
    assert_eq!(
        item.additional_text_edits
            .as_ref()
            .expect("the offer imports")[0]
            .new_text,
        "import @std (urls)\n\n"
    );
}

/// The core-shaped registration (a declaring graph's ambient) carries
/// none of the migrated members: the tier's members' table serves
/// their offers there, each member joining the answer as its own item
/// behind any prefix it matches — an exact spelling included, since
/// the name stays unknown bare over the core. The ambient's own
/// members keep their offers, a row that already selects a member
/// answers none, and the session runs no link pass, so the row's own
/// validation stays in the graph's compile (never asserted clean
/// here).
#[test]
fn auto_import_offers_the_std_members_over_the_core_ambient() {
    let mut session = Session::over_core_ambient();
    // The exact spelling is the widening's own case: over the core
    // `row` is unknown bare, so the tier fires and offers the member.
    let file = open(&mut session, "a.ds", "fn probe(x: row) -> int {\n  1\n}\n");
    // The cursor sits right after `row` in the parameter's type.
    let items = session.completion(file, 0, 15).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "row")
        .expect("the members' table offers the unknown name");
    let edits = item
        .additional_text_edits
        .as_ref()
        .expect("the offer imports");
    assert_eq!(edits[0].new_text, "import @std (row)\n\n");
    // The member's own kind rides the item: an alias renders through
    // the protocol's struct kind.
    assert_eq!(item.kind, Some(lsp::CompletionItemKind::STRUCT));
    // The value-namespace member joins at a bare-name position the
    // same way, its fresh row opening the document.
    let file = open(
        &mut session,
        "b.ds",
        "fn probe() -> list[string] {\n  url\n}\n",
    );
    let items = session.completion(file, 1, 5).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "urls")
        .expect("the value member offers");
    let edits = item
        .additional_text_edits
        .as_ref()
        .expect("the offer imports");
    assert_eq!(
        edits[0].range,
        lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 0))
    );
    assert_eq!(edits[0].new_text, "import @std (urls)\n\n");
    // A row that already selects the member answers no edit: the
    // file imports it, the graph's link pass owning the binding.
    let file = open(
        &mut session,
        "c.ds",
        "import @std (row)\n\nfn probe(x: row) -> int {\n  1\n}\n",
    );
    let items = session.completion(file, 2, 15).expect("the pass runs");
    assert!(
        items.iter().all(|item| item.label != "row"),
        "an already-selected member offers nothing: {items:?}"
    );
    // The json face's members ride the composed half.
    let file = open(
        &mut session,
        "f.ds",
        "fn probe() -> string {\n  parse_js(\"[]\")\n}\n",
    );
    let items = session.completion(file, 1, 10).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "parse_json")
        .expect("the json face's member offers");
    assert_eq!(
        item.additional_text_edits
            .as_ref()
            .expect("the offer imports")[0]
            .new_text,
        "import @std (parse_json)\n\n"
    );
    // The ambient's own members keep their offers over the core: the
    // composed set's ambient half. `unwrap_or` is the representative
    // — the core option face's own seam, still core-owned and
    // importable after the collection seam's member migration.
    let file = open(
        &mut session,
        "d.ds",
        "fn probe() -> int {\n  unwrap_o(3)\n}\n",
    );
    let items = session.completion(file, 1, 10).expect("the pass runs");
    let item = items
        .iter()
        .find(|item| item.label == "unwrap_or")
        .expect("the ambient member answers");
    assert_eq!(
        item.additional_text_edits
            .as_ref()
            .expect("the offer imports")[0]
            .new_text,
        "import @std (unwrap_or)\n\n"
    );
}
