//! The enum-block declaration story: cases mint into the case
//! namespace beside the shared type namespace like standalone tags, the
//! enum name is the union of its cases, construction is fixed per
//! declaration with cross-spellings as structured checker errors, and
//! qualified case paths test the case's own atom.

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

/// Checks a two-file source, returning every diagnostic.
fn diags_across(first: &str, second: &str) -> Vec<ds_diag::Diagnostic> {
    let mut files = Files::new();
    let a = files.add_source("a.ds", first);
    let b = files.add_source("b.ds", second);
    let a_ast = parse(&files, a).unwrap_or_else(|d| panic!("parses: {d:?}"));
    let b_ast = parse(&files, b).unwrap_or_else(|d| panic!("parses: {d:?}"));
    type_check(&files, &[a_ast, b_ast]).diags
}

#[test]
fn cases_mint_beside_the_type_namespace_like_tags() {
    // A union alias over enum-minted atoms behaves exactly like one over
    // standalone tags and structs: construction, narrowing, matching.
    // The case labels claim no entry of the shared type namespace, so a
    // struct, trait, or fn of the same label coexists beside them.
    clean(concat!(
        "tag int\n",
        "tag string\n",
        "enum read_err {\n",
        "  timeout\n",
        "  bad_port { got: int }\n",
        "  bad_msg(string)\n",
        "}\n",
        "type err = timeout | bad_port | bad_msg\n",
        "fn mk() -> err { bad_port(got: -1) }\n",
        "fn msg() -> err { bad_msg(\"nan\") }\n",
        "fn wait(e: err) -> int {\n",
        "  match e {\n",
        "    timeout => 0,\n",
        "    other if other is bad_port => other.got,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    ));
}

#[test]
fn the_enum_name_is_the_union_of_its_cases() {
    // The enum name narrows and carries exhaustiveness as a union would.
    clean(concat!(
        "tag int\n",
        "enum mark { red, blue { n: int } }\n",
        "fn f(m: mark) -> int {\n",
        "  if m is blue { m.n } else { 0 }\n",
        "}\n",
        "fn g(m: mark) -> int {\n",
        "  match m { red => 0, blue { n } => n }\n",
        "}\n",
        "type with_mark = mark | int\n",
        "fn h(x: with_mark) -> int {\n",
        "  match x { mark => 1, _ => 0 }\n",
        "}\n",
    ));
}

#[test]
fn construction_forms_check_clean_per_declaration() {
    // struct = brace form; payload case = call form (named or
    // positional); a unit case value resolves in both the bare label
    // and the qualified spelling (the corpus spells its value
    // positions qualified), the construction doors keeping their
    // bare readings.
    clean(concat!(
        "tag int\n",
        "enum e { a, b { x: int }, c(int) }\n",
        "struct s { y: int }\n",
        "const v1 = e::a\n",
        "const v2 = b(x: 1)\n",
        "const v3 = c(2)\n",
        "const v4 = s { y: 3 }\n",
    ));
}

#[test]
fn brace_form_on_a_case_is_the_cross_spelling() {
    let found = codes("tag int\nenum e { b { x: int } }\nconst v = b { x: 1 }\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2001");
    assert!(found[0].1.contains("is an enum case"), "{}", found[0].1);
}

#[test]
fn a_payload_case_used_bare_is_the_cross_spelling() {
    let found = codes("tag int\nenum e { b { x: int } }\nconst v = b\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2002");
    assert!(
        found[0].1.contains("construct it by call form"),
        "{}",
        found[0].1
    );
}

#[test]
fn call_forms_on_bare_cases_and_structs_stay_rejected() {
    // A bare case and a plain struct keep the existing "type called as a
    // function" error; a named argument against a tuple payload names no
    // field.
    let found = codes("tag int\nenum e { a, c(int) }\nstruct s { y: int }\nconst v1 = a()\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2002");
    let found = codes("tag int\nenum e { a, c(int) }\nstruct s { y: int }\nconst v1 = s(1)\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2002");
    let found = codes("tag int\nenum e { a, c(int) }\nconst v1 = c(x: 1)\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2001");
    assert!(found[0].1.contains("has no field"), "{}", found[0].1);
}

#[test]
fn a_case_label_beside_a_value_follows_the_fn_at_call_form() {
    // Tag names left the value namespace, so the call form always means
    // the fn — even beside a payloaded case of the same label. The
    // constructor families keep the DS2014 class.
    let found = codes(concat!(
        "tag int\n",
        "enum e { make(int) }\n",
        "fn make(n: int) -> int { n }\n",
        "const v = make(1)\n",
    ));
    assert!(found.is_empty(), "{found:?}");
    // The escape hatch keeps the case reachable beside the fn: the
    // qualified construction spells the case while the call form keeps
    // meaning the fn, so neither reading is lost.
    let found = codes(concat!(
        "tag int\n",
        "enum e { make(int) }\n",
        "fn make(n: int) -> int { n }\n",
        "const v = make(1)\n",
        "const w: e = e::make(1)\n",
    ));
    assert!(found.is_empty(), "{found:?}");
    let found = codes("tag int\ntag page\nfn page() -> int { 1 }\nconst v = page()\n");
    assert!(found.is_empty(), "{found:?}");
    let found = codes(concat!(
        "tag int\n",
        "struct make { n: int }\n",
        "fn make(n: int) -> int { n }\n",
        "const v = make(1)\n",
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2014");
}

#[test]
fn duplicate_case_names_report_both_spans() {
    let found = codes("enum e { a, a }\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2005");
}

#[test]
fn qualified_case_paths_test_the_case_atom() {
    clean(concat!(
        "tag int\n",
        "enum e { a(int) }\n",
        "fn f(x: e) -> int {\n",
        "  match x {\n",
        "    e::a(n) => n,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    ));
}

#[test]
fn generic_enums_mint_their_cases_per_application() {
    // A generic enum's payloaded case name resolves: its shape is a
    // per-instantiation fact the position's own application names, so
    // the construction and the arm read it over the applied head, and
    // a bare use with no application refuses naming the missing fact.
    clean(concat!(
        "tag int\n",
        "enum opt[t] { some(t), nada }\n",
        "fn f(x: opt[int]) -> int {\n",
        "  match x {\n",
        "    some(n) => n,\n",
        "    nada => 0,\n",
        "  }\n",
        "}\n",
    ));
    clean("tag int\nenum opt[t] { some(t), nada }\nfn f(x: opt[int]) -> opt[int] { some(1) }\n");
    let found = codes("tag int\nenum opt[t] { some(t) }\nconst v = some\n");
    // A bare payloaded-case name with no application carries no fact
    // of its own: the call form names the payload the application
    // carries.
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2002" && msg.contains("construct it by call form")),
        "{found:?}"
    );
}

/// A generic call's later argument reads the expectation its earlier
/// arguments already solved, so a case construction nested there knows
/// its application: the member clause solves like the free clause, and
/// a member spelling refuses exactly where the free spelling does not.
#[test]
fn a_nested_construction_reads_the_members_solved_clause() {
    clean(concat!(
        "tag int\n",
        "enum maybe[t] { some(t), nothing }\n",
        "fn fill[i] (seed: i, x: maybe[i]) -> maybe[i] { x }\n",
        "struct carrier {\n",
        "}\n",
        "impl carrier {\n",
        "  fn wrap[i] (self, seed: i, x: maybe[i]) -> maybe[i] { x }\n",
        "}\n",
        "fn free () -> maybe[int] { fill(1, some(2)) }\n",
        "fn member (c: carrier) -> maybe[int] { c.wrap(1, some(2)) }\n",
    ));
}

/// A generic enum's unit cases test over the applied head: a unit word
/// carries no substitution, so its atom is a member of every
/// application (the set algebra keeps applications opaque, the
/// membership reading the head's case atoms instead) and the arms
/// exhaust the head case-wise. A payloaded case can never be covered —
/// no spelling resolves its atom — so a match missing it stays honestly
/// non-exhaustive behind a catchall, and another enum's case over the
/// head refuses as a non-member.
#[test]
fn unit_cases_of_a_generic_enum_test_over_the_applied_head() {
    clean(concat!(
        "tag int\n",
        "enum flag[t] { on, off }\n",
        "fn f(x: flag[int]) -> int {\n",
        "  match x {\n",
        "    on => 1,\n",
        "    off => 2,\n",
        "  }\n",
        "}\n",
    ));
    let found = codes(concat!(
        "tag int\n",
        "enum flag[t] { on, off }\n",
        "fn f(x: flag[int]) -> int {\n",
        "  match x {\n",
        "    on => 1,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2003" && msg.contains("not exhaustive")),
        "a missing unit case stays non-exhaustive: {found:?}"
    );
    clean(concat!(
        "tag int\n",
        "enum keyed[t] { tiny, big(t) }\n",
        "fn f(x: keyed[int]) -> int {\n",
        "  match x {\n",
        "    tiny => 1,\n",
        "    _ => 2,\n",
        "  }\n",
        "}\n",
    ));
    let found = codes(concat!(
        "tag int\n",
        "enum flag[t] { on, off }\n",
        "enum other { alien }\n",
        "fn f(x: flag[int]) -> int {\n",
        "  match x {\n",
        "    alien => 1,\n",
        "    _ => 2,\n",
        "  }\n",
        "}\n",
    ));
    // the directed arm label refuses unknown-member, the
    // non-member reading of today's not-a-member mismatch
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2045" && msg.contains("names no member")),
        "another enum's case refuses as a non-member: {found:?}"
    );
}

/// A generic enum application held as one member of a union scrutinee
/// matches its cases: the applied head stays opaque to the set algebra,
/// so membership reads every application the scrutinee's members carry,
/// not only a scrutinee that is the application alone.
#[test]
fn a_generic_enum_application_inside_a_union_matches_its_cases() {
    // a payloaded case arm resolves over the application beside the
    // element union's own cases
    clean(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[inner] | inner) -> int {\n",
        "  match x {\n",
        "    foo(_) => 1,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    ));
    // the qualified spelling takes the same membership
    clean(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[inner] | inner) -> int {\n",
        "  match x {\n",
        "    outer::foo(_) => 1,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    ));
    // an application's unit case is a member of the union too
    clean(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[inner] | int) -> int {\n",
        "  match x {\n",
        "    bar => 1,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    ));
    // a case of an enum the scrutinee does not apply keeps its refusal
    let found = codes(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "enum other { alien }\n",
        "fn f(x: outer[inner] | inner) -> int {\n",
        "  match x {\n",
        "    alien => 1,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2045" && msg.contains("names no member")),
        "a foreign case remains a non-member: {found:?}"
    );
}

/// Case-wise exhaustiveness reads every generic-enum application the
/// scrutinee's members hold: a union must cover each application's
/// derived case set beside its element enum's own cases, and a missing
/// case refuses naming the remainder.
#[test]
fn a_union_holding_an_application_closes_case_wise() {
    // the application and its element enum both covered
    clean(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[inner] | inner) -> int {\n",
        "  match x {\n",
        "    foo(_) => 1,\n",
        "    bar => 2,\n",
        "    duo => 3,\n",
        "    mono => 4,\n",
        "  }\n",
        "}\n",
    ));
    // a missing element case names only the remainder
    let found = codes(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[inner] | inner) -> int {\n",
        "  match x {\n",
        "    foo(_) => 1,\n",
        "    bar => 2,\n",
        "    duo => 3,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2003" && msg.ends_with("missing: `mono`")),
        "{found:?}"
    );
    // a missing application case keeps the whole application opaque
    let found = codes(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[inner] | inner) -> int {\n",
        "  match x {\n",
        "    bar => 2,\n",
        "    duo => 3,\n",
        "    mono => 4,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found.iter().any(|(code, msg)| {
            *code == "DS2003" && msg.ends_with("missing: `outer[duo | mono]`")
        }),
        "{found:?}"
    );
    // two present applications close only together
    clean(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "enum alt[t] { hi(t), lo }\n",
        "fn f(x: outer[inner] | alt[inner]) -> int {\n",
        "  match x {\n",
        "    foo(_) => 1,\n",
        "    bar => 2,\n",
        "    hi(_) => 3,\n",
        "    lo => 4,\n",
        "  }\n",
        "}\n",
    ));
    let found = codes(concat!(
        "tag int\n",
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "enum alt[t] { hi(t), lo }\n",
        "fn f(x: outer[inner] | alt[inner]) -> int {\n",
        "  match x {\n",
        "    foo(_) => 1,\n",
        "    bar => 2,\n",
        "    hi(_) => 3,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found.iter().any(|(code, msg)| {
            *code == "DS2003" && msg.ends_with("missing: `alt[duo | mono]`")
        }),
        "{found:?}"
    );
    // two applications of one head share the unit case and stay
    // ambiguous to a bare payloaded spelling, so only a catchall closes
    // both
    clean(concat!(
        "tag int\n",
        "tag bool\n",
        "enum opt[t] { some(t), nada }\n",
        "fn f(x: opt[int] | opt[bool]) -> int {\n",
        "  match x {\n",
        "    nada => 0,\n",
        "    _ => 1,\n",
        "  }\n",
        "}\n",
    ));
    let found = codes(concat!(
        "tag int\n",
        "tag bool\n",
        "enum opt[t] { some(t), nada }\n",
        "fn f(x: opt[int] | opt[bool]) -> int {\n",
        "  match x {\n",
        "    nada => 0,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found.iter().any(|(code, msg)| {
            *code == "DS2003" && msg.ends_with("missing: `opt[int] | opt[bool]`")
        }),
        "{found:?}"
    );
}

