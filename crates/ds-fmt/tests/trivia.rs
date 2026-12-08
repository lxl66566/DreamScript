//! Trivia edge suite: comment attachment, blank-line collapsing, doc-comment
//! travel, `##` separator recovery, the nothing-is-dropped guarantee, and
//! the verbatim ranges an EOL fold must skip.

mod common;

use common::{check, fmt_once};
use ds_diag::Files;
use ds_fmt::{format_source, format_source_tracked};
use ds_parse::{Expr, ItemKind, TriviaKind, parse};

#[test]
fn line_comment_attaches_to_following_item() {
    assert_eq!(
        fmt_once("t.ds", "// about a\ntag a\n// about b\ntag b\n"),
        "// about a\ntag a\n// about b\ntag b\n"
    );
}

#[test]
fn same_line_comment_trails_its_item() {
    assert_eq!(
        fmt_once("t.ds", "tag a // done\ntag b\n"),
        "tag a // done\ntag b\n"
    );
}

#[test]
fn comment_run_keeps_order_before_item() {
    assert_eq!(
        fmt_once("t.ds", "// one\n// two\n/* three */\ntag a\n"),
        "// one\n// two\n/* three */\ntag a\n"
    );
}

#[test]
fn blank_line_runs_collapse_to_one() {
    assert_eq!(
        fmt_once(
            "t.ds",
            &"tag a\n\n\n\n\n<tag>\ntag b\n".replace("<tag>", "// gap")
        ),
        "tag a\n\n// gap\ntag b\n"
    );
    assert_eq!(
        fmt_once("t.ds", "tag a\n\n\nconst b = 1\n\n\n\nconst c = 2\n"),
        "tag a\n\nconst b = 1\n\nconst c = 2\n"
    );
}

#[test]
fn no_blank_between_adjacent_lines() {
    assert_eq!(fmt_once("t.ds", "tag a\ntag b\n"), "tag a\ntag b\n");
    // A trailing comment line then next item: adjacent, no blank injected.
    assert_eq!(
        fmt_once("t.ds", "tag a // x\ntag b\n"),
        "tag a // x\ntag b\n"
    );
}

/// Member lists follow the statement blank-line rule: at most one blank
/// line between members, kept when the source separates them, dropped at
/// the list's start and end. Struct fields, impl members, enum cases,
/// trait members, and match arms all ride the same element stream.
#[test]
fn member_lists_keep_the_statement_blank_rule() {
    // One blank kept where the source separates members.
    assert_eq!(
        fmt_once("t.ds", "struct s {\n  x: int\n\n  y: int\n}\n"),
        "struct s {\n  x: int\n\n  y: int\n}\n"
    );
    // A run of blanks between members collapses to one.
    assert_eq!(
        fmt_once("t.ds", "struct s {\n  x: int\n\n\n\n  y: int\n}\n"),
        "struct s {\n  x: int\n\n  y: int\n}\n"
    );
    // Adjacent members stay tight.
    assert_eq!(
        fmt_once("t.ds", "struct s {\n  x: int\n  y: int\n}\n"),
        "struct s {\n  x: int\n  y: int\n}\n"
    );
    // No blank at the list's start or end.
    assert_eq!(
        fmt_once("t.ds", "struct s {\n\n  x: int\n  y: int\n\n}\n"),
        "struct s {\n  x: int\n  y: int\n}\n"
    );
    // A blank above a member's doc run is the members' separation, kept
    // before the run that opens the member's print.
    assert_eq!(
        fmt_once(
            "t.ds",
            "struct s {\n  x: int\n\n  /// the y field\n  y: int\n}\n"
        ),
        "struct s {\n  x: int\n\n  /// the y field\n  y: int\n}\n"
    );
    // A loose comment between members migrates to the declaration's
    // tail, so its line never reads as the members' separation; a blank
    // above it is still the members' separation and keeps one blank.
    assert_eq!(
        fmt_once("t.ds", "struct s {\n  x: int\n  // note\n  y: int\n}\n"),
        "struct s {\n  x: int\n  y: int\n} // note\n"
    );
    // Impl members answer the same rule.
    assert_eq!(
        fmt_once(
            "t.ds",
            "impl t for s {\n  fn a(self) -> int { 0 }\n\n\n  fn b(self) -> int { 0 }\n\n}\n"
        ),
        "impl t for s {\n  fn a(self) -> int { 0 }\n\n  fn b(self) -> int { 0 }\n}\n"
    );
    // Enum cases, trait members, and match arms share the mechanism.
    assert_eq!(
        fmt_once("t.ds", "enum e {\n  a\n\n\n  b(int)\n}\n"),
        "enum e {\n  a\n\n  b(int)\n}\n"
    );
    assert_eq!(
        fmt_once(
            "t.ds",
            "trait t {\n  fn a(self) -> int\n\n  fn b(self) -> int\n}\n"
        ),
        "trait t {\n  fn a(self) -> int\n\n  fn b(self) -> int\n}\n"
    );
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn f() {\n  match x {\n    a => 1\n\n    _ => 0\n  }\n}\n"
        ),
        "fn f() {\n  match x {\n    a => 1\n\n    _ => 0\n  }\n}\n"
    );
    // The rule is a fixed point: every shape above re-formats unchanged
    // (check also re-parses and holds the comment and blank-line budgets).
    check("member_blank_keep", "struct s {\n  x: int\n\n  y: int\n}\n");
    check(
        "member_blank_collapse",
        "struct s {\n  x: int\n\n\n\n  y: int\n}\n",
    );
    check(
        "member_blank_edges",
        "struct s {\n\n  x: int\n  y: int\n\n}\n",
    );
    check(
        "member_blank_impl",
        "impl t for s {\n  fn a(self) -> int { 0 }\n\n  fn b(self) -> int { 0 }\n}\n",
    );
}

