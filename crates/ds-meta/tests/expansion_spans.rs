//! The expansion's written-span contract: every synthesized member fn,
//! receiver, target, and trait reference carries a span inside the
//! attributed declaration's own byte range, outside the spans its
//! written uses occupy, and distinct from every sibling node's (the
//! reason one `Mint` per attributed item exists). The contract holds for
//! the nodes below the member fn declaration too: `show` answers its
//! construction spelling as one string expression over match arms, and
//! every arm, pattern, and string part mints like the rest.
//! `written_use_spans` is the set `ds-lsp`'s rename reads to tell a
//! written occurrence from a minted one, so a drift here silently edits
//! synthesized source.

use ds_diag::{Files, Span};
use ds_meta::{derive::written_use_spans, expand_derives};
use ds_parse::{Ast, Expr, FieldDecl, Item, ItemKind, Pattern, StrPart, StructMember, parse};

/// One declaration per family, every family at least once: the trait
/// families cover the struct, enum, and tag shapes, and the driver pair
/// synthesizes the codec walkers beside them.
const SOURCE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "#[derive(show, ord, hash, clone, default)] struct p { x: int, y: int }\n",
    "#[derive(show, ord, hash, clone)] enum tone { low, high }\n",
    "#[derive(show, ord, hash, clone)] tag spot\n",
    "#[derive(to_json, from_json)] struct q { z: int }\n",
);

/// The family each synthesized impl answers: the trait it implements, or
/// the inherent member's name for the receiverless families.
const FAMILIES: &[&str] = &[
    "show",
    "ord",
    "hash",
    "clone",
    "default",
    "to_json",
    "from_json",
];

/// The expanded tree of [`SOURCE`].
fn expanded() -> Ast {
    let mut files = Files::new();
    let id = files.add_source("m.ds", SOURCE);
    let ast = parse(&files, id).unwrap_or_else(|diags| panic!("parses: {diags:?}"));
    let (mut trees, diags) = expand_derives(std::slice::from_ref(&ast));
    assert!(diags.is_empty(), "the source derives cleanly: {diags:?}");
    trees.remove(0).as_ref().clone()
}

/// Every item of the tree in source order.
fn items(ast: &Ast) -> Vec<&Item> {
    ast.blocks
        .iter()
        .flat_map(|block| block.items.iter())
        .collect()
}

/// One synthesized impl's member fn declaration.
fn member_fn(impl_item: &Item) -> &ds_parse::FnDecl {
    let ItemKind::Impl(decl) = &impl_item.kind else {
        panic!("a synthesized item is an impl");
    };
    let [member] = decl.fns.as_slice() else {
        panic!(
            "one member fn per synthesized impl, found {}",
            decl.fns.len()
        );
    };
    member
}

/// The family one synthesized impl answers.
fn family(impl_item: &Item) -> String {
    let ItemKind::Impl(decl) = &impl_item.kind else {
        panic!("a synthesized item is an impl");
    };
    decl.trait_ref
        .as_ref()
        .map_or_else(|| member_fn(impl_item).name.name.clone(), |t| t.path.text())
}

/// The written declaration one synthesized impl belongs to: the impl's
/// span is its attribute's, which sits inside the declaration's own.
fn declaration<'a>(items: &[&'a Item], impl_item: &Item) -> &'a Item {
    items
        .iter()
        .copied()
        .find(|item| {
            !item.synthesized
                && item.span.file == impl_item.span.file
                && item.span.start <= impl_item.span.start
                && impl_item.span.end <= item.span.end
        })
        .unwrap_or_else(|| panic!("no declaration owns the impl at {:?}", impl_item.span))
}

