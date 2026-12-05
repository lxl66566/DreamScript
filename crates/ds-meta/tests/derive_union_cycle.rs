//! The `#[default]` member annotation's construction walk: an annotated
//! payloaded member whose part spells the union again expands forever
//! unless the family refuses the cycle, so the expansion aborts the
//! compile with a stack overflow before the checker's cyclic-field
//! refusal can run. The family refuses the nesting at the attribute.

use ds_diag::{Diagnostic, Files};
use ds_meta::expand_derives;
use ds_parse::parse;

/// The expansion's diagnostics over one source.
fn expand(source: &str) -> Vec<Diagnostic> {
    let mut files = Files::new();
    let id = files.add_source("m.ds", source);
    let ast = parse(&files, id).expect("the probe parses");
    let (_trees, diags) = expand_derives(std::slice::from_ref(&ast));
    diags
}

/// The one refusal, naming the cycle at the annotated case's own bytes.
fn cycle_refusal(diags: &[Diagnostic]) -> &Diagnostic {
    let refusals: Vec<&Diagnostic> = diags
        .iter()
        .filter(|diag| diag.code.as_str() == "DS2026")
        .collect();
    let [one] = refusals.as_slice() else {
        panic!("exactly one cycle refusal, got {refusals:?}");
    };
    assert!(
        one.message.contains("nests back into its own union"),
        "the refusal names the cycle: {}",
        one.message
    );
    one
}

#[test]
fn a_self_referential_default_member_refuses_instead_of_nesting_forever() {
    let source = concat!(
        "#[derive(default)]\n",
        "enum rec {\n",
        "  leaf,\n",
        "  #[default]\n",
        "  node { next: rec },\n",
        "}\n",
    );
    let diags = expand(source);
    let refusal = cycle_refusal(&diags);
    let at = refusal.labels[0].span;
    assert!(
        source[at.start as usize..at.end as usize].starts_with("#[default]"),
        "the refusal names the annotated case"
    );
}

#[test]
fn a_mutual_union_cycle_refuses_instead_of_nesting_forever() {
    let source = concat!(
        "#[derive(default)]\n",
        "enum a {\n",
        "  #[default]\n",
        "  a_case { b: b },\n",
        "}\n",
        "enum b {\n",
        "  #[default]\n",
        "  b_case { a: a },\n",
        "}\n",
    );
    let diags = expand(source);
    let refusal = cycle_refusal(&diags);
    assert!(
        !refusal.labels.is_empty(),
        "the mutual cycle refuses at the attribute too"
    );
}