/// A statement's own leading comment run keeps the blank line the source put
/// between the run and the statement: the element separator probes the
/// statement's first token, the item-grain separator probes the item's, so a
/// blank line means the same thing in both element runs.
#[test]
fn a_statement_leading_comment_keeps_its_blank_line() {
    let src = "fn f() {\n  // note\n\n  g(a)\n}\n";
    common::check("statement_lead_blank", src);
    assert_eq!(fmt_once("t.ds", src), src);
    // The item-grain sibling keeps the same gap.
    let item = "tag a\n// note\n\ntag b\n";
    common::check("item_lead_blank", item);
    assert_eq!(fmt_once("t.ds", item), item);
    // A comment on the previous line keeps no blank line.
    assert_eq!(
        fmt_once("t.ds", "fn f() {\n  // note\n  g(a)\n}\n"),
        "fn f() {\n  // note\n  g(a)\n}\n"
    );
}

#[test]
fn doc_comments_travel_with_their_item() {
    let src = "/// doc for a\n// and a note\ntag a\ntag b\n";
    assert_eq!(
        fmt_once("t.ds", src),
        "/// doc for a\n// and a note\ntag a\ntag b\n"
    );
    // Attr sits between doc and item: attrs render above the decl, doc above
    // the attrs' position is preserved as leading trivia order.
    let src = "/// doc\n#[derive(show)]\ntag a\n";
    assert_eq!(fmt_once("t.ds", src), "/// doc\n#[derive(show)]\ntag a\n");
}

#[test]
fn doc_comments_stay_byte_stable_attached_or_loose() {
    // The doc slot is attachment data only: attached runs and runs a blank
    // line cut loose both print exactly where they stood.
    let src = "/// parses one row\nfn parse(s: string) -> int { 0 }\n/// loose\n\nfn other() -> \
               int { 1 }\n";
    assert_eq!(fmt_once("t.ds", src), src);
}

#[test]
fn block_local_fn_and_lambda_parameter_docs_open_the_signature() {
    // A block-local `fn` and a lambda carry no parse-layer parameter slot
    // either: the recovery reads the enclosing statement's deep trivia, so a
    // run above a parameter opens the list instead of riding the statement's
    // tail.
    let src = concat!(
        "fn f() {\n",
        "  fn g(\n",
        "    /// the x param\n",
        "    x: int,\n",
        "    /// the y param\n",
        "    y: int\n",
        "  ) -> int { x }\n",
        "  const h = (\n",
        "    /// the a param\n",
        "    a: int\n",
        "  ) => a\n",
        "  g(1, 2)\n",
        "}\n",
    );
    common::check("block_local_param_docs", src);
    assert_eq!(fmt_once("t.ds", src), src);
    // A docless block-local signature and lambda stay folded.
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn f() {\nfn g(\na: int,\n) -> int { a }\nconst h = (\na: int,\n) => a\n  g(1)\n}\n"
        ),
        "fn f() {\n  fn g(a: int) -> int { a }\n  const h = (a: int) => a\n  g(1)\n}\n"
    );
    // A run above the declaration line belongs to the declaration: it cannot
    // open the parameter list.
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn f() {\n  /// g doc\n  fn g(x: int) -> int { x }\n  g(1)\n}\n"
        ),
        "fn f() {\n  /// g doc\n  fn g(x: int) -> int { x }\n  g(1)\n}\n"
    );
    // A plain statement comment keeps the tail migration.
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn f() {\n  const h = (\n// note\na: int,\n) => a\n  h\n}\n"
        ),
        "fn f() {\n  const h = (a: int) => a // note\n  h\n}\n"
    );
}

#[test]
fn member_and_field_docs_print_where_they_stood() {
    // The member and field doc slots are the placement input at member
    // grain: an attached `///` run prints immediately above its member at
    // the member's indent, never migrating to the item's trailing line.
    assert_eq!(
        fmt_once(
            "t.ds",
            "trait animal {\n/// speaks\nfn speak(self) -> string\n}\n"
        ),
        "trait animal {\n  /// speaks\n  fn speak(self) -> string\n}\n"
    );
    assert_eq!(
        fmt_once(
            "t.ds",
            "struct point {\n/// x coord\nx: int\n/// y\ny: int\n}\n"
        ),
        "struct point {\n  /// x coord\n  x: int\n  /// y\n  y: int\n}\n"
    );
    // An impl member fn carries the same slot.
    assert_eq!(
        fmt_once(
            "t.ds",
            "impl animal for spot {\n/// the impl\nfn speak(self) -> string { \"\" }\n}\n"
        ),
        "impl animal for spot {\n  /// the impl\n  fn speak(self) -> string { \"\" }\n}\n"
    );
    // An enum-case payload field is the nested case: the doc sits at the
    // field's own indent inside the case's body.
    assert_eq!(
        fmt_once("t.ds", "enum shape {\npoint {\n/// radius\nr: int\n}\n}\n"),
        "enum shape {\n  point {\n    /// radius\n    r: int\n  }\n}\n"
    );
    // The run above a one-line member list attaches to every member on
    // the shared line; the expanded print renders it once, above the
    // first member.
    assert_eq!(
        fmt_once("t.ds", "struct point {\n/// shared\nx: int, y: int\n}\n"),
        "struct point {\n  /// shared\n  x: int\n  y: int\n}\n"
    );
    // A multi-line doc block keeps its whole run above the member.
    assert_eq!(
        fmt_once(
            "t.ds",
            "trait t {\n/// one\n/// two\nfn f(self) -> int\n}\n"
        ),
        "trait t {\n  /// one\n  /// two\n  fn f(self) -> int\n}\n"
    );
    // `////` is an ordinary comment: a separator line above a definition
    // survives formatting like any leading trivia.
    assert_eq!(
        fmt_once("t.ds", "//// section\ntag a\n"),
        "//// section\ntag a\n"
    );
}

