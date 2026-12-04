//! Unsolved written types: the pass that already refused the spelling
//! keeps its refusal alone, and a solve the resolver does not answer
//! names the action beside the unsolved name's own span.

use ds_check::type_check;
use ds_diag::{Diagnostic, Files, LabelStyle};
use ds_parse::parse;

const PRELUDE: &str = concat!("tag int\n", "struct list[t]\n");

/// Checks one source against the prelude.
fn check(source: &str) -> (Files, Vec<Diagnostic>) {
    let combined = format!("{PRELUDE}{source}");
    let mut files = Files::new();
    let file = files.add_source("probe.ds", &combined);
    let ast = parse(&files, file).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    let diags = type_check(&files, &[ast]).diags;
    (files, diags)
}

fn lines(diags: &[Diagnostic]) -> Vec<String> {
    diags
        .iter()
        .map(|diag| format!("{} {}", diag.code, diag.message))
        .collect()
}

/// The source text the diagnostic's primary span covers.
fn primary_text(files: &Files, diag: &Diagnostic) -> String {
    let label = diag
        .labels
        .iter()
        .find(|label| label.style == LabelStyle::Primary)
        .expect("the diagnostic carries a primary label");
    files.source(label.span.file)[label.span.start as usize..label.span.end as usize].to_owned()
}

/// A spelling the resolver already refused reports once: its unknown-name
/// diagnostic is the root cause, and the solve under it adds no cascade.
#[test]
fn the_resolver_refusal_stands_alone() {
    for source in [
        "const x: bogus = 1\n",
        "struct s { f: bogus }\nfn g(v: s) -> int {\n  v.f\n  0\n}\n",
        "const bad = list[bogus]()\n",
    ] {
        let (_, diags) = check(source);
        assert_eq!(
            lines(&diags),
            ["DS2004 unknown type `bogus`"],
            "{source} names one root cause"
        );
    }
}

/// The refusals the resolver does not answer name the action, and their
/// primary span sits on the spelling that did not solve.
#[test]
fn the_solve_refusal_names_the_action_at_the_unsolved_name() {
    let (files, diags) = check(concat!("type pair[t] = (t, t)\n", "const x: pair = 1\n",));
    assert_eq!(lines(&diags), ["DS2001 annotation `pair` does not solve \
                                against the package declarations; spell \
                                a declared type name"]);
    assert_eq!(primary_text(&files, &diags[0]), "pair");

    let (files, diags) = check("const bad = list[fn(bogus) -> int]()\n");
    assert_eq!(lines(&diags), ["DS2001 the type argument `fn(bogus) -> \
                                int` does not solve against the package \
                                declarations; spell a declared type name"]);
    assert_eq!(primary_text(&files, &diags[0]), "bogus");

    let (_, diags) = check(concat!(
        "type pair[t] = (t, t)\n",
        "impl pair {\n",
        "  fn keep(self) -> int { 1 }\n",
        "}\n",
    ));
    assert_eq!(lines(&diags), ["DS2001 impl target `pair` does not solve \
                                against the package declarations; spell \
                                a declared type name"]);
}

/// A field whose declared type does not solve reports at that declaration,
/// so the reader sees the spelling that needs the declared type name.
#[test]
fn the_field_refusal_marks_the_declared_type() {
    let (files, diags) = check(concat!(
        "type pair[t] = (t, t)\n",
        "struct s { f: pair }\n",
        "fn g(v: s) -> int {\n",
        "  v.f\n",
        "  0\n",
        "}\n",
    ));
    assert_eq!(lines(&diags), [
        "DS2001 field `f` does not solve; spell a declared type name"
    ]);
    assert_eq!(primary_text(&files, &diags[0]), "pair");
}

/// An impl head over a tuple past the solver's cap answers its own code
/// once, at the head, never the declaration door's generic wrapper plus
/// the body walk's copy.
#[test]
fn the_impl_head_tuple_cap_answers_its_own_code() {
    let (files, diags) = check(concat!(
        "tag a\n",
        "tag b\n",
        "tag c\n",
        "tag d\n",
        "type u = a | b | c | d\n",
        "trait t {\n",
        "  fn f(self) -> int\n",
        "}\n",
        "impl t for (u, u, u, u, u, u, u) {\n",
        "  fn f(self) -> int { 0 }\n",
        "}\n",
    ));
    assert_eq!(
        diags.len(),
        1,
        "one refusal for one root cause: {:?}",
        lines(&diags)
    );
    assert_eq!(diags[0].code.as_str(), "DS2012");
    assert!(
        diags[0]
            .message
            .ends_with("narrow the head's tuple elements to declared sets"),
        "{}",
        diags[0].message
    );
    assert_eq!(primary_text(&files, &diags[0]), "(u, u, u, u, u, u, u)");
}

/// An impl head the impl door cannot spell keeps its conversion refusal
/// alone; the body walk's solve refusal would repeat it.
#[test]
fn the_conversion_refusal_stands_alone() {
    let (_, diags) = check(concat!(
        "trait draw {\n",
        "  fn paint(self) -> int\n",
        "}\n",
        "impl draw for *const int {\n",
        "  fn paint(self) -> int { 0 }\n",
        "}\n",
    ));
    assert_eq!(lines(&diags), ["DS2001 impl head `*const int` names no \
                                type the impl door checks; spell a \
                                declared type or a set over declared \
                                types"]);
}

/// A top-level `fn` converts onto a local whose lambda carries the written
/// return: an unsolvable return refuses at its own spelling, and the body's
/// explicit `return` does not claim the declaration spells none.
#[test]
fn a_free_fn_s_unsolvable_return_refuses_at_its_spelling() {
    for source in [
        concat!("type pair[t] = (t, t)\n", "fn f() -> pair { 0 }\n"),
        concat!("type pair[t] = (t, t)\n", "fn f() -> pair { return 0 }\n"),
    ] {
        let (files, diags) = check(source);
        assert_eq!(lines(&diags), ["DS2001 return type `pair` does not solve \
                                    against the package declarations; spell \
                                    a declared type name"]);
        assert_eq!(primary_text(&files, &diags[0]), "pair");
    }
}

/// A solvable written return keeps directing its body, explicit exits
/// included.
#[test]
fn a_free_fn_s_solvable_return_stays_clean() {
    let (_, diags) = check(concat!(
        "fn f() -> int { 0 }\n",
        "fn g() -> int { return 1 }\n",
        "fn h() -> (int, int) { (1, 2) }\n",
    ));
    assert!(diags.is_empty(), "{:?}", lines(&diags));
}
