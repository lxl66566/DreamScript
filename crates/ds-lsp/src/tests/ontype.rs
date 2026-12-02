use super::*;

/// Applies one edit list to the document's source.
fn apply(session: &Session, file: FileId, edits: &[lsp::TextEdit]) -> String {
    let files = session.db.files();
    let mut out = files.source(file).to_owned();
    for edit in edits.iter().rev() {
        let start =
            convert::offset(files, file, edit.range.start, convert::Encoding::Utf16) as usize;
        let end = convert::offset(files, file, edit.range.end, convert::Encoding::Utf16) as usize;
        out.replace_range(start..end, &edit.new_text);
    }
    out
}

/// A newline typed inside a declaration body formats the enclosing
/// declaration: the body's mis-indentation repairs through one edit
/// whose range starts past the shared header — never a
/// whole-document edit — and applying it yields the canonical form.
#[test]
fn on_type_newline_formats_the_enclosing_declaration() {
    let mut session = Session::new();
    let source = "fn area(width: int) -> int {\nconst s = width\ns\n}\n";
    let file = open(&mut session, "a.ds", source);
    // Enter typed at the end of the first body line: the cursor
    // opens the next line inside the body.
    let edits = session
        .on_type_format(file, 2, 0, "\n")
        .expect("the pass runs")
        .expect("the parse is clean");
    assert_eq!(edits.len(), 1, "{edits:?}");
    // The shared header stays out of the edit: it starts on the
    // first body line, not at the document start.
    assert_eq!(edits[0].range.start.line, 1, "{edits:?}");
    assert_eq!(edits[0].range.start.character, 0, "{edits:?}");
    assert_eq!(
        apply(&session, file, &edits),
        "fn area(width: int) -> int {\n  const s = width\n  s\n}\n"
    );
}

/// A `}` closing a declaration formats that declaration alone: the
/// header's spacing and the body's indent repair, and a
/// mis-formatted neighbor stays untouched (the region discipline).
#[test]
fn on_type_brace_formats_the_closed_declaration() {
    let mut session = Session::new();
    let source = "const  one=1\nfn  greet( name:string ) ->string{\n\"hi\"\n}";
    let file = open(&mut session, "a.ds", source);
    // The typed `}` closes the fn; the cursor sits right behind it.
    let edits = session
        .on_type_format(file, 3, 1, "}")
        .expect("the pass runs")
        .expect("the parse is clean");
    assert_eq!(edits.len(), 1, "{edits:?}");
    assert_eq!(
        apply(&session, file, &edits),
        "const  one=1\nfn greet(name: string) -> string {\n  \"hi\"\n}",
        "the closed declaration repairs, the neighbor keeps its own form"
    );
}

/// A region already carrying the canonical form answers no edits,
/// not an identity edit; so do an unregistered trigger character and
/// a newline in the whitespace between declarations (no region names
/// the position).
#[test]
fn on_type_answers_no_edits_when_nothing_changes() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "fn area(width: int) -> int {\n  const s = width\n  s\n}\n",
    );
    let edits = session
        .on_type_format(file, 2, 0, "\n")
        .expect("the pass runs")
        .expect("the parse is clean");
    assert!(edits.is_empty(), "an already-canonical region: {edits:?}");
    let edits = session
        .on_type_format(file, 2, 0, ";")
        .expect("the pass runs")
        .expect("the parse is clean");
    assert!(edits.is_empty(), "an unregistered trigger: {edits:?}");
    let other = open(&mut session, "b.ds", "const one = 1\n\n\nconst two = 2\n");
    let edits = session
        .on_type_format(other, 2, 0, "\n")
        .expect("the pass runs")
        .expect("the parse is clean");
    assert!(
        edits.is_empty(),
        "a gap position names no region: {edits:?}"
    );
}

/// A poisoned parse answers no edits: broken code never reformats
/// the valid declarations around it (the whole-document formatter
/// refuses the same tree).
#[test]
fn on_type_poisoned_parse_answers_no_edits() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const one = 1\nconst broken = ,\n");
    match session.on_type_format(file, 1, 15, "\n") {
        Ok(None) => {},
        other => panic!("a poisoned parse answers no edits: {other:?}"),
    }
}