#[test]
fn only_attached_member_docs_print_in_place() {
    // The placement input is the attached run alone: a plain interior
    // comment, a doc a blank line cut loose, and the comments no slot
    // owns (associated types, deinit members) keep the v1
    // interior-comment migration to the item's trailing line.
    assert_eq!(
        fmt_once(
            "t.ds",
            "struct point {\n/// x\nx: int\n// note\ny: int\n}\n"
        ),
        "struct point {\n  /// x\n  x: int\n  y: int\n} // note\n"
    );
    assert_eq!(
        fmt_once("t.ds", "struct point {\n/// loose\n\nx: int\n}\n"),
        "struct point {\n  x: int\n} // loose\n"
    );
    // A same-line comment after the closing brace still trails the item,
    // past the member docs that printed inside.
    assert_eq!(
        fmt_once("t.ds", "struct point {\n/// x\nx: int\n} // tail\n"),
        "struct point {\n  /// x\n  x: int\n} // tail\n"
    );
    // Members without a slot keep the migration for their docs.
    assert_eq!(
        fmt_once("t.ds", "struct s {\n/// no slot\ndeinit { 0\n}\n}\n"),
        "struct s {\n  deinit {\n    0\n  }\n} // no slot\n"
    );
}

#[test]
fn bare_case_docs_print_on_their_cases() {
    // A bare case carries no parse-layer doc slot, so the formatter
    // recovers its run from the item's deep trivia and prints it above
    // its own case line: no stacking under the enum's head doc, nothing
    // left detached behind the closing brace. The trailing case's run is
    // the one the tail migration used to detach after the brace.
    let src = concat!(
        "/// The document value's grammar shape.\n",
        "pub enum toml_kind {\n",
        "  /// A string.\n",
        "  t_string\n",
        "  /// An integer literal,\n",
        "  /// spelled in source order.\n",
        "  t_int\n",
        "  t_float\n",
        "  /// A table.\n",
        "  t_table\n",
        "}\n",
    );
    assert_eq!(fmt_once("t.ds", src), src);
    // A tuple-payload case recovers the same way: no payload field holds
    // a slot for it either.
    assert_eq!(
        fmt_once(
            "t.ds",
            "enum e {\n/// A pair.\npair(int, string)\nnone\n}\n"
        ),
        "enum e {\n  /// A pair.\n  pair(int, string)\n  none\n}\n"
    );
    // A case list with no docs keeps its bare rendering.
    assert_eq!(
        fmt_once("t.ds", "enum plain {\na\nb\n}\n"),
        "enum plain {\n  a\n  b\n}\n"
    );
    // The run rules are the parse layer's: a doc a blank line cut loose
    // and a plain interior comment keep the interior-comment migration,
    // the cut-loose doc line printing in the demoted plain spelling.
    assert_eq!(
        fmt_once("t.ds", "enum e {\n/// loose\n\na\n}\n"),
        "enum e {\n  a\n} // loose\n"
    );
    assert_eq!(
        fmt_once("t.ds", "enum e {\n// note\na\n}\n"),
        "enum e {\n  a\n} // note\n"
    );
    // The in-place placement round-trips idempotently.
    let once = fmt_once("t.ds", "enum e {\n/// two\n/// lines\na\n/// b\nb\n}\n");
    assert_eq!(fmt_once("t.ds", &once), once);
    assert_eq!(
        once,
        "enum e {\n  /// two\n  /// lines\n  a\n  /// b\n  b\n}\n"
    );
}

/// A `#[default]` attribute on a line of its own leaves the case name below
/// it: the `///` run above the attribute and the run between the attribute
/// and the name are both the case's (the canonical print joins the attribute
/// to the name), so both print above the case in source order. The second
/// run used to ride the enum's tail line, detached from its case.
#[test]
fn default_case_docs_print_on_their_cases() {
    let canonical = concat!(
        "enum e {\n",
        "  /// above the attribute\n",
        "  /// the case's own\n",
        "  #[default] big(int)\n",
        "  quiet\n",
        "}\n",
        "enum f {\n",
        "  /// the case's own\n",
        "  #[default] big(int)\n",
        "  small\n",
        "}\n",
        "enum g {\n",
        "  #[default] big(int)\n",
        "  quiet\n",
        "}\n",
    );
    common::check("default_case_docs", canonical);
    assert_eq!(fmt_once("t.ds", canonical), canonical);
    // The split spelling recovers the same placement: the run under the
    // attribute travels to the case it belongs to.
    let split = concat!(
        "enum e {\n",
        "#[default]\n",
        "/// the case's own\n",
        "big(int)\n",
        "quiet\n",
        "}\n",
    );
    assert_eq!(
        fmt_once("t.ds", split),
        "enum e {\n  /// the case's own\n  #[default] big(int)\n  quiet\n}\n"
    );
}

