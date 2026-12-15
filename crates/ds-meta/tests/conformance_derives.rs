//! The derive slice's conformance gate, pinned beside the engine: the
//! refusal classes and the clean run items over
//! `conformance/derives.ds`, through the meta layer's expanding
//! analyze entry (the raw trees enter here).

use ds_check::corpus::stages;
use ds_corpus_path::resolve as corpus_path;
use ds_diag::{Diagnostic, Files, Span, human};
use ds_meta::analyze;
use ds_parse::{Ast, Item, ItemKind, Type, parse};

/// Ambient for the derive slice: the show, ord, hash, and clone traits
/// the derives target beside the primitives' own impls (ord's int
/// directly, string, char, and byte through their compare natives;
/// hash's int mixing its own word; clone's int answering itself), the
/// compare and hash externs those impls call, the Copyable marker (the
/// file's `res` names the marker in its supers), and the json face the
/// json families' synthesized walks read (the typed readers and the
/// object-map seam as signature stubs — the real ambient owns the
/// ds-source bodies).
const DERIVES_AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag float\n",
    "pub tag bool\n",
    "pub tag string\n",
    "pub tag char\n",
    "pub tag byte\n",
    "pub tag u32\n",
    "pub tag bytes\n",
    "pub tag parse_err { pos: int, path: string }\n",
    "pub trait Copyable { }\n",
    "pub struct list[t]\n",
    "pub enum json {\n",
    "  json_null\n",
    "  json_bool { value: bool }\n",
    "  json_int { value: int }\n",
    "  json_float { value: float }\n",
    "  json_string { value: string }\n",
    "  json_array { items: list[json] }\n",
    "  json_object { fields: map[string, json] }\n",
    "}\n",
    "pub struct map[k, v]\n",
    "pub extern fn map_set[k, v] (m: mut map[k, v], key: k, value: v) -> ()\n",
    "pub extern fn json_member (v: json, key: string) -> json | none\n",
    "pub extern fn json_as_int (v: json) -> int | parse_err\n",
    "pub extern fn json_as_float (v: json) -> float | parse_err\n",
    "pub extern fn json_as_bool (v: json) -> bool | parse_err\n",
    "pub extern fn json_as_string (v: json) -> string | parse_err\n",
    "pub extern fn json_as_array (v: json) -> list[json] | parse_err\n",
    "pub extern fn json_as_object (v: json) -> map[string, json] | parse_err\n",
    "pub extern fn json_as_byte (v: json) -> byte | parse_err\n",
    "pub extern fn json_as_u32 (v: json) -> u32 | parse_err\n",
    "pub extern fn json_as_char (v: json) -> char | parse_err\n",
    "pub extern fn json_as_bytes (v: json) -> bytes | parse_err\n",
    "pub extern fn json_of_byte (b: byte) -> json\n",
    "pub extern fn json_of_u32 (v: u32) -> json\n",
    "pub extern fn json_of_char (c: char) -> json\n",
    "pub extern fn json_of_bytes (b: bytes) -> json\n",
    "pub trait encoder {\n",
    "  fn enc_bool (self, value: bool) -> Self\n",
    "  fn enc_int (self, value: int) -> Self\n",
    "  fn enc_float (self, value: float) -> Self\n",
    "  fn enc_string (self, value: string) -> Self\n",
    "  fn enc_byte (self, value: byte) -> Self\n",
    "  fn enc_u32 (self, value: u32) -> Self\n",
    "  fn enc_char (self, value: char) -> Self\n",
    "  fn enc_bytes (self, value: bytes) -> Self\n",
    "  fn enc_array (self, items: list[Self]) -> Self\n",
    "  fn enc_object (self, fields: map[string, Self]) -> Self\n",
    "}\n",
    "pub trait decoder {\n",
    "  fn dec_object (self) -> map[string, Self] | parse_err\n",
    "  fn dec_array (self) -> list[Self] | parse_err\n",
    "  fn dec_member (self, key: string) -> Self | none\n",
    "  fn dec_string (self) -> string | parse_err\n",
    "  fn dec_int (self) -> int | parse_err\n",
    "  fn dec_float (self) -> float | parse_err\n",
    "  fn dec_bool (self) -> bool | parse_err\n",
    "  fn dec_byte (self) -> byte | parse_err\n",
    "  fn dec_u32 (self) -> u32 | parse_err\n",
    "  fn dec_char (self) -> char | parse_err\n",
    "  fn dec_bytes (self) -> bytes | parse_err\n",
    "}\n",
    "impl json {\n",
    "  fn default() -> json { json_null }\n",
    "}\n",
    "impl decoder for json {\n",
    "  fn dec_object (self) -> map[string, json] | parse_err { json_as_object(self) }\n",
    "  fn dec_array (self) -> list[json] | parse_err { json_as_array(self) }\n",
    "  fn dec_member (self, key: string) -> json | none { json_member(self, key) }\n",
    "  fn dec_string (self) -> string | parse_err { json_as_string(self) }\n",
    "  fn dec_int (self) -> int | parse_err { json_as_int(self) }\n",
    "  fn dec_float (self) -> float | parse_err { json_as_float(self) }\n",
    "  fn dec_bool (self) -> bool | parse_err { json_as_bool(self) }\n",
    "  fn dec_byte (self) -> byte | parse_err { json_as_byte(self) }\n",
    "  fn dec_u32 (self) -> u32 | parse_err { json_as_u32(self) }\n",
    "  fn dec_char (self) -> char | parse_err { json_as_char(self) }\n",
    "  fn dec_bytes (self) -> bytes | parse_err { json_as_bytes(self) }\n",
    "}\n",
    "impl encoder for json {\n",
    "  fn enc_bool (self, value: bool) -> json { json_bool(value: value) }\n",
    "  fn enc_int (self, value: int) -> json { json_int(value: value) }\n",
    "  fn enc_float (self, value: float) -> json { json_float(value: value) }\n",
    "  fn enc_string (self, value: string) -> json { json_string(value: value) }\n",
    "  fn enc_byte (self, value: byte) -> json { json_of_byte(value) }\n",
    "  fn enc_u32 (self, value: u32) -> json { json_of_u32(value) }\n",
    "  fn enc_char (self, value: char) -> json { json_of_char(value) }\n",
    "  fn enc_bytes (self, value: bytes) -> json { json_of_bytes(value) }\n",
    "  fn enc_array (self, items: list[json]) -> json { json_array(items: items) }\n",
    "  fn enc_object (self, fields: map[string, json]) -> json { json_object(fields: fields) }\n",
    "}\n",
    "pub trait encodes[d] {\n",
    "  fn encode (self, doc: d) -> d\n",
    "}\n",
    "pub trait decodes[d] {\n",
    "  fn decode (self, doc: d) -> Self | parse_err\n",
    "}\n",
    "impl encodes[json] for bool {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_bool(self) }\n",
    "}\n",
    "impl encodes[json] for int {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_int(self) }\n",
    "}\n",
    "impl encodes[json] for float {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_float(self) }\n",
    "}\n",
    "impl encodes[json] for string {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_string(self) }\n",
    "}\n",
    "impl encodes[json] for byte {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_byte(self) }\n",
    "}\n",
    "impl encodes[json] for u32 {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_u32(self) }\n",
    "}\n",
    "impl encodes[json] for char {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_char(self) }\n",
    "}\n",
    "impl encodes[json] for bytes {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_bytes(self) }\n",
    "}\n",
    "impl encodes[json] for list[json] {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_array(self) }\n",
    "}\n",
    "impl encodes[json] for map[string, json] {\n",
    "  fn encode (self, doc: json) -> json { doc.enc_object(self) }\n",
    "}\n",
    "impl encodes[json] for json? {\n",
    "  fn encode (self, doc: json) -> json {\n",
    "    match self {\n",
    "      none => { doc }\n",
    "      e => { e }\n",
    "    }\n",
    "  }\n",
    "}\n",
    "impl decodes[json] for int {\n",
    "  fn decode (self, doc: json) -> int | parse_err { doc.dec_int() }\n",
    "}\n",
    "impl decodes[json] for string {\n",
    "  fn decode (self, doc: json) -> string | parse_err { doc.dec_string() }\n",
    "}\n",
    "impl decodes[json] for list[json] {\n",
    "  fn decode (self, doc: json) -> list[json] | parse_err { doc.dec_array() }\n",
    "}\n",
    "impl decodes[json] for json? {\n",
    "  fn decode (self, doc: json) -> json? | parse_err { doc }\n",
    "}\n",
    "pub extern fn list_len[t] (xs: list[t]) -> int\n",
    "pub extern fn coll_len[t] (xs: t) -> int\n",
    "pub extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
    "pub extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
    "pub extern fn unwrap_or[t] (x: t?, y: t) -> t\n",
    "impl[t] list[t] {\n",
    "  fn get (self, i: int) -> t | none\n",
    "  fn push (mut self, x: t) -> list[t]\n",
    "  fn len (self) -> int\n",
    "}\n",
    "impl[k, v] map[k, v] {\n",
    "  fn get (self, key: k) -> v | none\n",
    "  fn set (mut self, key: k, value: v) -> map[k, v]\n",
    "}\n",
    "pub trait show {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "pub trait ord {\n",
    "  fn compare(self, other: Self) -> int\n",
    "}\n",
    "impl ord for int {\n",
    "  fn compare(self, other: Self) -> int {\n",
    "    if self < other { -1 } else if self > other { 1 } else { 0 }\n",
    "  }\n",
    "}\n",
    "impl ord for string {\n",
    "  fn compare(self, other: Self) -> int { str_compare(self, other) }\n",
    "}\n",
    "impl ord for char {\n",
    "  fn compare(self, other: Self) -> int { char_compare(self, other) }\n",
    "}\n",
    "impl ord for byte {\n",
    "  fn compare(self, other: Self) -> int { byte_compare(self, other) }\n",
    "}\n",
    "pub trait hash {\n",
    "  fn hash(self) -> int\n",
    "}\n",
    "impl hash for int {\n",
    "  fn hash(self) -> int { self }\n",
    "}\n",
    "pub trait clone {\n",
    "  fn clone(self) -> Self\n",
    "}\n",
    "impl clone for int {\n",
    "  fn clone(self) -> Self { self }\n",
    "}\n",
    "pub extern fn str[t] (v: t) -> string\n",
    "pub extern fn str_compare (a: string, b: string) -> int\n",
    "pub extern fn char_compare (a: char, b: char) -> int\n",
    "pub extern fn byte_compare (a: byte, b: byte) -> int\n",
    "pub extern fn println (s: string) -> ()\n",
);