/// A struct pattern over an applied case's payload reads the
/// application-minted atom's own solved signature — the same atom the
/// call form and the member arms resolve — not the def-keyed shape:
/// puns and plain bindings carry the solved slot types, an unknown
/// field rejects naming the payload's own shape, and both arms close
/// the match.
#[test]
fn an_applied_case_payload_takes_a_struct_pattern() {
    // the pun binding carries the solved slot types
    clean(concat!(
        "tag int\n",
        "tag string\n",
        "enum marked[t] { value { at: t, label: string }, idle }\n",
        "fn g(m: marked[int]) -> int {\n",
        "  match m {\n",
        "    value { at, label } => at,\n",
        "    idle => 0,\n",
        "  }\n",
        "}\n",
    ));
    // a field sub-pattern binds its own binder against the slot
    clean(concat!(
        "tag int\n",
        "enum slot[t] { filled { v: t }, empty }\n",
        "fn g(s: slot[int]) -> int {\n",
        "  match s {\n",
        "    filled { v: n } => n + 1,\n",
        "    empty => 0,\n",
        "  }\n",
        "}\n",
    ));
    // an unknown field names the payload's own shape
    let found = codes(concat!(
        "tag int\n",
        "tag string\n",
        "enum marked[t] { value { at: t, label: string }, idle }\n",
        "fn g(m: marked[int]) -> int {\n",
        "  match m {\n",
        "    value { at, labl } => at,\n",
        "    idle => 0,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2001" && msg.contains("`value` has no field `labl`")),
        "{found:?}"
    );
    // the struct arm covers the minted atom, so the shared unit case
    // alone leaves the whole application the remainder's name
    let found = codes(concat!(
        "tag int\n",
        "tag string\n",
        "enum marked[t] { value { at: t, label: string }, idle }\n",
        "fn g(m: marked[int]) -> int {\n",
        "  match m {\n",
        "    idle => 0,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2003" && msg.ends_with("missing: `marked[int]`")),
        "{found:?}"
    );
    // the single-application union spelling keeps its existing faces:
    // the call arm and the bare arm close as before
    clean(concat!(
        "tag int\n",
        "tag other\n",
        "enum slot[t] { filled { v: t }, empty }\n",
        "fn f(x: slot[int] | other) -> int {\n",
        "  match x {\n",
        "    filled { v } => v,\n",
        "    empty => 0,\n",
        "    other => 0,\n",
        "  }\n",
        "}\n",
    ));
}