#[test]
fn one_line_payload_case_docs_print_on_their_cases() {
    // A one-line struct-payload case claims its `///` run in the payload's
    // first field slot (case and field share the source line), and the
    // one-line payload print has no field-doc site: the case's own
    // recovery prints the run above the case or it disappears.
    let src = concat!(
        "enum shape {\n",
        "  /// Center and radius.\n",
        "  point { x: int, y: int }\n",
        "  /// No payload.\n",
        "  none\n",
        "  /// A tuple case.\n",
        "  pair(int, int)\n",
        "}\n",
    );
    assert_eq!(fmt_once("t.ds", src), src);
    // An odd-indent source recovers the same canonical placement.
    assert_eq!(
        fmt_once(
            "t.ds",
            "enum shape {\n/// Center and radius.\npoint { x: int, y: int }\n}\n"
        ),
        "enum shape {\n  /// Center and radius.\n  point { x: int, y: int }\n}\n"
    );
    // The multi-line form keeps its field-grain placement: a doc directly
    // above a payload field prints at that field inside the case, while
    // a doc above the case's own line is the case's to recover (no field
    // slot holds it: the payload opens on the case's line).
    assert_eq!(
        fmt_once("t.ds", "enum shape {\npoint {\n/// radius\nr: int\n}\n}\n"),
        "enum shape {\n  point {\n    /// radius\n    r: int\n  }\n}\n"
    );
    assert_eq!(
        fmt_once(
            "t.ds",
            "enum shape {\n/// the case's\npoint {\nr: int\n}\n}\n"
        ),
        "enum shape {\n  /// the case's\n  point {\n    r: int\n  }\n}\n"
    );
    // A field sharing the case's line claims the case's run in its slot
    // too; the case site prints first and the field drops the duplicate.
    assert_eq!(
        fmt_once(
            "t.ds",
            "enum shape {\n/// the case's\npoint { x: int\n}\n}\n"
        ),
        "enum shape {\n  /// the case's\n  point {\n    x: int\n  }\n}\n"
    );
    // The in-place placement round-trips idempotently.
    let once = fmt_once(
        "t.ds",
        "enum shape {\n/// one\n/// two\npoint { x: int }\nnone\n}\n",
    );
    assert_eq!(fmt_once("t.ds", &once), once);
    assert_eq!(
        once,
        "enum shape {\n  /// one\n  /// two\n  point { x: int }\n  none\n}\n"
    );
}

#[test]
fn multi_line_payload_case_docs_print_on_their_cases() {
    // A multi-line struct-payload case opens its payload on the case's
    // line, so no payload field's slot holds the run above the case (a
    // field's run sits directly above the field's own line, below the
    // case's): the case's own recovery prints that run above the case,
    // the field's run above its field inside the payload.
    let src = concat!(
        "enum shape {\n",
        "  square\n",
        "  /// The point case doc.\n",
        "  point {\n",
        "    /// The x axis.\n",
        "    x: int,\n",
        "    y: int\n",
        "  }\n",
        "  /// A one-line payload case.\n",
        "  pixel { w: int, h: int }\n",
        "  /// A tuple case.\n",
        "  pair(int, int)\n",
        "  /// A bare case.\n",
        "  none\n",
        "}\n",
    );
    assert_eq!(fmt_once("t.ds", src), src);
    // An odd-indent source recovers the same canonical placement, both
    // the case-level run and the field-level run.
    let once = fmt_once(
        "t.ds",
        "enum shape {\n/// case doc\npoint {\n/// field doc\nx: int,\n}\n}\n",
    );
    assert_eq!(fmt_once("t.ds", &once), once);
    assert_eq!(
        once,
        concat!(
            "enum shape {\n",
            "  /// case doc\n",
            "  point {\n",
            "    /// field doc\n",
            "    x: int\n",
            "  }\n",
            "}\n",
        )
    );
}

