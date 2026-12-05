//! The for-over-string arm and the additive byte facts at the checker:
//! a string iterable binds one `char` per code point, the walk composes
//! with `c.utf8_len()` and `s.byte_len()`, and a non-iterable operand
//! keeps the collection-shape diagnostic without the retired "walk its
//! `char_at` positions" clause.

use ds_check::type_check;
use ds_diag::{Files, human};
use ds_parse::parse;

/// Type-checks `source` beside the merged ambient, rendering every
/// diagnostic as one `CODE message` line.
fn check(source: &str) -> Vec<String> {
    let mut files = Files::new();
    let amb = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE);
    let src = files.add_source("probe.ds", source);
    let asts = [
        parse(&files, amb).expect("the ambient parses"),
        parse(&files, src).expect("the probe parses"),
    ];
    type_check(&files, &asts)
        .diags
        .iter()
        .map(|diag| human(diag, &files))
        .collect()
}

#[test]
fn a_string_iterable_binds_one_char_per_code_point() {
    let diags = check(
        "fn walk(s: string) -> int {\n\x20 var width: int = 0\n\x20 for c in s {\n\x20   width += \
         c.utf8_len()\n\x20 }\n\x20 width\n}\nfn main() -> () {\n\x20 const text = \
         \"aé世😀\"\n\x20 println(\"${walk(text)} ${text.byte_len()} ${text.starts_with(\"aé\")} \
         ${text.ends_with(\"😀\")}\")\n}\n",
    );
    assert!(diags.is_empty(), "the walk checks clean: {diags:?}");
}

#[test]
fn a_non_iterable_keeps_the_collection_diagnostic_without_the_char_at_clause() {
    let diags = check("fn main() -> () {\n  for c in 3 {\n  }\n}\n");
    let message = diags.join("\n");
    assert!(
        message.contains("not iterable"),
        "the refusal fires: {diags:?}"
    );
    assert!(
        !message.contains("char_at"),
        "the retired walk hint is gone: {diags:?}"
    );
    assert!(
        message.contains("strings iterate"),
        "the diagnostic names the string arm: {diags:?}"
    );
}