/// `none` is the predeclared unit atom, so a payloaded case named
/// `none` refuses at its own declaration. The def alone would claim the
/// case namespace's `none` entry — every `none` sentinel in the package
/// flips on it and all the predeclared `t | none` unions stop solving,
/// the flood pointing into files that never spelled the case — so the
/// gate sits at collection, ahead of the namespace claim, and the
/// poisoned universe never forms.
#[test]
fn a_payloaded_case_named_none_refuses_at_its_declaration() {
    for (label, source) in [
        ("tuple payload", "tag int\nenum opt {\n  none(int)\n}\n"),
        (
            "named payload",
            "tag int\nenum opt {\n  none { x: int }\n}\n",
        ),
        ("generic enum", "enum opt[t] {\n  none(t)\n}\n"),
    ] {
        let found = codes(source);
        assert_eq!(
            found.len(),
            1,
            "{label}: the declaration's refusal stands alone: {found:?}"
        );
        let (code, message) = &found[0];
        assert_eq!(*code, "DS2022", "{label}: the refusal code pins");
        assert!(
            message.contains("`none` is the predeclared unit atom"),
            "{label}: the refusal names the unit-atom seam: {message}"
        );
    }
    // The refused case claims no namespace entry: a construction of the
    // refused spelling hears the sentinel's own call refusal beside the
    // declaration's, never a payloaded-case routing.
    let found = codes(concat!(
        "tag int\n",
        "enum opt {\n",
        "  none(int)\n",
        "}\n",
        "const g = none(7)\n",
    ));
    assert_eq!(found.len(), 2, "declaration plus call site: {found:?}");
    assert_eq!(found[0].0, "DS2022", "{found:?}");
}