/// A tag's struct-payload field carries no parse-layer doc slot, and the
/// folded payload has no field site. Hoisting the run above the tag line
/// would make it the tag's own doc to the nearest-run readers (`ds doc` and
/// the LSP hover claim `item.doc`), so a doc-carrying payload opens and each
/// run prints above its own field, the shape structs print. Payload fields
/// are comma-only in the grammar, so the opened form keeps the commas.
#[test]
fn tag_payload_field_docs_open_the_payload() {
    let src = concat!(
        "tag t {\n",
        "  /// the a field\n",
        "  a: int,\n",
        "  /// the b field\n",
        "  b: int\n",
        "}\n",
    );
    common::check("tag_payload_field_docs", src);
    assert_eq!(fmt_once("t.ds", src), src);
    // The odd-indent source recovers the same canonical placement.
    assert_eq!(
        fmt_once("t.ds", "tag t {\n/// the a field\na: int,\n}\n"),
        "tag t {\n  /// the a field\n  a: int\n}\n"
    );
    // Only an attached field run opens the payload; the other fields print
    // bare inside it. The tag's own leading run stays above the tag line,
    // where it already stood.
    assert_eq!(
        fmt_once("t.ds", "tag t {\n/// the a field\na: int,\nb: int,\n}\n"),
        "tag t {\n  /// the a field\n  a: int,\n  b: int\n}\n"
    );
    assert_eq!(
        fmt_once(
            "t.ds",
            "/// the tag\ntag t {\n/// the a field\na: int,\n}\n"
        ),
        "/// the tag\ntag t {\n  /// the a field\n  a: int\n}\n"
    );
    // A multi-line run keeps its whole block above its field.
    assert_eq!(
        fmt_once("t.ds", "tag t {\n/// one\n/// two\na: int,\n}\n"),
        "tag t {\n  /// one\n  /// two\n  a: int\n}\n"
    );
    // A run a blank line cut loose and a plain interior comment are not
    // attached: the payload folds and the run keeps the tail migration.
    assert_eq!(
        fmt_once("t.ds", "tag t {\n/// loose\n\na: int,\n}\n"),
        "tag t { a: int } // loose\n"
    );
    assert_eq!(
        fmt_once("t.ds", "tag t {\n// note\na: int,\n}\n"),
        "tag t { a: int } // note\n"
    );
    // A docless payload keeps the folded spelling.
    assert_eq!(
        fmt_once("t.ds", "tag t {\na: int,\nb: int,\n}\n"),
        "tag t { a: int, b: int }\n"
    );
    // The run above the declaration stays the declaration's own doc: a
    // payload field sharing the tag's line must not claim it and open the
    // payload.
    assert_eq!(
        fmt_once("t.ds", "#[foo]\n/// head\ntag t { a: int }\n"),
        "#[foo]\n/// head\ntag t { a: int }\n"
    );
}

/// A fn parameter carries no doc slot and the folded parameter list has no
/// per-parameter site. Hoisting the run above the declaration would make it
/// the declaration's own doc to the nearest-run readers, so a doc-carrying
/// parameter list opens: each run prints above its own parameter line. Every
/// declaration spelling that folds its parameter list opens the same way
/// (top-level fn, extern fn, trait and impl member).
#[test]
fn fn_parameter_docs_open_the_signature() {
    let src = concat!(
        "fn f(\n",
        "  /// the a param\n",
        "  a: int,\n",
        "  /// the b param\n",
        "  b: int\n",
        ") -> int { a }\n",
        "extern fn open(\n",
        "  /// the path\n",
        "  path: *const c::char\n",
        ") -> int\n",
        "trait animal {\n",
        "  fn speak(\n",
        "    /// the name\n",
        "    name: string\n",
        "  ) -> string\n",
        "}\n",
        "impl animal for spot {\n",
        "  fn speak(\n",
        "    /// the name\n",
        "    name: string\n",
        "  ) -> string { name }\n",
        "}\n",
    );
    common::check("fn_parameter_docs", src);
    assert_eq!(fmt_once("t.ds", src), src);
    // The odd-indent source recovers the same canonical placement.
    assert_eq!(
        fmt_once("t.ds", "fn f(\n/// the a param\na: int,\n) -> int { a }\n"),
        "fn f(\n  /// the a param\n  a: int\n) -> int { a }\n"
    );
    // A multi-line run keeps its whole block above its parameter.
    assert_eq!(
        fmt_once("t.ds", "fn f(\n/// one\n/// two\na: int,\n) -> int { a }\n"),
        "fn f(\n  /// one\n  /// two\n  a: int\n) -> int { a }\n"
    );
    // A loose run and a plain comment stay deep trivia: the signature folds
    // and the run keeps the tail migration.
    assert_eq!(
        fmt_once("t.ds", "fn f(\n/// loose\n\na: int,\n) -> int { a }\n"),
        "fn f(a: int) -> int { a } // loose\n"
    );
    assert_eq!(
        fmt_once("t.ds", "fn f(\n// note\na: int,\n) -> int { a }\n"),
        "fn f(a: int) -> int { a } // note\n"
    );
    // A docless signature keeps the folded spelling.
    assert_eq!(
        fmt_once("t.ds", "fn f(\na: int,\nb: int,\n) -> int { a }\n"),
        "fn f(a: int, b: int) -> int { a }\n"
    );
    // A member's own leading run is not a parameter's: it stays above the
    // member and the signature folds. Beside a real parameter run it stays
    // above the member while the signature opens for the parameter alone.
    assert_eq!(
        fmt_once(
            "t.ds",
            "trait animal {\n/// speaks\nfn speak(self) -> string\n}\n"
        ),
        "trait animal {\n  /// speaks\n  fn speak(self) -> string\n}\n"
    );
    assert_eq!(
        fmt_once(
            "t.ds",
            "trait animal {\n/// speaks\nfn speak(\n/// the name\nname: string,\n) -> string\n}\n"
        ),
        "trait animal {\n  /// speaks\n  fn speak(\n    /// the name\n    name: string\n  ) -> \
         string\n}\n"
    );
}

