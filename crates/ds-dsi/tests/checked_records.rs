//! The checked-records bundle: one generic body's span-keyed checked
//! records behind the bundle's own version byte, every type as its
//! atom-name set and every definition, method, trait, and instance by
//! name. The producer encodes the records its lowering reads, and a
//! consumer decodes them onto its own universe — so the pins here are a
//! byte-identical round trip and a decode that hands back the same facts
//! the producer's walk recorded.

use ds_check::{Analyzed, type_of::InstanceBody};
use ds_diag::{Files, Span};
use ds_dsi::{body_records, decode_records, encode_body_records, encode_records};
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

/// One generic member body and one free generic body, both holding a
/// per-instance loop: the expansion writes rows for both, keyed by each
/// body's own identity.
const MEMBER_SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "struct field { name: string, type: type, tag: string }\n",
    "extern fn fields (t: type) -> list[field]\n",
    "\n",
    "struct pt { v: int }\n",
    "\n",
    "trait counts {\n",
    "  fn count(self) -> int\n",
    "}\n",
    "\n",
    "impl counts for pt {\n",
    "  fn count(self) -> int {\n",
    "    1\n",
    "  }\n",
    "}\n",
    "\n",
    "struct box2[t] { item: t }\n",
    "\n",
    "impl [t: counts] counts for box2[t] {\n",
    "  fn count(self) -> int {\n",
    "    var total = 0\n",
    "    for comptime f in fields(t) {\n",
    "      total += 1\n",
    "    }\n",
    "    total\n",
    "  }\n",
    "}\n",
    "\n",
    "fn wrap[u](x: u) -> int {\n",
    "  var total = 0\n",
    "  for comptime f in fields(u) {\n",
    "    total += 1\n",
    "  }\n",
    "  total\n",
    "}\n",
    "\n",
    "fn main() -> int {\n",
    "  const b: box2[pt] = box2 { item: pt { v: 1 } }\n",
    "  b.count() + wrap(pt { v: 1 })\n",
    "}\n",
);

/// The analyzed member probe, the free generic body's span, and the
/// member body's own span.
fn member_probe() -> (Analyzed, Span, Span) {
    let mut files = Files::new();
    let id = files.add_source("records_member_probe.ds", MEMBER_SOURCE);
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
    let mut free = None;
    let mut member = None;
    for block in &ast.blocks {
        for item in &block.items {
            match &item.kind {
                ItemKind::Local(local) => {
                    let Pattern::Binding { name, .. } = &local.pat else {
                        continue;
                    };
                    if name.name == "wrap" {
                        free = Some(local.init.span());
                    }
                },
                ItemKind::Impl(imp) => {
                    for f in &imp.fns {
                        if f.name.name == "count"
                            && let Some(body) = &f.body
                        {
                            member = Some(body.span);
                        }
                    }
                },
                _ => {},
            }
        }
    }
    (
        analyzed,
        free.expect("the probe declares `wrap`"),
        member.expect("the probe declares the member body"),
    )
}

/// The probe whose own `limit` a linked member exports too: the pair two
/// declarations cannot share, which the link tier mints beside one.
const LINKED_COLLISION: &str = concat!(
    "tag int\n",
    "\n",
    "import @lib (limit)\n",
    "\n",
    "fn limit (x: int) -> int {\n",
    "  x\n",
    "}\n",
    "\n",
    "fn wrap[t] (x: t) -> int {\n",
    "  limit(1)\n",
    "}\n",
    "\n",
    "fn main () -> int {\n",
    "  wrap(2)\n",
    "}\n",
);