/// The legal faces stay legal: a bare case restating `none` maps onto
/// the predeclared atom at its mint and stays transparent — the
/// optional spellings keep reading it — and a case label colliding with
/// nothing keeps passing.
#[test]
fn a_bare_none_case_stays_transparent() {
    clean(concat!(
        "tag int\n",
        "enum opt {\n",
        "  some(int)\n",
        "  none\n",
        "}\n",
        "fn f(x: int?) -> int | none { x }\n",
        "fn mk(o: opt) -> int {\n",
        "  match o {\n",
        "    some(n) => n,\n",
        "    none => 0,\n",
        "  }\n",
        "}\n",
    ));
}

/// The bare case's transparency is per-file vocabulary: a foreign
/// file's private `none` claim never flips this file's universe
/// spelling. The reserved atom's sentinel reads answer per file — a
/// claim serves its defining file alone — so both files' `t | none`
/// unions, `is none` tests, arm labels, and bare `none` values keep
/// their readings and neither file hears the other's claim (the same
/// defect family a foreign private head used to flood through the
/// package-wide "declares `none`" bit).
#[test]
fn a_bare_none_case_claims_its_own_file_alone() {
    // the claimant file uses its own case; the reader file spells the
    // universe's `none` everywhere
    let found = diags_across(
        concat!(
            "pub tag int\n",
            "enum opt {\n",
            "  some(int)\n",
            "  none\n",
            "}\n",
            "fn mk(o: opt) -> int {\n",
            "  match o {\n",
            "    some(n) => n,\n",
            "    none => 0,\n",
            "  }\n",
            "}\n",
        ),
        concat!(
            "fn g(x: int?) -> int | none {\n",
            "  if x is none { 0 } else { 1 }\n",
            "}\n",
            "fn k(v: int | none) -> int {\n",
            "  match v {\n",
            "    none => 0,\n",
            "    other => other,\n",
            "  }\n",
            "}\n",
            "const r = none\n",
        ),
    );
    assert!(found.is_empty(), "both files stay clean: {found:?}");
    // two claims: each file's own `none` spellings keep reading through
    // its own case, the shared namespace carrying the first alone
    let found = diags_across(
        "pub tag int\nenum e2 { none }\n",
        concat!(
            "enum e3 { none }\n",
            "fn g(x: int?) -> int | none { if x is none { 0 } else { 1 } }\n",
            "const r = none\n",
        ),
    );
    assert!(found.is_empty(), "coexisting claims stay clean: {found:?}");
}

