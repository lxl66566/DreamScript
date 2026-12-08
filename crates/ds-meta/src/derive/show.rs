//! `show` answers the construction spelling of the data. A struct's
//! fields and an enum's case payloads render in declaration order —
//! the same walk `ord` documents — and every part renders through a
//! `show` dispatch whose synthesized call carries the part's own
//! written span, so a part without an impl fails at its field or case
//! payload, never at the attribute.

use super::{mint::*, *};

/// Synthesizes `impl show for <decl> { fn show(self) -> string { ... } }`.
/// Refuses (returning `None`, diagnostic pushed) when the item is not a
/// data declaration, a payloaded case rides a generic head, or a part
/// refuses structural derivation.
pub(super) fn show_impl(
    item: &Item,
    attr: &Attribute,
    mint: &mut Mint<'_>,
    linear: &[String],
    diags: &mut Vec<Diagnostic>,
) -> Option<Item> {
    if let Some(case) = payloaded_case_of_generic(item) {
        diags.push(payloaded_refused(case, "show"));
        return None;
    }
    match &item.kind {
        ItemKind::Struct(decl) => {
            let fields: Vec<&FieldDecl> = decl
                .members
                .iter()
                .filter_map(|m| match m {
                    StructMember::Field(f) => Some(f),
                    StructMember::Deinit { .. } => None,
                })
                .collect();
            for field in &fields {
                check_part(
                    &field.ty,
                    field.span,
                    "show",
                    &field.name.name,
                    "field",
                    linear,
                    diags,
                )?;
            }
            let body = struct_body(&decl.name.name, &fields, mint);
            Some(show_impl_item(attr, &decl.name, &decl.generics, body, mint))
        },
        ItemKind::Enum(decl) => {
            for case in &decl.cases {
                let parts = payload_parts(&case.payload, &case.name.name);
                for (part_name, part, span) in parts {
                    check_part(
                        part,
                        span,
                        "show",
                        &part_name,
                        "enum case payload",
                        linear,
                        diags,
                    )?;
                }
            }
            let body = enum_body(decl, mint);
            Some(show_impl_item(attr, &decl.name, &decl.generics, body, mint))
        },
        ItemKind::Tag(decl) => {
            let body = name_body(&decl.name.name, mint);
            Some(show_impl_item(attr, &decl.name, &[], body, mint))
        },
        _ => {
            diags.push(non_data_refused(attr));
            None
        },
    }
}

/// `show`'s member: the receiver, no other parameter, `string` back.
fn show_member(span: Span, mint: &mut Mint<'_>) -> Member {
    Member {
        trait_name: Some("show"),
        trait_args: Vec::new(),
        fn_name: "show".to_owned(),
        params: vec![self_param(span)],
        ret: name_type(mint, "string"),
    }
}

/// The `show` impl over one already-checked body.
fn show_impl_item(
    attr: &Attribute,
    name: &Ident,
    generics: &[TypeParam],
    body: Expr,
    mint: &mut Mint<'_>,
) -> Item {
    let stmts = vec![expr_stmt(body)];
    impl_item(
        attr,
        name,
        generics,
        show_member(attr.span, mint),
        stmts,
        mint,
    )
}

/// The member body of a struct derive: `"{ x: ${self.x}, y: ${self.y} }"`
/// over the printable parts, a `.show()` dispatch over the rest, the
/// fields rendering in declaration order. Every
/// part mints its own span: the separators spell structure, and the
/// written field spans stay the declaration's uses.
fn struct_body(name: &str, fields: &[&FieldDecl], mint: &mut Mint<'_>) -> Expr {
    if fields.is_empty() {
        return name_body(name, mint);
    }
    let mut parts = vec![text(mint.span(), &format!("{name} {{ "))];
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            parts.push(text(mint.span(), ", "));
        }
        parts.push(text(mint.span(), &format!("{}: ", field.name.name)));
        parts.push(field_hole(field, mint));
    }
    parts.push(text(mint.span(), " }"));
    str_expr(mint.span(), parts)
}

/// The member body of an enum derive: one arm per case printing the
/// construction spelling of its payload, the cases walking in
/// declaration order and a payload's parts in their own order.
fn enum_body(decl: &EnumDecl, mint: &mut Mint<'_>) -> Expr {
    if decl.cases.is_empty() {
        return name_body(&decl.name.name, mint);
    }
    let scrutinee = self_expr(mint);
    let arms = decl
        .cases
        .iter()
        .map(|case| arm(case, mint))
        .collect::<Vec<_>>();
    Expr::Match {
        span: mint.span(),
        scrutinee: Box::new(scrutinee),
        arms,
    }
}

