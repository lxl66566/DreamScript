//! The part dispatch's presenting span, per family: a synthesized
//! `show`/`ord`/`hash`/`clone` call, or the driver pair's and
//! `default`'s type-keyed call, over a part with no instance names the
//! part's own written bytes, never a minted slice of the derive
//! attribute. `show`'s presenting span was the first; a family that
//! leaves the call minted reports the field's missing impl inside the
//! attribute's bytes instead.

use ds_diag::{Diagnostic, Files, Span};
use ds_meta::analyze;
use ds_parse::{Ast, EnumPayload, Item, ItemKind, StructMember, parse};

/// The four trait families' traits, the only ambient a part's dispatch
/// needs: `plain` carries no instance, so each family's synthesized call
/// refuses with the checker's missing-instance diagnostic. `int` carries
/// hash's instance alone, the enum walks' case-index fold needing it.
const AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub trait show {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "pub trait ord {\n",
    "  fn compare(self, other: Self) -> int\n",
    "}\n",
    "pub trait hash {\n",
    "  fn hash(self) -> int\n",
    "}\n",
    "pub trait clone {\n",
    "  fn clone(self) -> Self\n",
    "}\n",
    "impl hash for int {\n",
    "  fn hash(self) -> int { self }\n",
    "}\n",
    // the json face the driver pair's synthesized walks read: the
    // document type with its default and the object seam as signature
    // stubs, plus the value-tier delegation traits
    "pub tag parse_err { pos: int, path: string }\n",
    "pub enum json { json_null }\n",
    "pub struct map[k, v]\n",
    "impl json {\n",
    "  fn default() -> json\n",
    "  fn enc_object (self, fields: map[string, json]) -> json\n",
    "  fn dec_object (self) -> map[string, json] | parse_err\n",
    "  fn dec_member (self, key: string) -> json | none\n",
    "}\n",
    "impl[k, v] map[k, v] {\n",
    "  fn set (mut self, key: k, value: v) -> map[k, v]\n",
    "}\n",
    "pub trait encodes[d] {\n",
    "  fn encode (self, doc: d) -> d\n",
    "}\n",
    "pub trait decodes[d] {\n",
    "  fn decode (self, doc: d) -> Self | parse_err\n",
    "}\n",
);

/// One struct and one enum per family, each carrying the same instance-less
/// part: the member fn's struct body and its enum arm are both under test.
const SOURCE: &str = concat!(
    "struct plain { v: int }\n",
    "#[derive(show)] struct show_s { keep: plain }\n",
    "#[derive(ord)] struct ord_s { keep: plain }\n",
    "#[derive(hash)] struct hash_s { keep: plain }\n",
    "#[derive(clone)] struct clone_s { keep: plain }\n",
    "#[derive(show)] enum show_e { show_case { keep: plain } }\n",
    "#[derive(ord)] enum ord_e { ord_case { keep: plain } }\n",
    "#[derive(hash)] enum hash_e { hash_case { keep: plain } }\n",
    "#[derive(clone)] enum clone_e { clone_case { keep: plain } }\n",
    "#[derive(from_json)] struct fj_s { keep: plain }\n",
    "#[derive(to_json)] struct tj_s { keep: plain }\n",
    "#[derive(default)] struct d_s { keep: plain }\n",
    "#[derive(from_json)] enum fj_e { fj_case { keep: plain } }\n",
    "#[derive(to_json)] enum tj_e { tj_case { keep: plain } }\n",
    "#[derive(default)] enum d_e {\n",
    "  #[default] d_case { keep: plain }\n",
    "}\n",
);

/// Every item of one tree in source order.
fn items(ast: &Ast) -> Vec<&Item> {
    ast.blocks.iter().flat_map(|b| b.items.iter()).collect()
}

/// The one derived family an item's attribute names.
fn family(item: &Item) -> Option<&str> {
    item.attrs
        .iter()
        .filter(|attr| attr.name.name == "derive")
        .flat_map(|attr| attr.args.iter())
        .find_map(|arg| arg.segments.first().map(|seg| seg.name.as_str()))
}