/// A tag spelling `none` refuses at its own declaration on every face.
/// Unlike a bare enum case — which restates an existing unit atom of its
/// own enum and stays transparent — a tag mints a fresh nominal atom and
/// claims the label in the type namespace whatever its payload, the bare
/// face included: all three faces claim the predeclared atom's label and
/// would flip the package's `none` sentinels and `t | none` unions.
#[test]
fn a_tag_named_none_refuses_at_its_declaration() {
    for (label, source) in [
        ("bare", "tag int\ntag none\n"),
        ("named payload", "tag int\ntag none { x: int }\n"),
        ("tuple payload", "tag int\ntag none(int)\n"),
    ] {
        let found = codes(source);
        assert_eq!(
            found.len(),
            1,
            "{label}: the declaration's refusal stands alone: {found:?}"
        );
        let (code, message) = &found[0];
        assert_eq!(*code, "DS2022", "{label}: the refusal code pins");
        assert!(
            message.contains("`none` is the predeclared unit atom"),
            "{label}: the refusal names the unit-atom seam: {message}"
        );
    }
    // The refused tag claims no namespace entry: the `none` sentinel
    // keeps resolving to the predeclared atom, so a use beside the
    // refusal hears the declaration's refusal alone.
    let found = codes("tag int\ntag none\nfn f(x: int?) -> int | none { x }\n");
    assert_eq!(found.len(), 1, "the refusal stands alone: {found:?}");
    assert_eq!(found[0].0, "DS2022", "{found:?}");
}