/// One match arm: `circle(r0) => "circle(${r0})"`, `dot => "dot"`, or
/// `rect { w, h } => "rect { w: ${w}, h: ${h} }"`. Every node mints its
/// own span: the case path and each binder are name uses resolution
/// records, and the arm, its pattern, and the string parts spell
/// structure of their own, so the written case and field spans stay the
/// declaration's uses.
fn arm(case: &EnumCase, mint: &mut Mint<'_>) -> MatchArm {
    let pat_span = mint.span();
    let path = Path {
        span: pat_span,
        segments: vec![Ident {
            span: pat_span,
            name: case.name.name.clone(),
        }],
    };
    let mut parts = vec![text(mint.span(), &case.name.name)];
    let pat = match &case.payload {
        EnumPayload::None => Pattern::Path {
            span: pat_span,
            path,
        },
        EnumPayload::Tuple(items) => {
            parts.push(text(mint.span(), "("));
            let mut args = Vec::new();
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    parts.push(text(mint.span(), ", "));
                }
                let binder = Ident {
                    span: mint.span(),
                    name: format!("p{index}"),
                };
                args.push(Pattern::Binding {
                    span: binder.span,
                    name: binder.clone(),
                });
                let present = presenting_span(item.span(), case.span, mint);
                parts.push(binder_hole(&binder, item, mint, present));
            }
            parts.push(text(mint.span(), ")"));
            Pattern::Call {
                span: mint.span(),
                path,
                args,
            }
        },
        EnumPayload::Struct(fields) => {
            parts.push(text(mint.span(), " { "));
            let mut pat_fields = Vec::new();
            for (index, field) in fields.iter().enumerate() {
                if index > 0 {
                    parts.push(text(mint.span(), ", "));
                }
                parts.push(text(mint.span(), &format!("{}: ", field.name.name)));
                pat_fields.push((field.name.clone(), None));
                let present = presenting_span(field.span, case.span, mint);
                parts.push(binder_hole(&field.name, &field.ty, mint, present));
            }
            parts.push(text(mint.span(), " }"));
            Pattern::Struct {
                span: mint.span(),
                path,
                fields: pat_fields,
            }
        },
    };
    MatchArm {
        span: mint.span(),
        pat,
        ann: None,
        guard: None,
        body: str_expr(mint.span(), parts),
    }
}

/// The body of a derive whose declaration has no parts: the bare name.
fn name_body(name: &str, mint: &mut Mint<'_>) -> Expr {
    str_expr(mint.span(), vec![text(mint.span(), name)])
}

/// One interpolation hole over a part whose value expression is already
/// assembled (a field read in a struct body, a bound binder in an enum
/// arm): a printable primitive converts through the string context
/// itself (the int, float, bool, and char words, the float's own face
/// already literal-preserving); every other type dispatches through
/// `show` — the string's quoted face included — so a part without an
/// impl fails at its own span (`present`, a byte inside the part's
/// written extent). Every name the hole carries
/// gets its own minted span, because resolution records name uses by
/// span.
fn part_hole(part: Expr, ty: &Type, mint: &mut Mint<'_>, present: Span) -> StrPart {
    let expr = if printable(ty) {
        part
    } else {
        Expr::Call {
            span: present,
            callee: Box::new(Expr::Field {
                span: mint.span(),
                recv: Box::new(part),
                name: Ident {
                    span: mint.span(),
                    name: "show".to_owned(),
                },
            }),
            args: Vec::new(),
            trailing: None,
            selection: None,
        }
    };
    StrPart::Expr {
        span: expr.span(),
        expr: Box::new(expr),
    }
}

/// The struct-body hole: the part is a field of the receiver, the
/// dispatch presenting inside the field node's own bytes.
fn field_hole(field: &FieldDecl, mint: &mut Mint<'_>) -> StrPart {
    let part = Expr::Field {
        span: mint.span(),
        recv: Box::new(self_expr(mint)),
        name: Ident {
            span: mint.span(),
            name: field.name.name.clone(),
        },
    };
    let present = presenting_span(field.span, field.span, mint);
    part_hole(part, &field.ty, mint, present)
}

/// The enum-arm hole: the part is the arm's bound binder, one minted
/// span shared by the path expression and its identifier, the dispatch
/// presenting at `present`.
fn binder_hole(binder: &Ident, ty: &Type, mint: &mut Mint<'_>, present: Span) -> StrPart {
    let part = path_expr(&binder.name, mint.span());
    part_hole(part, ty, mint, present)
}

/// Whether the written type is one of the interpolation primitives.
fn printable(ty: &Type) -> bool {
    match ty {
        Type::Path { path, .. } => {
            matches!(path.segments.as_slice(), [only] if PRINTABLE.contains(&only.name.as_str()))
        },
        _ => false,
    }
}
