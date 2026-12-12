//! The bare-binder arm's misspelling hint (DS2066): a match arm's bare
//! identifier that spells no case warns as a suspected misspelling when
//! it nears a case label of the scrutinee in spelling or alone swallows
//! one untested payload-less case. The checker's accept/reject behavior
//! stays put: every case here still checks or refuses exactly as it did
//! before the warning existed, and a binder the arm uses, annotates, or
//! spells `_` never warns.

use ds_check::type_check;
use ds_diag::{Files, Severity};
use ds_parse::parse;

/// The scalar ambient the declared scalars answer through (`string`,
/// `int`, `bool`).
const AMBIENT: &str = concat!("pub tag int\n", "pub tag string\n", "pub tag bool\n",);

/// Checks one file beside the scalar ambient and returns its
/// diagnostics as `SEVERITY CODE message` lines in walk order.
fn check(source: &str) -> Vec<String> {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", AMBIENT);
    let file = files.add_source("app.ds", source);
    let amb_ast = parse(&files, amb).expect("the ambient stub parses");
    let ast = parse(&files, file).expect("the source parses");
    let checked = type_check(&files, &[amb_ast, ast]);
    checked
        .diags
        .iter()
        .map(|d| {
            let mut line = format!(
                "{} {} {}",
                if d.severity == Severity::Warning { "warning" } else { "error" },
                d.code.as_str(),
                d.message
            );
            for note in &d.notes {
                line.push_str(" | note: ");
                line.push_str(note);
            }
            line
        })
        .collect()
}

/// A final-arm label one edit from a declared case warns, naming the
/// case and its spelling; the match itself still checks (the binder
/// covers the remainder, so nothing else reports).
#[test]
fn a_near_miss_label_warns_and_names_the_case() {
    let diags = check(concat!(
        "enum color { red, green, blue }\n",
        "fn pick(c: color) -> string {\n",
        "  match c {\n",
        "    red => \"r\"\n",
        "    gren => \"g\"\n",
        "  }\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].starts_with("warning DS2066"), "{diags:?}");
    assert!(
        diags[0].contains("a bare `gren` binds a catch-all"),
        "{diags:?}"
    );
    assert!(
        diags[0].contains("did you mean the case `green`"),
        "{diags:?}"
    );
}

/// The review probe's shape: an invented label that nears nothing still
/// warns when it alone swallows one untested payload-less case.
#[test]
fn an_invented_label_swallowing_one_case_warns() {
    let diags = check(concat!(
        "enum color { red, green }\n",
        "fn pick(c: color) -> string {\n",
        "  match c {\n",
        "    red => \"red\"\n",
        "    blu => \"blue\"\n",
        "  }\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].starts_with("warning DS2066"), "{diags:?}");
    assert!(
        diags[0].contains("swallows the case `green` of `red | green` alone"),
        "{diags:?}"
    );
}

/// The warning rides beside the unchanged refusal: an arm after the
/// binder still answers DS2045 on the `never` remainder, and the binder
/// arm still warns.
#[test]
fn the_refusal_after_the_binder_stands() {
    let diags = check(concat!(
        "enum color { red, green }\n",
        "fn pick(c: color) -> string {\n",
        "  match c {\n",
        "    red => \"red\"\n",
        "    blu => \"blue\"\n",
        "    green => \"green\"\n",
        "  }\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(diags[0].starts_with("warning DS2066"), "{diags:?}");
    assert!(diags[1].starts_with("error DS2045"), "{diags:?}");
}

/// The near-miss probe reads the whole scrutinee: the typo'd case may
/// already sit tested by an earlier arm, and it still names the case
/// the writer plausibly meant over the solo-swallow reading.
#[test]
fn the_near_miss_wins_over_the_solo_swallow() {
    let diags = check(concat!(
        "enum color { red, green }\n",
        "fn pick(c: color) -> string {\n",
        "  match c {\n",
        "    green => \"g\"\n",
        "    gren => \"fallback\"\n",
        "  }\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].contains("did you mean the case `green`"),
        "{diags:?}"
    );
}

/// A binder the arm uses is a deliberate catch-all naming its value:
/// no warning, no other report.
#[test]
fn a_used_catchall_stays_silent() {
    let diags = check(concat!(
        "enum color { red, green, blue }\n",
        "fn pick(c: color) -> color {\n",
        "  match c {\n",
        "    red => red\n",
        "    rest => rest\n",
        "  }\n",
        "}\n",
    ));
    assert!(diags.is_empty(), "{diags:?}");
}

/// A mid-match catch-all over several remaining members and an
/// optional's `none` swallow are idiomatic: neither warns.
#[test]
fn the_ordinary_catchall_faces_stay_silent() {
    let diags = check(concat!(
        "enum color { red, green, blue }\n",
        "fn pick(c: color) -> string {\n",
        "  match c {\n",
        "    red => \"r\"\n",
        "    other => \"fallback\"\n",
        "  }\n",
        "}\n",
        "fn first(o: int?) -> int {\n",
        "  match o {\n",
        "    none => 0\n",
        "    nada => 1\n",
        "  }\n",
        "}\n",
    ));
    assert!(diags.is_empty(), "{diags:?}");
}

/// An annotated binder says what it binds: the annotation is the
/// deliberate-catchall spelling, so it never warns.
#[test]
fn an_annotated_binder_stays_silent() {
    let diags = check(concat!(
        "enum color { red, green }\n",
        "fn pick(c: color) -> string {\n",
        "  match c {\n",
        "    red => \"r\"\n",
        "    b: color => \"b\"\n",
        "  }\n",
        "}\n",
    ));
    assert!(diags.is_empty(), "{diags:?}");
}
