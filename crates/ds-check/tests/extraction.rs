//! The @std extraction family's local typing: `unwrap_or`'s eager
//! fallback meets the extracted type, `unwrap_or_else`'s zero-parameter
//! lambda checks against it, `ok_or` unions the new member in for `?` to
//! propagate, and `map_err` handles the written parameter or, without
//! one, the receiver's failure-taxonomy face — plus the negatives: a
//! receiver without the `none` member, a fallback width meeting,
//! wrong-arity and non-lambda spellings, and the disjoint map_err
//! handler.

use ds_check::type_check;
use ds_diag::Files;
use ds_parse::parse;

const AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub tag bool\n",
    "pub tag missing\n",
    "pub tag bad_port\n",
    "pub tag parse_err { pos: int, path: string }\n",
    "pub enum io_err { not_found }\n",
    "pub extern fn take_int(v: int) -> ()\n",
    "pub extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
    "pub extern fn unwrap_or[t] (x: t?, y: t) -> t\n",
    "pub extern fn unwrap_or_else[t] (x: t?, f: fn() -> t) -> t\n",
    "pub extern fn ok_or[t, e] (x: t?, err: e) -> t | e\n",
    "pub extern fn map_err[t, e, e2] (x: t | e, f: fn(e) -> e2) -> t | e2\n",
    "pub struct list[t]\n",
    "pub fn zero() -> int {\n",
    "  0\n",
    "}\n",
);

/// Type-checks `source` beside the family ambient, rendering every
/// diagnostic as one `CODE message` line.
fn check(source: &str) -> Vec<String> {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", AMBIENT);
    let src = files.add_source("probe.ds", source);
    let asts = [
        parse(&files, amb).expect("the ambient parses"),
        parse(&files, src).expect("the probe parses"),
    ];
    let checked = type_check(&files, &asts);
    checked
        .diags
        .iter()
        .map(|diag| format!("{} {}", diag.code.as_str(), diag.message))
        .collect()
}

