use super::*;

/// Hover answers the checked type at the position, rendered through
/// the analysis universe, with the definition's effect row.
#[test]
fn hover_answers_the_checked_type() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const msg: string = \"hi\"\n");
    // The position sits inside the string literal (chars 21..25),
    // whose checked type is the ambient's `string`.
    let answer = session
        .hover(&doc_path("a.ds"), file, 0, 22)
        .expect("the pass runs")
        .expect("the string literal covers the position");
    assert!(answer.contents.contains("string"), "{}", answer.contents);
    assert!(answer.contents.contains("~ pure"), "{}", answer.contents);
}

/// Hovering an ambient name answers its `.dsi` signature spelling —
/// the line `ds info` prints for the declaration — ahead of the
/// checked-expression answer.
#[test]
fn hover_answers_the_dsi_signature_of_an_ambient_name() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "const n = 255\nconst text: string = n.hex()\n",
    );
    // `hex` sits at chars 23..26 of the second line; the cursor lands
    // on its `e`.
    let answer = session
        .hover(&doc_path("a.ds"), file, 1, 24)
        .expect("the pass runs")
        .expect("the call covers the position");
    assert!(
        answer.contents.contains("fn hex(self) -> string"),
        "{}",
        answer.contents
    );
    // The checked-expression answer still follows the signature.
    assert!(answer.contents.contains("string"), "{}", answer.contents);
}

/// Hovering a use of another user document's `pub` declaration
/// answers its signature spelling; the defining document stays
/// unopened, so the declaration's own parse still serves the line.
#[test]
fn hover_answers_the_dsi_signature_across_documents() {
    let mut session = Session::new();
    open(
        &mut session,
        "lib.ds",
        "pub fn open_api(mut xs: list[int]) -> int | none {\n  first(xs)\n}\n",
    );
    let user = open(
        &mut session,
        "main.ds",
        "fn main() -> int | none {\n  open_api([1])\n}\n",
    );
    // `open_api` sits at line 1 chars 2..10; the cursor lands on its `p`.
    let answer = session
        .hover(&doc_path("main.ds"), user, 1, 5)
        .expect("the pass runs")
        .expect("the call covers the position");
    assert!(
        answer
            .contents
            .contains("pub fn open_api(mut xs: list[int]) -> int | none"),
        "{}",
        answer.contents
    );
}

/// Hovering a `pub` declaration carrying a `///` doc run answers
/// the run's lines after the signature spelling, before the checked
/// type.
#[test]
fn hover_answers_the_doc_run_of_a_pub_declaration() {
    let mut session = Session::new();
    open(
        &mut session,
        "lib.ds",
        "/// Doubles the word.\n/// The second line of the run.\npub fn twice(x: int) -> int { x \
         + x }\n",
    );
    let user = open(&mut session, "main.ds", "const four: int = twice(2)\n");
    // `twice` sits at chars 21..26; the cursor lands on its `w`.
    let answer = session
        .hover(&doc_path("main.ds"), user, 0, 22)
        .expect("the pass runs")
        .expect("the call covers the position");
    assert!(
        answer.contents.contains("pub fn twice(x: int) -> int"),
        "{}",
        answer.contents
    );
    assert!(
        answer
            .contents
            .contains("Doubles the word.\nThe second line of the run."),
        "the doc run renders between the signature and the type: {}",
        answer.contents
    );
    assert!(answer.contents.contains("int"), "{}", answer.contents);
}

/// Hovering a member call selects the member's own declaration: an
/// impl function's signature and `///` doc run answer the hover.
#[test]
fn hover_answers_the_doc_run_of_a_member() {
    let mut session = Session::new();
    open(
        &mut session,
        "lib.ds",
        concat!(
            "pub struct point { x: int, y: int }\n",
            "impl point {\n",
            "  /// The squared distance from the origin.\n",
            "  fn norm2(self) -> int { self.x * self.x + self.y * self.y }\n",
            "}\n",
        ),
    );
    let user = open(
        &mut session,
        "main.ds",
        "fn f(p: point) -> int { p.norm2() }\n",
    );
    // `norm2` sits at chars 27..32; the cursor lands on its `o`.
    let answer = session
        .hover(&doc_path("main.ds"), user, 0, 29)
        .expect("the pass runs")
        .expect("the member call covers the position");
    assert!(
        answer.contents.contains("fn norm2(self) -> int"),
        "{}",
        answer.contents
    );
    assert!(
        answer
            .contents
            .contains("The squared distance from the origin."),
        "the member's doc run renders: {}",
        answer.contents
    );
    assert!(answer.contents.contains("int"), "{}", answer.contents);
}

