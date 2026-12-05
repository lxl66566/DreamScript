//! The application-qualified spellings of a generic enum's payloaded
//! case: the constructor names the head's application with the bracket
//! argument beside the case path (`slot::filled[int](7)`), and the match
//! arm names it with the arm annotation (`slot::filled(v): slot[int]`).
//! The case path itself carries no type-argument segment, so a union
//! holding two applications of one head has a spelling on both sides.

use ds_check::type_check;
use ds_diag::Files;
use ds_parse::parse;

/// Checks one self-contained source, returning its diagnostics.
fn diags(source: &str) -> Vec<ds_diag::Diagnostic> {
    let mut files = Files::new();
    let file = files.add_source("t.ds", source);
    let ast = parse(&files, file).unwrap_or_else(|d| panic!("parses: {d:?}"));
    type_check(&files, &[ast]).diags
}

/// Asserts the source checks clean, printing any diagnostics.
fn clean(source: &str) {
    let found = diags(source);
    assert!(
        found.is_empty(),
        "{}",
        found
            .iter()
            .map(|d| format!("{} {}", d.code.as_str(), d.message))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The (code, message) pairs of a source's diagnostics.
fn codes(source: &str) -> Vec<(&'static str, String)> {
    diags(source)
        .iter()
        .map(|d| (d.code.as_str(), d.message.clone()))
        .collect()
}

const SLOT: &str = concat!(
    "tag int\ntag string\ntag bool\ntrait Copyable { }\n",
    "enum slot[t] { filled { v: t }, empty }\n",
);

/// Both applications of the head construct at one union position: the
/// bracket argument names the application the case fills.
#[test]
fn a_bracketed_case_constructs_into_the_positions_union() {
    clean(&format!(
        "{SLOT}const a: slot[int] | slot[string] = slot::filled[int](7)\n"
    ));
    clean(&format!(
        "{SLOT}const b: slot[int] | slot[string] = slot::filled[string](\"hi\")\n"
    ));
    // the position's own application is the one the bracket names
    clean(&format!(
        "{SLOT}const c: slot[int] = slot::filled[int](7)\n"
    ));
}

/// A bracket argument naming an application the position does not carry
/// keeps the containment refusal, naming both applications.
#[test]
fn a_wrong_bracketed_application_refuses_containment() {
    let found = codes(&format!(
        "{SLOT}const a: slot[int] = slot::filled[string](\"hi\")\n"
    ));
    assert!(
        found.iter().any(|(code, message)| {
            *code == "DS2001"
                && message.contains("`slot[string]`")
                && message.contains("not contained in `slot[int]`")
        }),
        "{found:?}"
    );
}

/// The unqualified spelling names no application, so the union position
/// keeps its ambiguity refusal.
#[test]
fn the_bare_spelling_keeps_its_ambiguity() {
    let found = codes(&format!(
        "{SLOT}const a: slot[int] | slot[string] = slot::filled(\"hi\")\n"
    ));
    assert!(
        found.iter().any(|(code, message)| {
            *code == "DS2046" && message.contains("several applications of the head")
        }),
        "{found:?}"
    );
}

/// The arm annotation disambiguates the case pattern: each arm names the
/// application its binder carries, and the position's catchall closes the
/// rest.
#[test]
fn an_annotated_arm_disambiguates_the_case() {
    clean(&format!(
        "{SLOT}fn f(u: slot[int] | slot[string]) -> int {{\n  match u {{\n    slot::filled(v): \
         slot[int] => v,\n    _ => 0,\n  }}\n}}\n"
    ));
    // both applications' cases close the position together
    clean(&format!(
        "{SLOT}fn f(u: slot[int] | slot[string]) -> string {{\n  match u {{\n    slot::filled(v): \
         slot[int] => \"int ${{v}}\",\n    slot::filled(v): slot[string] => \"str ${{v}}\",\n    \
         _ => \"other\",\n  }}\n}}\n"
    ));
}

/// An annotation naming a third application refuses at its own span with
/// the binding annotation's intersection wording.
#[test]
fn an_annotation_naming_a_third_application_refuses() {
    let found = codes(&format!(
        "{SLOT}fn f(u: slot[int] | slot[string]) -> int {{\n  match u {{\n    slot::filled(v): \
         slot[bool] => 1,\n    _ => 0,\n  }}\n}}\n"
    ));
    assert!(
        found.iter().any(|(code, message)| {
            *code == "DS2001"
                && message.contains("`slot[bool]`")
                && message.contains("intersects `slot[int] | slot[string]` emptily")
        }),
        "{found:?}"
    );
}

/// The unannotated case pattern keeps its ambiguous-application refusal.
#[test]
fn an_unannotated_case_pattern_keeps_its_ambiguity() {
    let found = codes(&format!(
        "{SLOT}fn f(u: slot[int] | slot[string]) -> int {{\n  match u {{\n    slot::filled(v) => \
         1,\n    _ => 0,\n  }}\n}}\n"
    ));
    assert!(
        found.iter().any(|(code, message)| {
            *code == "DS2046" && message.contains("several applications of the head")
        }),
        "{found:?}"
    );
}

/// A position carrying one application of the head keeps every spelling
/// it has today: the unqualified constructor and the unannotated or
/// annotated arm answer the same atom.
#[test]
fn a_single_application_position_is_unchanged() {
    clean(&format!(
            "{SLOT}const a: slot[int] = slot::filled(7)\nfn f(u: slot[int]) -> int {{\n  match u \
             {{\n    slot::filled(v) => v,\n    _ => 0,\n  }}\n}}\nfn g(u: slot[int]) -> int {{\n  \
             match u {{\n    slot::filled(v): slot[int] => v,\n    _ => 0,\n  }}\n}}\n"
        ));
}

/// An annotation on a pattern that names no application is ignored today,
/// and stays ignored: the case path reads no annotation.
#[test]
fn a_non_case_annotation_stays_ignored() {
    clean(concat!(
        "tag int\ntag string\ntag bool\ntrait Copyable { }\n",
        "tag other\n",
        "fn f(u: other | int) -> int {\n",
        "  match u {\n",
        "    other: int => 1,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    ));
}

/// A lying annotation on a position naming one application of the head
/// refuses: the annotation intersects the scrutinee emptily, so the arm
/// names a reading this match cannot take instead of passing silently.
#[test]
fn a_lying_annotation_on_a_single_application_refuses() {
    let found = codes(&format!(
        "{SLOT}fn f(u: slot[int]) -> int {{\n  match u {{\n    slot::filled(v): slot[string] => \
         1,\n    _ => 0,\n  }}\n}}\n"
    ));
    assert!(
        found.iter().any(|(code, message)| {
            *code == "DS2001"
                && message.contains("`slot[string]`")
                && message.contains("intersects `slot[int]` emptily")
        }),
        "{found:?}"
    );
}