/// A `///` run between an item's attributes and its declaration belongs to
/// the item: the parse files it as deep trivia, so the item's head prints it
/// between the attributes and the declaration, where it stood. Before this
/// pin the run vanished outright from a folded body (a one-line struct,
/// trait, impl, and enum — the one-line print has no member or field doc
/// site, the field slots claimed the run and no site printed it) and rode
/// the closing brace from every other shape, both of which the comment
/// budget catches.
#[test]
fn docs_between_an_attribute_and_its_item_print_on_the_declaration() {
    let src = concat!(
        "// A folded body: the member and field slots claim the run.\n",
        "#[derive(show)]\n",
        "/// The point.\n",
        "struct point { x: int, y: int }\n",
        "#[derive(show)]\n",
        "/// The trait.\n",
        "trait animal { fn speak(self) -> string }\n",
        "#[derive(show)]\n",
        "/// The impl.\n",
        "impl animal for int { fn speak(self) -> string { \"\" } }\n",
        "#[derive(show)]\n",
        "/// The enum.\n",
        "enum color { red, green(int) }\n",
        "// Every other item shape keeps the run at its declaration too.\n",
        "#[derive(show)]\n",
        "/// The spot, opened up.\n",
        "struct spot {\n",
        "  x: int\n",
        "  /// The field's own run stays at the field.\n",
        "  y: int\n",
        "}\n",
        "#[derive(show)]\n",
        "/// The renderer.\n",
        "fn render(p: point) -> string { p.show() }\n",
        "#[foo]\n",
        "/// The tag.\n",
        "tag ready\n",
        "#[derive(show)]\n",
        "/// The alias.\n",
        "type pair = int | string\n",
        "#[derive(show)]\n",
        "/// The binding.\n",
        "const k = 1\n",
        "#[derive(show)]\n",
        "/// The import.\n",
        "import a/b (c as d)\n",
    );
    common::check("attr_head_doc", src);
    assert_eq!(fmt_once("t.ds", src), src);
    // A run a blank line cut loose is not adjacent to the declaration: it
    // keeps the deep-trivia migration to the item's tail.
    assert_eq!(
        fmt_once("t.ds", "#[foo]\n/// loose\n\ntag u\n"),
        "#[foo]\ntag u // loose\n"
    );
}

#[test]
fn member_doc_placement_round_trips_idempotently() {
    // The in-place placement is stable: formatting the formatted output
    // re-attaches each doc run to the member it now precedes and prints
    // it back at the same spot, migrated comments included.
    let src = "//// helpers\ntrait animal {\n/// speaks\n/// loudly\nfn speak(self) -> string\n// \
               stray\n}\nstruct point {\n/// x\nx: int\n}\nenum shape {\npoint {\n/// radius\nr: \
               int\n}\n}\n";
    let once = fmt_once("t.ds", src);
    assert_eq!(fmt_once("t.ds", &once), once);
    assert_eq!(
        once,
        "//// helpers\ntrait animal {\n  /// speaks\n  /// loudly\n  fn speak(self) -> string\n} \
         // stray\nstruct point {\n  /// x\n  x: int\n}\nenum shape {\n  point {\n    /// \
         radius\n    r: int\n  }\n}\n"
    );
}

#[test]
fn eof_comments_survive() {
    assert_eq!(
        fmt_once("t.ds", "tag a\n// the end\n"),
        "tag a\n// the end\n"
    );
    assert_eq!(
        fmt_once("t.ds", "tag a\n\n\n// the end\n"),
        "tag a\n\n// the end\n"
    );
    // Comment-only file.
    assert_eq!(fmt_once("t.ds", "// nothing else\n"), "// nothing else\n");
}

#[test]
fn comments_before_closing_brace_survive() {
    assert_eq!(
        fmt_once("t.ds", "fn f() {\nconst x = 1\n// done with f\n}\n"),
        "fn f() {\n  const x = 1\n  // done with f\n}\n"
    );
    // Statement comments inside a block: leading attaches to the statement.
    assert_eq!(
        fmt_once("t.ds", "fn f() {\n// about x\nconst x = 1\nx\n}\n"),
        "fn f() {\n  // about x\n  const x = 1\n  x\n}\n"
    );
}

#[test]
fn trailing_comment_on_last_statement() {
    assert_eq!(
        fmt_once("t.ds", "fn f() {\nconst x = 1 // done\n}\n"),
        "fn f() {\n  const x = 1 // done\n}\n"
    );
}

#[test]
fn deep_trivia_rides_the_element_tail() {
    // A comment with no attachment slot inside a multi-line list rides the
    // statement's own last line: the declaration keeps its comment, and the
    // next element's blank-line probe reads the statement's end, not a
    // comment offset interior to it.
    assert_eq!(
        fmt_once(
            "t.ds",
            "fn f() {\n  const xs = [1, // one\n    2]\n  xs\n}\n"
        ),
        "fn f() {\n  const xs = [1, 2] // one\n  xs\n}\n"
    );
    // Two deep line comments cannot share one line: the line keeps the last
    // and the rest print directly above the declaration — position moves,
    // content never disappears.
    assert_eq!(
        fmt_once("t.ds", "const x = g(1, // one\n  // two\n  2)\n"),
        "// one\nconst x = g(1, 2) // two\n"
    );
    assert_eq!(
        fmt_once("t.ds", "const x = g(1, // a\n  2, // b\n  3)\n"),
        "// a\nconst x = g(1, 2, 3) // b\n"
    );
    // A line comment ends its line, so a block comment behind it moves ahead
    // of it and the tail line stays valid.
    assert_eq!(
        fmt_once("t.ds", "const x = g(1, // one\n  /* two */ 2)\n"),
        "const x = g(1, 2) /* two */ // one\n"
    );
}