/// A declaration head spelling `none` refuses at its own declaration on
/// every family. Unlike a bare enum case — which restates an existing
/// unit atom of its own enum and stays transparent — a head mints a def
/// in the type or the value namespace, and the claim alone flips the
/// package's `none` sentinels and `t | none` unions. A bodied top-level
/// `fn` reaches collection as a const-of-lambda binding, so the fn face
/// gates on the binding shape; the extern fn stays a fn declaration and
/// gates on the fn arm.
#[test]
fn a_declaration_head_named_none_refuses_at_its_declaration() {
    for (label, source) in [
        ("struct", "tag int\nstruct none { x: int }\n"),
        ("enum", "enum none { a }\n"),
        ("type alias", "tag int\ntype none = int\n"),
        ("fn", "tag int\nfn none() -> int { 7 }\n"),
        ("extern fn", "tag int\nextern fn none() -> int\n"),
        ("trait", "trait none { }\n"),
    ] {
        let found = codes(source);
        assert_eq!(
            found.len(),
            1,
            "{label}: the declaration's refusal stands alone: {found:?}"
        );
        let (code, message) = &found[0];
        assert_eq!(*code, "DS2022", "{label}: the refusal code pins");
        assert!(
            message.contains("`none` is the predeclared unit atom"),
            "{label}: the refusal names the unit-atom seam: {message}"
        );
    }
    // The refused head claims no namespace entry: the `none` sentinel
    // keeps resolving to the predeclared atom, so a use beside the
    // refusal hears the declaration's refusal alone.
    let found = codes("tag int\nfn none() -> int { 7 }\nfn f(x: int?) -> int | none { x }\n");
    assert_eq!(found.len(), 1, "the refusal stands alone: {found:?}");
    assert_eq!(found[0].0, "DS2022", "{found:?}");
}

/// A payloaded case with a minted atom types the binding with the case's
/// own atom — the union member carrying its payload span — so the match
/// arm binds the payload and the construction stays clean.
#[test]
fn a_payloaded_case_construction_types_the_binding_with_the_case_atom() {
    clean(concat!(
        "tag int\n",
        "enum opt {\n",
        "  boxed(int)\n",
        "  nada\n",
        "}\n",
        "fn mk() -> int {\n",
        "  const g = boxed(7)\n",
        "  match g {\n",
        "    boxed(n) => n,\n",
        "  }\n",
        "}\n",
    ));
}

/// A tag carrying a struct payload (the failure taxonomy's payloaded
/// members): it mints a struct-shaped atom, constructs by call form,
/// matches by struct pattern and by `is` narrowing, and both bare use
/// and the brace form refuse as cross-spellings.
#[test]
fn a_payloaded_tag_constructs_by_call_form() {
    clean(
        "tag int\ntag string\ntag bad { pos: int }\nfn f() -> int { match bad(pos: 3) { bad { pos \
         } => pos } }\nfn g(v: int | bad) -> int { if v is bad { 1 } else { 2 } }\n",
    );
    let found = codes("tag int\ntag bad { pos: int }\nconst v = bad\n");
    assert!(
        found[0].1.contains("construct it by call form"),
        "{found:?}"
    );
    let found = codes("tag int\ntag bad { pos: int }\nconst v = bad { pos: 1 }\n");
    assert!(
        found[0].1.contains("construct it by call form"),
        "{found:?}"
    );
}