#[test]
fn derives_rejects_carry_the_ruled_refusal_classes() {
    let rejects = gate("../../conformance/derives.ds", DERIVES_AMBIENT);
    let expected: &[(&str, &str, &str)] = &[
        (
            "eq-cell",
            "DS2027",
            "`==` is universal structural equality and is never derived",
        ),
        ("mystery-cell", "DS2025", "`mystery` is not a derive name"),
        (
            "cb-cell",
            "DS2026",
            "derive `show` refuses the field `cb`: a function-typed part compares and shows as no \
             structural value",
        ),
        (
            "holder",
            "DS2026",
            "derive `show` refuses the field `kept`: `res` declares the `~Copyable` linear layer",
        ),
        (
            "not-data",
            "DS2028",
            "a derive applies to a struct, enum, or tag declaration",
        ),
        (
            "fj-tag",
            "DS2026",
            "derive `from_json` refuses the declaration `fj_tag`: a tag declares no members, so \
             no json shape names it",
        ),
        (
            "fj-pair",
            "DS2026",
            "derive `from_json` refuses the field `both`: this shape spells no json read",
        ),
        (
            "fj-plain-holder",
            "DS2004",
            "type `fj_plain` carries no member `from_json`",
        ),
        (
            "tj-tag",
            "DS2026",
            "derive `to_json` refuses the declaration `tj_tag`: a tag declares no members, so no \
             json shape answers it",
        ),
        (
            "tj-pair",
            "DS2026",
            "derive `to_json` refuses the field `both`: this shape spells no json write",
        ),
        (
            "tj-plain-holder",
            "DS2004",
            "type `tj_plain` carries no member `to_json`",
        ),
    ];
    assert_eq!(rejects.len(), expected.len(), "one reject per class");
    for ((id, _what, diag), (want_id, code, message)) in rejects.iter().zip(expected) {
        assert_eq!(id, want_id, "the reject items align with the header");
        assert_eq!(diag.code.as_str(), *code, "{id}");
        assert_eq!(diag.message, *message, "{id}");
    }
}

