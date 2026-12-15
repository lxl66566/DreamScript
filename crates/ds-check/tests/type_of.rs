//! The `type_of` pass over focused sources:
//! boundary anchoring, monotone refinement with stores keeping the
//! stored value's face, the
//! union-error tokens, the numeric table, structural equality,
//! method-candidate selection, and exhaustiveness by set difference.

use ds_check::type_check;
use ds_diag::Files;
use ds_parse::parse;

/// Primitive atoms and one struct every case can share.
const PRELUDE: &str = concat!(
    "tag int\n",
    "tag float\n",
    "tag string\n",
    "tag bool\n",
    "tag char\n",
    "tag io_err\n",
    "struct config { host: string, port: int }\n",
    "struct list[t]\n",
    "extern fn str[t] (v: t) -> string\n",
);

/// Checks one source against the prelude, returning `CODE message` lines.
fn check(source: &str) -> Vec<String> {
    let combined = format!("{PRELUDE}{source}");
    let mut files = Files::new();
    let file = files.add_source("t.ds", &combined);
    let ast = parse(&files, file).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    type_check(&files, &[ast])
        .diags
        .iter()
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect()
}

fn clean(source: &str) {
    let diags = check(source);
    assert!(
        diags.is_empty(),
        "expected clean, got:\n{}",
        diags.join("\n")
    );
}

/// Byte-offset span of the `nth` (0-based) occurrence of `needle`.
fn span_of(source: &str, file: ds_diag::FileId, needle: &str, nth: usize) -> ds_diag::Span {
    let mut from = 0;
    for _ in 0..nth {
        let found = source[from..]
            .find(needle)
            .unwrap_or_else(|| panic!("occurrence {nth} of {needle:?} not found from {from}"));
        from += found + needle.len();
    }
    let start = source[from..]
        .find(needle)
        .unwrap_or_else(|| panic!("occurrence {nth} of {needle:?} not found from {from}"))
        + from;
    let end = start + needle.len();
    ds_diag::Span::new(
        file,
        u32::try_from(start).unwrap(),
        u32::try_from(end).unwrap(),
    )
}

#[test]
fn boundary_annotation_checks_by_containment() {
    // The written signature anchors the algebra: the body's final
    // expression must be contained in it.
    clean("fn f(x: int) -> int { x }\n");
    assert_eq!(check("fn f(x: int) -> string { x }\n"), [
        "DS2001 `function body` has type `int`, not contained in `string`"
    ]);
}

#[test]
fn boundary_parameters_require_annotations() {
    // Inference failure is a compile error; locals infer, boundaries do
    // not. A top-level `fn` converts onto the const-declaration
    // node, so it carries the lambda's message; a trait member keeps the
    // boundary wording.
    assert_eq!(check("fn f(x) -> int { 1 }\n"), ["DS2002 parameter `x` \
                                                  has no expected type \
                                                  to infer from; \
                                                  annotate it"]);
    assert_eq!(check("trait t {\n  fn g(self, x) -> int\n}\n"), [
        "DS2002 parameter `x` needs a type annotation at this boundary"
    ]);
}

#[test]
fn is_narrows_the_then_branch() {
    clean("fn f(x: int | string) -> int {\n  if x is int { x + 1 } else { 0 }\n}\n");
    // Without the test, the union does not support arithmetic.
    assert_eq!(check("fn f(x: int | string) -> int { x + 1 }\n"), [
        "DS2001 arithmetic needs numeric operands, `int | string` and `int` given"
    ]);
}

#[test]
fn and_right_operand_sees_the_left_narrowing() {
    // The record's own condition shape: `x is int && x >= 1`.
    clean("fn f(x: int | string) -> bool {\n  if x is int && x >= 1 { true } else { false }\n}\n");
}

#[test]
fn and_chain_else_branch_refines_nothing() {
    // The then branch sees every conjunct's narrowing; the else branch
    // runs on ¬(a∧b) = ¬a∨¬b, which guarantees no single conjunct false,
    // so an `&&` chain narrows nothing there.
    clean(concat!(
        "fn f(x: int | string, y: int | string) -> int {\n",
        "  if x is int && y is string { x + 1 } else { 0 }\n",
        "}\n",
    ));
    // `x` in else stays `int | string`: else also runs when x is int and
    // only y failed the test.
    assert_eq!(
        check(concat!(
            "fn f(x: int | string, y: int | string) -> string {\n",
            "  if x is int && y is string { \"both\" } else { x }\n",
            "}\n",
        )),
        ["DS2001 `function body` has type `int | string`, not contained in `string`"]
    );
    // A single conjunct still inverts soundly: ¬a is exactly the else.
    clean("fn f(x: int | none) -> int {\n  if x is none { 0 } else { x + 1 }\n}\n");
}

#[test]
fn and_chain_of_three_conjuncts_leaves_else_alone() {
    clean(concat!(
        "fn f(x: int | string, y: int | string, z: int | string) -> int {\n",
        "  if x is int && y is int && z is int { x + y + z } else { 0 }\n",
        "}\n",
    ));
    assert_eq!(
        check(concat!(
            "fn f(x: int | string, y: int | string, z: int | string) -> string {\n",
            "  if x is int && y is int && z is int { \"all\" } else { x }\n",
            "}\n",
        )),
        ["DS2001 `function body` has type `int | string`, not contained in `string`"]
    );
}

#[test]
fn forward_referenced_top_level_binding_keeps_the_return_union() {
    // Typing a later-declared top-level binding mid-body must not
    // clobber the enclosing function's return union: `?` and `return`
    // after the reference still see it.
    clean(concat!(
        "fn uses_try(x: int | io_err | string) -> int | io_err {\n",
        "  later() + 1\n",
        "  x?\n",
        "  1\n",
        "}\n",
        "fn uses_return(x: int | string) -> int {\n",
        "  later() + 1\n",
        "  if x is string { return 0 }\n",
        "  x + 1\n",
        "}\n",
        "fn later() -> int { 3 }\n",
    ));
}

#[test]
fn none_tests_narrow_both_branches() {
    clean("fn f(x: int | none) -> int {\n  if x != none { x + 1 } else { 0 }\n}\n");
    // The inverse: `== none` keeps none in the then branch.
    clean("fn f(x: int | none) -> int {\n  if x == none { 0 } else { x + 1 }\n}\n");
}

#[test]
fn refinement_stores_keep_the_stored_face() {
    // `var` is the only rebindable binding; a store leaves the binding
    // at the stored value's own face, and the arms' exit faces merge
    // over the entry state — both arms storing `int` answer `int`, so
    // the arithmetic reads the stored face, not the declared union.
    clean(concat!(
        "fn f(n: int | none) -> int {\n",
        "  var m: int | none = n\n",
        "  if m is none { m = 1 } else { m = 2 }\n",
        "  m + 1\n",
        "}\n",
    ));
    // The mixed shape keeps the union: the arm storing the declared
    // union folds to it, and the arithmetic reads `none | int`.
    assert_eq!(
        check(concat!(
            "fn f(n: int | none) -> int {\n",
            "  var m: int | none = n\n",
            "  if m is none { m = n } else { m = 2 }\n",
            "  m + 1\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2001 arithmetic needs numeric operands, `none | int` and `int` given")
    );
}

/// The store's face outruns every enclosing bracket: a store is a
/// runtime fact recorded in the frame's sticky map, so a nested block,
/// an inner branch, or a loop between the store and a read cannot
/// revive an older reading — each shape stores the declared union and
/// refuses the member-only field access against it. A bracket carrying
/// no store keeps the narrow, and a re-test after the store re-narrows
/// from the store's own face.
#[test]
fn refinement_reset_survives_enclosing_brackets() {
    let refused = |diags: Vec<String>| {
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].starts_with("DS2001 field access needs one struct"),
            "{diags:?}"
        );
    };
    // The store inside a plain nested block.
    refused(check(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  if x is io_err { return 0 }\n",
        "  {\n",
        "    x = make()\n",
        "  }\n",
        "  x.port\n",
        "}\n",
    )));
    // The store on the taken side of an inner branch, the read after
    // the join in the same arm.
    refused(check(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var go = 1\n",
        "  if x is io_err { return 0 }\n",
        "  if go != 0 { x = make() }\n",
        "  x.port\n",
        "}\n",
    )));
    // The store inside a loop body, the read after the loop.
    refused(check(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var n = 0\n",
        "  if x is io_err { return 0 }\n",
        "  while n < 1 {\n",
        "    n += 1\n",
        "    x = make()\n",
        "  }\n",
        "  x.port\n",
        "}\n",
    )));
    // No store in the bracket: the narrow survives it.
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  const x = make()\n",
        "  if x is io_err { return 0 }\n",
        "  {\n",
        "    const p = x.port\n",
        "    p\n",
        "  }\n",
        "  x.port\n",
        "}\n",
    ));
    // The store, then a re-test: the narrow re-derives from the
    // store's face and the read passes again.
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  if x is io_err { return 0 }\n",
        "  {\n",
        "    x = make()\n",
        "  }\n",
        "  if x is io_err { return 0 }\n",
        "  x.port\n",
        "}\n",
    ));
}

/// The branch join: each arm walks from the branch's entry faces and
/// the arms' exit faces merge member-wise over the entry state. A store
/// leaves its own face, so a path that never executed the store keeps
/// the narrow wherever the store's paths never reach the join: a
/// diverging then contributes nothing, and a straight-line re-test
/// after a store re-narrows the sticky face and survives brackets.
#[test]
fn branch_join_keeps_the_untouched_path_narrow() {
    // A diverging then never falls through: the continuation reads the
    // entry narrow, not the store's reset.
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var go = 1\n",
        "  if x is io_err { return 0 }\n",
        "  if go != 0 {\n",
        "    x = ok()\n",
        "    return 1\n",
        "  }\n",
        "  x.port\n",
        "  0\n",
        "}\n",
    ));
    // A store under one path leaves the sibling binder's narrow alone:
    // x's stored union face refuses, y's untouched narrow reads through.
    let diags = check(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var y = make()\n",
        "  var go = 1\n",
        "  if x is io_err { return 0 }\n",
        "  if y is io_err { return 0 }\n",
        "  if go != 0 { x = make() }\n",
        "  x.port\n",
        "  y.port\n",
        "  0\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].starts_with("DS2001 field access needs one struct"),
        "{diags:?}"
    );
    // A re-test after the store re-narrows the sticky face: the
    // re-tested reading survives the enclosing brackets.
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var go = 1\n",
        "  if x is io_err { return 0 }\n",
        "  if go != 0 { x = make() }\n",
        "  if x is io_err { return 0 }\n",
        "  {\n",
        "    const w = 1\n",
        "    w\n",
        "  }\n",
        "  x.port\n",
        "  0\n",
        "}\n",
    ));
}

/// The join's soundness faces: a genuinely mixed shape answers the
/// union, never either arm's face alone — the P0's conditional
/// reassignment still refuses (the store carries the declared union),
/// the disjoint match arms' store faces keep the union, and a `break`
/// keeps the widened exit over its untracked mid-body face.
#[test]
fn branch_join_mixed_shapes_answer_the_union() {
    let refused = |diags: Vec<String>| {
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].starts_with("DS2001 field access needs one struct"),
            "{diags:?}"
        );
    };
    // The P0's conditional-reassignment repro: the store of the declared
    // union widens the continuation to it.
    refused(check(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var go = 1\n",
        "  if x is io_err { return 0 }\n",
        "  if go != 0 { x = make() }\n",
        "  x.port\n",
        "  0\n",
        "}\n",
    )));
    // A genuinely mixed shape: the arms' store faces are disjoint, so
    // the continuation answers the union and no single member read
    // passes.
    refused(check(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "extern fn fail() -> io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var go = 1\n",
        "  if go != 0 { x = fail() } else { x = ok() }\n",
        "  x.port\n",
        "  0\n",
        "}\n",
    )));
    // The disjoint faces of an exhaustive match's arms keep the union.
    refused(check(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "extern fn fail() -> io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  match x {\n",
        "    io_err => { x = fail() }\n",
        "    config => { x = ok() }\n",
        "  }\n",
        "  x.port\n",
        "}\n",
    )));
    // A `break` carries an untracked mid-body face out of the loop, so
    // the body's stored binders widen to the declared face.
    refused(check(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var n = 0\n",
        "  var go = 1\n",
        "  if x is io_err { return 0 }\n",
        "  while n < 2 {\n",
        "    n += 1\n",
        "    x = ok()\n",
        "    if go != 0 { break }\n",
        "  }\n",
        "  x.port\n",
        "  0\n",
        "}\n",
    )));
}