/// A tag's payload spells named fields: the tuple form is a structured
/// refusal, not a silently accepted shape.
#[test]
fn a_tuple_payload_on_a_tag_refuses() {
    let found = codes("tag bad(int)\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2041", "{found:?}");
    assert!(found[0].1.contains("named fields"), "{found:?}");
}

/// The trait registry shares one label space with the atoms, so a case
/// of a trait's label refuses DS2005 in both declaration orders — the
/// trait's own gate when the case mints first, the case mint's gate
/// when the trait reserves first — over the unit and the payload mint
/// alike. A minted atom under a trait's label would corrupt every
/// solve the trait's member set answers.
#[test]
fn a_case_of_a_trait_label_refuses_in_both_orders() {
    for source in [
        "tag int\nenum e { clash, halt }\ntrait clash { fn m(self) -> int }\n",
        "tag int\ntrait clash { fn m(self) -> int }\nenum e { clash, halt }\n",
        "tag int\nenum e { clash { n: int }, halt }\ntrait clash { fn m(self) -> int }\n",
        "tag int\ntrait clash { fn m(self) -> int }\nenum e { clash { n: int }, halt }\n",
    ] {
        let found = codes(source);
        assert_eq!(
            found.len(),
            1,
            "{source}: the refusal stands alone: {found:?}"
        );
        assert_eq!(found[0].0, "DS2005", "{source}: {found:?}");
        assert!(
            found[0].1.contains("`clash` is already defined"),
            "{found:?}"
        );
    }
}

/// The same refusal across files, both orders: the trait gate reads
/// the whole universe, never one file's slice.
#[test]
fn a_case_of_a_trait_label_refuses_across_files() {
    for (first, second) in [
        (
            "pub trait clash { fn m(self) }\n",
            "pub enum e { clash, halt }\n",
        ),
        (
            "pub enum e { clash, halt }\n",
            "pub trait clash { fn m(self) }\n",
        ),
    ] {
        let found = diags_across(first, second);
        assert_eq!(found.len(), 1, "{first}|{second}: stands alone: {found:?}");
        assert_eq!(found[0].code.as_str(), "DS2005", "{found:?}");
    }
}

/// The reserved-label gate's sibling face: a case label colliding with
/// another file's case stays legal in both declaration orders. The case
/// namespace shadows per file — each file's own uses resolve through its
/// own shadow entry — so both files' cases construct with their own
/// atoms and neither declaration refuses, the coexistence the ambient's
/// own case labels live under.
#[test]
fn a_case_of_another_files_case_label_stays_legal() {
    for (first, second) in [
        (
            "pub tag int\npub enum wire_err { timeout, refused { code: int } }\nfn probe() -> \
             wire_err { timeout }\n",
            "pub enum mine { timeout(int) }\nconst t = timeout(1)\n",
        ),
        (
            "pub tag int\npub enum mine { timeout(int) }\nconst t = timeout(1)\n",
            "pub enum wire_err { timeout, refused { code: int } }\nfn probe() -> wire_err { \
             timeout }\n",
        ),
    ] {
        let found = diags_across(first, second);
        assert!(
            found.is_empty(),
            "cross-file case labels coexist: {found:?}"
        );
    }
}

/// A trait redefinition reports once, with both spans: the collection
/// refusal keeps the first declaration, and the trait registry's
/// reservation skips the duplicate without a second bare refusal. The
/// case-clash gate beside it stays its own single report.
#[test]
fn a_duplicate_trait_reports_once_with_both_spans() {
    let source = "tag int\ntrait show { fn m(self) -> int }\ntrait show { fn m(self) -> int }\n";
    let found = diags(source);
    let named: Vec<&ds_diag::Diagnostic> = found
        .iter()
        .filter(|d| d.message.contains("`show` is already defined"))
        .collect();
    assert_eq!(named.len(), 1, "{named:?}");
    assert_eq!(named[0].code.as_str(), "DS2005");
    assert_eq!(named[0].labels.len(), 2, "both spans: {named:?}");
    assert_eq!(named[0].labels[0].label, "first defined here");
    assert_eq!(named[0].labels[1].label, "redefined here");
    // the same single report across files
    let cross = diags_across(
        "pub trait show { fn m(self) -> int }\n",
        "pub trait show { fn m(self) -> int }\n",
    );
    let named: Vec<&ds_diag::Diagnostic> = cross
        .iter()
        .filter(|d| d.message.contains("`show` is already defined"))
        .collect();
    assert_eq!(named.len(), 1, "{cross:?}");
    assert_eq!(named[0].labels.len(), 2, "both spans: {cross:?}");
}