#[test]
fn derives_run_items_check_clean_with_synthesized_impls() {
    // The show, ord, hash, and clone derives synthesize their impls and
    // every run item checks clean beside the ambient's own traits;
    // `res` (the linear declaration the holder reject names)
    // typechecks on its own.
    let path = ds_corpus_path::resolve("../../conformance/derives.ds");
    let source = std::fs::read_to_string(&path).unwrap();
    let stages = stages(&source);
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", DERIVES_AMBIENT);
    let cor = files.add_source("corpus.ds", &source);
    let asts = [parse(&files, amb).unwrap(), parse(&files, cor).unwrap()];
    let checked = analyze(&files, &asts).checked;
    let items = items_of(&asts[1]);
    for (item, stage) in items.iter().zip(stages.iter()) {
        if stage.stage != "run" && stage.stage != "typecheck" {
            continue;
        }
        let item_diags: Vec<&Diagnostic> = checked
            .diags
            .iter()
            .filter(|d| d.labels.iter().any(|l| within(l.span, item)))
            .collect();
        assert!(
            item_diags.is_empty(),
            "item `{}` must check clean, got:\n{}",
            stage.id,
            item_diags
                .iter()
                .map(|d| format!("{} {}", d.code.as_str(), d.message))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

/// One item's positions: the declaration spans a corpus item owns.
fn items_of(ast: &Ast) -> Vec<&Item> {
    ast.blocks.iter().flat_map(|b| b.items.iter()).collect()
}

/// Whether one span sits inside one item.
fn within(span: Span, item: &Item) -> bool {
    span.file == item.span.file && span.start >= item.span.start && span.end <= item.span.end
}

/// Runs the check over one corpus file plus ambient and returns every
/// `reject` item with the diagnostic whose label falls inside it.
fn gate(corpus: &str, ambient: &str) -> Vec<(String, String, Diagnostic)> {
    let path = corpus_path(corpus);
    let source = std::fs::read_to_string(&path).unwrap();
    let stages = stages(&source);
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", ambient);
    let cor = files.add_source("corpus.ds", &source);
    let amb_ast = parse(&files, amb).unwrap_or_else(|d| panic!("{corpus} ambient: {d:?}"));
    let cor_ast = parse(&files, cor).unwrap_or_else(|d| panic!("{corpus} corpus: {d:?}"));
    let checked = analyze(&files, &[amb_ast, cor_ast.clone()]).checked;

    let items = items_of(&cor_ast);
    assert_eq!(
        items.len(),
        stages.len(),
        "{corpus}: header items and parsed items disagree"
    );
    let mut out = Vec::new();
    for (item, stage) in items.iter().zip(stages.iter()) {
        let item_diags: Vec<&Diagnostic> = checked
            .diags
            .iter()
            .filter(|d| d.labels.iter().any(|l| within(l.span, item)))
            .collect();
        if stage.stage == "typecheck" {
            assert!(
                item_diags.is_empty(),
                "{}: item `{}` must typecheck, got:\n{}",
                corpus,
                stage.id,
                item_diags
                    .iter()
                    .map(|d| format!("{} {}", d.code.as_str(), d.message))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        } else if let Some(what) = stage.stage.strip_prefix("reject ") {
            assert_eq!(
                item_diags.len(),
                1,
                "{}: item `{}` expects exactly one rejection, got {:?}",
                corpus,
                stage.id,
                what
            );
            out.push((stage.id.clone(), what.to_owned(), item_diags[0].clone()));
        }
    }
    out
}

/// The minted split helpers spell past the identifier grammar: a space
/// joins the family and the part label (`from_json g0`, `to_json g0`), a
/// separator no declaration can carry, so a user member named like a
/// former helper (`from_json_g0`, `to_json_g0`) checks clean beside the
/// derive — the duplicate-method refusal answers real user conflicts
/// only, never a minted slice inside the attributed declaration's own
/// bytes. The expanded impls pin the minted spellings beside the
/// surviving user members.
#[test]
fn the_split_helpers_mint_outside_the_identifier_grammar() {
    let fields = (0..15)
        .map(|i| format!("f{i}: int"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        concat!(
            "#[derive(from_json)]\n",
            "struct wide {{ {fields}, w: byte }}\n",
            "impl wide {{\n",
            "  fn from_json_g0(doc: json) -> wide | parse_err {{ parse_err(pos: 0, path: \"\") \
             }}\n",
            "}}\n",
            "#[derive(to_json)]\n",
            "struct tall {{ {fields} }}\n",
            "impl tall {{\n",
            "  fn to_json_g0(m: map[string, json]) -> map[string, json] {{ m }}\n",
            "}}\n",
        ),
        fields = fields,
    );
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", DERIVES_AMBIENT);
    let cor = files.add_source("corpus.ds", &source);
    let asts = [parse(&files, amb).unwrap(), parse(&files, cor).unwrap()];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the user members beside the derive check clean:\n{}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|d| human(d, &files))
            .collect::<Vec<_>>()
            .join("\n")
    );
    // The expanded impls carry the minted helpers under the unspellable
    // spellings beside the user's own members, untouched.
    let member_names = |ast: &Ast, target: &str| -> Vec<String> {
        ast.blocks
            .iter()
            .flat_map(|b| b.items.iter())
            .filter_map(|item| match &item.kind {
                ItemKind::Impl(decl) => match &decl.target {
                    Type::Path { path, .. } if path.text() == target => Some(
                        decl.fns
                            .iter()
                            .map(|f| f.name.name.clone())
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                },
                _ => None,
            })
            .flatten()
            .collect()
    };
    let decode = member_names(&analyzed.asts[1], "wide");
    assert!(
        decode.contains(&"from_json_g0".to_owned()),
        "the user's member survives: {decode:?}"
    );
    assert!(
        decode.contains(&"from_json g0".to_owned()),
        "the group helper mints past the identifier grammar: {decode:?}"
    );
    assert!(
        decode.iter().any(|name| name.starts_with("from_json f")),
        "the fallback field helper mints past the identifier grammar: {decode:?}"
    );
    let encode = member_names(&analyzed.asts[1], "tall");
    assert!(
        encode.contains(&"to_json_g0".to_owned()),
        "the user's member survives: {encode:?}"
    );
    assert!(
        encode.contains(&"to_json g0".to_owned()),
        "the group helper mints past the identifier grammar: {encode:?}"
    );
}