/// The written extent of the item's one part: the struct's field, or the
/// enum case payload's field.
fn part_extent(item: &Item) -> Span {
    match &item.kind {
        ItemKind::Struct(decl) => decl
            .members
            .iter()
            .find_map(|member| match member {
                StructMember::Field(field) => Some(field.span),
                StructMember::Deinit { .. } => None,
            })
            .unwrap_or_else(|| panic!("the probe's structs spell one field")),
        ItemKind::Enum(decl) => decl
            .cases
            .iter()
            .find_map(|case| match &case.payload {
                EnumPayload::Struct(fields) => fields.first().map(|field| field.span),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the probe's enums spell one payloaded case")),
        _ => panic!("the probe derives data declarations alone"),
    }
}

/// Whether a diagnostic's primary label sits inside the part's own bytes.
fn presents_at(diag: &Diagnostic, extent: Span) -> bool {
    diag.labels.iter().any(|label| {
        label.span.file == extent.file
            && label.span.start >= extent.start
            && label.span.end <= extent.end
    })
}

#[test]
fn every_trait_family_presents_a_missing_part_at_the_parts_own_extent() {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", AMBIENT);
    let id = files.add_source("m.ds", SOURCE);
    let amb_ast = parse(&files, amb).expect("the ambient parses");
    let ast = parse(&files, id).expect("the probe parses");
    let checked = analyze(&files, &[amb_ast, ast.clone()]).checked;
    let misses: Vec<&Diagnostic> = checked
        .diags
        .iter()
        .filter(|diag| diag.message.starts_with("no instance of"))
        .collect();
    assert_eq!(
        misses.len(),
        8,
        "one missing instance per declaration: {:?}",
        misses.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
    for item in items(&ast) {
        let Some(family) = family(item) else {
            continue;
        };
        if !matches!(family, "show" | "ord" | "hash" | "clone") {
            continue;
        }
        let extent = part_extent(item);
        let needle = format!("no instance of `{family}`");
        assert!(
            misses
                .iter()
                .any(|diag| diag.message.starts_with(&needle) && presents_at(diag, extent)),
            "the `{family}` dispatch over the part at {extent:?} names the part's own bytes, got \
             {:?}",
            misses
                .iter()
                .filter(|diag| diag.message.starts_with(&needle))
                .flat_map(|diag| diag
                    .labels
                    .iter()
                    .map(|label| label.span)
                    .collect::<Vec<_>>())
                .collect::<Vec<_>>()
        );
    }
}

/// The driver pair's and `default`'s part dispatches: the synthesized
/// type-keyed call over the instance-less part refuses with the
/// checker's missing-member diagnostic, the primary label inside the
/// part's own written extent — the minted slice of the derive
/// attribute never serves the label. The enum probes walk the same
/// part through a payloaded case, the annotated enum defaulting over
/// its one `#[default]` member.
#[test]
fn every_driver_family_presents_a_missing_part_at_the_parts_own_extent() {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", AMBIENT);
    let id = files.add_source("m.ds", SOURCE);
    let amb_ast = parse(&files, amb).expect("the ambient parses");
    let ast = parse(&files, id).expect("the probe parses");
    let checked = analyze(&files, &[amb_ast, ast.clone()]).checked;
    let misses: Vec<&Diagnostic> = checked
        .diags
        .iter()
        .filter(|diag| diag.message.contains("carries no member `"))
        .collect();
    assert_eq!(
        misses.len(),
        6,
        "one missing member per driver/default declaration: {:?}",
        misses.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
    for item in items(&ast) {
        let Some(family) = family(item) else {
            continue;
        };
        if !matches!(family, "from_json" | "to_json" | "default") {
            continue;
        }
        let extent = part_extent(item);
        let needle = format!("type `plain` carries no member `{family}`");
        assert!(
            misses
                .iter()
                .any(|diag| diag.message == needle && presents_at(diag, extent)),
            "the `{family}` dispatch over the part at {extent:?} names the part's own bytes, got \
             {:?}",
            misses
                .iter()
                .filter(|diag| diag.message == needle)
                .flat_map(|diag| diag
                    .labels
                    .iter()
                    .map(|label| label.span)
                    .collect::<Vec<_>>())
                .collect::<Vec<_>>()
        );
    }
}

/// Two families presenting into one written extent never hand out the
/// same byte: a defaulting field typing a `#[default]`-annotated enum
/// inlines the annotated member's construction, whose payload fields
/// are the enum's own written extents — the struct's mint and the
/// enum's mint must claim its bytes through the file's shared claim
/// set, and the resolver's use records (keyed by span) then stay
/// unique. The shape is the resolve use-uniqueness assert's exact
/// repro: per-item claim sets minted two same-span `default` calls
/// into one expanded tree.
#[test]
fn two_families_reaching_one_extent_claim_its_bytes_once() {
    let mut files = Files::new();
    // `int` carries the `default` member the inlined constructions
    // dispatch, so the only thing under test is the claims, not a
    // missing-member refusal.
    let ambient = format!("{AMBIENT}impl int {{\n  fn default() -> int {{ 0 }}\n}}\n");
    let amb = files.add_source("ambient.ds", &ambient);
    let source = concat!(
        "#[derive(show, default)]\n",
        "enum tone {\n",
        "  quiet\n",
        "  #[default] loud { volume: int }\n",
        "}\n",
        "#[derive(show, default)]\n",
        "struct holder { pick: tone }\n",
    );
    let id = files.add_source("m.ds", source);
    let amb_ast = parse(&files, amb).expect("the ambient parses");
    let ast = parse(&files, id).expect("the probe parses");
    let checked = analyze(&files, &[amb_ast, ast.clone()]).checked;
    assert!(
        checked.diags.is_empty(),
        "the union-default shape checks clean: {:?}",
        checked.diags.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
}

/// The defect card's exact probe: the label byte moved out of the
/// minted attribute-area slice into the part's own written bytes, and
/// the position is pinned — offset 62, the second byte of `keep` (the
/// walk's `dec_member` row claims the extent's first free byte, the
/// type-keyed dispatch's member name the next one).
#[test]
fn the_todo_probe_labels_the_part_at_byte_62() {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", AMBIENT);
    let source = concat!(
        "struct plain { v: int }\n",
        "#[derive(from_json)] struct holder { keep: plain }\n",
    );
    let id = files.add_source("m.ds", source);
    let amb_ast = parse(&files, amb).expect("the ambient parses");
    let ast = parse(&files, id).expect("the probe parses");
    let checked = analyze(&files, &[amb_ast, ast.clone()]).checked;
    let file = id;
    let label = checked
        .diags
        .iter()
        .find(|diag| diag.message == "type `plain` carries no member `from_json`")
        .expect("the probe refuses the instance-less part")
        .labels
        .iter()
        .find(|label| label.span.file == file && label.span.start == 62 && label.span.end == 63)
        .expect("the refusal labels byte 62 inside `keep`, got otherwise");
    assert_eq!(label.span, Span::new(file, 62, 63));
}
