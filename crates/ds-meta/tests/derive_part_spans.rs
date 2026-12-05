//! The part dispatch's presenting span, per trait family: a synthesized
//! `show`/`ord`/`hash`/`clone` call over a part with no instance names
//! the part's own written bytes, never a minted slice of the derive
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