/// A bare non-generic enum head in an arm tests its whole case set over
/// the scrutinee — the same intersection an `is` test narrows by — so
/// the catchall binder takes the remainder instead of the whole
/// scrutinee union. A head whose cases name no scrutinee member keeps
/// the unknown-member refusal, never a silent binding, and an
/// alias-named arm keeps the binder reading (aliases are sets, not
/// constructors).
#[test]
fn enum_head_arms_cover_their_case_set_and_narrow_the_catchall() {
    clean(concat!(
        "tag int\n",
        "enum mark { red, blue { n: int } }\n",
        "fn f(r: int | mark) -> int {\n",
        "  match r {\n",
        "    mark => 0,\n",
        "    xs => xs + 1,\n",
        "  }\n",
        "}\n",
    ));
    // the binder takes the remainder: a diverging sibling arm leaves
    // the catchall the list alone, so the loop reads its elements
    clean(concat!(
        "tag int\n",
        "tag string\n",
        "tag bool\n",
        "enum mark { red, blue { n: int } }\n",
        "struct list[t]\n",
        "fn f(r: list[string] | mark) -> int {\n",
        "  match r {\n",
        "    mark => {\n",
        "      while true { }\n",
        "      0\n",
        "    },\n",
        "    xs => {\n",
        "      var n = 0\n",
        "      for x in xs { n = n + 1 }\n",
        "      n\n",
        "    },\n",
        "  }\n",
        "}\n",
    ));
    // a per-case arm beside the head arm still names its own case
    clean(concat!(
        "tag int\n",
        "enum mark { red, blue { n: int } }\n",
        "fn g(r: mark | int) -> int {\n",
        "  match r {\n",
        "    mark => 0,\n",
        "    i => i + 1,\n",
        "  }\n",
        "}\n",
        "fn h(r: mark | int) -> int {\n",
        "  match r {\n",
        "    red => 0,\n",
        "    blue { n } => n,\n",
        "    i => i + 1,\n",
        "  }\n",
        "}\n",
    ));
    // the head alone leaves the other members honestly missing
    let found = codes(concat!(
        "tag int\n",
        "enum mark { red, blue { n: int } }\n",
        "fn f(r: mark | int) -> int {\n",
        "  match r {\n",
        "    mark => 0,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2003" && msg.contains("missing: `int`")),
        "the head arm leaves the sibling member missing: {found:?}"
    );
    // a head whose cases name no member refuses; the catchall binder
    // then keeps the whole scrutinee union
    let found = codes(concat!(
        "tag int\n",
        "enum mark { red, blue { n: int } }\n",
        "enum tone { dark, light }\n",
        "fn f(r: tone | int) -> int {\n",
        "  match r {\n",
        "    mark => 0,\n",
        "    x => x + 1,\n",
        "  }\n",
        "}\n",
    ));
    assert!(
        found.iter().any(|(code, msg)| *code == "DS2045"
            && msg.contains("a bare `mark` names no member of `int | dark | light`")),
        "the non-member head refuses unknown-member: {found:?}"
    );
    assert!(
        found
            .iter()
            .any(|(code, msg)| *code == "DS2001" && msg.contains("`int | dark | light`")),
        "the catchall keeps the whole union: {found:?}"
    );
    // an alias-named arm keeps the binder reading: aliases are sets,
    // not constructors, so the label binds instead of testing
    clean(concat!(
        "tag int\n",
        "enum mark { red, blue { n: int } }\n",
        "type with_mark = mark | int\n",
        "fn f(x: with_mark) -> int {\n",
        "  match x {\n",
        "    with_mark => 0,\n",
        "  }\n",
        "}\n",
    ));
}