/// One synthesized expression's span-carrying nodes: each match arm, its
/// pattern, and every string part, recursed through the arm bodies.
fn expression_spans(expr: &Expr, out: &mut Vec<(&'static str, Span)>) {
    match expr {
        Expr::Str { parts, .. } => {
            for part in parts {
                match part {
                    StrPart::Text { span, .. } => out.push(("text part", *span)),
                    StrPart::Ident { span, .. } => out.push(("string hole", *span)),
                    // A hole's part span is the expression's own.
                    StrPart::Expr { expr, .. } => expression_spans(expr, out),
                }
            }
        },
        Expr::Match { arms, .. } => {
            for arm in arms {
                out.push(("arm", arm.span));
                pattern_spans(&arm.pat, out);
                expression_spans(&arm.body, out);
            }
        },
        _ => {},
    }
}

/// One pattern's span and its payload sub-patterns': a path pattern
/// shares its span with the path it names, so the name use never joins
/// the walk twice.
fn pattern_spans(pat: &Pattern, out: &mut Vec<(&'static str, Span)>) {
    match pat {
        Pattern::Wildcard(span)
        | Pattern::Binding { span, .. }
        | Pattern::Literal { span, .. }
        | Pattern::Str { span, .. }
        | Pattern::RawStr { span, .. }
        | Pattern::Path { span, .. }
        | Pattern::Call { span, .. }
        | Pattern::Struct { span, .. }
        | Pattern::Tuple { span, .. }
        | Pattern::Or { span, .. } => out.push(("pattern", *span)),
    }
    match pat {
        Pattern::Call { args, .. }
        | Pattern::Tuple { pats: args, .. }
        | Pattern::Or { pats: args, .. } => {
            for arg in args {
                pattern_spans(arg, out);
            }
        },
        Pattern::Struct { fields, .. } => {
            for (_, field) in fields {
                if let Some(field) = field {
                    pattern_spans(field, out);
                }
            }
        },
        Pattern::Wildcard(_)
        | Pattern::Binding { .. }
        | Pattern::Literal { .. }
        | Pattern::Str { .. }
        | Pattern::RawStr { .. }
        | Pattern::Path { .. } => {},
    }
}

/// One synthesized impl's span-carrying nodes: the member fn
/// declaration, the target, the trait reference, the receiver where the
/// family spells one, and — for `show` — every arm, pattern, and string
/// part of the member's body.
fn synthesized_spans(impl_item: &Item) -> Vec<(&'static str, Span)> {
    let ItemKind::Impl(decl) = &impl_item.kind else {
        panic!("a synthesized item is an impl");
    };
    let member = member_fn(impl_item);
    let mut out = vec![("member fn", member.span), ("target", decl.target.span())];
    if let Some(trait_ref) = &decl.trait_ref {
        out.push(("trait reference", trait_ref.span));
    }
    if let [receiver, ..] = member.params.as_slice()
        && receiver.name.name == "self"
    {
        out.push(("receiver", receiver.span));
    }
    if family(impl_item) == "show" {
        let body = member
            .body
            .as_ref()
            .unwrap_or_else(|| panic!("the synthesized member spells a body"));
        for stmt in &body.stmts {
            if let ds_parse::StmtKind::Expr(expr) = &stmt.kind {
                expression_spans(expr, &mut out);
            }
        }
    }
    out
}

/// The families the source derives: every one expands, so the walk below
/// covers the whole derive vocabulary rather than a surviving subset.
#[test]
fn every_family_expands() {
    let tree = expanded();
    let families: Vec<String> = items(&tree)
        .iter()
        .filter(|item| item.synthesized)
        .map(|item| family(item))
        .collect();
    for expected in FAMILIES {
        assert!(
            families.iter().any(|family| family == expected),
            "`{expected}` expands; the tree answers {families:?}"
        );
    }
}

/// The written set the walk reads back covers the declaration's own
/// written uses: an empty or truncated set would pass every assertion
/// below without exposing an occurrence.
#[test]
fn written_use_spans_cover_the_declaration() {
    let tree = expanded();
    let decl = items(&tree)
        .into_iter()
        .find(|item| matches!(&item.kind, ItemKind::Struct(d) if d.name.name == "p"))
        .unwrap_or_else(|| panic!("`p` answers"));
    let ItemKind::Struct(written) = &decl.kind else {
        panic!("`p` is a struct");
    };
    let spans = written_use_spans(decl);
    assert!(spans.contains(&written.name.span), "the declared name");
    for field in &written.members {
        let StructMember::Field(FieldDecl { name, ty, .. }) = field else {
            continue;
        };
        assert!(spans.contains(&name.span), "`{}`'s name", name.name);
        assert!(spans.contains(&ty.span()), "`{}`'s type", name.name);
    }
}

/// Every synthesized node of one declaration's expansion sits inside the
/// declaration's bytes, avoids its written uses, and is distinct from
/// every sibling family's: a span-keyed table would otherwise keep only
/// one family's record.
#[test]
fn every_synthesized_node_mints_a_distinct_span() {
    let tree = expanded();
    let items = items(&tree);
    let impls: Vec<&Item> = items
        .iter()
        .copied()
        .filter(|item| item.synthesized && matches!(item.kind, ItemKind::Impl(_)))
        .collect();
    assert!(
        impls.len() >= FAMILIES.len(),
        "the families all expand, found {} impls",
        impls.len()
    );
    let mut seen: Vec<Span> = Vec::new();
    for impl_item in &impls {
        let decl = declaration(&items, impl_item);
        let written = written_use_spans(decl);
        let range = decl.span;
        // The impl's span is its attribute's: the anchor the expansion
        // places and the allocator skips, so no minted node repeats it.
        let anchor = impl_item.span;
        for (node, span) in synthesized_spans(impl_item) {
            assert_eq!(span.file, range.file, "`{node}` stays in the file");
            assert!(
                range.start <= span.start && span.end <= range.end,
                "`{node}` at {span:?} sits inside the declaration's {range:?}"
            );
            assert!(
                !written.contains(&span),
                "`{node}` at {span:?} collides with a written use"
            );
            assert!(
                !seen.contains(&span),
                "`{node}` at {span:?} repeats a sibling node's span"
            );
            if node != "receiver" {
                assert_ne!(span, anchor, "`{node}` repeats its impl's attribute anchor");
            }
            seen.push(span);
        }
    }
}

/// `show`'s receiver is the one synthesized node keeping a written span:
/// it carries its attribute's, the same anchor the synthesized impl
/// item does, so the allocator's skip list owns it rather than a mint.
#[test]
fn the_show_receiver_keeps_its_attributes_span() {
    let tree = expanded();
    let items = items(&tree);
    let show_impls: Vec<&Item> = items
        .iter()
        .copied()
        .filter(|item| item.synthesized && family(item) == "show")
        .collect();
    assert!(!show_impls.is_empty(), "`show` expands");
    for impl_item in show_impls {
        let receiver = member_fn(impl_item)
            .params
            .first()
            .unwrap_or_else(|| panic!("`show` spells a receiver"));
        assert_eq!(receiver.name.name, "self");
        assert_eq!(
            receiver.span, impl_item.span,
            "the receiver keeps the attribute's span"
        );
    }
}

/// The part dispatch's presenting span: the synthesized `.show()` call
/// over a non-printable part carries the part's written extent's first
/// byte, so a missing-impl diagnostic over it names the field's own
/// source instead of a minted slice of the attribute. The span stays
/// outside the written uses and joins the mint's skip list, so no other
/// node — this family's or a sibling family's — allocates it again.
#[test]
fn the_part_dispatch_presents_at_the_parts_own_extent() {
    let mut files = Files::new();
    let id = files.add_source(
        "m.ds",
        "tag string\n#[derive(show)] struct rec { s: string }\n",
    );
    let ast = parse(&files, id).unwrap_or_else(|diags| panic!("parses: {diags:?}"));
    let (mut trees, diags) = expand_derives(std::slice::from_ref(&ast));
    assert!(diags.is_empty(), "the source derives cleanly: {diags:?}");
    let tree = trees.remove(0).as_ref().clone();
    let impl_item = items(&tree)
        .into_iter()
        .find(|item| item.synthesized && family(item) == "show")
        .unwrap_or_else(|| panic!("`show` expands"));
    let body = member_fn(impl_item)
        .body
        .as_ref()
        .unwrap_or_else(|| panic!("the synthesized member spells a body"));
    let mut part_calls: Vec<Span> = Vec::new();
    for stmt in &body.stmts {
        if let ds_parse::StmtKind::Expr(Expr::Str { parts, .. }) = &stmt.kind {
            for part in parts {
                if let StrPart::Expr { expr, .. } = part
                    && let Expr::Call { span, .. } = expr.as_ref()
                {
                    part_calls.push(*span);
                }
            }
        }
    }
    let [call_span] = part_calls.as_slice() else {
        panic!("one part dispatch in the body, found {}", part_calls.len());
    };
    let decl = items(&tree)
        .into_iter()
        .find(|item| matches!(&item.kind, ItemKind::Struct(d) if d.name.name == "rec"))
        .unwrap_or_else(|| panic!("`rec` answers"));
    let ItemKind::Struct(written) = &decl.kind else {
        panic!("`rec` is a struct");
    };
    let field = written
        .members
        .iter()
        .find_map(|m| match m {
            StructMember::Field(f) => Some(f),
            StructMember::Deinit { .. } => None,
        })
        .unwrap_or_else(|| panic!("`rec` spells a field"));
    // the one-character name's own span is a written use the scan may
    // not claim, so the presenting byte lands on the field's separator
    assert!(
        field.span.start <= call_span.start && call_span.end <= field.span.end,
        "the dispatch sits inside the field's own bytes"
    );
    assert_ne!(
        *call_span, field.name.span,
        "the written use stays unclaimed"
    );
    assert!(
        !written_use_spans(decl).contains(call_span),
        "the dispatch is no written use"
    );
}