/// The store's own face, positively: a store leaves the binding at the
/// stored value's face, so a narrower store keeps the member read (and
/// a disjoint re-test stays true on the second guard), the jump-free
/// loop exit unions the stored face with the entry narrow, the mixed
/// reassignment reads the stored members, the dead `is` test refuses in
/// value position, and the back edge never claims the previous
/// iteration's store.
#[test]
fn store_keeps_the_stored_value_face() {
    // The if-store of a narrower value: the stored `config` unions
    // with the untouched path's entry narrow, and the member read
    // passes without a re-test.
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var go = 1\n",
        "  if x is io_err { return 0 }\n",
        "  if go != 0 { x = ok() }\n",
        "  x.port\n",
        "  0\n",
        "}\n",
    ));
    // The second guard over the stored face: the store keeps `config`,
    // the disjoint re-test refines to the empty arm, and the read
    // stays true after it.
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  if x is io_err { return 0 }\n",
        "  x = ok()\n",
        "  if x is io_err { return 0 }\n",
        "  x.port\n",
        "  0\n",
        "}\n",
    ));
    // The jump-free loop exit: the body's stored `config` unions with
    // the zero-iteration path's entry narrow, and the member read
    // passes.
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var n = 0\n",
        "  if x is io_err { return 0 }\n",
        "  while n < 1 {\n",
        "    n += 1\n",
        "    x = ok()\n",
        "  }\n",
        "  x.port\n",
        "  0\n",
        "}\n",
    ));
    // The match probe over the stored face: after a store of the
    // narrower success union the bare `io_err` label names no member,
    // while the stored face's own arms stay live.
    let diags = check(concat!(
        "tag parse_error\n",
        "extern fn parse(text: string) -> config | parse_error\n",
        "fn store(text: string) -> () {\n",
        "  var kept: config | io_err | parse_error = parse(text)\n",
        "  kept = parse(text)\n",
        "  match kept {\n",
        "    io_err => ()\n",
        "    parse_error => ()\n",
        "    c => ()\n",
        "  }\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].starts_with("DS2045 a bare `io_err` names no member of `config | parse_error`"),
        "{diags:?}"
    );
    clean(concat!(
        "tag parse_error\n",
        "extern fn parse(text: string) -> config | parse_error\n",
        "fn store(text: string) -> () {\n",
        "  var kept: config | io_err | parse_error = parse(text)\n",
        "  kept = parse(text)\n",
        "  match kept {\n",
        "    parse_error => ()\n",
        "    c => ()\n",
        "  }\n",
        "}\n",
    ));
    // The provably dead test: over the stored face the disjoint `is`
    // test refuses in value position, and a condition position keeps
    // its sound empty-arm refinement (the case above).
    let diags = check(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  x = ok()\n",
        "  const b = x is io_err\n",
        "  0\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].starts_with("DS2045 the tested label `io_err` names no member of `config`"),
        "{diags:?}"
    );
    // The back edge never claims the previous iteration's store: the
    // pre-loop narrow store's sticky face demotes at the head, so the
    // body walk after a bracket reads the declared union while the
    // body re-stores the binder.
    let diags = check(concat!(
        "extern fn make() -> config | io_err\n",
        "extern fn ok() -> config\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  var n = 0\n",
        "  x = ok()\n",
        "  while n < 2 {\n",
        "    {\n",
        "      const w = x.port\n",
        "      w\n",
        "    }\n",
        "    x = make()\n",
        "    n += 1\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].starts_with("DS2001 field access needs one struct"),
        "{diags:?}"
    );
}

#[test]
fn match_arms_type_over_the_remainder() {
    // Sequential set semantics: the second arm binds what the first left;
    // the annotated first arm is a narrowing filter.
    clean(concat!(
        "fn f(x: int | string | bool) -> int {\n",
        "  match x {\n",
        "    s: string => 0,\n",
        "    i: int    => i + 1,\n",
        "    _         => 2,\n",
        "  }\n",
        "}\n",
    ));
}

#[test]
fn match_guards_narrow_the_arm_body() {
    clean(concat!(
        "fn f(x: int | string) -> int {\n",
        "  match x {\n",
        "    n if n is int => n + 1,\n",
        "    _             => 0,\n",
        "  }\n",
        "}\n",
    ));
}

#[test]
fn literal_arm_keeps_the_scrutinee_type() {
    // A literal arm covers no member atom, so it refines nothing: the
    // scrutinee binder keeps its type inside the arm body.
    clean(concat!(
        "fn f(x: int) -> int {\n",
        "  match x {\n",
        "    1 => x + 1,\n",
        "    _ => 0,\n",
        "  }\n",
        "}\n",
    ));
}

#[test]
fn match_arm_pattern_errors_report_once() {
    // The arm's pattern walks once (coverage and binders from the same
    // walk), so a pattern error is not double-reported.
    assert_eq!(
        check(concat!(
            "fn f(x: int | string) -> int {\n",
            "  match x {\n",
            "    1.5 => 0,\n",
            "    _   => 1,\n",
            "  }\n",
            "}\n",
        )),
        ["DS2001 a `float` literal cannot match `int | string`"]
    );
}

#[test]
fn non_exhaustive_match_names_the_missing_set() {
    assert_eq!(
        check(concat!(
            "tag timeout\n",
            "tag refused\n",
            "fn f(x: io_err | timeout | refused) -> int {\n",
            "  match x {\n",
            "    e if e is io_err => 0,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some(
            "DS2003 match on `io_err | timeout | refused` is not exhaustive: missing: `io_err | \
             timeout | refused`"
        )
    );
    // A guarded arm proves nothing; an unguarded arm covers.
    assert_eq!(
        check(concat!(
            "tag timeout\n",
            "tag refused\n",
            "fn f(x: io_err | timeout | refused) -> int {\n",
            "  match x {\n",
            "    e if e is io_err => 0,\n",
            "    e if e is timeout => 1,\n",
            "    _                 => 2,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        None
    );
}

/// A member arm carrying a value test can fail at run, so it closes
/// no atom: `foo(1)` leaves `foo` in the missing set, while `foo(_)`
/// and a later no-test member arm cover it, nested payload positions
/// and applied enum heads alike.
#[test]
fn a_value_tested_member_arm_covers_nothing() {
    // a value-tested member arm closes no atom: `foo(1)` can fail at
    // run, so `bar` alone does not exhaust; a later no-test member arm
    // or a wildcard payload covers the atom
    assert_eq!(
        check(concat!(
            "enum e { foo(int), bar }\n",
            "fn f(x: e) -> int {\n",
            "  match x {\n",
            "    foo(1) => 0,\n",
            "    bar => 1,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `foo | bar` is not exhaustive: missing: `foo`")
    );
    clean(concat!(
        "enum e { foo(int), bar }\n",
        "fn f(x: e) -> int {\n",
        "  match x {\n",
        "    foo(1) => 0,\n",
        "    foo(n) => n,\n",
        "    bar => 1,\n",
        "  }\n",
        "}\n",
    ));
    clean(concat!(
        "enum e { foo(int), bar }\n",
        "fn f(x: e) -> int {\n",
        "  match x {\n",
        "    foo(_) => 0,\n",
        "    bar => 1,\n",
        "  }\n",
        "}\n",
    ));
    // a guarded member arm proves nothing either way
    assert_eq!(
        check(concat!(
            "enum e { foo(int), bar }\n",
            "fn f(x: e) -> int {\n",
            "  match x {\n",
            "    foo(n) if n > 0 => n,\n",
            "    bar => 1,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `foo | bar` is not exhaustive: missing: `foo`")
    );
    // a value test at a nested case-payload position leaves the outer
    // atom open the same way; a later no-test payload arm covers it
    assert_eq!(
        check(concat!(
            "enum inner { one(int) }\n",
            "enum e { foo(inner), bar }\n",
            "fn f(x: e) -> int {\n",
            "  match x {\n",
            "    foo(one(1)) => 0,\n",
            "    bar => 1,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `foo | bar` is not exhaustive: missing: `foo`")
    );
    clean(concat!(
        "enum inner { one(int) }\n",
        "enum e { foo(inner), bar }\n",
        "fn f(x: e) -> int {\n",
        "  match x {\n",
        "    foo(one(1)) => 0,\n",
        "    foo(one(n)) => n,\n",
        "    bar => 1,\n",
        "  }\n",
        "}\n",
    ));
    // an applied enum head stays case-wise: `some(1)` leaves the head
    // open, `some(_)` beside it closes it
    assert_eq!(
        check(concat!(
            "enum opt[t] { some(t), nada }\n",
            "fn f(x: opt[int]) -> int {\n",
            "  match x {\n",
            "    some(1) => 1,\n",
            "    nada => 0,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `opt[int]` is not exhaustive: missing: `opt[int]`")
    );
    clean(concat!(
        "enum opt[t] { some(t), nada }\n",
        "fn f(x: opt[int]) -> int {\n",
        "  match x {\n",
        "    some(1) => 1,\n",
        "    some(_) => 2,\n",
        "    nada => 0,\n",
        "  }\n",
        "}\n",
    ));
}

/// A nested case pattern inside an enum-payload arm resolves against
/// the payload's own type: its coverage stays inside the payload — a
/// partial case test is a run-failing tag test like a literal, closing
/// no outer atom and leaving the later arms the full remainder — so
/// the foreign-case refusal names the payload type, a tested payload
/// arm needs a later settling arm, and both nested spellings beside a
/// settling arm check clean.
#[test]
fn nested_case_payload_arms_resolve_the_payloads_own_type() {
    // the settling spellings: a tested payload arm beside a no-test
    // payload arm closes the case; both spellings accepted
    clean(concat!(
        "enum inner { duo, mono }\n",
        "enum bar { foo(inner), baz }\n",
        "fn f(x: bar) -> int {\n",
        "  match x {\n",
        "    foo(inner::duo) => 1,\n",
        "    foo(v) => 2,\n",
        "    baz => 3,\n",
        "  }\n",
        "}\n",
    ));
    clean(concat!(
        "enum inner { duo, mono }\n",
        "enum bar { foo(inner), baz }\n",
        "fn f(x: bar) -> int {\n",
        "  match x {\n",
        "    foo(duo) => 1,\n",
        "    foo(_) => 2,\n",
        "    baz => 3,\n",
        "  }\n",
        "}\n",
    ));
    // a full case-set or-pattern in the payload matches every payload
    // value, so it closes the outer atom by itself
    clean(concat!(
        "enum inner { duo, mono }\n",
        "enum bar { foo(inner), baz }\n",
        "fn f(x: bar) -> int {\n",
        "  match x {\n",
        "    foo(duo | mono) => 1,\n",
        "    baz => 2,\n",
        "  }\n",
        "}\n",
    ));
    // the same member test inside a struct payload field
    clean(concat!(
        "enum inner { duo, mono }\n",
        "enum bar { foo { it: inner }, baz }\n",
        "fn f(x: bar) -> int {\n",
        "  match x {\n",
        "    foo { it: inner::duo } => 1,\n",
        "    foo { it: _ } => 2,\n",
        "    baz => 3,\n",
        "  }\n",
        "}\n",
    ));
    // the foreign nested case refuses naming the payload's own type,
    // never the outer case or the scrutinee: the qualified spelling
    // reports the case atom, the bare spelling the unknown member
    assert_eq!(
        check(concat!(
            "enum inner { duo, mono }\n",
            "enum other { alien }\n",
            "enum bar { foo(inner) }\n",
            "fn f(x: bar) -> int {\n",
            "  match x {\n",
            "    foo(other::alien) => 1,\n",
            "    _ => 0,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2001 pattern `alien` is not a member of `duo | mono`")
    );
    assert_eq!(
        check(concat!(
            "enum inner { duo, mono }\n",
            "enum other { alien }\n",
            "enum bar { foo(inner) }\n",
            "fn f(x: bar) -> int {\n",
            "  match x {\n",
            "    foo(alien) => 1,\n",
            "    _ => 0,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2045 a bare `alien` names no member of `duo | mono`")
    );
    // a tested payload arm alone closes no outer atom, the same
    // discipline a literal test follows: it needs a later no-test payload arm or
    // catchall, and it never shrinks the remainder the sibling arms
    // resolve against
    assert_eq!(
        check(concat!(
            "enum inner { duo, mono }\n",
            "enum bar { foo(inner), baz }\n",
            "fn f(x: bar) -> int {\n",
            "  match x {\n",
            "    foo(inner::duo) => 1,\n",
            "    foo(inner::mono) => 2,\n",
            "    baz => 3,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `foo | baz` is not exhaustive: missing: `foo`")
    );
}

/// The one literal vocabulary the exhaustiveness walk closes at the
/// value level: both `true` and `false` tested by unguarded arms
/// exhaust the bool atom itself, so a literal bool match needs no
/// catchall; one literal alone, or a guarded literal, keeps the honest
/// missing-`bool` refusal, and a catchall beside the pair stays clean.
#[test]
fn literal_bool_arms_exhaust_the_bool_atom_when_both_tested() {
    clean(concat!(
        "fn f(ok: bool) -> string {\n",
        "  match ok {\n",
        "    true => \"yes\",\n",
        "    false => \"no\",\n",
        "  }\n",
        "}\n",
    ));
    // the arms run in order, so the reversed pair is the same cover
    clean(concat!(
        "fn f(ok: bool) -> string {\n",
        "  match ok {\n",
        "    false => \"no\",\n",
        "    true => \"yes\",\n",
        "  }\n",
        "}\n",
    ));
    // an or-pattern carrying both literals is one always-matching arm
    clean(concat!(
        "fn f(ok: bool) -> string {\n",
        "  match ok {\n",
        "    true | false => \"either\",\n",
        "  }\n",
        "}\n",
    ));
    // one literal alone misses the other value, so the atom stays
    // uncovered and the missing set names the whole atom
    assert_eq!(
        check(concat!(
            "fn f(ok: bool) -> string {\n",
            "  match ok {\n",
            "    true => \"yes\",\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `bool` is not exhaustive: missing: `bool`")
    );
    // a guarded literal proves nothing, so the pair needs the unguarded
    // test on both sides
    assert_eq!(
        check(concat!(
            "fn f(ok: bool, c: bool) -> string {\n",
            "  match ok {\n",
            "    true if c == true => \"yes\",\n",
            "    false => \"no\",\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `bool` is not exhaustive: missing: `bool`")
    );
    // the literal closure composes beside a catchall over a wider
    // union; the literal arms subtract nothing from the remainder, so
    // the catchall binder keeps the whole scrutinee type
    clean(concat!(
        "fn f(x: bool | int) -> int {\n",
        "  match x {\n",
        "    true => 1,\n",
        "    false => 2,\n",
        "    i => 3,\n",
        "  }\n",
        "}\n",
    ));
    // without the catchall the union's other member stays missing
    assert_eq!(
        check(concat!(
            "fn f(x: bool | int) -> int {\n",
            "  match x {\n",
            "    true => 1,\n",
            "    false => 2,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `int | bool` is not exhaustive: missing: `int`")
    );
}

#[test]
fn bare_tag_arms_are_member_tests() {
    // A bare unit-tag arm names a member test: it credits
    // exhaustiveness, dispatches by value, and binds nothing.
    clean(concat!(
        "tag on\n",
        "tag off\n",
        "fn f(s: on | off) -> string {\n",
        "  match s {\n",
        "    on => \"a\",\n",
        "    off => \"b\",\n",
        "  }\n",
        "}\n",
    ));
    // A missing tag arm names the missing member.
    assert_eq!(
        check(concat!(
            "tag on\n",
            "tag off\n",
            "fn f(s: on | off) -> string {\n",
            "  match s {\n",
            "    on => \"a\",\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2003 match on `on | off` is not exhaustive: missing: `off`")
    );
    // A tag the scrutinee does not carry is an error, not a binding.
    assert_eq!(
        check(concat!(
            "tag on\n",
            "fn f(x: int | io_err) -> int {\n",
            "  match x {\n",
            "    on => 1,\n",
            "    _   => 2,\n",
            "  }\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2045 a bare `on` names no member of `int | io_err`")
    );
}

#[test]
fn tag_arms_win_over_same_named_locals_and_declarations_still_bind() {
    // The type-namespace entry wins in test positions: the local `on`
    // cannot capture the arm, and the match still exhausts by tags.
    clean(concat!(
        "tag on\n",
        "tag off\n",
        "fn f(s: on | off, on: int) -> string {\n",
        "  match s {\n",
        "    on => \"a\",\n",
        "    off => \"b\",\n",
        "  }\n",
        "}\n",
    ));
    // Declaration positions bind as ever: a local may share a tag's name.
    clean(concat!(
        "tag on\n",
        "fn f() -> int {\n",
        "  const on = 3\n",
        "  on\n",
        "}\n",
    ));
}

#[test]
fn or_patterns_of_unit_tags_form_one_member_set() {
    // Alternatives that are both tag tests bind no names, so the
    // or-pattern is one member set, not an inconsistent-binding error.
    clean(concat!(
        "tag timeout\n",
        "tag refused\n",
        "tag ready\n",
        "fn f(e: timeout | refused | ready) -> int {\n",
        "  match e {\n",
        "    timeout | refused => 1,\n",
        "    ready => 2,\n",
        "  }\n",
        "}\n",
    ));
    // Mixing a tag test with a binder still binds different names.
    assert_eq!(
        check(concat!(
            "tag timeout\n",
            "tag refused\n",
            "fn f(e: timeout | refused) -> int {\n",
            "  match e {\n",
            "    timeout | other => 1,\n",
            "    refused => 2,\n",
            "  }\n",
            "}\n",
        ))
        .first()
        .map(String::as_str),
        Some("DS2001 or-pattern alternatives bind different names")
    );
}

#[test]
fn try_propagation_checks_containment() {
    // The ok part survives, the error members must be contained:
    // at an expected position the split runs by the expectation, and
    // every propagated member must be carried by the return union.
    clean("fn f(x: int | io_err) -> string | io_err { str(x?) }\n");
    assert_eq!(
        check(concat!(
            "fn f(x: int | io_err) -> config {\n",
            "  config { host: \"h\", port: x? }\n",
            "}\n",
        ))
        .first()
        .map(String::as_str),
        Some("DS2008 `?` propagates `io_err`, which the return union `config` does not contain")
    );
}

#[test]
fn tail_try_over_a_contained_union_is_the_return() {
    // The canonical shape: the final-expression `?` splits against the
    // return union, so a fully-contained operand yields itself — the
    // expression IS the return.
    clean(concat!(
        "tag parse_err\n",
        "extern fn read_file (path: string) -> string | io_err\n",
        "extern fn parse_config (text: string) -> config | parse_err\n",
        "fn load_config(path: string) -> config | io_err | parse_err {\n",
        "  const text = read_file(path)?\n",
        "  parse_config(text)?\n",
        "}\n",
    ));
    // An operand sharing no member with the return union still leaves
    // nothing.
    assert_eq!(
        check(concat!(
            "extern fn read_file (path: string) -> string | io_err\n",
            "fn f(path: string) -> config {\n",
            "  read_file(path)?\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2065 `?` leaves nothing: every member of `string | io_err` propagates")
    );
    // A member outside the return union cannot propagate through the tail.
    assert_eq!(
        check(concat!(
            "extern fn read_file (path: string) -> string | io_err\n",
            "fn f() -> config | io_err {\n",
            "  read_file(\"x\")?\n",
            "}\n",
        ))
        .last()
        .map(String::as_str),
        Some(
            "DS2008 `?` propagates `string`, which the return union `io_err | config` does not \
             contain"
        )
    );
}

/// The wrapper shape: a binding over an operand fully contained in the
/// return union keeps nothing — every member propagates — and the note
/// names the two spellings that work, the annotated binding keeping the
/// success side and the tail position.
#[test]
fn a_binding_over_a_fully_contained_union_names_the_annotated_fix() {
    let note_of = |source: &str| -> Vec<String> {
        let combined = format!("{PRELUDE}{source}");
        let mut files = Files::new();
        let file = files.add_source("t.ds", &combined);
        let ast = parse(&files, file).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
        type_check(&files, &[ast])
            .diags
            .iter()
            .flat_map(|d| d.notes.clone())
            .collect()
    };
    assert_eq!(
        check(concat!(
            "extern fn read_file (path: string) -> string | io_err\n",
            "fn wrap(path: string) -> string | io_err {\n",
            "  const t = read_file(path)?\n",
            "  t\n",
            "}\n",
        )),
        [
            "DS2065 `?` leaves nothing: every member of `string | io_err` propagates into the \
             enclosing return union"
        ]
    );
    assert_eq!(
        note_of(concat!(
            "extern fn read_file (path: string) -> string | io_err\n",
            "fn wrap(path: string) -> string | io_err {\n",
            "  const t = read_file(path)?\n",
            "  t\n",
            "}\n",
        )),
        [
            "keep the success side with an annotated binding (`const t: string = ...?`), or leave \
             the `?` in tail position"
        ]
    );
    // the annotated binding the note names checks clean
    clean(concat!(
        "extern fn read_file (path: string) -> string | io_err\n",
        "fn wrap(path: string) -> string | io_err {\n",
        "  const t: string = read_file(path)?\n",
        "  t\n",
        "}\n",
    ));
}

#[test]
fn mid_block_return_try_over_a_contained_union_is_the_return() {
    // A statement-position `return e?` types its operand against the
    // declared return, exactly like the final-expression shape: a
    // fully-contained union keeps itself instead of reporting an empty
    // success part.
    clean(concat!(
        "extern fn read_file (path: string) -> config | io_err\n",
        "fn load_config(path: string) -> config | io_err {\n",
        "  if path == \"x\" {\n",
        "    return read_file(path)?\n",
        "  }\n",
        "  read_file(path)?\n",
        "}\n",
    ));
    // A member outside the return union still cannot propagate.
    assert_eq!(
        check(concat!(
            "extern fn read_file (path: string) -> string | io_err\n",
            "fn f(path: string) -> config | io_err {\n",
            "  if path == \"x\" {\n",
            "    return read_file(path)?\n",
            "  }\n",
            "  read_file(path)?\n",
            "}\n",
        ))
        .first()
        .map(String::as_str),
        Some(
            "DS2008 `?` propagates `string`, which the return union `io_err | config` does not \
             contain"
        )
    );
}

#[test]
fn branch_final_try_splits_against_the_expected_return() {
    // The final-expression anchor threads through if and match branch
    // finals, so a fully-contained union keeps itself in every branch.
    clean(concat!(
        "extern fn read_file (path: string) -> config | io_err\n",
        "fn load(path: string) -> config | io_err {\n",
        "  if path == \"x\" {\n",
        "    read_file(path)?\n",
        "  } else {\n",
        "    read_file(path)?\n",
        "  }\n",
        "}\n",
    ));
    clean(concat!(
        "tag on\n",
        "tag off\n",
        "extern fn read_file (path: string) -> config | io_err\n",
        "fn load(g: on | off, path: string) -> config | io_err {\n",
        "  match g {\n",
        "    on => read_file(path)?,\n",
        "    off => read_file(path)?,\n",
        "  }\n",
        "}\n",
    ));
    // A member outside the return union still cannot propagate through a
    // branch final.
    assert_eq!(
        check(concat!(
            "extern fn read_file (path: string) -> string | io_err\n",
            "fn f(path: string) -> config | io_err {\n",
            "  if path == \"x\" {\n",
            "    read_file(path)?\n",
            "  } else {\n",
            "    read_file(path)?\n",
            "  }\n",
            "}\n",
        ))
        .first()
        .map(String::as_str),
        Some(
            "DS2008 `?` propagates `string`, which the return union `io_err | config` does not \
             contain"
        )
    );
}

#[test]
fn for_over_a_range_binds_the_element_and_gates_endpoints() {
    // The range's element type is the endpoints' shared integer width;
    // the body's binder carries it.
    clean(concat!(
        "fn f() -> int {\n",
        "  var total: int = 0\n",
        "  for i in 1..5 {\n",
        "    total += i\n",
        "  }\n",
        "  total\n",
        "}\n",
    ));
    clean(concat!(
        "fn f(x: int, n: int) -> bool {\n",
        "  for i in x..n { }\n",
        "  x in 0..n\n",
        "}\n",
    ));
    // Float endpoints are rejected naming the conversion discipline.
    assert_eq!(
        check("fn f() -> () { for i in 1.0..5.0 { } }\n")
            .first()
            .map(String::as_str),
        Some(
            "DS2001 range endpoints are integers, `float` and `float` given; conversions are \
             explicit"
        )
    );
    // Mixed integer widths name the conversion, like arithmetic.
    assert_eq!(
        check(concat!(
            "tag u32\n",
            "fn f(a: u32, b: int) -> () {\n",
            "  for i in a..b { }\n",
            "}\n",
        ))
        .first()
        .map(String::as_str),
        Some("DS2001 mixed integer widths `u32` and `int`; conversions are explicit: `u32(x)`")
    );
    // Non-numeric endpoints never iterate.
    assert_eq!(
        check("fn f(s: string) -> () { for i in s..5 { } }\n")
            .first()
            .map(String::as_str),
        Some(
            "DS2001 range endpoints are integers, `string` and `int` given; conversions are \
             explicit"
        )
    );
}

#[test]
fn range_membership_checks_against_the_element_type() {
    // `x in a..b` is bool-typed against the range's element type.
    clean("fn f(x: int) -> bool { x in 1..=5 }\n");
    assert_eq!(
        check("fn f(x: float) -> bool { x in 1..5 }\n")
            .first()
            .map(String::as_str),
        Some(
            "DS2001 range membership needs the range's integer type, `float` given; conversions \
             are explicit: `int(x)`"
        )
    );
    // A range itself is not a storable value: only `for`-in and `in`
    // consume it.
    assert_eq!(
        check("fn f() -> () { const r = 1..5 }\n")
            .first()
            .map(String::as_str),
        Some("DS2002 a range is not a storable value; ranges are `for`-in and `in` sugar")
    );
}

#[test]
fn err_handler_is_difference_typed() {
    // (config | io_err) - io_err == config, so the `==` against config is
    // well-typed.
    clean(concat!(
        "extern fn load () -> config | io_err\n",
        "extern fn default_config () -> config\n",
        "const cfg = load().err((e) => {\n",
        "  default_config()\n",
        "})\n",
        "const same = cfg == default_config()\n",
    ));
    // A handler whose parameter is disjoint from the operand is an error.
    assert_eq!(
        check(concat!(
            "extern fn load () -> config | io_err\n",
            "extern fn default_config () -> config\n",
            "const cfg = load().err((e: int) => { default_config() })\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2001 the handler's `err` handles `int`, which `io_err | config` does not carry")
    );
}

#[test]
fn handler_parameters_take_the_handled_members() {
    // An identity handler covers nothing: no disjoint refusal fires, the
    // first walk stands, and the operand stays whole.
    clean(concat!(
        "extern fn load () -> config | io_err\n",
        "const cfg = load().ok((x) => x)\n",
    ));
    // The handled members are the parameter's expected type: `e` lands
    // at io_err and the use at the handled type checks.
    clean(concat!(
        "extern fn load () -> config | io_err\n",
        "extern fn announce (e: io_err) -> config\n",
        "const cfg = load().err((e) => announce(e))\n",
    ));
    // A forward-declared binding's error, first used inside a handler
    // body the re-walk would re-type, reports exactly once: a walk that
    // reported from outside the body keeps the first walk whole. The
    // handler body's own read of the plain top-level binding refuses at
    // the value-use door, once beside it.
    let diags = check(concat!(
        "extern fn load () -> config | io_err\n",
        "extern fn announce (e: io_err) -> config\n",
        "const cfg = load().err((e) => late_value)\n",
        "const late_value = announce(1)\n",
    ));
    assert_eq!(
        diags.iter().filter(|d| d.starts_with("DS2001 ")).count(),
        1,
        "the argument mismatch reports once: {diags:?}"
    );
    assert_eq!(
        diags.iter().filter(|d| d.starts_with("DS2067 ")).count(),
        1,
        "the handler body's top-level read refuses once: {diags:?}"
    );
}

#[test]
fn the_ok_handler_defaults_to_the_present_value_arm() {
    // A body walk deriving no set over a `t | none` receiver defaults the
    // handled side to the receiver minus `none`: the un-annotated parameter
    // lands at the present type and the body re-walks there, the `none`
    // member flowing the remainder.
    clean(concat!(
        "extern fn peek () -> int | none\n",
        "const v = peek().ok((x) => x + 1)\n",
    ));
    // The defaulted answer carries the flowed `none` beside the handler's
    // own answer.
    let diags = check(concat!(
        "extern fn peek () -> int | none\n",
        "const v: string = peek().ok((x) => x + 1)\n",
    ));
    assert!(
        diags
            .iter()
            .any(|diag| diag.contains("has type `none | int`")),
        "the defaulted answer should type `none | int`, got: {diags:?}"
    );
}

#[test]
fn numeric_table_int_float_split() {
    clean("fn f(a: int, b: int) -> int { a +% b }\n");
    clean("fn f(a: float, b: float) -> float { a + b }\n");
    // Wrapping operators are integer-only.
    assert_eq!(check("fn f(a: float, b: float) -> float { a +% b }\n"), [
        "DS2001 wrapping operators are integer-only; floats are IEEE"
    ]);
    // Mixed int/float arithmetic suggests the explicit conversion.
    let diags = check("fn f(a: int, b: float) -> float { a + b }\n");
    assert_eq!(diags.as_slice(), [
        "DS2001 mixed numeric operands `int` and `float`; conversions are explicit"
    ]);
    // Suffixes name their atoms: unsuffixed is int, `f32` needs the atom.
    clean("fn f() -> int { 1 + 2 }\n");
    assert_eq!(check("fn f() -> float { 1.5f32 }\n"), ["DS2002 `float \
                                                        literal suffix` \
                                                        needs a declared \
                                                        `f32` type; \
                                                        inference never \
                                                        falls back"]);
}

#[test]
fn byte_literals_type_through_a_declared_byte_atom() {
    // The record pins `b'x'` as a single byte but names no byte
    // type, so the literal types through the declared-atom convention
    // like any width suffix: inference never falls back, and a
    // declared `byte` is a distinct atom disjoint from `int`.
    assert_eq!(check("fn f() -> () { const b: int = b'x' }\n"), [
        "DS2002 `byte literal` needs a declared `byte` type; inference never falls back"
    ]);
    clean("tag byte\nfn f() -> () { const b: byte = b'x' }\n");
    assert_eq!(check("tag byte\nfn f() -> () { const n: int = b'x' }\n"), [
        "DS2001 `annotated binding` has type `byte`, not contained in `int`"
    ]);
}

#[test]
fn structural_equality_carve_outs() {
    clean("fn f(a: int, b: int) -> bool { a == b }\n");
    clean("const same = config { host: \"h\", port: 1 } == config { host: \"h\", port: 1 }\n");
    // Disjoint operands make `==` constant: rejected.
    assert_eq!(check("fn f(a: int, b: string) -> bool { a == b }\n"), [
        "DS2001 `int` and `string` share no member; `==` would be constant"
    ]);
    // Function comparison is rejected statically.
    assert_eq!(check("fn f(g: fn(int) -> int) -> bool { g == g }\n"), [
        "DS2001 function comparison is rejected"
    ]);
}

#[test]
fn interpolation_holes_convert_printable_primitives() {
    // A hole is a string context; the printable primitives convert
    // through str(e) implicitly, in both hole spellings
    clean("const s = \"count: ${1}\"\n");
    clean("const s = \"${1.5} ${true} ${'x'}\"\n");
    clean("fn f(x: int, s: string) -> string { \"v=${x} w=$s\" }\n");
    clean("const s = \"${str(1)}\"\n");
}

#[test]
fn interpolation_rejects_unprintable_and_union_holes() {
    // a struct operand without a `show` impl refuses naming the remedy
    assert_eq!(
        check(concat!(
            "const c = config { host: \"h\", port: 1 }\n",
            "const s = \"${c}\"\n",
        )),
        [
            "DS2001 interpolation hole has type `config`; the printable primitives (bool, byte, \
             char, float, int, string) convert implicitly, every other type carries `show`"
        ]
    );
    // a union operand extracts first (or carries a whole-union impl)
    assert_eq!(check("fn f(x: int | io_err) -> string { \"${x}\" }\n"), [
        "DS2001 interpolation hole has type `int | io_err`; the printable primitives (bool, byte, \
         char, float, int, string) convert implicitly, every other type carries `show`"
    ]);
}

/// The refusal's help note names what to do: derive or implement
/// `show` for a single-member type, extract or impl for a union.
#[test]
fn interpolation_refusal_notes_name_the_remedy() {
    let note_of = |prelude: &str, source: &str| -> Vec<String> {
        let combined = format!("{prelude}{source}");
        let mut files = Files::new();
        let file = files.add_source("t.ds", &combined);
        let ast = parse(&files, file).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
        type_check(&files, &[ast])
            .diags
            .iter()
            .flat_map(|d| d.notes.clone())
            .collect()
    };
    assert_eq!(
        note_of(
            PRELUDE,
            concat!(
                "const c = config { host: \"h\", port: 1 }\n",
                "const s = \"${c}\"\n",
            )
        ),
        ["derive `show` (`#[derive(show)]`) or implement `show` for this type"]
    );
    assert_eq!(
        note_of(PRELUDE, "fn f(x: int | io_err) -> string { \"${x}\" }\n"),
        ["extract a member first, or implement `show` over the whole union"]
    );
    // the keyed-union gate's note names the extraction and the narrowing
    let shows_note_of = |source: &str| note_of(&format!("{PRELUDE}{SHOW_FAMILY}"), source);
    assert_eq!(
        shows_note_of("const x: int | none = 5\nconst s = \"${x}\"\n"),
        ["extract a member first (`unwrap_or` on an optional), or narrow with `is` or a `match`"]
    );
}

/// A hole whose operand carries `show` checks clean: the derived
/// impl, the hand-written trait impl, the inherent member, a
/// whole-union head, and a bound-variable receiver (the assumption's
/// runtime-evidence dispatch) all answer; a boundless type variable
/// keeps the standard refusal.
#[test]
fn interpolation_accepts_show_carrying_operands() {
    clean(concat!(
        "trait show {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "struct cell { v: int }\n",
        "impl show for cell {\n",
        "  fn show(self) -> string { \"cell\" }\n",
        "}\n",
        "const c = cell { v: 1 }\n",
        "const s = \"$c and ${c}\"\n",
    ));
    clean(concat!(
        "trait show {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "struct cell { v: int }\n",
        "impl cell {\n",
        "  fn show(self) -> string { \"cell\" }\n",
        "}\n",
        "const c = cell { v: 1 }\n",
        "const s = \"$c\"\n",
    ));
    clean(concat!(
        "trait show {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "impl show for int | io_err {\n",
        "  fn show(self) -> string { \"u\" }\n",
        "}\n",
        "fn f(x: int | io_err) -> string { \"${x}\" }\n",
    ));
    // the assumption-answered form checks clean: the hole records the
    // member and the lowering resolves the dispatch through the frame's
    // runtime-evidence slot
    clean(concat!(
        "trait show {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "fn f[t: show](v: t) -> string { \"$v\" }\n",
    ));
    // a boundless type variable names no assumption and no instance
    // serves it: the standard refusal, the variable rendering under
    // its minted internal name
    let boundless = check(concat!(
        "trait show {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "fn f[t](v: t) -> string { \"$v\" }\n",
    ));
    assert_eq!(boundless.len(), 1);
    assert!(
        boundless[0].starts_with("DS2001 interpolation hole has type `$t#")
            && boundless[0].ends_with(
                "the printable primitives (bool, byte, char, float, int, string) convert \
                 implicitly, every other type carries `show`"
            ),
        "the boundless variable hole keeps the standard refusal: {boundless:?}"
    );
}

#[test]
fn explicit_str_shares_the_holes_show_dispatch() {
    // A show-carrying operand dispatches at the call's own span, exactly
    // like the interpolation hole.
    clean(concat!(
        "trait show {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "impl show for config {\n",
        "  fn show(self) -> string { \"${self.port}\" }\n",
        "}\n",
        "fn f(c: config) -> string { str(c) }\n",
    ));
    // A list and a tuple carry no show instance: the explicit call refuses
    // naming the operand's type, never the lowering's internal boundary.
    assert_eq!(check("fn f(xs: list[int]) -> string { str(xs) }\n"), [
        "DS2001 `str` operand has type `list[int]`; the printable primitives (bool, byte, char, \
         float, int, string) convert directly, every other type carries `show`"
    ]);
    assert_eq!(check("fn f(t: (int, int)) -> string { str(t) }\n"), [
        "DS2001 `str` operand has type `(int, int)`; the printable primitives (bool, byte, char, \
         float, int, string) convert directly, every other type carries `show`"
    ]);
}

#[test]
fn bare_ident_hole_resolves_and_reports() {
    clean("fn f(x: int) -> string { \"v=$x\" }\n");
    assert_eq!(check("const s = \"v=$missing\"\n"), [
        "DS2004 unknown name `missing`",
        "DS2002 `missing` does not resolve to a value"
    ]);
}

#[test]
fn method_selection_through_instances_and_assumptions() {
    // A concrete receiver resolves through the instance environment.
    clean(concat!(
        "trait show {\n",
        "  fn text(self) -> string\n",
        "}\n",
        "impl show for int {\n",
        "  fn text(self) -> string { str(self) }\n",
        "}\n",
        "fn f(x: int) -> string { x.text() }\n",
    ));
    // No instance: an unsatisfied constraint, not any fallback.
    assert_eq!(
        check(concat!(
            "trait show {\n",
            "  fn text(self) -> string\n",
            "}\n",
            "fn f(x: int) -> string { x.text() }\n",
        ))
        .last()
        .map(String::as_str),
        Some("DS2013 no instance of `show` for `int`")
    );
    // A generic bound carries the assumption into the body.
    clean(concat!(
        "trait show {\n",
        "  fn text(self) -> string\n",
        "}\n",
        "fn shown[t: show](x: t) -> string { x.text() }\n",
    ));
    // Two traits, both satisfied: true ambiguity.
    assert_eq!(
        check(concat!(
            "trait show {\n",
            "  fn text(self) -> string\n",
            "}\n",
            "trait render {\n",
            "  fn text(self) -> string\n",
            "}\n",
            "impl show for int { }\n",
            "impl render for int { }\n",
            "fn f(x: int) -> string { x.text() }\n",
        ))
        .last()
        .map(String::as_str),
        Some(
            "DS2014 dot-call `text` is truly ambiguous between `show` and `render`; qualify with \
             `Trait::text`"
        )
    );
}

#[test]
fn tuples_and_struct_literals_check_shapes() {
    clean("const kv: (string, int) = (\"host\", 8080)\n");
    clean("const c = config { host: \"h\", port: 1 }\n");
    // Missing fields and wrong field types are named.
    assert_eq!(check("const c = config { host: \"h\" }\n"), [
        "DS2001 `config` literal misses field `port`"
    ]);
    assert_eq!(check("const c = config { host: \"h\", port: \"x\" }\n"), [
        "DS2001 `field value` has type `string`, not contained in `int`"
    ]);
    // Punning reads the field name as a value use.
    clean("fn f(host: string) -> config {\n  config { host, port: 1 }\n}\n");
}

#[test]
fn receivers_bind_self_and_annotate_self_type() {
    // Record 6.1: the receiver is `self` (borrow) or `mut self` (exclusive
    // window), exempt from annotation and typed `Self`; other parameters
    // and the return may spell `Self`.
    clean(concat!(
        "trait add {\n",
        "  fn add(self, other: Self) -> Self\n",
        "}\n",
        "impl add for int {\n",
        "  fn add(self, other: Self) -> Self { self + other }\n",
        "}\n",
    ));
    clean(concat!(
        "trait bump {\n",
        "  fn bump(mut self) -> int\n",
        "}\n",
        "impl bump for int {\n",
        "  fn bump(mut self) -> int { self + 1 }\n",
        "}\n",
    ));
    // Inherent impls see `Self` too, and the receiver binds their target.
    clean(concat!(
        "impl int {\n",
        "  fn zero(self) -> Self { self - self }\n",
        "}\n",
    ));
    // The receiver's type is the implementing type: a field access
    // through it checks.
    clean(concat!(
        "impl config {\n",
        "  fn host(self) -> string { self.host }\n",
        "}\n",
    ));
    // A member referencing `Self` outside the member scopes does not
    // resolve: `Self` binds inside trait/impl declarations only, and the
    // resolver's refusal stands alone (the parameter's inference
    // fallback would only repeat it).
    assert_eq!(check("fn f(x: Self) -> int { 1 }\n").as_slice(), [
        "DS2004 unknown type `Self`",
    ]);
}

#[test]
fn self_as_a_type_name_is_retired() {
    // One diagnostic names the replacement; the annotation fallbacks stay
    // silent under it.
    assert_eq!(check("fn f(x: self) -> int { 1 }\n").as_slice(), [
        "DS2015 `self` is retired as a type name; the receiver type is spelled `Self`"
    ]);
    assert_eq!(check("trait t {\n  fn f(self) -> self\n}\n").as_slice(), [
        "DS2015 `self` is retired as a type name; the receiver type is spelled `Self`"
    ]);
}

#[test]
fn the_annotated_receiver_is_the_old_spelling() {
    // The pre-adoption `(self: self, ...)` shape reports the receiver
    // refusal once per member, not per annotation site.
    assert_eq!(
        check(concat!("trait t {\n", "  fn f(self: self) -> int\n", "}\n",)).as_slice(),
        [
            "DS2016 the receiver is spelled `self` or `mut self` with no annotation; it is typed \
             `Self`"
        ]
    );
    assert_eq!(
        check(concat!(
            "trait t {\n",
            "  fn f(self) -> int\n",
            "}\n",
            "impl t for int {\n",
            "  fn f(self: int) -> int { 1 }\n",
            "}\n",
        ))
        .as_slice(),
        [
            "DS2016 the receiver is spelled `self` or `mut self` with no annotation; it is typed \
             `Self`"
        ]
    );
}

#[test]
fn field_access_needs_one_struct() {
    clean("fn f(c: config) -> int { c.port }\n");
    assert_eq!(check("fn f(c: config | int) -> int { c.port }\n"), [
        "DS2001 field access needs one struct, `int | config` given; narrow with `is` first"
    ]);
}

#[test]
fn difference_types_erase_to_the_solved_shape() {
    // `io_err - io_err` erases entirely: the annotation solves to
    // `empty`, and nothing inhabits it — no any fallback.
    // the erased annotation refuses the never-typed binding, and the
    // directed label against the erased set refuses unknown-member,
    // rendering the empty shape the difference solved to
    assert_eq!(check("const x: io_err - io_err = io_err\n"), [
        "DS2053 binding annotated `never`: no value inhabits the type, so the binder holds nothing",
        "DS2045 a bare `io_err` names no member of `never`",
    ]);
}

#[test]
fn optional_sugar_is_union_none_everywhere() {
    clean("fn f(x: int?) -> int | none { x }\n");
    clean("fn g(x: int | none) -> int? { x }\n");
}

#[test]
fn a_binding_tail_checks_and_the_block_value_is_unit() {
    // The final statement of a block checks even when it is a binding
    // (script entry files fold into exactly this shape), and the block's
    // value is then unit: a non-unit boundary still fails containment.
    clean("fn f() -> int { const x = 1\n x\n}\n");
    clean("fn f() -> () { const x = 1\n}\n");
    let diags = check("fn f() -> int { const x = 1\n}\n");
    assert!(
        diags
            .iter()
            .any(|d| d.starts_with("DS2001") && d.contains("`function body`")),
        "the unit block fails the int boundary: {diags:?}"
    );
    let diags = check("fn f() -> () { const x = 1 + \"s\"\n}\n");
    assert!(
        diags
            .iter()
            .any(|d| d.starts_with("DS2001") && d.contains("`string` operands")),
        "the binding tail itself is checked: {diags:?}"
    );
}

/// A destructuring declaration binds exactly one tuple: the element
/// binders take their element types, a wrong arity is the tuple-pattern
/// error, and a union-typed initializer is rejected outright — picking
/// one member's types would bind without a coverage proof.
#[test]
fn destructuring_declarations_bind_one_tuple_or_reject() {
    clean("fn f(t: (int, string)) -> int { const (a, b) = t\n a }\n");
    clean("fn f(t: (int, string)) -> int { const (a, _) = t\n a }\n");
    // wrong arity: no member of the initializer's type matches
    assert_eq!(
        check("fn f(t: (int, string)) -> int { const (a, b, c) = t\n 0 }\n"),
        ["DS2001 tuple pattern of 3 element(s) matches no member of `(int, string)`"]
    );
    // a union initializer would bind one member's types unproven
    assert_eq!(
        check(concat!(
            "fn pick() -> (int, int) | none { (1, 2) }\n",
            "fn f() -> int { const u = pick()\n const (a, b) = u\n a }\n",
        )),
        [
            "DS2001 a destructuring declaration over `none | (int, int)` needs one tuple of 2 \
             element(s); narrow the union with a match first"
        ]
    );
}

/// A match arm's tuple pattern types and binds each element.
#[test]
fn match_arm_tuple_patterns_type_each_element() {
    clean("fn f(t: (int, string)) -> int { match t { (a, b) => a, } }\n");
    clean("fn f(t: (int, string)) -> string { match t { (_, b) => b, } }\n");
    // the element binder carries its own element type
    assert_eq!(
        check("fn f(t: (int, string)) -> string { match t { (a, b) => a, } }\n"),
        ["DS2001 `function body` has type `int`, not contained in `string`"]
    );
}

/// An arm's tuple pattern matches the distributed tuple members each
/// element sub-pattern selects: a union scrutinee solves the tuple
/// product as one member per element combination, so a case test inside
/// an element names that element type's members instead of refusing
/// against every other member's atom.
#[test]
fn distributed_tuple_members_match_their_element_tests() {
    // the case tests narrow the distribution and the remainder walk
    // closes the match: each tested position leaves only its own members
    clean(concat!(
        "enum inner { duo, mono }\n",
        "fn f(x: (inner, int) | none) -> int {\n",
        "  match x {\n",
        "    (duo, n) => n,\n",
        "    (mono, n) => n,\n",
        "    none => 0,\n",
        "  }\n",
        "}\n",
    ));
    // both positions distribute independently
    clean(concat!(
        "enum inner { duo, mono }\n",
        "fn f(x: (inner, inner)) -> int {\n",
        "  match x {\n",
        "    (duo, _) => 1,\n",
        "    (mono, duo) => 2,\n",
        "    (mono, mono) => 3,\n",
        "  }\n",
        "}\n",
    ));
    // a nested tuple element distributes the same way
    clean(concat!(
        "enum inner { duo, mono }\n",
        "enum mark { red, blue }\n",
        "fn f(x: ((inner, int), mark) | none) -> int {\n",
        "  match x {\n",
        "    ((duo, n), red) => n,\n",
        "    ((_, _), _) => 0,\n",
        "    none => 1,\n",
        "  }\n",
        "}\n",
    ));
    // a foreign case in an element test reports once, against the
    // element type's own members
    assert_eq!(
        check(concat!(
            "enum inner { duo, mono }\n",
            "enum other { alien }\n",
            "fn f(x: (inner, int) | none) -> int {\n",
            "  match x {\n",
            "    (alien, n) => n,\n",
            "    _ => 0,\n",
            "  }\n",
            "}\n",
        )),
        ["DS2045 a bare `alien` names no member of `duo | mono`"]
    );
    // a pattern whose arity names no member still refuses once
    assert_eq!(
        check(concat!(
            "enum inner { duo, mono }\n",
            "fn f(x: inner | none) -> int {\n",
            "  match x {\n",
            "    (a, b) => 0,\n",
            "    _ => 1,\n",
            "  }\n",
            "}\n",
        )),
        ["DS2001 tuple pattern of 2 element(s) matches no member of `none | duo | mono`"]
    );
}

/// Tuple construction is bidirectional against an expected tuple type:
/// each element receives its expected type, so the expected-consuming
/// forms infer inside a tuple the way they do in a return position.
#[test]
fn tuple_construction_propagates_expected_element_types() {
    clean("fn f() -> (list[int], int) { ([], 3) }\n");
    // the expected element reaches the empty literal; without a
    // matching element expectation the empty literal still demands one
    assert_eq!(check("fn f() -> (int, int) { ([], 3) }\n"), ["DS2002 the \
                                                              empty list \
                                                              literal needs \
                                                              an expected \
                                                              `list[t]`; \
                                                              write `list[t]()` \
                                                              for the explicit \
                                                              empty list"]);
}

/// Generic ambient externs check their arguments: the structural
/// binder stays silent on a constructor mismatch, so the solved
/// parameter has to contain the argument or the mismatch reports.
#[test]
fn generic_calls_check_arguments() {
    // A mismatched constructor binds nothing and reports against the
    // written parameter spelling.
    assert_eq!(
        check(concat!(
            "extern fn list_len[t] (xs: list[t]) -> int
",
            "fn f() -> int { list_len(\"words\") }
",
        )),
        ["DS2001 `argument` has type `string`, not contained in `list[t]`"]
    );
    assert_eq!(
        check(concat!(
            "struct map[k, v]
",
            "extern fn map_set[k, v] (m: mut map[k, v], key: k, value: v) -> ()
",
            "fn f(mut m: map[string, int]) -> () { map_set(m, 8080, 1) }
",
        )),
        ["DS2001 `argument` has type `int`, not contained in `string`"]
    );
    // A bound variable carries into the next argument's check: `t` is
    // `string` by the time the second argument arrives.
    assert_eq!(
        check(concat!(
            "extern fn list_cons[t] (x: t, xs: list[t]) -> list[t]
",
            "fn f() -> list[string] { list_cons(\"x\", 1) }
",
        )),
        ["DS2001 `argument` has type `int`, not contained in `list[string]`"]
    );
    // The honest spelling checks clean.
    clean(concat!(
        "extern fn list_len[t] (xs: list[t]) -> int
",
        "fn f(xs: list[string]) -> int { list_len(xs) }
",
    ));
}

/// Nested generic applications construct: `list[list[string]]()` and
/// the map spellings apply their own bracketed type arguments.
#[test]
fn nested_generic_applications_construct() {
    clean(concat!(
        "fn f() -> list[list[string]] {
",
        "  list[list[string]]()
",
        "}
",
    ));
    clean(concat!(
        "struct map[k, v]
",
        "fn f() -> map[string, list[int]] {
",
        "  map[string, list[int]]()
",
        "}
",
    ));
    clean(concat!(
        "struct map[k, v]
",
        "fn f() -> list[map[string, int]] {
",
        "  list[map[string, int]]()
",
        "}
",
    ));
    // A value in the brackets stays the cross-spelling error.
    assert_eq!(
        check(
            "fn f() -> list[int] { list[1]() }
"
        ),
        ["DS2001 the bracketed argument of `list[...]` is a type, not a value"]
    );
}

#[test]
fn trailing_block_arguments_feed_the_final_lambda_parameter() {
    // The block after a call is the callee's final zero-argument lambda:
    // it fills the open parameter slot and types against the
    // fn-typed parameter, identical to the parenthesized lambda
    clean(concat!(
        "fn call(x: int, f: fn() -> int) -> int { x + f() }\n",
        "fn main() -> int { call(5) { 42 } }\n",
    ));
    clean(concat!(
        "fn call(x: int, f: fn() -> int) -> int { x + f() }\n",
        "fn main() -> int { call(5, () => 42) }\n",
    ));
    assert_eq!(
        check(concat!(
            "fn one(x: int) -> int { x }\n",
            "fn main() -> int { one(5) { 42 } }\n",
        )),
        ["DS2007 the trailing lambda has no parameter to feed"]
    );
}

/// A lambda literal's own arity matches the expected fn type's exactly:
/// the call ABI stages the declared parameter count, so a lambda taking
/// fewer (or more) parameters than the fn type would trap at the arity
/// validation the moment it is called — the mismatch refuses at the
/// literal's check over every expectation source (the direct call, the
/// generic call's solved fn-typed parameter, and the trailing block's
/// sugar-fed slot), with the arity refusal as the single root cause.
#[test]
fn lambda_literals_match_the_expected_fn_type_arity() {
    // The direct call: fewer and more parameters than `fn(int) -> int`.
    assert_eq!(
        check(concat!(
            "fn take(f: fn(int) -> int) -> int { f(1) }\n",
            "fn main() -> int { take(() => 3) }\n",
        )),
        ["DS2007 the lambda takes 0 parameters, the expected fn type takes 1"]
    );
    assert_eq!(
        check(concat!(
            "fn take(f: fn(int) -> int) -> int { f(1) }\n",
            "fn main() -> int { take((x, y) => 3) }\n",
        )),
        ["DS2007 the lambda takes 2 parameters, the expected fn type takes 1"]
    );
    // The generic call's fn-typed parameter (the seam the few-params
    // acceptance left open: both spellings checked clean and trapped at
    // the hosted per-element arity validation).
    assert_eq!(
        check(concat!(
            "extern fn list_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n",
            "fn main() -> int {\n",
            "  const ys = list_map([1, 2], () => 3)\n",
            "  0\n",
            "}\n",
        )),
        ["DS2007 the lambda takes 0 parameters, the expected fn type takes 1"]
    );
    // The trailing-block argument is an anonymous fn body: its refusal
    // names the function, where the written `=>` literals name the
    // lambda.
    assert_eq!(
        check(concat!(
            "extern fn list_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n",
            "fn main() -> int {\n",
            "  const ys = list_map([1, 2]) { 3 }\n",
            "  0\n",
            "}\n",
        )),
        ["DS2007 the function takes 0 parameters, the expected fn type takes 1"]
    );
    // An annotated binding directs its initializer: the lambda
    // checks its shape against the expected fn type and the arity
    // refusal is the sharper diagnostic.
    assert_eq!(
        check(concat!(
            "fn main() -> () {\n",
            "  const g: fn(int) -> int = () => 3\n",
            "}\n",
        )),
        ["DS2007 the lambda takes 0 parameters, the expected fn type takes 1"]
    );
    // The arity-matched spellings stay clean, block and written both.
    clean(concat!(
        "fn take(f: fn(int) -> int) -> int { f(1) }\n",
        "fn main() -> int { take((x: int) => x * 2) }\n",
    ));
    clean(concat!(
        "fn take() -> int { 1 }\n",
        "fn main() -> int { take() }\n",
    ));
}

#[test]
fn generic_calls_enforce_their_parameter_bounds() {
    // The solved instantiation carries each parameter's declared trait
    // bound: an argument type the instance environment (or an
    // in-scope assumption) covers passes, anything else reports the
    // unsatisfied constraint once. Bound-free generic externs stay
    // clean.
    clean(concat!(
        "trait show {\n",
        "  fn text(self) -> string\n",
        "}\n",
        "impl show for int {\n",
        "  fn text(self) -> string { str(self) }\n",
        "}\n",
        "extern fn list_len[t] (xs: list[t]) -> int\n",
        "fn shown[t: show](x: t) -> string { x.text() }\n",
        "fn calls(n: int, xs: list[int]) -> () {\n",
        "  shown(n)\n",
        "  list_len(xs)\n",
        "  ()\n",
        "}\n",
    ));
    assert_eq!(
        check(concat!(
            "trait show {\n",
            "  fn text(self) -> string\n",
            "}\n",
            "impl show for int {\n",
            "  fn text(self) -> string { str(self) }\n",
            "}\n",
            "extern fn list_len[t] (xs: list[t]) -> int\n",
            "fn shown[t: show](x: t) -> string { x.text() }\n",
            "fn calls(n: int, s: string, xs: list[int]) -> () {\n",
            "  shown(n)\n",
            "  shown(s)\n",
            "  list_len(xs)\n",
            "  ()\n",
            "}\n",
        )),
        ["DS2013 no instance of `show` for `string`"]
    );
    // A caller-side generic bound propagates as an assumption: the inner
    // call needs no instance of its own.
    clean(concat!(
        "trait show {\n",
        "  fn text(self) -> string\n",
        "}\n",
        "fn shown[t: show](x: t) -> string { x.text() }\n",
        "fn relay[t: show](x: t) -> string { shown(x) }\n",
    ));
    // An errored argument solves to the empty type; the bound check
    // skips the cascade instead of piling a constraint failure onto it.
    let diags = check(concat!(
        "trait show {\n",
        "  fn text(self) -> string\n",
        "}\n",
        "fn shown[t: show](x: t) -> string { x.text() }\n",
        "fn calls() -> () {\n",
        "  shown(missing)\n",
        "  ()\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 2, "only the unknown-name pair: {diags:?}");
    assert!(
        diags.iter().all(|d| !d.contains("no instance of")),
        "the cascade skips the bound check: {diags:?}"
    );
}

#[test]
fn dot_call_on_a_value_binding_reports_not_callable() {
    // The dot's free tier searches the value namespace, so the
    // callee can be a plain const or var: a call against it is a
    // call-shape error with the receiver and arguments walked, never a
    // silently empty type.
    assert_eq!(
        check(concat!("const n = 5\n", "fn f(x: int) -> int { x.n() }\n",)),
        ["DS2002 `n` is a value binding, not a function"]
    );
}

#[test]
fn indirect_calls_check_the_argument_count() {
    // The fn-typed-value path matches the direct path's arity
    // discipline: extras report at the first extra argument and still
    // walk (inner errors surface), missing arguments report at the call.
    assert_eq!(
        check(concat!(
            "fn id(x: int) -> int { x }\n",
            "const f = id\n",
            "fn g() -> int { f(1, 2) }\n",
        )),
        ["DS2007 more arguments than the function type takes"]
    );
    assert_eq!(
        check(concat!(
            "fn id(x: int) -> int { x }\n",
            "const f = id\n",
            "fn g() -> int { f() }\n",
        )),
        ["DS2007 missing argument(s): the function type takes 1"]
    );
    // The dropped argument still walks: its own unknown name surfaces
    // alongside the arity error (the resolution pair plus the walk's
    // not-a-value fallback).
    let diags = check(concat!(
        "fn id(x: int) -> int { x }\n",
        "const f = id\n",
        "fn g() -> int { f(1, missing) }\n",
    ));
    assert_eq!(
        diags.len(),
        3,
        "arity plus the walked extra's pair: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| d.contains("unknown name")),
        "the extra argument walked for inner errors: {diags:?}"
    );
}

#[test]
fn duplicate_inherent_method_keeps_the_first_signature() {
    // Two inherent impls defining one method name: the duplicate reports
    // at collection (both spans, first registration kept), and the call
    // checks against the first impl's signature — never the second's
    // silently overwriting slot.
    let diags = check(concat!(
        "tag t\n",
        "impl t { fn m(self) -> int { 1 } }\n",
        "impl t { fn m(self) -> int { 2 } }\n",
        "fn use(x: t) -> int { x.m() }\n",
    ));
    assert_eq!(diags.len(), 1, "the duplicate alone: {diags:?}");
    assert_eq!(diags[0], "DS2005 method `m` is already defined");
    // With the duplicate only, the call still checks: swapping the second
    // impl's return to string must not leak into the call's typing.
    let diags = check(concat!(
        "tag t\n",
        "impl t { fn m(self) -> int { 1 } }\n",
        "impl t { fn m(self) -> string { \"s\" } }\n",
        "fn use(x: t) -> int { x.m() + 1 }\n",
    ));
    assert_eq!(
        diags.len(),
        1,
        "no type cascade off the duplicate: {diags:?}"
    );
    assert_eq!(diags[0], "DS2005 method `m` is already defined");
}

#[test]
fn same_name_inherent_methods_select_by_owner() {
    // Two owner types share one method name: each dot-call binds its own
    // owner's signature — distinct returns prove no cross-binding — a
    // generic owner accepts its applications, and a receiver the owner
    // does not cover reports at the dot.
    clean(concat!(
        "struct counter { ticks: int }\n",
        "struct timer { laps: int }\n",
        "impl counter { fn peek(self) -> int { 1 } }\n",
        "impl timer { fn peek(self) -> int { 2 } }\n",
        "fn use(c: counter, t: timer) -> int { c.peek() + t.peek() }\n",
    ));
    // timer.peek returns string: the sum reports the arithmetic meeting,
    // proving t.peek() bound timer's signature and c.peek() counter's.
    assert_eq!(
        check(concat!(
            "struct counter { ticks: int }\n",
            "struct timer { laps: int }\n",
            "impl counter { fn peek(self) -> int { 1 } }\n",
            "impl timer { fn peek(self) -> string { \"t\" } }\n",
            "fn use(c: counter, t: timer) -> int { c.peek() + t.peek() }\n",
        )),
        ["DS2001 string `+` concatenates two `string` operands; `int` given"]
    );
    // A generic impl owns the bare constructor; applications of it accept.
    clean(concat!(
        "struct box[t]\n",
        "impl[t] box[t] { fn size(self) -> int { 1 } }\n",
        "fn use(b: box[int]) -> int { b.size() }\n",
    ));
    // The receiver must be contained in the owner: a wrong type and an
    // unnarrowed union both report at the dot.
    assert_eq!(
        check(concat!(
            "struct counter { ticks: int }\n",
            "impl counter { fn peek(self) -> int { 1 } }\n",
            "fn wrong(x: int) -> int { x.peek() }\n",
        )),
        ["DS2013 no method `peek` accepts receiver `int`"]
    );
    let union = check(concat!(
        "struct counter { ticks: int }\n",
        "impl counter { fn peek(self) -> int { 1 } }\n",
        "fn use(c: int | counter) -> int { c.peek() }\n",
    ));
    assert_eq!(
        union.len(),
        1,
        "the unnarrowed union reports once: {union:?}"
    );
    assert!(
        union[0].contains("no method `peek` accepts receiver"),
        "{union:?}"
    );
    // Narrowing restores the call.
    clean(concat!(
        "struct counter { ticks: int }\n",
        "impl counter { fn peek(self) -> int { 1 } }\n",
        "fn use(c: int | counter) -> int {\n",
        "  if c is counter { c.peek() } else { 0 }\n",
        "}\n",
    ));
}

#[test]
fn mut_self_member_calls_share_the_const_receiver_gate() {
    // The exclusivity gate is per mut window, not per call spelling: a
    // `mut self` member — trait or inherent — rejects a
    // `const` receiver exactly like the free-function spelling, while a
    // `var` receiver and a fresh value pass.
    assert_eq!(
        check(concat!(
            "struct point { x: int, y: int }\n",
            "trait bump { fn bump(mut self) -> int }\n",
            "impl bump for point {\n",
            "  fn bump(mut self) -> int { 1 }\n",
            "}\n",
            "fn f() -> int {\n",
            "  const p = point { x: 1, y: 2 }\n",
            "  p.bump()\n",
            "}\n",
        )),
        ["DS3006 `p` is a `const` binding; a `mut` window needs a `var` receiver"]
    );
    assert_eq!(
        check(concat!(
            "struct point { x: int, y: int }\n",
            "impl point { fn bump(mut self) -> int { 1 } }\n",
            "fn f() -> int {\n",
            "  const p = point { x: 1, y: 2 }\n",
            "  p.bump()\n",
            "}\n",
        )),
        ["DS3006 `p` is a `const` binding; a `mut` window needs a `var` receiver"]
    );
    clean(concat!(
        "struct point { x: int, y: int }\n",
        "trait bump { fn bump(mut self) -> int }\n",
        "impl bump for point {\n",
        "  fn bump(mut self) -> int { 1 }\n",
        "}\n",
        "fn f() -> int {\n",
        "  var p = point { x: 1, y: 2 }\n",
        "  p.bump()\n",
        "}\n",
    ));
    clean(concat!(
        "struct point { x: int, y: int }\n",
        "trait bump { fn bump(mut self) -> int }\n",
        "impl bump for point {\n",
        "  fn bump(mut self) -> int { 1 }\n",
        "}\n",
        "fn f() -> int { point { x: 1, y: 2 }.bump() }\n",
    ));
}

#[test]
fn only_mut_parameters_are_reassignable() {
    // Exactly two carriers are re-assignable: `var` bindings and `mut`
    // parameter windows. `move` transfers once and `comptime` is a
    // compile-time value, so assignments to them reject like a borrow
    // parameter's — in fn and lambda position alike.
    let expected = ["DS2001 assignment needs a `var` binding; `const` bindings are immutable"];
    assert_eq!(
        check(concat!(
            "struct point { x: int, y: int }\n",
            "fn bump(move p: point) -> point {\n",
            "  p = point { x: 1, y: 2 }\n",
            "  p\n",
            "}\n",
        )),
        expected
    );
    assert_eq!(
        check(concat!(
            "struct point { x: int, y: int }\n",
            "fn bump(comptime p: int) -> int {\n",
            "  p = 2\n",
            "  p\n",
            "}\n",
        )),
        expected
    );
    assert_eq!(
        check(concat!(
            "struct point { x: int, y: int }\n",
            "fn bump() -> int {\n",
            "  const f = (move p: point) -> int {\n",
            "    p = point { x: 1, y: 2 }\n",
            "    p.x\n",
            "  }\n",
            "  f(point { x: 0, y: 0 })\n",
            "}\n",
        )),
        expected
    );
    clean(concat!(
        "struct point { x: int, y: int }\n",
        "fn bump(mut p: point) -> point {\n",
        "  p = point { x: 1, y: 2 }\n",
        "  p\n",
        "}\n",
    ));
}

#[test]
fn top_level_destructuring_patterns_type_their_binders() {
    // A top-level tuple/struct-pun pattern declares package defs whose
    // types memoize like any single-name binding — uses far from the
    // declaration see the element types, not "no initializer".
    clean(concat!("const (n, s) = (1, \"x\")\n", "const m = n\n",));
    clean(concat!(
        "struct pair { a: int, b: string }\n",
        "extern fn make_pair () -> pair\n",
        "const pair { a, b } = make_pair()\n",
        "const total = a\n",
    ));
    // The binders carry their element types: `b` is a string read into an
    // int-annotated binding, reported at the read site.
    assert_eq!(
        check(concat!(
            "struct pair { a: int, b: string }\n",
            "extern fn make_pair () -> pair\n",
            "const pair { a, b } = make_pair()\n",
            "const total: int = b\n",
        )),
        ["DS2001 `annotated binding` has type `string`, not contained in `int`"]
    );
}

/// The inference-hole boundary of `?`: the split needs a known
/// return union, so a lambda whose return is inferred — no annotation, or
/// a bare type-variable expectation from a generic callee's `r` — reports
/// honestly instead of binding the whole union; the declared-return
/// spelling keeps the split. Deferring through a placeholder variable
/// would mistype mid-body uses (the binding would carry the error
/// members), so the checker rejects.
#[test]
fn return_without_a_written_annotation_names_the_annotation() {
    // A declaration with no written return has no return union for an
    // early exit to check against; the diagnostic names the annotation the
    // exit needs instead of claiming the body is not a function's.
    let bare = "DS2008 a bare `return` exits a function whose return type is spelled `-> ()`; \
                this declaration spells no return type, so annotate it `-> ()`";
    assert_eq!(check("fn f() {\n  return\n}\n"), [bare]);
    let valued = "DS2008 a `return` checks its value against the enclosing declaration's return \
                  type; this declaration spells none, so annotate the declaration's return";
    assert_eq!(check("fn f() {\n  return 1\n}\n"), [valued]);
    // The written `-> ()` hosts the bare exit.
    let none: [String; 0] = [];
    assert_eq!(
        check("fn f() -> () {\n  return\n}\n\nfn g() {\n  f()\n}\n"),
        none
    );
}

#[test]
fn question_mark_over_an_operand_the_return_union_cannot_carry_refuses() {
    // the operator propagates a member out through the enclosing return
    // union: an operand sharing none of its members rides nothing, and
    // the spelling would run as a silent identity — the extraction
    // family's own refusal shape, at the `?`'s span
    let nothing = "DS2008 `?` on `string` propagates nothing: the return union `none | int` \
                   shares none of its members, so the operator would run as an identity over the \
                   whole value; narrow with `is`, extract with the unwrap family, or declare the \
                   return carrying the failure member";
    // a plain scalar over an optional return
    assert_eq!(
        check("fn f() -> int | none {\n  const y = \"s\"?\n  y\n}\n"),
        [nothing]
    );
    // a union operand none of whose members the return carries
    assert_eq!(
        check(concat!(
            "fn fail() -> string | io_err\n",
            "fn f() -> int | none {\n",
            "  const y = fail()?\n",
            "  y\n",
            "}\n",
        )),
        [
            "DS2008 `?` on `string | io_err` propagates nothing: the return union `none | int` \
             shares none of its members, so the operator would run as an identity over the whole \
             value; narrow with `is`, extract with the unwrap family, or declare the return \
             carrying the failure member"
        ]
    );
    // the legal face keeps splitting: the return union carries the
    // operand's failure member and keeps its success member in the
    // value
    clean(concat!(
        "fn fail() -> string | io_err\n",
        "fn f() -> int | io_err {\n",
        "  const y = fail()?\n",
        "  if y is string { 4 } else { 5 }\n",
        "}\n",
    ));
}

#[test]
fn question_marks_need_a_known_return_union() {
    // Declared returns split cleanly, in value and argument position.
    clean(concat!(
        "extern fn read (p: string) -> string | io_err\n",
        "fn g() -> string | io_err {\n",
        "  const h = (p: string) -> string | io_err { read(p)? }\n",
        "  h(\"x\")\n",
        "}\n",
    ));
    clean(concat!(
        "extern fn read (p: string) -> string | io_err\n",
        "extern fn list_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n",
        "fn g(xs: list[string]) -> list[string | io_err] {\n",
        "  list_map(xs, (w: string) -> string | io_err { read(w)? })\n",
        "}\n",
    ));
    // An inferred return cannot split: the report names the missing
    // return union (never "outside a function" — a function encloses).
    let stray = "DS2008 `?` needs an enclosing return union to propagate into";
    assert_eq!(
        check(concat!(
            "extern fn read (p: string) -> string | io_err\n",
            "fn g() -> string | io_err {\n",
            "  const h = (p: string) => read(p)?\n",
            "  h(\"x\")\n",
            "}\n",
        )),
        [stray]
    );
    // The bare type-variable expectation (a generic callee's `r`) is the
    // same hole: the expectation is not a union to split against — and the
    // missing union is the ONLY diagnostic: the empty `r` wrapping into
    // `list[empty]` at the boundary consumed the poisoned call without
    // re-reporting.
    assert_eq!(
        check(concat!(
            "extern fn read (p: string) -> string | io_err\n",
            "extern fn list_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n",
            "fn g(xs: list[string]) -> list[string] {\n",
            "  list_map(xs, (w: string) => read(w)?)\n",
            "}\n",
        )),
        [stray]
    );
}

/// The expression-error epoch: once an expression reports, its enclosing
/// positions consume the poisoned value without re-reporting — the root
/// cause stands alone. Sibling positions keep their own errors.
#[test]
fn root_expression_errors_do_not_cascade_upward() {
    // The DS2008 inside the lambda body must not re-surface as a
    // `list[empty]` containment at the function boundary.
    assert_eq!(
        check(concat!(
            "extern fn read (p: string) -> string | io_err\n",
            "extern fn list_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n",
            "fn g(xs: list[string]) -> list[string] {\n",
            "  list_map(xs, (w: string) => read(w)?)\n",
            "}\n",
        )),
        ["DS2008 `?` needs an enclosing return union to propagate into"]
    );
    // An errored initializer reports once; the empty-type fallback at the
    // binding is not a second error.
    assert_eq!(
        check(concat!(
            "fn f(x: int | string) -> int {\n",
            "  const y = 1 + \"s\"\n",
            "  y\n",
            "}\n",
        )),
        ["DS2001 string `+` concatenates two `string` operands; `int` given"]
    );
    // The wrapper shapes: a poisoned operand silences the operator's own
    // complaint, and the field/method/call reports over it.
    assert_eq!(check("fn f(x: int) -> bool { 1 + \"s\" == x }\n"), [
        "DS2001 string `+` concatenates two `string` operands; `int` given"
    ]);
    assert_eq!(check("fn f(c: config) -> int { (1 + \"s\").port }\n"), [
        "DS2001 string `+` concatenates two `string` operands; `int` given"
    ]);
}

#[test]
fn sibling_positions_keep_their_own_errors() {
    // One bad sibling reports its root; the good sibling's mismatch is an
    // independent error and still reports.
    assert_eq!(
        check(concat!(
            "extern fn two (a: int, b: int) -> int\n",
            "fn f() -> int {\n",
            "  two(1 + \"s\", \"t\")\n",
            "}\n",
        )),
        [
            "DS2001 string `+` concatenates two `string` operands; `int` given",
            "DS2001 `argument` has type `string`, not contained in `int`"
        ]
    );
    // Two bad siblings each report their own root.
    assert_eq!(
        check(concat!(
            "extern fn two (a: int, b: int) -> int\n",
            "fn f() -> int {\n",
            "  two(1 + \"s\", 2 + \"u\")\n",
            "}\n",
        )),
        [
            "DS2001 string `+` concatenates two `string` operands; `int` given",
            "DS2001 string `+` concatenates two `string` operands; `int` given"
        ]
    );
}

/// A provably-disjoint `is` test computes a constant false: in value or
/// assert position it is a compile error (mirroring the constant `==`
/// carve-out), while condition positions refine legitimately — a disjoint
/// test narrows the kept branch to empty, which is sound dead code, and a
/// match arm covering nothing is the exhaustiveness story.
#[test]
fn always_false_is_tests_report_only_in_value_position() {
    // Value position: the test can never hold.
    assert_eq!(
        check(concat!(
            "fn f(x: string) -> bool {\n",
            "  const b = x is io_err\n",
            "  b\n",
            "}\n",
        )),
        ["DS2045 the tested label `io_err` names no member of `string`"]
    );
    // The operand's flow-refined current type is what the test meets: in
    // the else branch `x` is narrowed away from int, so `is int` there is
    // still honest refinement (condition), but its value use reports the
    // unknown-member refusal.
    assert_eq!(
        check(concat!(
            "fn f(x: int | string) -> bool {\n",
            "  if x is int { true } else { x is io_err }\n",
            "}\n",
        )),
        ["DS2045 the tested label `io_err` names no member of `string`"]
    );
    // Condition positions stay quiet: if, while, and match guards.
    clean("fn f(x: string) -> int {\n  if x is io_err { 1 } else { 0 }\n}\n");
    clean(concat!(
        "fn f(x: string) -> int {\n",
        "  var n = 0\n",
        "  while x is io_err { n = n + 1 }\n",
        "  n\n",
        "}\n",
    ));
    clean(concat!(
        "fn f(x: string) -> int {\n",
        "  match x { s if s is io_err => 0, _ => 1 }\n",
        "}\n",
    ));
    // A test that CAN hold never reports, in any position.
    clean("fn f(x: int | string) -> bool { x is int }\n");
    clean("fn f(x: int | string) -> int {\n  if x is int { 1 } else { 0 }\n}\n");
}

/// The universe predeclares `none` as its distinguished unit atom; a
/// bare unit enum case `none` restates that atom instead of minting a
/// second — every written `none`, in type and value position, keeps
/// solving. A tag spelling `none` refuses instead: a tag mints a fresh
/// nominal atom and claims the label whatever its payload, so the
/// restatement reading never applies to it.
#[test]
fn none_restatement_maps_onto_the_predeclared_atom() {
    clean(concat!(
        "enum opt { none, some }\n",
        "fn f(x: int | none) -> int {\n",
        "  if x is none { 0 } else { x }\n",
        "}\n",
        "const a = none\n",
        "const g: none = a\n",
    ));
    // Optional sugar still meets the predeclared member.
    clean("fn f(x: int?) -> int | none { x }\n");
    // A tag cannot restate: the declaration refuses on every face, at
    // the tag's own span, ahead of the namespace claim.
    assert_eq!(check("tag none\n"), ["DS2022 `none` is the predeclared \
                                      unit atom; a tag cannot claim the \
                                      name"],);
}

/// A field whose type solves to the `none` atom alone refuses at the
/// field's own span: `none` is the optional's absent member, never a
/// standalone field type, and the silent drop used to surface later as a
/// lowering refusal over the wrong vocabulary. Every spelling that folds
/// to the none-only set hears the refusal — the paren, the optional of
/// none, the union of none with itself, an alias of none, and a payload
/// slot beside the named fields.
#[test]
fn a_none_typed_field_refuses_at_the_field_span() {
    let refusal = "DS2042 field `x` cannot be typed `none`: `none` is the optional's absent \
                   member, a member of `t?` and `t | none` spellings, never a standalone field \
                   type";
    for (label, source) in [
        ("bare", "struct s { x: none }\n"),
        ("paren", "struct s { x: (none) }\n"),
        ("optional of none", "struct s { x: none? }\n"),
        ("union of none with itself", "struct s { x: none | none }\n"),
        ("alias of none", "type n = none\nstruct s { x: n }\n"),
        ("tag payload", "tag t { x: none }\n"),
        ("case payload", "enum e { bad { x: none } }\n"),
    ] {
        assert_eq!(check(source), [refusal], "{label}: the door refuses once");
    }
    assert_eq!(
        check("enum e { box(none) }\n"),
        [
            "DS2042 case `box`'s payload slot cannot be typed `none`: `none` is the optional's \
             absent member, a member of `t?` and `t | none` spellings, never a standalone field \
             type"
        ],
        "a positional slot hears the same refusal over the case's name"
    );
    // The bare spelling's label sits on the whole field, `name: type`.
    let combined = format!("{PRELUDE}struct s {{ x: none }}\n");
    let mut files = Files::new();
    let file = files.add_source("t.ds", &combined);
    let ast = parse(&files, file).unwrap_or_else(|d| panic!("parses: {d:?}"));
    let diags = type_check(&files, &[ast]).diags;
    let field = span_of(&combined, file, "x: none", 0);
    let [label] = &diags[0].labels[..] else {
        panic!("the refusal carries one label: {:#?}", diags[0].labels);
    };
    assert_eq!(label.span, field, "the refusal labels the field's own span");
    assert_eq!(label.label, "none-typed field");
}

/// The nearby spellings stay clean: a lone unit-tag field and a
/// case-payloaded field check and construct, the optional spellings
/// (`t?` and `t | none`) carry their present side, and a zero-case
/// enum's empty set is the conversion layer's own spelling — none of
/// them is the none-only set.
#[test]
fn nearby_field_spellings_stay_clean() {
    clean(concat!(
        "tag quiet\n",
        "enum shade { red, blue }\n",
        "enum wav { on, blip { times: int } }\n",
        "struct s {\n",
        "  a: quiet\n",
        "  b: shade\n",
        "  c: int?\n",
        "  d: int | none\n",
        "  f: wav\n",
        "}\n",
        "const v = s { a: quiet, b: red, c: none, d: none, f: on }\n",
    ));
    // a field typed the zero-case enum refuses under the bottom rule:
    // no value inhabits the type, so the field holds nothing
    assert_eq!(check("enum void {}\nstruct s { e: void }\n"), [
        "DS2053 field `e` is typed `never`: no value inhabits the type, so the field holds nothing"
    ]);
}

/// `none` applied with type arguments is a unit-tag head that takes
/// none, the same refusal a local tag's application hears, instead of
/// the field silently missing its atom.
#[test]
fn a_none_headed_application_refuses_like_a_tags() {
    let refusal = "DS2040 `none` is a tag and takes no type arguments";
    assert_eq!(check("struct s { x: none[int] }\n"), [refusal]);
}

/// One string side with a non-string other names the concat native and
/// carries the `str(...)` replacement, where the generic arithmetic
/// refusal would point at numerics.
#[test]
fn string_plus_non_string_names_the_concat_native() {
    clean("fn f(s: string, t: string) -> string { s + t }\n");
    // The mixed form refuses at the non-string side with the conversion.
    let mut files = Files::new();
    let source = format!("{PRELUDE}fn f() -> string {{ \"a\" + 1 }}\n");
    let file = files.add_source("t.ds", &source);
    let ast = parse(&files, file).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    let diags = type_check(&files, &[ast]).diags;
    assert_eq!(diags.len(), 1, "the mixed concat reports once: {diags:?}");
    assert_eq!(
        format!("{} {}", diags[0].code.as_str(), diags[0].message),
        "DS2001 string `+` concatenates two `string` operands; `int` given"
    );
    let [suggestion] = &diags[0].suggestions[..] else {
        panic!("the mixed concat carries a replacement: {diags:?}");
    };
    let ds_diag::Suggestion::Replace { with, .. } = suggestion else {
        panic!("the suggestion replaces the operand: {suggestion:?}");
    };
    assert_eq!(with, "str(1)");
    // A non-numeric other side keeps the refusal without a replacement.
    assert_eq!(check("fn f(xs: list[int]) -> string { \"a\" + xs }\n"), [
        "DS2001 string `+` concatenates two `string` operands; `list[int]` given"
    ]);
    // Either side can carry the string.
    assert_eq!(check("fn f() -> string { 1 + \"a\" }\n"), [
        "DS2001 string `+` concatenates two `string` operands; `int` given"
    ]);
}

/// A `?` whose failure the return union cannot carry reports at the `?`:
/// the inverted split would otherwise leave the failure to surface at the
/// body's containment check, naming no `?` at all.
#[test]
fn propagation_failure_left_in_the_value_reports_at_the_operator() {
    let parse_int = concat!(
        "tag parse_err\n",
        "extern fn str_parse_int (s: string) -> int | parse_err\n",
    );
    assert_eq!(
        check(
            format!("{parse_int}fn f() -> int {{ const n = str_parse_int(\"zz\")?\n n }}\n")
                .as_str()
        ),
        [
            "DS2008 `?` on `int | parse_err` leaves its failure in the value: the return union \
             `int` does not contain it"
        ]
    );
    // The tail spelling keeps its own containment refusal.
    assert_eq!(
        check(format!("{parse_int}fn f() -> int {{ str_parse_int(\"zz\")? }}\n").as_str()),
        ["DS2008 `?` propagates `parse_err`, which the return union `int` does not contain"]
    );
    // The read split stays clean: the failure member is the one that
    // propagates, the success member stays outside the return union.
    clean(concat!(
        "extern fn read (p: string) -> string | io_err\n",
        "extern fn size (s: string) -> int\n",
        "fn f() -> int | io_err { const s = read(\"p\")?\n size(s)? }\n",
    ));
}

/// The script-entry fold's synthesized `main` checks through a lambda node
/// the user never wrote; its boundary label names the script entry, not a
/// lambda (a written fn names the function body; only a written lambda
/// literal keeps the lambda-body label).
#[test]
fn script_entry_value_tail_names_the_script_main_body() {
    let mut files = Files::new();
    // The boundary return resolves the ambient failure taxonomy by name;
    // the stub declares the four names the fold's entry unions.
    let source = format!("{PRELUDE}tag net_err\ntag parse_err\ntag utf8_err\n1\n\"tail\"\n");
    let file = files.add_source("t.ds", &source);
    let ast = ds_parse::parse_script(&files, file)
        .unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    let diags = type_check(&files, &[ast])
        .diags
        .iter()
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect::<Vec<_>>();
    assert_eq!(diags.len(), 1, "the value tail refuses once: {diags:?}");
    assert!(
        diags[0].starts_with("DS2001 `script main body` has type `string`, not contained in ")
            && diags[0].ends_with(""),
        "the boundary label names the script entry: {diags:?}"
    );
}

/// The loop depth is frame-scoped: a lambda or spawned body inherits no
/// enclosing loop, so a loop exit lexically inside one reports the
/// crossed boundary instead of waiting for the lowering refusal.
#[test]
fn loop_exits_never_cross_a_lambda_or_spawned_body_frame() {
    let boundary = "DS2002 loop exits never cross a lambda or spawned-body frame boundary";
    assert_eq!(
        check(concat!(
            "fn call(f: fn() -> ()) -> () { f() }\n",
            "fn main() -> () {\n",
            "  var i = 0\n",
            "  while i < 3 {\n",
            "    call(() => { break })\n",
            "    i += 1\n",
            "  }\n",
            "}\n",
        )),
        [boundary]
    );
    assert_eq!(
        check(concat!(
            "fn call(f: fn() -> ()) -> () { f() }\n",
            "fn main() -> () {\n",
            "  var i = 0\n",
            "  while i < 3 {\n",
            "    call(() => { continue })\n",
            "    i += 1\n",
            "  }\n",
            "}\n",
        )),
        [boundary]
    );
    assert_eq!(
        check(concat!(
            "fn main() -> () {\n",
            "  var i = 0\n",
            "  while i < 3 {\n",
            "    nursery {\n",
            "      spawn { break }\n",
            "    }\n",
            "    i += 1\n",
            "  }\n",
            "}\n",
        )),
        [boundary]
    );
}

/// A loop lexically inside a lambda body still owns that body's exits,
/// and a nursery body lowers inline in the enclosing frame, so its
/// exits keep addressing the enclosing loop.
#[test]
fn frame_scoped_loops_own_their_exits() {
    clean(concat!(
        "fn call(f: fn() -> ()) -> () { f() }\n",
        "fn main() -> () {\n",
        "  call(() => {\n",
        "    var j = 0\n",
        "    while j < 3 {\n",
        "      break\n",
        "      j += 1\n",
        "    }\n",
        "  })\n",
        "}\n",
    ));
    clean(concat!(
        "fn main() -> () {\n",
        "  var i = 0\n",
        "  while i < 3 {\n",
        "    nursery {\n",
        "      i += 1\n",
        "      break\n",
        "    }\n",
        "  }\n",
        "}\n",
    ));
}

/// A top-level initializer is its own frame even when its lazy fill is
/// triggered from inside a loop walk in another body.
#[test]
fn a_top_level_initializer_is_its_own_frame() {
    assert_eq!(check("const k = break\n"), [
        "DS2002 loop exit outside a loop"
    ]);
}

/// A value-level arm subtracts nothing from the remainder: an arm
/// carrying a literal test may fail at
/// run, so a later member arm checks over the full scrutinee type (it
/// may be dead, never wrong), and so do two tested struct arms over a
/// single-member scrutinee.
#[test]
fn a_value_tested_arm_subtracts_nothing_from_the_remainder() {
    clean(concat!(
        "enum shape {\n",
        "  dot\n",
        "  at(int)\n",
        "}\n",
        "fn f(s: shape) -> int {\n",
        "  match s {\n",
        "    at(1) => 1,\n",
        "    at(n) => n,\n",
        "    dot => 2,\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    clean(concat!(
        "struct pt { x: int, y: int }\n",
        "fn f(p: pt) -> int {\n",
        "  match p {\n",
        "    pt { x: 1, y: _ } => 1,\n",
        "    pt { x: _, y: 2 } => 2,\n",
        "    other => 3,\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
}

/// A literal-`true` while whose body cannot break keeps the body's own
/// diverge flag: the loop never completes normally, so a `return` tail
/// inside it leaves through the return — the function body's tail check
/// once failed the whole loop as a `()` value.
#[test]
fn while_true_return_diverges() {
    clean("fn go() -> int {\n  while true { return 1 }\n}\n");
}

/// The same loop with a `break` inside keeps its unit value reachable:
/// the break path exits the loop normally, so the missing int tail still
/// refuses. A `for` body's break binds the `for`, never an enclosing
/// while-true, so the for variant stays diverging.
#[test]
fn while_true_break_keeps_the_unit_tail() {
    let diags = check("fn go() -> int {\n  while true { break }\n}\n");
    assert!(
        diags.iter().any(|m| m.starts_with("DS2001")),
        "the break path keeps the loop's unit value: {diags:?}"
    );
    let diags =
        check("fn go() -> int {\n  while true {\n    if true { break }\n    return 1\n  }\n}\n");
    assert!(
        diags.iter().any(|m| m.starts_with("DS2001")),
        "a conditional break keeps the loop's unit value: {diags:?}"
    );
    clean("fn go() -> int {\n  while true {\n    for i in 0..3 { break }\n    return 1\n  }\n}\n");
}

/// The for loop and a non-`true` condition never diverge: zero iterations
/// (or a false condition) complete the loop with its unit value, so an
/// early `return` inside the body cannot stand in for the fn's own tail.
#[test]
fn for_and_guarded_while_keep_the_unit_tail() {
    let diags = check("fn go() -> int {\n  for i in 0..10 { return i }\n}\n");
    assert!(
        diags.iter().any(|m| m.starts_with("DS2001")),
        "the for body's return never diverges the for: {diags:?}"
    );
    let diags = check("fn go() -> int {\n  while false { return 1 }\n}\n");
    assert!(
        diags.iter().any(|m| m.starts_with("DS2001")),
        "a false condition completes the loop with unit: {diags:?}"
    );
}

/// A `return` in a value-consumed position refuses at the checker (the
/// early exit is a statement): a block whose value feeds a binding,
/// an argument, or a join arm has no answer for the consuming slot, so
/// the seam never reaches the lowerer's dead-answer path. The statement
/// spellings — including a narrow inside a value block's head — stay
/// clean.
#[test]
fn value_position_returns_refuse_with_the_statement_ruling() {
    const MSG: &str = "DS2039 `return` is a statement; this position consumes the block's value, \
                       so the exit has no answer to feed it";
    // the if-arm const initializer that once checked clean and trapped
    assert_eq!(
        check(
            "fn f(n: int) -> int | io_err {\n  const x = if n > 0 { n } else { return io_err }\n  \
             x\n}\n"
        ),
        [MSG]
    );
    assert_eq!(
        check(
            "fn f(n: int) -> int | io_err {\n  const x = if n > 0 { return io_err } else { 1 }\n  \
             x\n}\n"
        ),
        [MSG]
    );
    // a value match arm, a bare block initializer, and a direct value slot
    assert_eq!(
        check(
            "fn f(n: int) -> int | io_err {\n  const x = match n { 0 => return io_err, _ => 1 }\n  x\n}\n"
        ),
        [MSG]
    );
    assert_eq!(
        check(
            "fn f(n: int) -> int | io_err {\n  const x = { if n > 0 { n } else { return io_err } \
             }\n  x\n}\n"
        ),
        [MSG]
    );
    assert_eq!(
        check("fn f(n: int) -> int | io_err {\n  const x = return io_err\n  x\n}\n"),
        [MSG]
    );
    // statement spellings stay clean: the bare statement, the body tail,
    // the loop body, and the narrow inside a value block's head (the
    // decode route the from_json synthesis rides)
    clean("fn f(n: int) -> int | io_err {\n  if n < 0 { return io_err }\n  n\n}\n");
    clean("fn f(n: int) -> int | io_err { return io_err }\n");
    clean("fn f(n: int) -> int | io_err {\n  while true { return io_err }\n  0\n}\n");
    clean(
        "fn pick(n: int) -> int | io_err { n }\nfn f(n: int) -> int | io_err {\n  const o = if n > 0 {\n    1\n  } else {\n    const r = pick(n)\n    if r is io_err { return io_err }\n    r\n  }\n  o\n}\n",
    );
}

#[test]
fn integer_literals_fold_the_leading_sign_into_the_i64_range() {
    // i64::MIN is writable: `-` directly over the exact min magnitude
    // folds the sign into the literal's range check, in decimal and
    // prefixed radices alike.
    clean("fn f() -> int { -9223372036854775808 }\n");
    clean("fn f() -> int { -0x8000000000000000 }\n");
    clean("fn f() -> int { -9223372036854775807 }\n");
    // The bare magnitude and anything wider refuse at the source level,
    // not at lowering.
    assert_eq!(check("fn f() -> int { 9223372036854775808 }\n"), [
        "DS1003 integer literal `9223372036854775808` does not fit the i64 range"
    ]);
    assert_eq!(check("fn f() -> int { -99999999999999999999 }\n"), [
        "DS1003 integer literal `99999999999999999999` negated does not fit the i64 range"
    ]);
    // A parenthesized magnitude keeps the bare-literal refusal: only the
    // direct negation folds.
    assert_eq!(check("fn f() -> int { -(9223372036854775808) }\n"), [
        "DS1003 integer literal `9223372036854775808` does not fit the i64 range"
    ]);
}

#[test]
fn written_type_applications_validate_arity_and_constructor_kind() {
    // A generic head applied with the wrong count names the declaration
    // and both counts, at a parameter annotation, a struct field, and an
    // `is` test alike (the prelude's `list` declares one parameter).
    assert_eq!(
        check("struct pair[t] { a: t, b: t }\nfn f(x: pair[int, string]) -> int { 0 }\n"),
        ["DS2040 `pair` declares 1 type parameter(s); the application spells 2"]
    );
    assert_eq!(check("struct s { f: list[int, string] }\n"), [
        "DS2040 `list` declares 1 type parameter(s); the application spells 2"
    ]);
    assert_eq!(
        check("fn f(x: int) -> int { if x is list[int, string] { 0 } else { 1 } }\n"),
        ["DS2040 `list` declares 1 type parameter(s); the application spells 2"]
    );
    // A non-generic head declares zero parameters; a tag never takes
    // type arguments at all.
    assert_eq!(check("fn f(x: config[int]) -> int { 0 }\n"), [
        "DS2040 `config` declares 0 type parameter(s); the application spells 1"
    ]);
    assert_eq!(check("fn f(x: int[string]) -> int { 0 }\n"), [
        "DS2040 `int` is a tag and takes no type arguments"
    ]);
    // The positive spellings stay clean: the matching counts, the map's
    // two, and an alias expanded at its use.
    clean("fn f(x: list[int]) -> int { 0 }\n");
    clean("struct map[k, v]\nfn f(m: map[string, int]) -> int { 0 }\n");
    clean("type rw = list[int]\nfn f() -> rw { list[int]() }\n");
}

#[test]
fn a_zero_case_enum_s_name_solves_to_its_type() {
    // The union of zero case atoms is the empty set: uninhabited, still
    // a type — an inherent impl head hosts members over it, while a
    // position typed the name refuses under the bottom rule.
    clean(concat!(
        "enum never { }\n",
        "impl never { fn size(self) -> int { 0 } }\n",
        "fn main() -> int { 0 }\n",
    ));
    assert_eq!(
        check("enum never { }\nfn f(v: never) -> never { v }\nfn main() -> int { 0 }\n"),
        [
            "DS2053 parameter `v` is typed `never`: no value inhabits the type, so no call ever \
             supplies one"
        ]
    );
    // No value inhabits it: a construction attempt keeps the union's
    // own refusal.
    assert_eq!(
        check(concat!("enum never { }\n", "fn f() -> never { 0 }\n",)),
        ["DS2001 `function body` has type `int`, not contained in `never`"]
    );
}

/// The never-typed scrutinee and receiver answer their covers: a
/// `match` over a never call covers silently (the arm's binding keeps
/// the shape's own field types) and a field read off one answers
/// poisoned-empty, both keeping the one diagnostic world instead of
/// cascading over the bottom type.
#[test]
fn never_typed_scrutinees_and_receivers_answer_their_covers() {
    // the empty enum spells the bottom set the prelude carries no name
    // for; a never-returning call puts its empty answer in value
    // positions
    clean(concat!(
        "enum never { }\n",
        "extern fn boom (m: string) -> never\n",
        "fn f() -> int {\n",
        "  match boom(\"x\") {\n",
        "    c => { str(c.host)\n      0 }\n",
        "    _ => 1\n",
        "  }\n",
        "}\n",
    ));
    clean(concat!(
        "enum never { }\n",
        "extern fn boom (m: string) -> never\n",
        "fn f() -> int { boom(\"y\").port }\n",
    ));
    clean(concat!(
        "enum never { }\n",
        "extern fn boom (m: string) -> never\n",
        "fn f() -> int {\n",
        "  const q = boom(\"z\")\n",
        "  str(q.host)\n",
        "  0\n",
        "}\n",
    ));
}

/// A value of a trait's name keeps the instance-call reading at the
/// dot-call: the receiver reads value-first (the type-keyed tier is
/// the no-value-reading fallback), so the call dispatches the value's
/// own members — the module init's and the fn-local spelling alike —
/// while a name no value carries still rides the type-keyed tier.
#[test]
fn a_value_shadowing_a_trait_name_keeps_the_instance_call() {
    clean(concat!(
        "trait label { fn spell(self) -> string }\n",
        "impl label for string { fn spell(self) -> string { self } }\n",
        "const label: string = \"hi\"\n",
        "const shown = label.spell()\n",
        "\n",
        "fn f() -> string {\n",
        "  const label = \"local\"\n",
        "  label.spell()\n",
        "}\n",
    ));
    clean(concat!(
        "struct bag2 { n: int }\n",
        "impl bag2 { fn make(n: int) -> bag2 { bag2 { n } } }\n",
        "const b2 = bag2.make(3)\n",
    ));
}

/// Checks a member source beside a first file that already declares the
/// prelude's atoms, answering the diagnostics whole (message, notes,
/// labels) — the two-file shape the shadowing tags mint under.
fn check_two_files(first: &str, second: &str) -> Vec<ds_diag::Diagnostic> {
    let mut files = Files::new();
    let one = files.add_source("first.ds", first);
    let two = files.add_source("second.ds", second);
    let ast_one = parse(&files, one).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    let ast_two = parse(&files, two).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    type_check(&files, &[ast_one, ast_two]).diags
}

#[test]
fn a_shadowing_tag_renders_both_declarations() {
    // A second file's `tag bool` mints its own atom under the spelling
    // the first file's declaration already owns, so a mismatch between
    // the two renders both sides by the same label. The message keeps
    // its shape; the disambiguation points at each side's own
    // declaration and notes the shared spelling.
    let second = concat!(
        "tag bool\n",
        "fn main() -> () {\n",
        "  const c: bool = none\n",
        "  if c { }\n",
        "}\n",
    );
    let diags = check_two_files("tag bool\n", second);
    let texts: Vec<String> = diags
        .iter()
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect();
    assert_eq!(texts, [
        "DS2001 `annotated binding` has type `none`, not contained in `bool`",
        "DS2001 condition has type `bool`, expected `bool`",
    ]);
    let condition = &diags[1];
    assert_eq!(condition.notes, ["two declarations share the `bool` \
                                  spelling; the labels point at each \
                                  side's own"]);
    let labels: Vec<&str> = condition
        .labels
        .iter()
        .map(|label| label.label.as_str())
        .collect();
    assert_eq!(labels, [
        "not a boolean",
        "the expected `bool`'s declaration",
        "this `bool`'s declaration",
    ]);
    // The two declarations are the two files' own.
    assert_eq!(condition.labels[1].span.file.as_u32(), 0);
    assert_eq!(condition.labels[2].span.file.as_u32(), 1);
}

#[test]
fn a_handler_over_a_receiver_without_a_tag_word_refuses_at_the_call() {
    // The dispatch tests the receiver's tag word: over a receiver whose
    // checked type spells none — a scalar, a struct — the call only ever
    // trapped at lowering's tag read, so the gate refuses at the call's
    // own span, annotated or not.
    for (source, rendered) in [
        ("const v = 5.err((e: int) => 0)\n", "int"),
        ("const v = 5.ok((x: int) => x)\n", "int"),
        ("const v = 5.ok((x) => x)\n", "int"),
        (
            "const c = config { host: \"x\", port: 1 }\nconst v = c.ok((x: config) => x)\n",
            "config",
        ),
    ] {
        assert_eq!(
            check(source),
            [format!(
                "DS2001 `.err`/`.ok` dispatch a union receiver; `{rendered}` carries no tag word"
            )],
            "{source}"
        );
    }
    // The tagged receivers keep checking clean: the unions, a declared
    // enum, the bare case atoms.
    clean("extern fn peek () -> int | none\nconst v = peek().ok((x) => x + 1)\n");
    clean(concat!(
        "enum my_err { timeout, nope }\n",
        "fn g(b: bool) -> my_err {\n",
        "  if b { my_err::timeout } else { my_err::nope }\n",
        "}\n",
        "const v = g(true).err((e: my_err) => 0)\n",
    ));
    clean(concat!(
        "enum my_err { timeout, nope }\n",
        "const c = my_err::timeout\n",
        "const v = c.err((e: my_err) => 4)\n",
    ));
    clean("extern fn load () -> config | io_err\nconst cfg = load().err((e) => 0)\n");
}
/// The duplicate-claim flood's regression pin: a later file declaring a
/// name the first file already declared — a struct over the generic
/// `list`, an alias or struct over the reserved `str` conversion —
/// refuses once at the claim's own line, and the first file's own sites
/// keep reading the first declaration's rows. The claim used to mint its
/// atom and shape under the first def, so the first file's every
/// `list[int]` application refused against the duplicate's shape and
/// every `str(v)` call form turned ambiguous — dozens of diagnostics
/// pointing into the file that never spelled the claim. The pin holds
/// the DS2005 at the second file's lines and nothing beside it.
#[test]
fn a_duplicate_claim_refuses_at_the_claim_alone() {
    let first = concat!(
        "pub tag int\n",
        "pub tag string\n",
        "pub struct list[t]\n",
        "pub fn pick(xs: list[int]) -> int { 0 }\n",
        "pub extern fn str[t] (v: t) -> string\n",
        "pub fn show_it(x: int) -> string { str(x) }\n",
    );
    let mut files = Files::new();
    let one = files.add_source("first.ds", first);
    let two = files.add_source("second.ds", "struct list { x: int }\ntype str = int\n");
    let ast_one = parse(&files, one).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    let ast_two = parse(&files, two).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    let diags = type_check(&files, &[ast_one, ast_two]).diags;
    assert_eq!(
        diags.len(),
        2,
        "each claim refuses once, the first file stays clean: {diags:?}"
    );
    for diag in &diags {
        assert_eq!(diag.code.as_str(), "DS2005", "{diag:?}");
        let primary = diag
            .labels
            .iter()
            .find(|label| label.style == ds_diag::LabelStyle::Primary)
            .expect("the refusal names its claim");
        assert_eq!(
            primary.span.file, two,
            "the refusal stands at the claim's own line: {diag:?}"
        );
    }
}

/// The call-formed-value gate's unit pin: the first file declares a
/// value and call-forms it in its own body; the second file's type
/// claim over that name refuses at its own line — the claim would turn
/// the first file's call form ambiguous (DS2014), the refusal landing
/// in a file that never spelled the claim. The refused claim declares
/// nothing, so the first file's call form and the second file's own
/// both read the value alone. The contrast: a name the first file
/// declares but never call-forms keeps the cross-namespace
/// coexistence, its struct beside the value clean.
#[test]
fn a_claim_over_a_call_formed_value_refuses_at_the_claim() {
    let first = concat!(
        "pub tag int\n",
        "pub tag string\n",
        "pub extern fn boom (m: string) -> string\n",
        "pub fn fire () -> string { boom(\"x\") }\n",
        "pub extern fn quiet (m: string) -> string\n",
    );
    let second = concat!(
        "struct boom { x: int }\n",
        "struct quiet { x: int }\n",
        "fn use_boom () -> string { boom(\"y\") }\n",
    );
    let mut files = Files::new();
    let one = files.add_source("first.ds", first);
    let two = files.add_source("second.ds", second);
    let ast_one = parse(&files, one).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    let ast_two = parse(&files, two).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    let diags = type_check(&files, &[ast_one, ast_two]).diags;
    assert_eq!(
        diags.len(),
        1,
        "the call-formed claim refuses once, every call form reads the value: {diags:?}"
    );
    assert_eq!(diags[0].code.as_str(), "DS2005", "{:?}", diags[0]);
    let primary = diags[0]
        .labels
        .iter()
        .find(|label| label.style == ds_diag::LabelStyle::Primary)
        .expect("the refusal names its claim");
    assert_eq!(
        primary.span.file, two,
        "the refusal stands at the claim's own line: {:?}",
        diags[0]
    );
}

/// The show family the container-render pins type against: the trait,
/// its scalar impls, and the one generic container impl the ambient
/// spells. `none` rides the predeclared unit atom; `wide` is the
/// two-field element whose span the gate reads.
const SHOW_FAMILY: &str = concat!(
    "trait shows { fn show(self) -> string }\n",
    "impl shows for int { fn show(self) -> string { \"i\" } }\n",
    "impl shows for string { fn show(self) -> string { \"s\" } }\n",
    "impl shows for none { fn show(self) -> string { \"n\" } }\n",
    "struct wide { a: int, b: string }\n",
    "impl shows for wide { fn show(self) -> string { \"w\" } }\n",
    "impl shows for (int, string) { fn show(self) -> string { \"t\" } }\n",
    "impl [t: shows] shows for list[t] { fn show(self) -> string { \"l\" } }\n",
);

fn check_shows(source: &str) -> Vec<String> {
    check(&format!("{SHOW_FAMILY}{source}"))
}

/// The show dispatch's one-word gate, stood down for the substitutions
/// the site concretizes: those enter the lowerer's per-instance copy
/// route, whose static re-seat answers the body's bound dispatches, so
/// the container faces over a wide element keep checking clean through
/// the hole, the str conversion, and the written member call. The
/// keyed-union receiver keeps the gate — the member-keyed tier's own
/// floor, which no per-instance re-seat serves — and every tier the
/// width face cannot decide keeps the lowerer's voice.
#[test]
fn the_show_dispatch_over_a_wide_span_keeps_only_the_keyed_seat() {
    // the re-seated faces: the generic container body's element read
    // re-seats inside the per-instance copy, whatever the call spelling
    clean_shows("const xs: list[wide] = [wide { a: 1, b: \"x\" }]\nconst s = \"${xs}\"\n");
    clean_shows("const xs: list[wide] = [wide { a: 1, b: \"x\" }]\nconst s = str(xs)\n");
    clean_shows("const xs: list[wide] = [wide { a: 1, b: \"x\" }]\nconst s = xs.show()\n");
    // a union element rides its member-keyed cover through the same
    // re-seated copy
    clean_shows("const xs: list[int | none] = [1, none]\nconst s = \"${xs}\"\n");
    // the keyed-union face: the anonymous union hole's receiver spans a
    // tag word beside its payload
    let union_hole = check_shows("const x: int | none = 5\nconst s = \"${x}\"\n");
    assert_eq!(union_hole.len(), 1, "one diagnostic: {union_hole:?}");
    assert!(
        union_hole[0].starts_with("DS2001 `show` over the union refuses")
            && union_hole[0].contains("spans a tag word beside its payload"),
        "{union_hole:?}"
    );
    // the served renders keep checking clean: one-word elements, the
    // direct tuple hole and the tuple carrier over one-word parts, the
    // bare scalar hole, the whole-span struct hole
    clean_shows("const xs: list[int] = [1]\nconst s = \"${xs}\"\n");
    clean_shows("const xs: list[string] = [\"a\"]\nconst s = \"${xs}\"\n");
    clean_shows("const xs: list[list[int]] = [[1]]\nconst s = \"${xs}\"\n");
    clean_shows("const w = wide { a: 1, b: \"x\" }\nconst s = \"${w}\"\n");
    clean_shows("const s = \"${(1, \"a\")}\"\n");
    clean_shows("const x = 5\nconst s = \"${x}\"\n");
}

fn clean_shows(source: &str) {
    let diags = check_shows(source);
    assert!(
        diags.is_empty(),
        "expected clean, got:\n{}",
        diags.join("\n")
    );
}
#[test]
fn a_suffixed_literal_refuses_at_its_own_span() {
    // The declared width names a runtime atom the uop set does not
    // cover: the suffixed literal only ever trapped DS4009 at lowering,
    // so the gate refuses at the literal's own span.
    assert_eq!(check("tag u32\nconst x = 42u32\n"), ["DS2001 a `u32` \
                                                      width suffix is \
                                                      outside the \
                                                      runtime contract; \
                                                      write the unsuffixed \
                                                      literal and \
                                                      convert through \
                                                      the width's \
                                                      checked bridge"],);
    assert_eq!(check("tag f32\nconst x = 1.5f32\n"), ["DS2001 a `f32` \
                                                       width suffix is \
                                                       outside the \
                                                       runtime contract; \
                                                       write the unsuffixed \
                                                       literal and \
                                                       convert through \
                                                       the width's \
                                                       checked bridge"],);
    // The unsuffixed literals keep typing, and an undeclared suffix
    // keeps the missing-type refusal the atom vocabulary answers.
    clean("const x = 42\nconst y = 1.5\n");
    // The parser's width vocabulary reaches past the declared atoms: an
    // undeclared width keeps the missing-type refusal.
    assert_eq!(
        check("const x = 42u8\n").len(),
        1,
        "the undeclared width keeps the missing-type refusal"
    );
}

#[test]
fn named_arguments_on_function_calls_refuse_at_the_call() {
    // The named-argument form constructs an enum case's payload alone:
    // the fn-call spelling dropped names into positional slots and only
    // ever refused DS4009 at lowering.
    assert_eq!(
        check("fn add(a: int, b: int) -> int {\n  a + b\n}\nconst v = add(a: 1, b: 2)\n"),
        [
            "DS2001 named arguments fill an enum case's payload only; a function call takes its \
             arguments positionally"
        ],
    );
    // The value callee's spelling refuses at the same sentence.
    assert_eq!(
        check(
            "fn add(a: int, b: int) -> int {\n  a + b\n}\nconst g = add\nconst v = g(a: 1, b: 2)\n"
        ),
        [
            "DS2001 named arguments fill an enum case's payload only; a function call takes its \
             arguments positionally"
        ],
    );
    // The case constructor keeps its named payload, and the positional
    // call keeps running.
    clean("enum shape { dot { x: int } }\nconst s = shape::dot(x: 3)\n");
    clean("fn add(a: int, b: int) -> int {\n  a + b\n}\nconst v = add(1, 2)\n");
}

#[test]
fn a_tuple_element_over_several_members_refuses_at_the_tuple() {
    // The product distributes into several tuple atoms: the
    // construction only ever refused DS4009 at lowering, so the gate
    // refuses at the tuple's own span. A declared enum's element is the
    // same union face.
    assert_eq!(
        check("fn probe(maybe: int | none) -> int {\n  const t = (1, maybe)\n  0\n}\n"),
        [
            "DS2001 a tuple element `none | int` spans several members; the product distributes \
             into several tuple atoms — narrow the element through a match before the tuple"
        ],
    );
    // A variable-mentioning element keeps its feet off: the member span
    // is the instantiation's runtime fact, and the lowerer's own voice
    // stays.
    clean("fn probe[t](x: t) -> int {\n  const t2 = (1, x)\n  0\n}\n");
    // The scalar tuple keeps constructing.
    clean("const t = (1, \"a\")\n");
}

#[test]
fn a_union_element_collection_equality_refuses_at_the_comparison() {
    // The content compare descends into the element channel, and a
    // union element carries no content equality: the comparison only
    // ever refused DS4009 at lowering's chain.
    assert_eq!(
        check("fn probe(xs: list[int | none], ys: list[int | none]) -> bool {\n  xs == ys\n}\n"),
        [
            "DS2001 a structural equality descends into `list[none | int]`'s contents, and a \
             channel in it carries no content equality — the content compare covers the scalars, \
             bytes, structs, tuples, and nested collections; narrow the union element through a \
             match before collecting"
        ],
    );
    // The direct union operand keeps its keyed tag dispatch, and the
    // scalar-element list compares.
    clean("fn probe(a: int | none, b: int | none) -> bool {\n  a == b\n}\n");
    clean("fn probe(xs: list[int], ys: list[int]) -> bool {\n  xs == ys\n}\n");
}

#[test]
fn an_impl_over_a_bareless_struct_refuses_at_the_impl_head() {
    // The brace-less bodiless form seeds the tag tables and carries no
    // value layout: the impl member's receiver frame only ever trapped
    // DS4009 at lowering, so the gate refuses at the impl target's own
    // span.
    assert_eq!(
        check(concat!(
            "struct bare_tag\n",
            "trait marked {\n  fn mark(self) -> string\n}\n",
            "impl marked for bare_tag {\n  fn mark(self) -> string { \"bare\" }\n}\n",
        )),
        [
            "DS2001 `bare_tag` declares no body, so it carries no value layout; an impl over it \
             dispatches no receiver — declare the shape (`struct bare_tag { }`) or impl over a \
             laid-out type"
        ],
    );
    // The empty-brace form lays its one reserved word and keeps its
    // impl, and the bare mention stays the tag-table territory.
    clean(concat!(
        "struct bare_tag { }\n",
        "trait marked {\n  fn mark(self) -> string\n}\n",
        "impl marked for bare_tag {\n  fn mark(self) -> string { \"bare\" }\n}\n",
    ));
    clean("struct bare_tag\nfn probe(t: bare_tag) -> int {\n  0\n}\n");
}

#[test]
fn a_bareless_struct_constructs_no_value() {
    assert_eq!(
        check("struct bare_tag\nfn main() -> int {\n  const t = bare_tag { }\n  0\n}\n"),
        [
            "DS2001 `bare_tag` declares no body, so it carries no value layout; the brace-less \
             form seeds the tag tables and constructs no value — declare the shape (`struct \
             bare_tag { }`)"
        ],
    );
    // The empty-brace form keeps constructing.
    clean("struct bare_tag { }\nfn main() -> int {\n  const t = bare_tag { }\n  0\n}\n");
}

/// The owning-container ambient the box-borrow gate reads: a
/// deinit-carrying held type, the box family's own member tier.
const BOX_AMBIENT: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "struct held: ~Copyable {\n  id: int\n  deinit { free_held(self.id) }\n}\n",
    "extern fn free_held (id: int) -> ()\n",
    "struct box[t]\n",
    "impl[t] box[t] {\n  fn get(self) -> t\n  fn unbox(move self) -> t\n}\n",
);

/// Checks one source over the box ambient.
fn check_box(source: &str) -> Vec<String> {
    let combined = format!("{BOX_AMBIENT}{source}");
    let mut files = Files::new();
    let file = files.add_source("t.ds", &combined);
    let ast = parse(&files, file).unwrap_or_else(|diags| panic!("should parse: {diags:?}"));
    type_check(&files, &[ast])
        .diags
        .iter()
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect()
}

#[test]
fn a_var_binding_over_the_box_borrowed_answer_refuses_at_the_binding() {
    // The box's copied-out answer over a claimed held value is a borrow:
    // the claim belongs to the container's hook fact, and a re-storable
    // `var` span would re-anchor it past the enclosing statement.
    let var = check_box(
        "fn main() -> int {\n  const b = box[held](held { id: 3 })\n  var v = b.get()\n  0\n}\n",
    );
    assert_eq!(var.len(), 1, "{var:?}");
    assert!(
        var[0].starts_with("DS3005 the box's copied-out answer is a borrow")
            && var[0].contains("bind with `const`, or move the held value out with `unbox`"),
        "{var:?}"
    );
    // The const alias keeps the borrow-copy discipline, and `unbox`
    // moves the claim out whole-span.
    check_box_clean(
        "fn main() -> int {\n  const b = box[held](held { id: 3 })\n  const v = b.get()\n  0\n}\n",
    );
    check_box_clean(
        "fn main() -> int {\n  const b = box[held](held { id: 3 })\n  var v = b.unbox()\n  0\n}\n",
    );
    // The store door refuses the same reach extension.
    let store = check_box(
        "fn main() -> int {\n  const b = box[held](held { id: 3 })\n  var v = held { id: 0 }\n  v \
         = b.get()\n  0\n}\n",
    );
    assert_eq!(store.len(), 1, "{store:?}");
    assert!(
        store[0].contains("a `var` store re-anchors it"),
        "{store:?}"
    );
    // An unclaimed held value copies out freely.
    check_box_clean("fn main() -> int {\n  const b = box[int](7)\n  var v = b.get()\n  0\n}\n");
}

fn check_box_clean(source: &str) {
    let diags = check_box(source);
    assert!(
        diags.is_empty(),
        "expected clean, got:\n{}",
        diags.join("\n")
    );
}

/// The narrows established before a loop stay live in its body: the
/// loop head re-widens only the binders the cond+body subtree assigns
/// or a nested loop, nursery, spawn, lambda, or block-local `fn`
/// references, so the narrowed use inside `while`/`for` reads the
/// pinned face (the loop-entry clear was the documented pitfall), and
/// a nursery block keeps the entry narrows the same way.
#[test]
fn flow_narrow_survives_into_loop_and_nursery_bodies() {
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  const x = make()\n",
        "  if x is io_err { return 0 }\n",
        "  var n = 0\n",
        "  while n < 3 {\n",
        "    n += x.port\n",
        "    n += 1\n",
        "  }\n",
        "  for i in 1..5 {\n",
        "    n += x.port\n",
        "  }\n",
        "  x.port + n\n",
        "}\n",
    ));
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  const x = make()\n",
        "  if x is io_err { return 0 }\n",
        "  var n = 0\n",
        "  nursery {\n",
        "    n += x.port\n",
        "    n += 1\n",
        "  }\n",
        "  n\n",
        "}\n",
    ));
}

/// The binders the loop can re-widen still read their declared face at
/// the loop head: an assignment in the body hands the next iteration
/// the assigned value's face, and a nested construct that references
/// the binder re-derives the overlay itself, so the head use keeps the
/// union refusal (the genuinely re-widened shapes must not start
/// passing).
#[test]
fn flow_assigned_and_nested_referenced_binders_still_rewiden() {
    let head_use = |diags: Vec<String>| {
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].starts_with("DS2001 field access needs one struct"),
            "{diags:?}"
        );
        assert!(diags[0].contains("narrow with `is` first"), "{diags:?}");
    };
    // The assigned binder: the back edge re-widens it before the head
    // use.
    head_use(check(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  var x = make()\n",
        "  if x is io_err { return 0 }\n",
        "  while true {\n",
        "    const p = x.port\n",
        "    x = make()\n",
        "    break\n",
        "  }\n",
        "  0\n",
        "}\n",
    )));
    // The nested lambda's reference re-widens the binder the same way;
    // inside the lambda the binder re-narrows through its own `is`
    // test, so the lambda body stays clean and only the head use
    // refuses.
    head_use(check(concat!(
        "extern fn make() -> config | io_err\n",
        "fn call(f: fn() -> int) -> int { f() }\n",
        "fn main() -> int {\n",
        "  const x = make()\n",
        "  if x is io_err { return 0 }\n",
        "  var n = 0\n",
        "  while n < 3 {\n",
        "    n += x.port\n",
        "    call(() => { if x is io_err { 0 } else { 1 } })\n",
        "    n += 1\n",
        "  }\n",
        "  0\n",
        "}\n",
    )));
}

/// A spawned body's frame carries the entry narrows whole. A copyable
/// capture's copy stages at the spawn site, where the narrow holds, so
/// a copyable binder narrowed before a spawn reads the narrowed face
/// inside the child, and an owned non-copyable capture keeps moving
/// under its pinned face. The inherited face is the narrow itself: a
/// field beside the narrowed member's own refuses there, the same
/// reading a lambda over the binder takes.
#[test]
fn flow_spawned_bodies_carry_the_narrow_for_copyable_captures() {
    // The owned non-copyable capture moves under the pinned face.
    clean(concat!(
        "trait Copyable { }\n",
        "struct res: ~Copyable { id: int }\n",
        "extern fn make() -> res | io_err\n",
        "fn main() -> int {\n",
        "  const r = make()\n",
        "  if r is io_err { return 0 }\n",
        "  nursery {\n",
        "    spawn { r.id }\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    // The copyable capture's copy keeps the narrow: the child reads the
    // narrowed member's field with no refusal.
    clean(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  const c = make()\n",
        "  if c is io_err { return 0 }\n",
        "  nursery {\n",
        "    spawn { c.port }\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    // The narrow genuinely applies inside the child: the field read
    // types against the narrowed member (`config`), so a field beside
    // that member's own refuses as no-such-field there.
    let diags = check(concat!(
        "extern fn make() -> config | io_err\n",
        "fn main() -> int {\n",
        "  const c = make()\n",
        "  if c is io_err { return 0 }\n",
        "  nursery {\n",
        "    spawn { c.host.port }\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].starts_with("DS2001 `string` has no field `port`"),
        "{diags:?}"
    );
}
