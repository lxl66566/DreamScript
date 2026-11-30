//! The checked-records bundle: one generic body's span-keyed checked
//! records behind the bundle's own version byte, every type as its
//! atom-name set and every definition, method, trait, and instance by
//! name. The producer encodes the records its lowering reads, and a
//! consumer decodes them onto its own universe — so the pins here are a
//! byte-identical round trip and a decode that hands back the same facts
//! the producer's walk recorded.

use ds_check::Analyzed;
use ds_diag::{Files, Span};
use ds_dsi::{decode_records, encode_body_records, encode_records};
use ds_parse::{Expr, ItemKind, Pattern, parse};

/// One generic body with a trait dispatch, a local binder, and the
/// expression types between them — the tables a replay reads.
const SOURCE: &str = concat!(
    "tag int\n",
    "\n",
    "trait shows {\n",
    "  fn show(self) -> int\n",
    "}\n",
    "\n",
    "impl shows for int {\n",
    "  fn show(self) -> int {\n",
    "    self\n",
    "  }\n",
    "}\n",
    "\n",
    "fn render[t: shows] (x: t) -> int {\n",
    "  const n = (1).show() + x.show()\n",
    "  n\n",
    "}\n",
    "\n",
    "fn main () -> int {\n",
    "  7\n",
    "}\n",
);

/// The probe's finished analyze, its files, and the declared generic
/// body's own span: the slice of the records the bundle carries.
fn probe() -> (Files, Analyzed, Span) {
    let mut files = Files::new();
    let id = files.add_source("records_probe.ds", SOURCE);
    let ast = parse(&files, id).expect("the probe parses");
    let analyzed = ds_check::analyze(&files, std::slice::from_ref(&ast));
    assert!(
        analyzed.checked.diags.is_empty(),
        "the probe checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| ds_diag::human(diag, &files))
            .collect::<String>()
    );
    let mut span = None;
    for block in &ast.blocks {
        for item in &block.items {
            let ItemKind::Local(local) = &item.kind else {
                continue;
            };
            let Pattern::Binding { name, .. } = &local.pat else {
                continue;
            };
            if name.name == "render" {
                let Expr::Lambda { .. } = &local.init else {
                    panic!("a fn declaration lowers from a lambda");
                };
                span = Some(local.init.span());
            }
        }
    }
    let span = span.expect("the probe declares `render`");
    (files, analyzed, span)
}

#[test]
fn one_bodys_records_decode_back_to_the_bundle_bytes() {
    let (_files, analyzed, span) = probe();
    let bytes = encode_records(&analyzed, span);
    assert_eq!(bytes.first(), Some(&ds_dsi::RECORDS_VERSION));
    let mut universe = analyzed.decls.universe.clone();
    let decoded = decode_records(
        &bytes,
        &mut universe,
        &analyzed.package,
        &analyzed.decls.instances,
        None,
    )
    .expect("the bundle decodes onto the universe that minted it");
    // The body's own records ride the bundle: the trait dispatch, the
    // binder, and the expression types inside the body.
    assert_eq!(decoded.trait_calls.len(), 1, "the show dispatch rides");
    assert!(
        decoded.binders.len() >= 2,
        "the parameter and the local binder ride"
    );
    assert!(!decoded.expr_types.is_empty(), "the expression types ride");
    // The second pin: the decoded records re-encode byte-identically, so
    // the encoder's row order is a function of the content alone and a
    // consumer's re-encode agrees with the producer's bytes.
    let again = encode_body_records(
        &decoded,
        &universe,
        &analyzed.package,
        &analyzed.decls.instances,
    );
    assert_eq!(again, bytes, "encode/decode/encode is a fixpoint");
}

#[test]
fn the_decoded_facts_are_the_producers_own() {
    let (_files, analyzed, span) = probe();
    let bytes = encode_records(&analyzed, span);
    let mut universe = analyzed.decls.universe.clone();
    let decoded = decode_records(
        &bytes,
        &mut universe,
        &analyzed.package,
        &analyzed.decls.instances,
        None,
    )
    .expect("the bundle decodes onto the universe that minted it");
    // The handles resolve to the same interned sets as the producer's:
    // the name mapping is lossless over one package's own universe.
    for (at, val) in &analyzed.checked.expr_types {
        if !(at.file == span.file && at.start >= span.start && at.end <= span.end) {
            continue;
        }
        let decoded = decoded.expr_types.get(at).expect("every body type rides");
        assert_eq!(decoded.ty, val.ty, "the solved type resolves at {at:?}");
        assert_eq!(decoded.diverges, val.diverges);
        assert_eq!(decoded.poisoned, val.poisoned);
    }
    for (at, call) in &analyzed.checked.trait_calls {
        let decoded = decoded.trait_calls.get(at).expect("the dispatch rides");
        assert_eq!(decoded.method, call.method);
        assert_eq!(decoded.instance, call.instance);
        assert_eq!(decoded.recv, call.recv);
    }
}

#[test]
fn a_name_the_consumer_cannot_resolve_refuses_loud() {
    let (_files, analyzed, span) = probe();
    let bytes = encode_records(&analyzed, span);
    // A fresh universe knows only the two predeclared atoms, so every
    // record naming a declared atom must refuse instead of landing on a
    // wrong word.
    let mut foreign = ds_check::Universe::new();
    let outcome = decode_records(
        &bytes,
        &mut foreign,
        &analyzed.package,
        &analyzed.decls.instances,
        None,
    );
    let error = outcome.expect_err("a foreign universe cannot resolve the names");
    assert!(
        matches!(error, ds_dsi::RecordsError::Unresolved { .. }),
        "the refusal names the missing seam: {error}"
    );
}

#[test]
fn a_body_with_no_records_still_carries_its_version_byte() {
    let (_files, analyzed, _span) = probe();
    // The empty span of a body that recorded nothing: the bundle is then
    // the version byte plus an empty payload, which still decodes.
    let empty = Span::new(ds_diag::FileId::new(0), 0, 0);
    let bytes = encode_records(&analyzed, empty);
    let mut universe = analyzed.decls.universe.clone();
    let decoded = decode_records(
        &bytes,
        &mut universe,
        &analyzed.package,
        &analyzed.decls.instances,
        None,
    )
    .expect("an empty bundle decodes");
    assert_eq!(decoded.expr_types.len(), 0);
    assert_eq!(
        encode_body_records(
            &decoded,
            &universe,
            &analyzed.package,
            &analyzed.decls.instances
        ),
        bytes
    );
}
