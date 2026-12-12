//! The union and optional spellings in a constructor's bracketed type
//! arguments: `list[int?]()` and `list[a | b]()` construct exactly like
//! the same spellings in annotation positions, the map's two-argument
//! application composes them (parenthesized, nested containers), and a
//! bracket argument that spells no type keeps the not-a-type refusal at
//! its own span.

use ds_check::type_check;
use ds_diag::Files;
use ds_parse::parse;

const AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub tag bool\n",
    "pub tag tone\n",
    "pub struct list[t]\n",
    "pub struct map[k, v]\n",
    "pub extern fn list_len[t] (xs: list[t]) -> int\n",
    "pub extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
    "pub extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
    "pub extern fn map_set[k, v] (m: mut map[k, v], key: k, value: v) -> ()\n",
    "pub extern fn map_get[k, v] (m: map[k, v], key: k) -> v | none\n",
);

/// Type-checks `source` beside the ambient, rendering every diagnostic as
/// one `CODE message` line.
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
fn optional_and_union_arguments_construct_like_annotations() {
    for source in
        [
            // the list's element spells optional and union both ways
            "var v = list[int?]()\n",
            "var v = list[int | none]()\n",
            "var v = list[tone?]()\n",
            "var v = list[tone | none]()\n",
            // the constructed type agrees with the annotated binding
            "const v: list[int?] = list[int?]()\n",
            // the map's key and value compose every spelling
            "var m = map[string, int?]()\n",
            "var m = map[string, int | none]()\n",
            "var m = map[string, (int | none)]()\n",
            // the nesting composes through the inner application
            "var m = map[string, list[int?]]()\n",
            "var v = list[list[int?]]()\n",
            // elements stage against the solved element type both ways
            "fn use() {\n  var v = list[int?]()\n  v.list_push(1)\n  v.list_push(none)\n}\n",
            // read-back carries the element type over `t | none`
            "fn use() -> int {\n  var v = list[int?]()\n  v.list_push(1)\n  const g = \
             v.list_get(0)\n  if g is none { 0 } else { 1 }\n}\n",
        ]
    {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
}

#[test]
fn non_type_arguments_refuse_at_their_own_spans() {
    // a literal keeps the not-a-type refusal
    assert_eq!(check("var bad = list[1]()\n"), ["DS2001 the bracketed \
                                                 argument of `list[...]` \
                                                 is a type, not a value"],);
    assert_eq!(check("var bad = map[string, 1]()\n"), ["DS2001 the \
                                                        bracketed arguments \
                                                        of `map[...]` \
                                                        are types, not \
                                                        values"],);
    // a value name in the type-argument position keeps the resolver's
    // unknown-type word alone, exactly as in an annotation
    assert_eq!(check("var bad = list[nope?]()\n"), [
        "DS2004 unknown type `nope`"
    ],);
    assert_eq!(check("const x = 1\nvar bad = list[x | none]()\n"), [
        "DS2004 unknown type `x`"
    ],);
}