/// A deep `///` line the tail run relocates prints in the plain `//`
/// spelling: no doc slot exists at the grain the run places comments at,
/// and a printed `///` would re-parse as the declaration's doc run — an
/// attachment `ds doc` and the LSP hover render that the splice must not
/// fabricate. The re-parsed item carries no doc from the splice, and the
/// statement grain keeps the relocated line a plain comment too.
#[test]
fn a_migrated_doc_line_demotes_to_a_plain_comment() {
    let src = "const x = g(1, /// one\n  /// two\n  2)\n";
    let out = fmt_once("t.ds", src);
    assert_eq!(out, "// one\nconst x = g(1, 2) // two\n");
    // The splice fabricates no attachment: the migrated line is plain
    // leading trivia and the item's doc run stays empty.
    let mut files = Files::new();
    let file = files.add_source("t.ds", &out);
    let ast = parse(&files, file).expect("formatted output parses");
    let item = &ast.blocks[0].items[0];
    assert!(item.doc.is_empty(), "the splice promoted a doc run");
    let lead = &item.leading_trivia;
    assert_eq!(lead.len(), 1);
    assert_eq!(lead[0].kind, TriviaKind::Line);
    let text = &files.source(file)[lead[0].span.start as usize..lead[0].span.end as usize];
    assert_eq!(text, "// one");
    // The demoted line prints where the splice put it: the second pass is
    // a fixed point.
    assert_eq!(fmt_once("t.ds", &out), out);
    // The statement grain has no doc slot either: the relocated run lands
    // in the statement's leading trivia, still a plain comment.
    let src = "fn f() {\n  g(1, /// one\n    /// two\n    2)\n}\n";
    let out = fmt_once("t.ds", src);
    assert_eq!(out, "fn f() {\n  // one\n  g(1, 2) // two\n}\n");
    let mut files = Files::new();
    let file = files.add_source("t.ds", &out);
    let ast = parse(&files, file).expect("formatted output parses");
    let item = &ast.blocks[0].items[0];
    assert!(item.doc.is_empty(), "the fn item gained a doc run");
    // A bodied fn item converts onto one lambda binding.
    let ItemKind::Local(local) = &item.kind else {
        panic!("the fn item should parse as a binding")
    };
    let Expr::Lambda { body, .. } = &local.init else {
        panic!("the fn binding should hold a lambda")
    };
    let Expr::Block(block_body) = body.as_ref() else {
        panic!("the lambda body should be a block")
    };
    let stmt = &block_body.stmts[0];
    assert_eq!(stmt.leading_trivia.len(), 1);
    assert_eq!(stmt.leading_trivia[0].kind, TriviaKind::Line);
    let text = &files.source(file)
        [stmt.leading_trivia[0].span.start as usize..stmt.leading_trivia[0].span.end as usize];
    assert_eq!(text, "// one");
}

#[test]
fn a_one_line_block_keeps_its_statement_comments() {
    // A one-line braced block cannot carry a line comment (it would swallow
    // the closing brace), so every comment inside one is a block comment and
    // rides its own element inline.
    assert_eq!(
        fmt_once("t.ds", "fn f() { g(1, /* c */ 2) }\n"),
        "fn f() { g(1, 2) /* c */ }\n"
    );
    assert_eq!(
        fmt_once("t.ds", "fn f() { /* a */ g() }\n"),
        "fn f() { /* a */ g() }\n"
    );
}

#[test]
fn a_hole_comment_is_carried_by_its_literal() {
    // An interpolation hole's comment is part of the literal's bytes, which
    // re-render verbatim; the trivia copy must not print a second time.
    assert_eq!(
        fmt_once("t.ds", "const s = \"x ${1 /* hole */ } y\"\n"),
        "const s = \"x ${1 /* hole */ } y\"\n"
    );
    assert_eq!(
        fmt_once("t.ds", "fn f() { g(\"a ${1 /* h */ } b\") }\n"),
        "fn f() { g(\"a ${1 /* h */ } b\") }\n"
    );
}

#[test]
fn deep_trivia_migrates_but_never_disappears() {
    // A comment inside a declaration (between header and body) has no deeper
    // attachment point: it rides the item's tail line (v1 limit, documented
    // in the crate docs). The body keeps its source-driven layout (it spanned
    // lines, so it opens up).
    assert_eq!(
        fmt_once("t.ds", "fn f() /* mid */ { x\n}\n"),
        "fn f() {\n  x\n} /* mid */\n"
    );
    // Same-line deep trivia lands inline behind the item.
    assert_eq!(
        fmt_once("t.ds", "const x = 1 /* unit */\n"),
        "const x = 1 /* unit */\n"
    );
}

#[test]
fn block_comments_on_their_own_line() {
    assert_eq!(
        fmt_once("t.ds", "/* a */\n/* b */\ntag a\n"),
        "/* a */\n/* b */\ntag a\n"
    );
}

#[test]
fn separators_recovered_verbatim() {
    assert_eq!(fmt_once("t.ds", "tag a\n##\ntag b\n"), "tag a\n##\ntag b\n");
    // Separator text after the marker is preserved.
    assert_eq!(
        fmt_once("t.ds", "tag a\n## section two\ntag b\n"),
        "tag a\n## section two\ntag b\n"
    );
    // Blank lines around a separator collapse to one each side.
    assert_eq!(
        fmt_once("t.ds", "tag a\n\n\n## s\n\n\ntag b\n"),
        "tag a\n\n## s\n\ntag b\n"
    );
    // A comment in the gap belongs to the following block's content.
    assert_eq!(
        fmt_once("t.ds", "tag a\n##\n// lead\ntag b\n"),
        "tag a\n##\n// lead\ntag b\n"
    );
}