/// Hovering a use of an `@std` member answers the member's
/// signature and `///` doc run — the swept source's own text, served
/// through the session's ambient parse.
#[test]
fn hover_answers_the_doc_of_a_std_member() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "fn f(xs: list[int]) -> int { xs.len() }\n",
    );
    // `len` sits at chars 32..35; the cursor lands on its `e`.
    let answer = session
        .hover(&doc_path("a.ds"), file, 0, 33)
        .expect("the pass runs")
        .expect("the member call covers the position");
    assert!(
        answer.contents.contains("fn len(self) -> int"),
        "{}",
        answer.contents
    );
    assert!(
        answer.contents.contains("The element count."),
        "the @std member's doc run serves hover: {}",
        answer.contents
    );
}

/// Hovering a use of an `@std` free declaration answers the
/// declaration's signature and `///` doc run.
#[test]
fn hover_answers_the_doc_of_a_std_declaration() {
    let mut session = Session::new();
    let file = open(&mut session, "a.ds", "const t = read_file(\"a\")\n");
    // `read_file` sits at chars 10..19; the cursor lands on its `a`.
    let answer = session
        .hover(&doc_path("a.ds"), file, 0, 12)
        .expect("the pass runs")
        .expect("the call covers the position");
    assert!(
        answer
            .contents
            .contains("pub extern fn read_file(path: string) -> string | io_err"),
        "{}",
        answer.contents
    );
    assert!(
        answer
            .contents
            .contains("One file's whole text, or its io failure."),
        "the @std declaration's doc run serves hover: {}",
        answer.contents
    );
}

/// A non-exported declaration has no `.dsi` line: hovering a use of
/// it answers the checked expression alone, never a guessed surface
/// (`pub(pkg)` and private names stay out of the .dsi).
#[test]
fn hover_stays_honest_for_non_exported_declarations() {
    let mut session = Session::new();
    let file = open(
        &mut session,
        "a.ds",
        "fn hidden() -> int {\n  7\n}\n\nfn main() -> int {\n  hidden()\n}\n",
    );
    // `hidden` in main's body sits at line 5 chars 2..8; the cursor
    // lands on its `i`.
    let answer = session
        .hover(&doc_path("a.ds"), file, 5, 4)
        .expect("the pass runs")
        .expect("the call covers the position");
    assert!(
        !answer.contents.contains("pub "),
        "a private fn renders no .dsi line: {}",
        answer.contents
    );
    assert!(answer.contents.contains("int"), "{}", answer.contents);
}

/// Hovering a name an import selects — a use the session's
/// package-free resolution leaves unknown — answers the linked
/// tier's `.dsi` line from the embedder's provider, at the use and
/// at the selection itself alike.
#[test]
fn hover_answers_a_linked_names_signature() {
    let mut session = linking_session();
    let file = open(
        &mut session,
        "main.ds",
        "import @lib (pick)\n\nfn main() -> int {\n  pick(3)\n}\n",
    );
    // `pick` in the body sits at line 3 chars 2..6; the cursor lands
    // on its `i`.
    let answer = session
        .hover(&doc_path("main.ds"), file, 3, 4)
        .expect("the pass runs")
        .expect("the linked tier answers");
    assert!(
        answer.contents.contains("pub fn pick(n: int) -> int"),
        "{}",
        answer.contents
    );
    assert!(
        answer
            .contents
            .contains("The identity: the number back, unchanged."),
        "the artifact's doc run answers beside the line: {}",
        answer.contents
    );
    // the selection in the import row answers the same line
    let answer = session
        .hover(&doc_path("main.ds"), file, 0, 15)
        .expect("the pass runs")
        .expect("the selection answers");
    assert!(
        answer.contents.contains("pub fn pick(n: int) -> int"),
        "{}",
        answer.contents
    );
}

/// Hover's effect row reads the linked bundle's own effects pass —
/// the one resolution the checked type beside it answers: an
/// import-bound call's row is the imported member's carried row, what
/// the package-free query values cannot answer (their resolution
/// leaves the callee unknown, so their pass records a pure row at the
/// call), the split the publish path healed.
#[test]
fn hover_answers_the_linked_bundles_effect_row() {
    let mut session = member_import_session(
        "fn ask() -> int\n",
        ds_check::EffectRow::of(ds_check::Effect::World),
    );
    let file = open(
        &mut session,
        "main.ds",
        "import @lib (ask)\nfn probe() -> int {\n  ask()\n}\n",
    );
    // `ask` sits at line 2 chars 2..5; the cursor lands on its `s`.
    let answer = session
        .hover(&doc_path("main.ds"), file, 2, 3)
        .expect("the pass runs")
        .expect("the linked call covers the position");
    assert!(answer.contents.contains("int"), "{}", answer.contents);
    assert!(
        answer.contents.contains("~ world"),
        "the imported member's carried row answers: {}",
        answer.contents
    );
    assert!(
        !answer.contents.contains("~ pure"),
        "the package-free pass's pure row never answers: {}",
        answer.contents
    );
}