#[test]
fn unwrap_or_types_t_none_to_t_and_checks_eagerly() {
    // the extracted type is the receiver minus none, the fallback meets
    // it, and the plain-name spelling carries the same rule
    for source in [
        "pub fn x() -> int? { list_get([1, 2], 0) }\nfn f() -> int {\n  x().unwrap_or(0)\n}\n",
        "fn f(present: bool) -> int {\n  const x = if present {\n    1\n  } else {\n    none\n  \
         }\n  x.unwrap_or(2)\n}\n",
        "pub fn f(x: int?) -> int {\n  unwrap_or(x, 3)\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
}

#[test]
fn a_receiver_without_the_none_member_is_an_error_naming_it() {
    // the task's sharp negative: `unwrap_or` over a plain `t`
    assert_eq!(check("fn f(x: int) -> int {\n  x.unwrap_or(0)\n}\n"), [
        "DS2001 `unwrap_or` extracts a `t | none` receiver; `int` carries no `none` member",
    ]);
    // the same rule over a string receiver
    assert_eq!(
        check("fn f(s: string) -> string {\n  s.unwrap_or(\"x\")\n}\n"),
        ["DS2001 `unwrap_or` extracts a `t | none` receiver; `string` carries no `none` member",]
    );
    // ok_or names the receiver too
    assert_eq!(
        check("fn f(x: bool) -> bool | missing {\n  x.ok_or(missing)\n}\n"),
        ["DS2001 `ok_or` extracts a `t | none` receiver; `bool` carries no `none` member",]
    );
}

#[test]
fn the_fallback_must_meet_the_extracted_type() {
    // the width meeting is diagnosed, not assumed through inference
    assert_eq!(
        check("fn f(x: int?) -> int {\n  x.unwrap_or(\"s\")\n}\n"),
        ["DS2001 the fallback `string` does not meet the extracted type `int`",]
    );
    // the lazy spelling checks the lambda's result against the same type
    assert_eq!(
        check("fn f(x: int?) -> int {\n  x.unwrap_or_else(() => \"s\")\n}\n"),
        ["DS2001 the fallback lambda's `string` does not meet the extracted type `int`",]
    );
}

#[test]
fn the_lazy_fallback_takes_a_zero_parameter_lambda() {
    // a named function reference and a parameter-taking lambda are both
    // refused: only a literal lambda inlines at the call site
    assert_eq!(
        check("fn f(x: int?) -> int {\n  x.unwrap_or_else(zero)\n}\n"),
        ["DS2001 `unwrap_or_else` takes a `fn() -> t` lambda that inlines at the call site"]
    );
    assert_eq!(
        check("fn f(x: int?) -> int {\n  x.unwrap_or_else(() => 1)\n}\n"),
        Vec::<String>::new()
    );
}

#[test]
fn ok_or_unions_the_new_member_for_the_propagation() {
    // the produced union is exactly t plus the error's members, and `?`
    // composes with it against the declared return
    for source in [
        "pub fn f(x: int?) -> int | missing {\n  x.ok_or(missing)?\n}\n",
        "pub fn f(x: int?) -> int {\n  x.ok_or(missing).err((_: missing) => 0)\n}\n",
        "pub fn f(x: int?) -> int | missing | bad_port {\n  x.ok_or(missing)?\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
    // a return that does not carry the new member is the containment
    // error of the `?`, not of ok_or itself
    assert_eq!(check("fn f(x: int?) -> int {\n  x.ok_or(missing)?\n}\n"), [
        "DS2008 `?` propagates `missing`, which the return union `int` does not contain"
    ]);
}

#[test]
fn map_err_follows_the_handler_rules() {
    // the annotated parameter handles, the remainder flows, and the
    // handler's result unions in
    for source in [
        "pub fn f(x: int | missing) -> int | bad_port {\n  x.map_err((e: missing) => \
         bad_port)\n}\n",
        "fn f(x: int | missing) -> int {\n  x.map_err((e: missing) => bad_port).err((_: bad_port) \
         => 0)\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
    // a handler disjoint from the receiver is the `.err`-style error
    assert_eq!(
        check(
            "fn f(x: int | missing) -> int | bad_port {\n  x.map_err((e: bad_port) => \
             bad_port)\n}\n"
        ),
        ["DS2001 `map_err` handles `bad_port`, which `int | missing` does not carry"]
    );
    // the arity and lambda spellings
    assert_eq!(
        check("fn f(x: int | missing) -> int {\n  x.map_err(0)\n}\n"),
        ["DS2001 `map_err` takes a one-parameter lambda `(e) => ...`"]
    );
}

#[test]
fn map_err_keeps_the_ok_side_on_the_unannotated_handler() {
    // The unannotated handler maps the receiver's failure-taxonomy face:
    // the ok members survive into the answer, and `?` at a binding
    // position splits the mapped face against the declared return (the
    // parse-int composition `?` refused end to end before the rule).
    for source in [
        "pub fn f(x: int | parse_err, s: string) -> string | bad_port {\n  const v = \
         x.map_err((e) => bad_port)?\n  take_int(v)\n  s\n}\n",
        // the identity lambda keeps the whole receiver: the mapped face
        // replaces itself
        "pub fn f(x: int | parse_err) -> int | parse_err {\n  x.map_err((e) => e)\n}\n",
        // the body reads the parameter at the mapped face alone: the
        // re-walk binds `e` at parse_err, so the payload field reads
        "pub fn f(x: int | parse_err) -> int | parse_err {\n  const p = x.map_err((e) => \
         parse_err(pos: e.pos, path: e.path))\n  p\n}\n",
        // the taxonomy face includes an enum's case members: io_err's
        // not_found maps beside parse_err and int survives
        "pub fn f(x: int | io_err | parse_err, s: string) -> string | bad_port {\n  const v = \
         x.map_err((e) => bad_port)?\n  take_int(v)\n  s\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
    // a receiver with no taxonomy member names no mappable face: the
    // disjoint refusal fires instead of a silent whole-receiver handling
    assert_eq!(
        check("fn f(x: int | missing) -> string | bad_port {\n  x.map_err((e) => bad_port)?\n}\n"),
        ["DS2001 `map_err` handles `never`, which `int | missing` does not carry"]
    );
    // the unit-return swallow refusal stays shut through a map_err
    // chain: the mapped answer still has nowhere to propagate
    assert_eq!(
        check(
            "pub extern fn fetch() -> string | parse_err\nfn load() -> () {\n  const text = \
             fetch().map_err((e) => parse_err(pos: 0, path: \"\"))?\n  ()\n}\n"
        ),
        [
            "DS2008 `?` on `string | parse_err` has nowhere to propagate: the return type `()` \
             carries no member a failure can ride, so the failure swallows; narrow with `is`, \
             extract with the unwrap family, or declare a failing return type"
        ]
    );
}

#[test]
fn a_map_err_receiver_without_a_tag_word_refuses_at_the_call() {
    // The same receiver gate the `.err`/`.ok` handlers carry: over a
    // scalar the handler inlines onto no tag word and only ever trapped
    // at lowering's tag read.
    assert_eq!(
        check("fn f(x: int) -> int {\n  x.map_err((e: int) => 0)\n}\n"),
        ["DS2001 `map_err` dispatches a union receiver; `int` carries no tag word",]
    );
    // The tagged receivers keep checking clean.
    assert_eq!(
        check("pub fn f(x: int?) -> int {\n  x.map_err((n: none) => 0)\n}\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        check("pub fn f(x: bool | missing) -> int | bool {\n  x.map_err((m: missing) => 0)\n}\n"),
        Vec::<String>::new()
    );
}

// The empty-remainder face: a handler or `?` that consumes every member
// refuses as its own set-algebra refusal, never the inference code.

/// Checks one source against the real stdlib ambient alone: the
/// `.err`/`.ok` handlers and `panic` live there.
fn check_ambient(source: &str) -> Vec<String> {
    let mut files = Files::new();
    let amb = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE);
    let file = files.add_source("t.ds", source);
    let asts = [
        parse(&files, amb).unwrap_or_else(|d| panic!("ambient parses: {d:?}")),
        parse(&files, file).unwrap_or_else(|d| panic!("should parse: {d:?}")),
    ];
    type_check(&files, &asts)
        .diags
        .iter()
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect()
}

#[test]
fn a_handler_that_consumes_every_member_refuses_the_empty_remainder() {
    // The ok handler consumed `int`, the err handler's body diverges, so
    // no member survives to answer — the extraction's remainder is the
    // empty set, and the refusal names the consumed receiver.
    let source = concat!(
        "fn probe(u: int | none) -> int {\n",
        "  u.ok((v: int) => v * 2).err((_) => panic(\"was none\"))\n",
        "}\n",
    );
    assert_eq!(check_ambient(source), ["DS2065 `.err` leaves nothing: \
                                        the handler consumed all of \
                                        `none | int`"],);
}

#[test]
fn the_other_empty_remainder_faces_refuse_the_same_code() {
    // `map_err` over a receiver that is nothing but the taxonomy face:
    // the handler consumed it whole and its own body diverges.
    let map_err = concat!(
        "enum gone { }\n",
        "extern fn die () -> gone\n",
        "fn probe(x: io_err) -> int {\n",
        "  x.map_err((_) => die())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        check(map_err),
        // a sole-case enum's receiver interns as its case atom, the
        // rendering the refusal names
        ["DS2065 `map_err` leaves nothing: the handler consumed all of `not_found`"],
    );
    // `unwrap_or` over a receiver that is nothing but `none`: nothing
    // survives to extract.
    let unwrap_or = "fn probe() -> int {\n  none.unwrap_or(3)\n}\n";
    assert_eq!(check(unwrap_or), [
        "DS2065 `unwrap_or` over `none` leaves nothing to extract"
    ],);
}