#[test]
fn separator_only_and_empty_blocks() {
    assert_eq!(fmt_once("t.ds", "##\n"), "##\n");
    assert_eq!(fmt_once("t.ds", "##\n##\ntag a\n"), "##\n##\ntag a\n");
    assert_eq!(fmt_once("t.ds", ""), "");
    assert_eq!(fmt_once("t.ds", "  \n\n\t\n"), "");
}

#[test]
fn crlf_input_formats_to_lf() {
    assert_eq!(
        fmt_once("t.ds", "const a = 1\r\nconst b = 2\r\n"),
        "const a = 1\nconst b = 2\n"
    );
}

/// Verbatim line endings are program data: a raw string's bare-LF line
/// survives inside a CRLF-dominant source, and the tracked ranges cover
/// exactly the literals and comments, so an EOL fold can leave them
/// byte-identical.
#[test]
fn verbatim_line_endings_and_ranges_survive_formatting() {
    let mut files = Files::new();
    let src = "const a = 1\r\n// note\r\nconst s = r\"one\ntwo\"\r\n";
    let file = files.add_source("t.ds", src);
    let ast = parse(&files, file).expect("parses");
    let formatted = format_source_tracked(&files, file, &ast);
    assert_eq!(
        formatted.text,
        "const a = 1\n// note\nconst s = r\"one\ntwo\"\n"
    );
    let verbatim: Vec<&str> = formatted
        .verbatim
        .iter()
        .map(|&(s, e)| &formatted.text[s..e])
        .collect();
    assert_eq!(verbatim, vec!["// note", "r\"one\ntwo\""]);
    // The mixed output is a fixed point of the formatter itself.
    let mut re_files = Files::new();
    let re = re_files.add_source("t.ds", &formatted.text);
    let re_ast = parse(&re_files, re).expect("the output parses");
    assert_eq!(format_source(&re_files, re, &re_ast), formatted.text);
}

/// The above-run splices its comment lines in ahead of the element it
/// trails: the verbatim ranges the element's own literals recorded must
/// shift with the splice, or the tracked contract breaks and an EOL
/// fold rewrites bytes inside a literal.
#[test]
fn above_run_splice_keeps_verbatim_ranges_aligned() {
    let tracked = |src: &str| {
        let mut files = Files::new();
        let file = files.add_source("t.ds", src);
        let ast = parse(&files, file).expect("parses");
        let formatted = format_source_tracked(&files, file, &ast);
        let text = formatted.text;
        (
            text.clone(),
            formatted
                .verbatim
                .iter()
                .map(|&(s, e)| text[s..e].to_owned())
                .collect::<Vec<_>>(),
        )
    };
    // A leading statement forces the splice site past the first byte, so
    // a stale range would slice the wrong text (or past the end). CRLF
    // input keeps the same contract: comment spans exclude the line
    // break, so both spellings track the same three verbatim runs.
    for eol in ["\n", "\r\n"] {
        let (text, verbatim) = tracked(&format!(
            "const y = 0{eol}const x = g(\"s\", // one{eol}  // two{eol}  2){eol}"
        ));
        assert_eq!(text, "const y = 0\n// one\nconst x = g(\"s\", 2) // two\n");
        assert_eq!(verbatim, vec![
            "// one".to_owned(),
            "\"s\"".to_owned(),
            "// two".to_owned()
        ]);
    }
}

#[test]
fn nothing_dropped_over_the_corpus() {
    // Every `//` and `/*` byte of the source must survive formatting: the
    // formatter may move comments, never lose them.
    for src in [
        "tag a\n// one\n\n\n/* two */\n##\n// three\ntag b\n// eof\n",
        "fn f() {\n// a\nconst x = 1 // b\n// c\n}\n// after\n",
    ] {
        let out = fmt_once("t.ds", src);
        assert_eq!(out.matches("//").count(), src.matches("//").count());
        assert_eq!(out.matches("/*").count(), src.matches("/*").count());
    }
}

/// A struct literal — the struct and the enum-payload spellings share the
/// node — folds inline whatever its source layout, so a multi-line field
/// value indents from the literal's own line: the enclosing expression's
/// base, never column 0. A tuple element and a nested literal carry the same
/// base.
#[test]
fn a_literal_folds_its_multi_line_value_from_its_own_line() {
    let src = concat!(
        "fn f() {\n",
        "  const p = point { f: (\n",
        "    /// f doc\n",
        "    x: int\n",
        "  ) => x }\n",
        "  const t = ((\n",
        "    /// a doc\n",
        "    a: int\n",
        "  ) => a, 1)\n",
        "  const n = outer { inner: inner { f: (\n",
        "    /// n doc\n",
        "    x: int\n",
        "  ) => x } }\n",
        "  const b = point { f: {\n",
        "    g(x)\n",
        "  } }\n",
        "  const c = point { f: p\n",
        "    .x }\n",
        "}\n",
    );
    common::check("literal_multi_line_value", src);
    assert_eq!(fmt_once("t.ds", src), src);
}