/// The linked tier never displaces the session's own answers: an
/// ambient name resolves through the ambient's parse and keeps its
/// own `.dsi` line even when a provider offers a bogus one for the
/// same name, and a word no import selects answers nothing.
#[test]
fn the_linked_tier_never_displaces_resolution() {
    let mut session = Session::with_linked(std::sync::Arc::new(|_doc, link| {
        (link == "@std").then(|| {
            std::sync::Arc::new(LinkedSurface {
                signatures: std::collections::HashMap::from([(
                    "str".to_owned(),
                    "pub fn str(s: bogus) -> bogus".to_owned(),
                )]),
                docs: std::collections::HashMap::new(),
                declarations: std::collections::HashMap::new(),
            })
        })
    }));
    let file = open(&mut session, "a.ds", "const text: string = str(1)\n");
    let answer = session
        .hover(&doc_path("a.ds"), file, 0, 22)
        .expect("the pass runs")
        .expect("the ambient name answers");
    assert!(
        answer
            .contents
            .contains("pub extern fn str[t](v: t) -> string"),
        "the ambient path answers through the ambient's own parse: {}",
        answer.contents
    );
    assert!(
        !answer.contents.contains("bogus"),
        "the provider never displaces a resolved name: {}",
        answer.contents
    );
    // a word no import selects answers no `.dsi` line: an unresolved
    // name's hover keeps whatever checked-expression answer covers it
    // (here the enclosing body's annotated type) and never a
    // provider's guess
    let file = open(&mut session, "c.ds", "fn main() -> int {\n  nowhere\n}\n");
    let answer = session
        .hover(&doc_path("c.ds"), file, 1, 4)
        .expect("the pass runs");
    if let Some(answer) = answer {
        assert!(
            !answer.contents.contains("pub "),
            "an unknown name no import selects renders no surface line: {}",
            answer.contents
        );
    }
}

/// Two open members importing one name from different packages: the
/// hovered document's own import is the binder the checker would
/// resolve, whichever member was opened first.
#[test]
fn the_hovered_documents_own_import_binds_the_linked_name() {
    let mut session = Session::with_linked(std::sync::Arc::new(|_doc, link| {
        let line = match link {
            "@first" => "pub fn pick(n: int) -> int",
            "@second" => "pub fn pick(s: string) -> string",
            _ => return None,
        };
        Some(std::sync::Arc::new(LinkedSurface {
            signatures: std::collections::HashMap::from([("pick".to_owned(), line.to_owned())]),
            docs: std::collections::HashMap::new(),
            declarations: std::collections::HashMap::new(),
        }))
    }));
    // The other member opens first, binding `pick` elsewhere: the
    // hovered document's own row still answers its own package.
    let _ = open(&mut session, "other.ds", "import @first (pick)\n");
    let file = open(
        &mut session,
        "main.ds",
        "import @second (pick)\n\nfn main() -> int {\n  pick(\"a\")\n}\n",
    );
    let answer = session
        .hover(&doc_path("main.ds"), file, 3, 4)
        .expect("the pass runs")
        .expect("the linked tier answers");
    assert!(
        answer.contents.contains("pub fn pick(s: string) -> string"),
        "the document's own import binds the name: {}",
        answer.contents
    );
}

/// A hover answers the edited package's model, never the pre-edit one:
/// the declaration tier reads the link pass stamped at the engine
/// revision, so a sibling member's save re-keys it.
#[test]
fn hover_answers_the_edited_model() {
    let mut session = Session::new();
    open(
        &mut session,
        "lib.ds",
        "/// Old.\npub fn twice(x: int) -> int { x + x }\n",
    );
    let user = open(&mut session, "main.ds", "const four: int = twice(2)\n");
    // `twice` sits at chars 18..23; the cursor lands on its `i`.
    let answer = session
        .hover(&doc_path("main.ds"), user, 0, 20)
        .expect("the pass runs")
        .expect("the call covers the position");
    assert!(answer.contents.contains("Old."), "{}", answer.contents);
    assert!(
        answer.contents.contains("fn twice(x: int) -> int"),
        "{}",
        answer.contents
    );
    // The same package's sibling member is edited: the signature and
    // the doc run both move.
    session
        .set(
            &doc_path("lib.ds"),
            "/// New.\npub fn twice(x: string) -> int { 0 }\n",
        )
        .expect("the edit runs");
    let answer = session
        .hover(&doc_path("main.ds"), user, 0, 20)
        .expect("the pass runs")
        .expect("the call still covers the position");
    assert!(
        answer.contents.contains("fn twice(x: string) -> int"),
        "the edited signature answers: {}",
        answer.contents
    );
    assert!(
        answer.contents.contains("New."),
        "the edited doc run answers: {}",
        answer.contents
    );
    assert!(
        !answer.contents.contains("Old."),
        "the pre-edit doc run never answers: {}",
        answer.contents
    );
}