/// The collision probe's analyzed compile: the linked member's surface
/// over a source that declares the same callable itself.
fn linked_collision() -> (Analyzed, Span) {
    use ds_check::{ForeignEntry, ForeignKind, ImportGraph, ImportSurface, MemberSurface, Vis};

    let mut files = Files::new();
    let id = files.add_source("records_collision_probe.ds", LINKED_COLLISION);
    let ast = parse(&files, id).expect("the probe parses");
    let at = Span::new(id, 1, 1);
    let surface = MemberSurface {
        templates: Vec::new(),
        tags: Vec::new(),
        impls: Vec::new(),
        inherent: Vec::new(),
        entries: vec![ForeignEntry {
            name: "limit".to_owned(),
            vis: Vis::Pub,
            kind: ForeignKind::Fn,
            generic: false,
            defaulted: false,
            decl_span: at,
            sig: None,
            row: ds_check::EffectRow::default(),
            caps: 0,
            value: None,
            ty: None,
            link: 0,
            origin: None,
            via: None,
            func: Some(0),
            std: false,
        }],
    };
    let mut imports = ImportGraph::new();
    for item in ast.blocks.iter().flat_map(|block| block.items.iter()) {
        if let ItemKind::Import(import) = &item.kind {
            imports.add(import.span, ImportSurface::Linked(surface.clone()));
        }
    }
    let (package, resolutions, resolve_diags) = ds_check::resolve_package_linked(&[&ast], &imports);
    assert!(
        resolve_diags.is_empty(),
        "the checker sees no redeclaration in the pair: {resolve_diags:?}"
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
            if name.name == "wrap" {
                span = Some(local.init.span());
            }
        }
    }
    let analyzed = ds_check::type_of::analyze_resolved(
        &files,
        vec![std::sync::Arc::new(ast)].into(),
        package.into(),
        resolutions.into(),
        Vec::new(),
        std::sync::Arc::default(),
    );
    assert!(
        analyzed.checked.diags.is_empty(),
        "the probe checks clean: {:?}",
        analyzed.checked.diags
    );
    (analyzed, span.expect("the probe declares `wrap`"))
}

/// A local declaration and a linked member's row of one name both answer
/// the value tier, and the redeclaration refusal never sees the pair: the
/// link tier mints its row outside the namespace. A bundle naming that
/// name therefore refuses instead of picking a side, which is what the
/// namespace's own lookup cannot report.
#[test]
fn a_link_minted_row_beside_a_declaration_refuses_the_bundle() {
    let (analyzed, span) = linked_collision();
    let rows: Vec<ds_check::DefKind> = analyzed
        .package
        .defs()
        .filter(|def| def.name == "limit")
        .map(|def| def.kind)
        .collect();
    assert_eq!(
        rows.len(),
        2,
        "the declaration and the link tier's row both stand: {rows:?}"
    );
    let bytes = encode_records(&analyzed, span);
    let mut universe = analyzed.decls.universe.clone();
    let error = decode_records(
        &bytes,
        &mut universe,
        &analyzed.package,
        &analyzed.decls.instances,
        None,
    )
    .expect_err("two value rows answer the name");
    assert_eq!(
        error,
        ds_dsi::RecordsError::Ambiguous {
            kind: "definition",
            name: "limit".to_owned(),
        },
        "the refusal names the ambiguous definition"
    );
}

/// The checked-records bundle filters every table to the encoded body's
/// own span, so a free body's bytes carry no member-scope row: a member
/// body's rows sit inside its impl item, outside every free body. The
/// encoder asserts the same invariant, so the filter alone keeps a
/// member row out of a bundle.
#[test]
fn a_free_bodys_records_carry_no_member_scope_rows() {
    let (analyzed, free_body, member_body) = member_probe();
    let member_rows = analyzed
        .checked
        .comptime_instance_records
        .iter()
        .filter(|((body, _, _, at), _)| {
            matches!(body, InstanceBody::Member { .. })
                && at.file == member_body.file
                && at.start >= member_body.start
                && at.end <= member_body.end
        })
        .count();
    assert!(
        member_rows > 0,
        "the member expansion lands its per-copy rows under the member key"
    );
    let records = body_records(&analyzed, free_body);
    assert!(
        !records.comptime_instance_records.is_empty(),
        "the free body's own expansion rows ride its bundle"
    );
    assert!(
        records
            .comptime_instance_records
            .keys()
            .all(|(body, ..)| matches!(body, InstanceBody::Fn(_))),
        "no member-scope row enters a free body's bundle"
    );
}
