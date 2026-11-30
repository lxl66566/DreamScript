//! The cyclic-field refusal: a declaration whose field graph nests back
//! into itself with no container word between has no finite value
//! layout, refusing at the declaration for every inline spelling (a
//! struct field, a tag payload, an enum case payload, a tuple element,
//! an optional/union side, a mutual cycle), while recursion spelled
//! through a container word stays the legal indirection.

use ds_check::type_check;
use ds_diag::Files;
use ds_parse::parse;

/// Checks one self-contained source, returning the (code, message)
/// pairs of its diagnostics.
fn codes(source: &str) -> Vec<(&'static str, String)> {
    let mut files = Files::new();
    let file = files.add_source("t.ds", source);
    let ast = parse(&files, file).unwrap_or_else(|d| panic!("parses: {d:?}"));
    type_check(&files, &[ast])
        .diags
        .iter()
        .map(|d| (d.code.as_str(), d.message.clone()))
        .collect()
}

/// Asserts the source refuses exactly once with DS2059 naming `name`.
fn refuses_cyclic(source: &str, name: &str) {
    let found = codes(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "DS2059", "{found:?}");
    assert!(
        found[0]
            .1
            .contains(&format!("`{name}` has no finite value layout")),
        "{}",
        found[0].1
    );
}

/// The container words beside the probe, so a container application
/// resolves in a universe without the ambient: a bare generic struct
/// per constructor is the declared atom the application keys on.
const CONTAINERS: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub struct list[t]\n",
    "pub struct map[k, v]\n",
    "pub struct chan[t]\n",
    "pub struct arena[t]\n",
    "pub struct box[t]\n",
    "pub struct ref[t]\n",
);

/// Checks `source` beside the container declarations, asserting every
/// diagnostic is absent: the recursion is legal through its container.
fn clean_with_containers(source: &str) {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", CONTAINERS);
    let src = files.add_source("probe.ds", source);
    let asts = [
        parse(&files, amb).expect("the ambient parses"),
        parse(&files, src).expect("the probe parses"),
    ];
    let found = type_check(&files, &asts).diags;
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

#[test]
fn a_struct_field_nesting_into_itself_refuses() {
    refuses_cyclic(
        concat!(
            "tag int\n",
            "struct node { v: int, next: node }\n",
            "fn main() -> int { 0 }\n",
        ),
        "node",
    );
}

#[test]
fn an_enum_case_payload_nesting_into_its_enum_refuses() {
    // the corpus repro: an inductive enum whose case payload embeds the
    // enum itself, not behind a container
    refuses_cyclic(
        concat!(
            "tag int\n",
            "enum expr { num { v: int }, bin { left: expr, right: expr } }\n",
            "fn main() -> int { 0 }\n",
        ),
        "bin",
    );
}

#[test]
fn a_tag_payload_nesting_into_itself_refuses() {
    refuses_cyclic(
        concat!(
            "tag int\n",
            "tag group { inner: group }\n",
            "fn main() -> int { 0 }\n"
        ),
        "group",
    );
}

#[test]
fn a_mutual_struct_cycle_refuses_each_declaration() {
    let found = codes(concat!(
        "tag int\n",
        "struct a { b: b }\n",
        "struct b { a: a }\n",
        "fn main() -> int { 0 }\n",
    ));
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "DS2059");
    assert!(found[0].1.contains("`a` has no finite value layout"));
    assert_eq!(found[1].0, "DS2059");
    assert!(found[1].1.contains("`b` has no finite value layout"));
}

#[test]
fn inline_tuple_union_and_optional_spellings_refuse() {
    refuses_cyclic(
        concat!(
            "tag int\n",
            "struct t { pair: (t, int) }\n",
            "fn main() -> int { 0 }\n"
        ),
        "t",
    );
    refuses_cyclic(
        concat!(
            "tag int\n",
            "struct u { side: u | int }\n",
            "fn main() -> int { 0 }\n"
        ),
        "u",
    );
    refuses_cyclic(
        concat!(
            "tag int\n",
            "struct o { next: o? }\n",
            "fn main() -> int { 0 }\n"
        ),
        "o",
    );
}

#[test]
fn recursion_through_a_container_word_stays_legal() {
    clean_with_containers("struct node { v: int, next: box[node] }\n");
    clean_with_containers("struct node { v: int, kids: list[node] }\n");
    clean_with_containers("struct node { v: int, names: map[string, node] }\n");
    clean_with_containers("struct node { v: int, peers: chan[node] }\n");
    clean_with_containers("struct node { v: int, slots: arena[node] }\n");
    clean_with_containers("struct node { v: int, at: ref[node] }\n");
    // the json face's own shape: an enum recursing through its map's
    // value element stays the legal inductive spelling
    clean_with_containers(concat!(
        "enum jtree { text { s: string }, obj { m: map[string, jtree] } }\n",
        "fn main() -> int { 0 }\n",
    ));
}

#[test]
fn a_cycle_between_a_struct_and_an_enum_refuses_both() {
    let found = codes(concat!(
        "tag int\n",
        "struct s { e: e }\n",
        "enum e { k { f: s } }\n",
        "fn main() -> int { 0 }\n",
    ));
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "DS2059");
    assert!(found[0].1.contains("`s` has no finite value layout"));
    assert_eq!(found[1].0, "DS2059");
    // the second diagnostic names the case whose payload closes the
    // cycle through the enum's union: inside the enum's declaration the
    // enum's name resolves to the union of its case atoms
    assert!(found[1].1.contains("`k` has no finite value layout"));
}
