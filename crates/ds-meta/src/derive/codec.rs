//! The codec-face derive pair: `to_<driver>`/`from_<driver>` synthesize
//! the per-target walker bodies in ds source over the driver face's own
//! `enc_*`/`dec_*` members and the type-keyed recursion — the walk the
//! value-tier codec face (`encodes[d]`/`decodes[d]`, the serialization
//! face's own traits) generalizes. The face's identity carries the trait
//! application's arguments, so two drivers' face impls over one scalar
//! head declare beside each other and a bound variable's member dispatch
//! types through the bound's application. The walkers spell the driver
//! face's own `enc_*`/`dec_*` members — the construction vocabulary
//! every driver's declared obligation carries, so the synthesized bodies
//! depend on no row set — and the derived target's delegating
//! `encodes[<driver>]`/`decodes[<driver>]` impls hand call sites the
//! value-tier spellings. A hand-implemented
//! target spells the face impls where the derived shape is wrong; the
//! `to_<driver>`/`from_<driver>` call spellings stay the inherent
//! members' own. The driver argument is data, never an engine: the
//! document type's obligation (a declared type carrying `default()` and
//! the face impls) discharges at the check through the driver's own
//! declaration, and the failure side stays the shared taxonomy's
//! `parse_err` for every driver.

use super::{mint::*, *};

/// Synthesizes the encode family: the receiverless inherent member
/// `fn to_<driver>(v: Self) -> <driver>` whose body fills one object
/// map with one member per field through the codec face (the struct
/// walk), or the discriminator walk (the enum body — the unit cases
/// answering their name spellings through the face's string row, the
/// sole payloaded case its bare shape, several payloaded cases
/// one-member objects keyed by their own names), plus the concrete
/// target's delegating `encodes[<driver>]` and `decodes[<driver>]`
/// impls. A zero-case enum
/// hosts the inherent member over its name-solved head with the
/// vacuous body and mints no codec pair (the instance can never be
/// selected). Refuses: a payloaded case over a generic head, a
/// non-data declaration, a function-typed or `~Copyable` part, a part
/// mentioning the declaration's own type variable, a part whose shape
/// spells no write. A field whose type spells no codec impl fails at
/// the synthesized call with the standard missing-instance
/// diagnostic.
pub(super) fn driver_encode(
    item: &Item,
    attr: &Attribute,
    mint: &mut Mint<'_>,
    linear: &[String],
    driver: &str,
    diags: &mut Vec<Diagnostic>,
) -> Vec<Item> {
    let family = format!("to_{driver}");
    if let Some(case) = payloaded_case_of_generic(item) {
        diags.push(payloaded_refused(case, &family));
        return Vec::new();
    }
    let (name, generics, body): (&Ident, &[TypeParam], Vec<Stmt>) = match &item.kind {
        ItemKind::Struct(decl) => {
            let fields: Vec<&FieldDecl> = struct_fields(&decl.members);
            let params: Vec<String> = decl.generics.iter().map(|p| p.name.name.clone()).collect();
            if !checked_fields(&fields, &params, &family, driver, linear, diags) {
                return Vec::new();
            }
            let mut fresh = 0;
            let seed = doc_seed_local(mint, driver);
            let map = fresh_binder(&mut fresh, "m");
            let empty = map_empty(mint, driver);
            let mut stmts = vec![seed, local(mint, &map, empty, true)];
            let sources = fields
                .iter()
                .map(|field| (*field, field_read("v", &field.name, mint)))
                .collect::<Vec<_>>();
            let Some(rows) = member_rows(&sources, &map, mint, &mut fresh, driver, diags) else {
                return Vec::new();
            };
            stmts.extend(rows);
            let map_read = path_expr(&map, mint.span());
            let seed_read = path_expr(SEED, mint.span());
            stmts.push(expr_stmt(member_call(
                seed_read,
                "enc_object",
                vec![map_read],
                mint,
            )));
            (&decl.name, &decl.generics, stmts)
        },
        ItemKind::Enum(decl) => {
            // A zero-case enum hosts the encode member over the
            // name-solved head: the receiver cannot exist, so the body
            // is vacuous and answers the driver's empty document.
            if decl.cases.is_empty() {
                let body = vec![expr_stmt(doc_seed(mint, driver))];
                return vec![impl_item(
                    attr,
                    &decl.name,
                    &decl.generics,
                    encode_member(mint, driver),
                    body,
                    mint,
                )];
            }
            let mut fresh = 0;
            let Some(walk) = enum_encode_body(decl, mint, &mut fresh, driver, diags) else {
                return Vec::new();
            };
            let body = vec![doc_seed_local(mint, driver), expr_stmt(walk)];
            (&decl.name, &decl.generics, body)
        },
        ItemKind::Tag(decl) => {
            diags.push(part_refused(
                attr.span,
                &family,
                "declaration",
                &decl.name.name,
                &format!("a tag declares no members, so no {driver} shape answers it"),
            ));
            return Vec::new();
        },
        _ => {
            diags.push(non_data_refused(attr));
            return Vec::new();
        },
    };
    let recv = target_receiver(mint, &name.name, generics);
    let value = self_expr(mint);
    let minted = mint.span();
    // the delegation calls the expansion's own member, so the dispatch
    // always resolves and keeps the minted span
    let delegate = type_keyed_encode(mint, &recv, value, driver, minted);
    vec![
        impl_item(
            attr,
            name,
            generics,
            encode_member(mint, driver),
            body,
            mint,
        ),
        impl_item(
            attr,
            name,
            generics,
            encode_delegation(mint, driver),
            vec![expr_stmt(delegate)],
            mint,
        ),
    ]
}

/// Synthesizes the decode family: the receiverless inherent member
/// `fn from_<driver>(v: <driver>) -> Self | parse_err` whose body
/// guards the object shape, reads one member per field (a required
/// member none-testing into `parse_err`, an optional member reading
/// absence as `none`), routes every value through the codec face, and
/// answers the construction — plus the concrete target's delegating
/// `decodes[<driver>]` impl (the face's target seed the delegation
/// ignores, the walker constructing). The enum body probes the driver
/// reads: the unit cases matching the string read against their own
/// names, the sole payloaded case from its payload's bare shape, and
/// several payloaded cases each from the member its own name keys, any
/// other shape answering `parse_err` at the probe chain's tail. A
/// zero-case enum hosts the inherent member with the unconditional
/// `parse_err` body and mints no codec pair. Refuses: a generic enum
/// (the body constructs a case), a non-data declaration, a
/// function-typed or `~Copyable` part, a part mentioning the
/// declaration's own type variable, a part whose shape spells no read.
pub(super) fn driver_decode(
    item: &Item,
    attr: &Attribute,
    mint: &mut Mint<'_>,
    linear: &[String],
    driver: &str,
    diags: &mut Vec<Diagnostic>,
) -> Vec<Item> {
    let family = format!("from_{driver}");
    if matches!(&item.kind, ItemKind::Enum(decl) if !decl.generics.is_empty()) {
        diags.push(generic_refused(attr.span, &family));
        return Vec::new();
    }
    let (name, generics, body): (&Ident, &[TypeParam], Vec<Stmt>) = match &item.kind {
        ItemKind::Struct(decl) => {
            let fields: Vec<&FieldDecl> = struct_fields(&decl.members);
            let params: Vec<String> = decl.generics.iter().map(|p| p.name.name.clone()).collect();
            if !checked_fields(&fields, &params, &family, driver, linear, diags) {
                return Vec::new();
            }
            // the shared failure value: one construction feeds every
            // none-test's early return (the per-site spelling would
            // mint a fresh payload span per field, past the frame slot
            // cap on wide targets); the seed beside it feeds every
            // element default the same way
            let fail = fresh_binder(&mut 0, "f");
            let mut stmts = vec![
                fail_local(mint, &fail),
                doc_seed_local(mint, driver),
                guard_stmt(mint),
            ];
            let Some((rows, literal)) =
                field_rows(&fields, "v", mint, &mut 0, driver, &fail, diags)
            else {
                return Vec::new();
            };
            stmts.extend(rows);
            stmts.push(expr_stmt(Expr::Struct {
                span: mint.span(),
                path: minted_path(&decl.name.name, mint),
                fields: literal,
            }));
            (&decl.name, &decl.generics, stmts)
        },
        ItemKind::Enum(decl) => {
            // A zero-case enum hosts the decode member over the
            // name-solved head: no member case can match, so the body
            // answers `parse_err` unconditionally and never binds the
            // shared fail seed.
            if decl.cases.is_empty() {
                let body = vec![expr_stmt(parse_err_expr(mint))];
                return vec![impl_item(
                    attr,
                    &decl.name,
                    &decl.generics,
                    decode_member(mint, driver),
                    body,
                    mint,
                )];
            }
            let fail = fresh_binder(&mut 0, "f");
            let Some(walk) = enum_decode_body(decl, mint, driver, &fail, diags) else {
                return Vec::new();
            };
            let body = vec![
                fail_local(mint, &fail),
                doc_seed_local(mint, driver),
                expr_stmt(walk),
            ];
            (&decl.name, &decl.generics, body)
        },
        ItemKind::Tag(decl) => {
            diags.push(part_refused(
                attr.span,
                &family,
                "declaration",
                &decl.name.name,
                &format!("a tag declares no members, so no {driver} shape names it"),
            ));
            return Vec::new();
        },
        _ => {
            diags.push(non_data_refused(attr));
            return Vec::new();
        },
    };
    let recv = target_receiver(mint, &name.name, generics);
    let minted = mint.span();
    // the delegation calls the expansion's own member, so the dispatch
    // always resolves and keeps the minted span
    let delegate = type_keyed_decode(mint, &recv, "doc", driver, minted);
    vec![
        impl_item(
            attr,
            name,
            generics,
            decode_member(mint, driver),
            body,
            mint,
        ),
        impl_item(
            attr,
            name,
            generics,
            decode_delegation(mint, driver),
            vec![expr_stmt(delegate)],
            mint,
        ),
    ]
}

/// The struct's field members, the deinit hook skipped.
fn struct_fields(members: &[StructMember]) -> Vec<&FieldDecl> {
    members
        .iter()
        .filter_map(|m| match m {
            StructMember::Field(f) => Some(f),
            StructMember::Deinit { .. } => None,
        })
        .collect()
}

/// The parts' shared attribute-level refusals: a function-typed or
/// `~Copyable` part, and a part mentioning the declaration's own type
/// variable — the inherent walkers' rows spell no dispatch over a
/// variable (the inherent impl carries no `encodes[<driver>]` bound),
/// so the families refuse the part at the attribute naming it.
fn checked_fields(
    fields: &[&FieldDecl],
    params: &[String],
    family: &str,
    driver: &str,
    linear: &[String],
    diags: &mut Vec<Diagnostic>,
) -> bool {
    for field in fields {
        if check_part(
            &field.ty,
            field.span,
            family,
            &field.name.name,
            "field",
            linear,
            diags,
        )
        .is_none()
        {
            return false;
        }
        if mentions_param(&field.ty, params) {
            diags.push(part_refused(
                field.span,
                family,
                "field",
                &field.name.name,
                &format!(
                    "a type variable carries no {driver} member (the members are type-keyed, \
                     never bound)"
                ),
            ));
            return false;
        }
    }
    true
}

/// The encode member: receiverless in the type's own impl (the
/// `default` shape), one borrowed `Self` parameter, the driver's
/// document back.
fn encode_member(mint: &mut Mint<'_>, driver: &str) -> Member {
    Member {
        trait_name: None,
        trait_args: Vec::new(),
        fn_name: format!("to_{driver}"),
        params: vec![borrowed_param(mint, "v", "Self")],
        ret: name_type(mint, driver),
    }
}

/// The decode member: receiverless in the type's own impl (the
/// `default` shape), one document parameter, the target-or-`parse_err`
/// union back.
fn decode_member(mint: &mut Mint<'_>, driver: &str) -> Member {
    let span = mint.span();
    Member {
        trait_name: None,
        trait_args: Vec::new(),
        fn_name: format!("from_{driver}"),
        params: vec![borrowed_param(mint, "v", driver)],
        ret: Type::Union {
            span,
            left: Box::new(name_type(mint, "Self")),
            right: Box::new(name_type(mint, "parse_err")),
        },
    }
}

/// One borrowed parameter at minted spans.
fn borrowed_param(mint: &mut Mint<'_>, name: &str, ty: &str) -> Param {
    Param {
        span: mint.span(),
        mode: ParamMode::Borrow,
        name: Ident {
            span: mint.span(),
            name: name.to_owned(),
        },
        ty: Some(name_type(mint, ty)),
        default: None,
    }
}

/// The target-tier encode delegation: the value-tier face's row over the
/// derived type, its body the inherent walker — `impl encodes[<driver>]
/// for T { fn encode(self, doc) -> <driver> { T.to_<driver>(self) } }`
/// — so a call site dispatches `.encode(<seed>)` without hand-writing
/// the row.
fn encode_delegation(mint: &mut Mint<'_>, driver: &str) -> Member {
    Member {
        trait_name: Some("encodes"),
        trait_args: vec![driver.to_owned()],
        fn_name: "encode".to_owned(),
        params: vec![self_param(mint.span()), borrowed_param(mint, "doc", driver)],
        ret: name_type(mint, driver),
    }
}

/// The target-tier decode delegation: the face's target seed the body
/// ignores (the inherent walker constructs), the answer the decode
/// union.
fn decode_delegation(mint: &mut Mint<'_>, driver: &str) -> Member {
    let span = mint.span();
    Member {
        trait_name: Some("decodes"),
        trait_args: vec![driver.to_owned()],
        fn_name: "decode".to_owned(),
        params: vec![self_param(mint.span()), borrowed_param(mint, "doc", driver)],
        ret: Type::Union {
            span,
            left: Box::new(name_type(mint, "Self")),
            right: Box::new(name_type(mint, "parse_err")),
        },
    }
}

/// The delegation's target receiver: the declaration's bare name, or
/// its written application when it is generic — the fn-type carrier the
/// constructor brackets cannot spell for an arbitrary arity.
fn target_receiver(mint: &mut Mint<'_>, name: &str, generics: &[TypeParam]) -> Expr {
    if generics.is_empty() {
        return path_expr(name, mint.span());
    }
    let path = minted_path(name, mint);
    let ty = Type::Path {
        span: path.span,
        path,
        args: generics
            .iter()
            .map(|p| name_type(mint, &p.name.name))
            .collect(),
        delim: Delim::Bracket,
    };
    Expr::FnType {
        span: mint.span(),
        ty: Box::new(minted_type(&ty, mint)),
    }
}

/// The empty object map the member rows fill: `map[string, <driver>]()`,
/// the collection face's empty construction.
fn map_empty(mint: &mut Mint<'_>, driver: &str) -> Expr {
    let apply_span = mint.span();
    let head = Ident {
        span: mint.span(),
        name: "map".to_owned(),
    };
    let key = path_expr("string", mint.span());
    let value = path_expr(driver, mint.span());
    let callee = Expr::MapApply {
        span: apply_span,
        head,
        key: Box::new(key),
        value: Box::new(value),
    };
    Expr::Call {
        span: mint.span(),
        callee: Box::new(callee),
        args: Vec::new(),
        trailing: None,
        selection: None,
    }
}

/// One member's `set`-member statement, presenting at `present` (the
/// part's own written byte): a missing `set` member on the driver's
/// document names the field or case the row fills.
fn member_set(present: Span, mint: &mut Mint<'_>, map: &str, key: Expr, value: Expr) -> Stmt {
    let map_read = path_expr(map, mint.span());
    expr_stmt(member_call_at(
        map_read,
        "set",
        present,
        vec![key, value],
        mint,
    ))
}

/// The object walk's member rows: per field the one `set` row through
/// the face — a required field's row directly, an optional field's
/// inside the presence narrow, absence leaving the member out (the
/// decode mirror: the absent member reads back as `none`). The source
/// expression is the field read (a struct target) or the arm's bound
/// binder (an enum payload field).
fn member_rows(
    fields: &[(&FieldDecl, Expr)],
    map: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<Vec<Stmt>> {
    let mut stmts = Vec::with_capacity(fields.len());
    for &(field, ref source) in fields {
        let key = key_literal(mint, &field.name.name);
        if let Type::Optional { inner, .. } = paren_free(&field.ty) {
            let binder = fresh_binder(fresh, "o");
            let inner_name = fresh_binder(fresh, "n");
            let narrowed = path_expr(&inner_name, mint.span());
            let (rows, value) = encode_part(
                inner,
                narrowed,
                mint,
                fresh,
                field.span,
                &field.name.name,
                "field",
                driver,
                diags,
            )?;
            let mut set = rows;
            let present = presenting_span(field.span, field.span, mint);
            set.push(member_set(present, mint, map, key, value));
            stmts.push(local(mint, &binder, source.clone(), false));
            stmts.push(presence_narrow(mint, &binder, &inner_name, set));
        } else {
            let (rows, value) = encode_part(
                &field.ty,
                source.clone(),
                mint,
                fresh,
                field.span,
                &field.name.name,
                "field",
                driver,
                diags,
            )?;
            stmts.extend(rows);
            let present = presenting_span(field.span, field.span, mint);
            stmts.push(member_set(present, mint, map, key, value));
        }
    }
    Some(stmts)
}

/// One part's encode keyed by its written type: a scalar writes its
/// driver-face construction over the walk's seed
/// (`<seed>.enc_<scalar>(<value>)`), a bare-name or application type
/// dispatches its own `to_<driver>` member (a type carrying none failing
/// at the synthesized call with the standard missing-member diagnostic);
/// a `list[t]` part walks one element per
/// position into a fresh accumulator, a `t?` element narrowing at its
/// push, absence skipping the element (the decode mirror). Every other
/// shape refuses at the attribute; an optional reaching here directly
/// (a nested optional its consumer sites do not narrow) keeps the
/// refusal, since the narrow wraps the consumer's own statement and
/// this walk cannot spell it twice.
#[allow(clippy::too_many_arguments)]
fn encode_part(
    ty: &Type,
    source: Expr,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    span: Span,
    part: &str,
    what: &str,
    driver: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<(Vec<Stmt>, Expr)> {
    let ty = paren_free(ty);
    match ty {
        Type::Optional { .. } => {
            diags.push(part_refused(
                span,
                &format!("to_{driver}"),
                what,
                part,
                "a nested optional the consumer sites do not narrow spells no second presence \
                 narrow at this walk",
            ));
            None
        },
        Type::Path { path, args, .. } => {
            let [only] = path.segments.as_slice() else {
                diags.push(part_refused(
                    span,
                    &format!("to_{driver}"),
                    what,
                    part,
                    "a multi-segment path spells no write",
                ));
                return None;
            };
            if only.name == "list"
                && let [element] = args.as_slice()
            {
                return list_write(
                    element, source, mint, fresh, span, part, what, driver, diags,
                );
            }
            if args.is_empty() {
                // The driver face's constructions: every scalar and
                // width writes through one `enc_*` member over the
                // walk's seed — the vocabulary a driver's declared
                // obligation carries, so the walk needs no row set of
                // its own; every other bare name — a nested target —
                // encodes through its own `to_<driver>` member.
                if SCALARS.contains(&only.name.as_str()) {
                    let seed = path_expr(SEED, mint.span());
                    let enc = scalar_writer(&only.name);
                    return Some((Vec::new(), member_call(seed, enc, vec![source], mint)));
                }
                let recv = path_expr(&only.name, mint.span());
                let present = presenting_span(span, span, mint);
                return Some((
                    Vec::new(),
                    type_keyed_encode(mint, &recv, source, driver, present),
                ));
            }
            // Every other application encodes through the applied
            // type's own member over the fn-type carrier (the
            // `default` family's applied-receiver precedent).
            let recv = Expr::FnType {
                span: mint.span(),
                ty: Box::new(minted_type(ty, mint)),
            };
            let present = presenting_span(span, span, mint);
            Some((
                Vec::new(),
                type_keyed_encode(mint, &recv, source, driver, present),
            ))
        },
        _ => {
            diags.push(part_refused(
                span,
                &format!("to_{driver}"),
                what,
                part,
                &format!("this shape spells no {driver} write"),
            ));
            None
        },
    }
}

/// One type-keyed encode call: `<recv>.to_<driver>(source)`. The
/// member name carries `present` (a byte inside the part's own written
/// extent, claimed through the mint's skip list) — the type-keyed
/// member refusal labels that identifier, so a nested target carrying
/// no member names the part's written source.
fn type_keyed_encode(
    mint: &mut Mint<'_>,
    recv: &Expr,
    source: Expr,
    driver: &str,
    present: Span,
) -> Expr {
    let callee = Expr::Field {
        span: mint.span(),
        recv: Box::new(recv.clone()),
        name: Ident {
            span: present,
            name: format!("to_{driver}"),
        },
    };
    Expr::Call {
        span: mint.span(),
        callee: Box::new(callee),
        args: vec![CallArg {
            span: mint.span(),
            name: None,
            value: source,
        }],
        trailing: None,
        selection: None,
    }
}

/// The array walk over a `list[t]` part: one document element per
/// position into a fresh accumulator, the element write keyed by the
/// element's own type through the face (an element shape spelling no
/// write refusing at the attribute). A `t?` element narrows at the
/// push — the presence narrow over the for-bound element, absence
/// skipping the element (the decode mirror: the element never reads
/// back).
#[allow(clippy::too_many_arguments)]
fn list_write(
    element: &Type,
    source: Expr,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    span: Span,
    part: &str,
    what: &str,
    driver: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<(Vec<Stmt>, Expr)> {
    let out = fresh_binder(fresh, "w");
    let at = fresh_binder(fresh, "e");
    let empty = Expr::Call {
        span: mint.span(),
        callee: Box::new(Expr::Index {
            span: mint.span(),
            recv: Box::new(path_expr("list", mint.span())),
            index: Box::new(path_expr(driver, mint.span())),
        }),
        args: Vec::new(),
        trailing: None,
        selection: None,
    };
    let body = if let Type::Optional { inner, .. } = paren_free(element) {
        let inner_name = fresh_binder(fresh, "n");
        let narrowed = path_expr(&inner_name, mint.span());
        let (rows, value) = encode_part(
            inner, narrowed, mint, fresh, span, part, what, driver, diags,
        )?;
        let mut arm = rows;
        let out_read = path_expr(&out, mint.span());
        arm.push(expr_stmt(member_call_at(
            out_read,
            "push",
            presenting_span(span, span, mint),
            vec![value],
            mint,
        )));
        vec![presence_narrow(mint, &at, &inner_name, arm)]
    } else {
        let (rows, value) = encode_part(
            element,
            path_expr(&at, mint.span()),
            mint,
            fresh,
            span,
            part,
            what,
            driver,
            diags,
        )?;
        let mut body = rows;
        let out_read = path_expr(&out, mint.span());
        body.push(expr_stmt(member_call_at(
            out_read,
            "push",
            presenting_span(span, span, mint),
            vec![value],
            mint,
        )));
        body
    };
    let pat_span = mint.span();
    let walk = Expr::For {
        span: mint.span(),
        pat: Pattern::Binding {
            span: pat_span,
            name: Ident {
                span: pat_span,
                name: at,
            },
        },
        iter: Box::new(source),
        body: Box::new(Expr::Block(BlockExpr {
            span: mint.span(),
            stmts: body,
            trailing_trivia: Vec::new(),
        })),
        comptime: false,
    };
    let stmts = vec![local(mint, &out, empty, true), expr_stmt(walk)];
    let out_read = path_expr(&out, mint.span());
    let seed = path_expr(SEED, mint.span());
    Some((stmts, member_call(seed, "enc_array", vec![out_read], mint)))
}

/// The enum walk: the receiver's case names the arm — the unit cases
/// answering their name spellings through the face's string row, the
/// sole payloaded case its bare payload shape (a struct payload's
/// members as one object, a tuple payload's positions as one array),
/// and several payloaded cases one-member objects keyed by their own
/// names.
fn enum_encode_body(
    decl: &EnumDecl,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<Expr> {
    debug_assert!(!decl.cases.is_empty(), "the empty enum hosts its own body");
    // Several payloaded cases wrap; the sole
    // payloaded case answers its bare shape.
    let wrap = decl
        .cases
        .iter()
        .filter(|case| !matches!(case.payload, EnumPayload::None))
        .count()
        >= 2;
    let arms = decl
        .cases
        .iter()
        .map(|case| {
            let (pat, binders) = case_pattern(case, "p", mint);
            let body = match &case.payload {
                EnumPayload::None => {
                    let name = key_literal(mint, &case.name.name);
                    let seed = path_expr(SEED, mint.span());
                    member_call(seed, "enc_string", vec![name], mint)
                },
                EnumPayload::Struct(fields) => {
                    let map = fresh_binder(fresh, "m");
                    let sources = fields
                        .iter()
                        .zip(binders.iter())
                        .map(|(field, binder)| (field, binder_use(binder, mint)))
                        .collect::<Vec<_>>();
                    let rows = member_rows(&sources, &map, mint, fresh, driver, diags)?;
                    let empty = map_empty(mint, driver);
                    let mut stmts = vec![local(mint, &map, empty, true)];
                    stmts.extend(rows);
                    let map_read = path_expr(&map, mint.span());
                    let seed = path_expr(SEED, mint.span());
                    let value = member_call(seed, "enc_object", vec![map_read], mint);
                    let (mut stmts, value) = if wrap {
                        wrapped_case(
                            mint,
                            fresh,
                            case.span,
                            &case.name.name,
                            stmts,
                            value,
                            driver,
                        )
                    } else {
                        (stmts, value)
                    };
                    stmts.push(expr_stmt(value));
                    Expr::Block(BlockExpr {
                        span: mint.span(),
                        stmts,
                        trailing_trivia: Vec::new(),
                    })
                },
                EnumPayload::Tuple(items) => {
                    let out = fresh_binder(fresh, "w");
                    let empty = Expr::Call {
                        span: mint.span(),
                        callee: Box::new(Expr::Index {
                            span: mint.span(),
                            recv: Box::new(path_expr("list", mint.span())),
                            index: Box::new(path_expr(driver, mint.span())),
                        }),
                        args: Vec::new(),
                        trailing: None,
                        selection: None,
                    };
                    let mut stmts = vec![local(mint, &out, empty, true)];
                    for (index, item) in items.iter().enumerate() {
                        // a `t?` tuple-payload item narrows at its push —
                        // the presence narrow over the payload binder,
                        // absence skipping the position (the decode
                        // mirror: the element never reads back)
                        let position = if let Type::Optional { inner, .. } = paren_free(item) {
                            let inner_name = fresh_binder(fresh, "n");
                            let narrowed = path_expr(&inner_name, mint.span());
                            let (rows, value) = encode_part(
                                inner,
                                narrowed,
                                mint,
                                fresh,
                                case.span,
                                &case.name.name,
                                "enum case",
                                driver,
                                diags,
                            )?;
                            let mut arm = rows;
                            let out_read = path_expr(&out, mint.span());
                            arm.push(expr_stmt(member_call_at(
                                out_read,
                                "push",
                                presenting_span(case.span, case.span, mint),
                                vec![value],
                                mint,
                            )));
                            vec![presence_narrow(
                                mint,
                                &binders[index].name,
                                &inner_name,
                                arm,
                            )]
                        } else {
                            let (rows, value) = encode_part(
                                item,
                                binder_use(&binders[index], mint),
                                mint,
                                fresh,
                                case.span,
                                &case.name.name,
                                "enum case",
                                driver,
                                diags,
                            )?;
                            let mut set = rows;
                            let out_read = path_expr(&out, mint.span());
                            set.push(expr_stmt(member_call_at(
                                out_read,
                                "push",
                                presenting_span(case.span, case.span, mint),
                                vec![value],
                                mint,
                            )));
                            set
                        };
                        stmts.extend(position);
                    }
                    let out_read = path_expr(&out, mint.span());
                    let seed = path_expr(SEED, mint.span());
                    let value = member_call(seed, "enc_array", vec![out_read], mint);
                    let (mut stmts, value) = if wrap {
                        wrapped_case(
                            mint,
                            fresh,
                            case.span,
                            &case.name.name,
                            stmts,
                            value,
                            driver,
                        )
                    } else {
                        (stmts, value)
                    };
                    stmts.push(expr_stmt(value));
                    Expr::Block(BlockExpr {
                        span: mint.span(),
                        stmts,
                        trailing_trivia: Vec::new(),
                    })
                },
            };
            Some(MatchArm {
                span: case.span,
                pat,
                ann: None,
                guard: None,
                body,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Expr::Match {
        span: mint.span(),
        scrutinee: Box::new(path_expr("v", mint.span())),
        arms,
    })
}

/// The discriminator's encode half: the case's bare payload value set
/// as the one member its own name keys, the wrap answered as the
/// object carrying that member.
#[allow(clippy::too_many_arguments)]
fn wrapped_case(
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    case: Span,
    case_name: &str,
    rows: Vec<Stmt>,
    value: Expr,
    driver: &str,
) -> (Vec<Stmt>, Expr) {
    let map = fresh_binder(fresh, "m");
    let key = key_literal(mint, case_name);
    let mut stmts = Vec::with_capacity(rows.len() + 2);
    let empty = map_empty(mint, driver);
    stmts.push(local(mint, &map, empty, true));
    stmts.extend(rows);
    stmts.push(member_set(case, mint, &map, key, value));
    let map_read = path_expr(&map, mint.span());
    let seed = path_expr(SEED, mint.span());
    (stmts, member_call(seed, "enc_object", vec![map_read], mint))
}

/// One minted construction row: the field's name and its initializer.
type FieldRow = (Ident, Option<Expr>);

/// The per-field member reads (the staging statements) and the
/// construction's field literal: one `dec_member` read per field over
/// `source` (the struct's `v`, the enum's narrowed `v`), a required
/// member none-testing into `parse_err` while an optional member leaves
/// absence to its value route, then the value route keyed by the
/// field's type. A field whose type spells no read refuses at the
/// attribute, naming the field.
#[allow(clippy::too_many_arguments)]
fn field_rows(
    fields: &[&FieldDecl],
    source: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<(Vec<Stmt>, Vec<FieldRow>)> {
    let mut stmts = Vec::with_capacity(fields.len() * 2);
    let mut literal = Vec::with_capacity(fields.len());
    for field in fields {
        let member = fresh_binder(fresh, "m");
        let source_read = path_expr(source, mint.span());
        let key = key_literal(mint, &field.name.name);
        let present = presenting_span(field.span, field.span, mint);
        let read = member_call_at(source_read, "dec_member", present, vec![key], mint);
        stmts.push(local(mint, &member, read, false));
        if !matches!(field.ty, Type::Optional { .. }) {
            stmts.push(none_test(mint, &member, fail));
        }
        let value = route_read(
            &field.ty,
            &member,
            mint,
            fresh,
            field.span,
            &field.name.name,
            "field",
            driver,
            fail,
            diags,
        )?;
        stmts.extend(value.0);
        literal.push((
            Ident {
                span: mint.span(),
                name: field.name.name.clone(),
            },
            Some(value.1),
        ));
    }
    Some((stmts, literal))
}

/// The scalar widths the route choice keys on: a bare name outside the
/// set routes the type-keyed recursion.
const SCALARS: &[&str] = &[
    "int", "float", "bool", "string", "byte", "u32", "char", "bytes",
];

/// The scalar's driver-face construction name, `scalar_reader`
/// mirrored: both directions spell the one driver face.
fn scalar_writer(scalar: &str) -> &'static str {
    match scalar {
        "int" => "enc_int",
        "float" => "enc_float",
        "bool" => "enc_bool",
        "string" => "enc_string",
        "byte" => "enc_byte",
        "u32" => "enc_u32",
        "char" => "enc_char",
        "bytes" => "enc_bytes",
        _ => unreachable!("the SCALARS table names the writers"),
    }
}

/// The scalar's driver-face reader name.
fn scalar_reader(scalar: &str) -> &'static str {
    match scalar {
        "int" => "dec_int",
        "float" => "dec_float",
        "bool" => "dec_bool",
        "string" => "dec_string",
        "byte" => "dec_byte",
        "u32" => "dec_u32",
        "char" => "dec_char",
        "bytes" => "dec_bytes",
        _ => unreachable!("the SCALARS table names the readers"),
    }
}

/// The value route keyed by one written type over the document named
/// `source`: a scalar reads through its reader inline, a bare-name or
/// application type dispatches its own
/// `from_<driver>` member (the `is parse_err` narrow, since the `?`
/// kept-set assumes word payloads); a list reads the array then walks
/// one element per position into a fresh accumulator, a `t?` element
/// narrowing at its push (the presence narrow over the per-element
/// binder, absence contributing nothing — to_json's mirror); an
/// optional reads absence as `none` and presence through its inner
/// route — a list inner through the statement-position member row
/// (to_json's mirror, since the array walk's statements spell no
/// value-position else that carries them). Every other shape refuses
/// at the attribute.
#[allow(clippy::too_many_arguments)]
fn route_read(
    ty: &Type,
    source: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    span: Span,
    part: &str,
    what: &str,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<(Vec<Stmt>, Expr)> {
    match ty {
        Type::Paren { inner, .. } => route_read(
            inner, source, mint, fresh, span, part, what, driver, fail, diags,
        ),
        Type::Optional { inner, .. } => {
            if let Type::Path { path, args, .. } = paren_free(inner)
                && path.segments.len() == 1
                && path.segments[0].name == "list"
                && let [element] = args.as_slice()
            {
                return optional_list_row(
                    element, ty, source, mint, fresh, span, part, what, driver, fail, diags,
                );
            }
            let binder = fresh_binder(fresh, "o");
            let (els, staged_narrow) =
                optional_else(inner, source, mint, span, part, what, driver, diags)?;
            let source_read = path_expr(source, mint.span());
            let cond = Expr::Is {
                span: mint.span(),
                expr: Box::new(source_read),
                ty: Box::new(name_type(mint, "none")),
            };
            let absent = path_expr("none", mint.span());
            let then = block_of(mint, absent);
            let init = Expr::If {
                span: mint.span(),
                cond: Box::new(cond),
                then,
                else_: Some(Box::new(els)),
            };
            let mut stmts = vec![local(mint, &binder, init, false)];
            if staged_narrow {
                // The recursive call answers its own error union into
                // the if's union, so the wrong-shape narrow runs at
                // statement position over the bound optional.
                stmts.push(err_test(mint, &binder, fail));
            }
            Some((stmts, path_expr(&binder, mint.span())))
        },
        Type::Path { path, args, .. } => {
            let [only] = path.segments.as_slice() else {
                diags.push(part_refused(
                    span,
                    &format!("from_{driver}"),
                    what,
                    part,
                    "a multi-segment path spells no read",
                ));
                return None;
            };
            if args.is_empty() {
                if let Some(scalar) = SCALARS.iter().find(|s| **s == only.name.as_str()) {
                    let source_read = path_expr(source, mint.span());
                    let read = member_call(source_read, scalar_reader(scalar), Vec::new(), mint);
                    return Some((Vec::new(), Expr::Try {
                        span: mint.span(),
                        expr: Box::new(read),
                    }));
                }
                // The recursive composition: the field's own type
                // decodes through its own `from_<driver>` member, a type
                // carrying none failing at the synthesized call with
                // the standard missing-member diagnostic.
                let recv = path_expr(&only.name, mint.span());
                let present = presenting_span(span, span, mint);
                let call = type_keyed_decode(mint, &recv, source, driver, present);
                return Some(member_decode(mint, fresh, call, fail));
            }
            if only.name == "list"
                && let [element] = args.as_slice()
            {
                return list_read(
                    element, source, mint, fresh, span, part, what, driver, fail, diags,
                );
            }
            // Every other application decodes through the applied
            // type's own member over the fn-type carrier (the
            // `default` family's applied-receiver precedent).
            let recv = Expr::FnType {
                span: mint.span(),
                ty: Box::new(minted_type(ty, mint)),
            };
            let present = presenting_span(span, span, mint);
            let call = type_keyed_decode(mint, &recv, source, driver, present);
            Some(member_decode(mint, fresh, call, fail))
        },
        _ => {
            diags.push(part_refused(
                span,
                &format!("from_{driver}"),
                what,
                part,
                &format!("this shape spells no {driver} read"),
            ));
            None
        },
    }
}

/// The optional read's else half: a scalar inner answers its face row's
/// `?`, a member-typed inner answers the raw recursive call (its
/// wrong-shape narrow running at statement position after the if — a
/// `return` inside a value-position block is outside the lowering
/// seam); every other inner shape spells no read the else can carry
/// (a list inner never reaches here — the member row owns it).
#[allow(clippy::too_many_arguments)]
fn optional_else(
    inner: &Type,
    source: &str,
    mint: &mut Mint<'_>,
    span: Span,
    part: &str,
    what: &str,
    driver: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<(Expr, bool)> {
    let mut refused = |because: &str| {
        diags.push(part_refused(
            span,
            &format!("from_{driver}"),
            what,
            part,
            because,
        ));
    };
    let inner = match inner {
        Type::Paren { inner, .. } => inner.as_ref(),
        other => other,
    };
    let Type::Path { path, args, .. } = inner else {
        refused("an optional of this shape spells no read");
        return None;
    };
    let [only] = path.segments.as_slice() else {
        refused("a multi-segment path spells no read");
        return None;
    };
    if args.is_empty() {
        if let Some(scalar) = SCALARS.iter().find(|s| **s == only.name.as_str()) {
            let source_read = path_expr(source, mint.span());
            let read = member_call(source_read, scalar_reader(scalar), Vec::new(), mint);
            return Some((
                Expr::Try {
                    span: mint.span(),
                    expr: Box::new(read),
                },
                false,
            ));
        }
        let recv = path_expr(&only.name, mint.span());
        let present = presenting_span(span, span, mint);
        let call = type_keyed_decode(mint, &recv, source, driver, present);
        return Some((call, true));
    }
    let recv = Expr::FnType {
        span: mint.span(),
        ty: Box::new(minted_type(inner, mint)),
    };
    let present = presenting_span(span, span, mint);
    let call = type_keyed_decode(mint, &recv, source, driver, present);
    Some((call, true))
}

/// The optional list field's decode row, to_json's member row
/// mirrored: the field's value rides a mutable binder typed by the
/// field's own optional and initialized to `none`, and the presence
/// narrow's catchall arm runs the array walk and stores its
/// accumulator. The walk must run at statement position — a value
/// block whose tail reads the accumulator answers the var's slot, and
/// the block's scope end releases the reference before the join's
/// consumer claims it — so the rows run where to_json's member rows
/// run, and absence leaves the binder at `none`.
// Threads route_read's context plus the field's own type; the minting family shares this shape.
#[allow(clippy::too_many_arguments)]
fn optional_list_row(
    element: &Type,
    ty: &Type,
    source: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    span: Span,
    part: &str,
    what: &str,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<(Vec<Stmt>, Expr)> {
    let binder = fresh_binder(fresh, "o");
    let inner = fresh_binder(fresh, "j");
    let (rows, value) = list_read(
        element, &inner, mint, fresh, span, part, what, driver, fail, diags,
    )?;
    let mut arm = rows;
    arm.push(assign(mint, &binder, value));
    let narrow = presence_narrow(mint, source, &inner, arm);
    let ann = minted_type(ty, mint);
    let init = path_expr("none", mint.span());
    Some((
        vec![local_typed(mint, &binder, ann, init), narrow],
        path_expr(&binder, mint.span()),
    ))
}

/// One type-keyed decode call: `<recv>.from_<driver>(source)`. The
/// member name carries `present` (a byte inside the part's own written
/// extent, claimed through the mint's skip list) — the type-keyed
/// member refusal labels that identifier, so a nested target carrying
/// no member names the part's written source.
fn type_keyed_decode(
    mint: &mut Mint<'_>,
    recv: &Expr,
    source: &str,
    driver: &str,
    present: Span,
) -> Expr {
    let callee = Expr::Field {
        span: mint.span(),
        recv: Box::new(recv.clone()),
        name: Ident {
            span: present,
            name: format!("from_{driver}"),
        },
    };
    Expr::Call {
        span: mint.span(),
        callee: Box::new(callee),
        args: vec![CallArg {
            span: mint.span(),
            name: None,
            value: path_expr(source, mint.span()),
        }],
        trailing: None,
        selection: None,
    }
}

/// The array walk over a `list[t]` field: read the array, then one
/// element route per position into a fresh accumulator (an element
/// shape spelling no read refusing at the attribute). A `t?` element
/// narrows at its push — the presence narrow over the per-element
/// binder, presence reading and pushing, absence contributing nothing
/// to the list (to_json's mirror); the raw per-element read keeps its
/// own `none` side for the narrow to test (the tuple-payload item's
/// discipline).
#[allow(clippy::too_many_arguments)]
fn list_read(
    element: &Type,
    source: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    span: Span,
    part: &str,
    what: &str,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<(Vec<Stmt>, Expr)> {
    let array = fresh_binder(fresh, "a");
    let out = fresh_binder(fresh, "w");
    let index = fresh_binder(fresh, "i");
    let at = fresh_binder(fresh, "e");
    // The empty accumulator's element type rides the constructor
    // brackets, the ctor-arg vocabulary the language spells.
    let Ok(element_expr) = bracket_arg(element, mint) else {
        diags.push(part_refused(
            span,
            &format!("from_{driver}"),
            what,
            part,
            "the element type spells no constructor-bracket argument",
        ));
        return None;
    };
    let array_source = path_expr(source, mint.span());
    let array_read = member_call_at(
        array_source,
        "dec_array",
        presenting_span(span, span, mint),
        Vec::new(),
        mint,
    );
    let read_array = Expr::Try {
        span: mint.span(),
        expr: Box::new(array_read),
    };
    let empty = Expr::Call {
        span: mint.span(),
        callee: Box::new(Expr::Index {
            span: mint.span(),
            recv: Box::new(path_expr("list", mint.span())),
            index: Box::new(element_expr),
        }),
        args: Vec::new(),
        trailing: None,
        selection: None,
    };
    let array_read = path_expr(&array, mint.span());
    let index_read = path_expr(&index, mint.span());
    let get = member_call_at(
        array_read,
        "get",
        presenting_span(span, span, mint),
        vec![index_read],
        mint,
    );
    // An optional element keeps the raw read's own `none` side: the
    // narrow below tests absence off it, so the unwrap to the seed
    // must not run first (a required element unwraps, a missing
    // element answering the seed document whose read fails into
    // `parse_err`); the tuple-payload item reads the same shape.
    let elem = if matches!(paren_free(element), Type::Optional { .. }) {
        get
    } else {
        Expr::Call {
            span: mint.span(),
            callee: Box::new(Expr::Field {
                span: mint.span(),
                recv: Box::new(get),
                name: Ident {
                    span: mint.span(),
                    name: "unwrap_or".to_owned(),
                },
            }),
            args: vec![CallArg {
                span: mint.span(),
                name: None,
                value: path_expr(SEED, mint.span()),
            }],
            trailing: None,
            selection: None,
        }
    };
    let mut loop_body = vec![local(mint, &at, elem, false)];
    if let Type::Optional { inner, .. } = paren_free(element) {
        // A `t?` element narrows at its push: the presence narrow
        // over the element binder, presence reading through the
        // element's own route and pushing, absence contributing
        // nothing to the list (to_json's mirror); a present
        // wrong-shape element (a json null) answers `parse_err`
        // through its route like the tuple-payload item.
        let inner_name = fresh_binder(fresh, "n");
        let (rows, value) = route_read(
            inner,
            &inner_name,
            mint,
            fresh,
            span,
            part,
            what,
            driver,
            fail,
            diags,
        )?;
        let mut arm = rows;
        let out_read = path_expr(&out, mint.span());
        arm.push(expr_stmt(member_call_at(
            out_read,
            "push",
            presenting_span(span, span, mint),
            vec![value],
            mint,
        )));
        loop_body.push(presence_narrow(mint, &at, &inner_name, arm));
    } else {
        let (rows, value) = route_read(
            element, &at, mint, fresh, span, part, what, driver, fail, diags,
        )?;
        loop_body.extend(rows);
        let out_read = path_expr(&out, mint.span());
        loop_body.push(expr_stmt(member_call_at(
            out_read,
            "push",
            presenting_span(span, span, mint),
            vec![value],
            mint,
        )));
    }
    loop_body.push(assign_add(mint, &index));
    let index_cmp = path_expr(&index, mint.span());
    let array_len_arg = path_expr(&array, mint.span());
    let array_len = member_call_at(
        array_len_arg,
        "len",
        presenting_span(span, span, mint),
        vec![],
        mint,
    );
    let cond = Expr::Binary {
        span: mint.span(),
        op: BinaryOp::Lt,
        left: Box::new(index_cmp),
        right: Box::new(array_len),
    };
    let zero = int_answer(mint, "0");
    let stmts = vec![
        local(mint, &array, read_array, false),
        local(mint, &out, empty, true),
        local(mint, &index, zero, true),
        expr_stmt(Expr::While {
            span: mint.span(),
            cond: Box::new(cond),
            body: BlockExpr {
                span: mint.span(),
                stmts: loop_body,
                trailing_trivia: Vec::new(),
            },
        }),
    ];
    Some((stmts, path_expr(&out, mint.span())))
}

/// The enum walk: the value's shape names the arm — the unit cases read
/// from their own names (the face's string row), the sole payloaded
/// case from its payload's bare shape (a struct payload's members as an
/// object, a tuple payload's positions as an array), and several
/// payloaded cases each from the member its own name keys, any other
/// shape answering `parse_err`.
#[allow(clippy::too_many_arguments)]
fn enum_decode_body(
    decl: &EnumDecl,
    mint: &mut Mint<'_>,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<Expr> {
    debug_assert!(!decl.cases.is_empty(), "the empty enum hosts its own body");
    let payloaded: Vec<&EnumCase> = decl
        .cases
        .iter()
        .filter(|case| !matches!(case.payload, EnumPayload::None))
        .collect();
    let mut fresh = 0;
    match payloaded.as_slice() {
        [] => {
            let binder = fresh_binder(&mut fresh, "s");
            let chain = name_chain(decl, &binder, mint, fail)
                .expect("a non-empty enum with no payloaded case carries one");
            let tail = fail_block(mint, fail);
            Some(shape_probe(mint, "dec_string", &binder, chain, tail))
        },
        [only] => {
            let arm = Expr::Block(case_decode_arm(
                only, "v", mint, &mut fresh, driver, fail, diags,
            )?);
            // The sole payloaded case's bare shape names it: the object
            // read for a struct payload, the array read for a tuple
            // payload — a driver probe whose wrong shape falls to the
            // failure tail (the arm re-reads over `v`, so the probe's
            // binder serves the narrow alone).
            let read = match only.payload {
                EnumPayload::Struct(_) => "dec_object",
                EnumPayload::Tuple(_) => "dec_array",
                EnumPayload::None => unreachable!("the filter keeps payloaded cases alone"),
            };
            let binder = fresh_binder(&mut fresh, "g");
            let fail_tail = fail_block(mint, fail);
            let tail = shape_probe(mint, read, &binder, arm, fail_tail);
            let string_binder = fresh_binder(&mut fresh, "s");
            match name_chain(decl, &string_binder, mint, fail) {
                Some(chain) => Some(shape_probe(mint, "dec_string", &string_binder, chain, tail)),
                None => Some(tail),
            }
        },
        many => {
            let probe = payload_probe(many, mint, &mut fresh, driver, fail, diags)?;
            let binder = fresh_binder(&mut fresh, "s");
            match name_chain(decl, &binder, mint, fail) {
                Some(chain) => Some(shape_probe(mint, "dec_string", &binder, chain, probe)),
                None => Some(probe),
            }
        },
    }
}

/// The probe chain's failure tail: a block answering the shared fail
/// binder.
fn fail_block(mint: &mut Mint<'_>, fail: &str) -> Expr {
    Expr::Block(BlockExpr {
        span: mint.span(),
        stmts: vec![expr_stmt(path_expr(fail, mint.span()))],
        trailing_trivia: Vec::new(),
    })
}

/// One driver probe over the document `v`: the read bound, a
/// `parse_err` narrow falling to `rest`, the arm over the success. The
/// decode's shape dispatch — the driver face's own reads carry it, so
/// no json case name appears here.
fn shape_probe(mint: &mut Mint<'_>, read: &str, binder: &str, arm: Expr, rest: Expr) -> Expr {
    let doc = path_expr("v", mint.span());
    let read = member_call(doc, read, Vec::new(), mint);
    let cond = Expr::Is {
        span: mint.span(),
        expr: Box::new(path_expr(binder, mint.span())),
        ty: Box::new(name_type(mint, "parse_err")),
    };
    let probe = Expr::If {
        span: mint.span(),
        cond: Box::new(cond),
        then: BlockExpr {
            span: mint.span(),
            stmts: vec![expr_stmt(rest)],
            trailing_trivia: Vec::new(),
        },
        else_: Some(Box::new(arm)),
    };
    Expr::Block(BlockExpr {
        span: mint.span(),
        stmts: vec![local(mint, binder, read, false), expr_stmt(probe)],
        trailing_trivia: Vec::new(),
    })
}

/// One payloaded case's decode block over the document named `source`
/// (the whole document for a sole payloaded case, the member its own
/// name keys among several): a struct payload reads one member per
/// field and constructs through named arguments; a tuple payload reads
/// the array and one position per element, constructing through
/// positional arguments. The bare shape stays the same whatever names
/// the case — the wrap is the probe chain's, never the payload's.
#[allow(clippy::too_many_arguments)]
fn case_decode_arm(
    case: &EnumCase,
    source: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<BlockExpr> {
    // One minted span shared by the construction's callee path and its
    // identifier: resolution records the case's name use at the
    // identifier's span and the lowerer's case-ctor probe looks it up
    // by the expression's, which must coincide.
    let case_span = mint.span();
    let construction = |args: Vec<CallArg>| -> Expr {
        Expr::Call {
            span: case_span,
            callee: Box::new(Expr::Path {
                span: case_span,
                path: Path {
                    span: case_span,
                    segments: vec![Ident {
                        span: case_span,
                        name: case.name.name.clone(),
                    }],
                },
            }),
            args,
            trailing: None,
            selection: None,
        }
    };
    let mut stmts = Vec::new();
    let args: Vec<CallArg> = match &case.payload {
        EnumPayload::None => unreachable!("the callers hand a payloaded case alone"),
        EnumPayload::Struct(fields) => {
            let (rows, literal) = field_rows(
                &fields.iter().collect::<Vec<_>>(),
                source,
                mint,
                fresh,
                driver,
                fail,
                diags,
            )?;
            stmts.extend(rows);
            literal
                .into_iter()
                .map(|(name, value)| CallArg {
                    span: mint.span(),
                    name: Some(name),
                    value: value.expect("the literal always carries its value"),
                })
                .collect()
        },
        EnumPayload::Tuple(items) => {
            let array = fresh_binder(fresh, "a");
            let array_source = path_expr(source, mint.span());
            let present = presenting_span(case.span, case.span, mint);
            let array_call = member_call_at(array_source, "dec_array", present, Vec::new(), mint);
            let array_read = Expr::Try {
                span: mint.span(),
                expr: Box::new(array_call),
            };
            stmts.push(local(mint, &array, array_read, false));
            let mut values = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let at = fresh_binder(fresh, "e");
                let array_read = path_expr(&array, mint.span());
                let index_arg = int_answer(mint, &index.to_string());
                let get = member_call_at(
                    array_read,
                    "get",
                    presenting_span(item.span(), case.span, mint),
                    vec![index_arg],
                    mint,
                );
                // an optional item keeps its element read's own `none`
                // side: the optional test below reads absence off it,
                // so the unwrap to the seed must not run first (a
                // required item unwraps, a missing element answering
                // the seed document whose read fails into `parse_err`);
                // the field rows read this same shape over the member
                // probe
                let elem = if matches!(paren_free(item), Type::Optional { .. }) {
                    get
                } else {
                    Expr::Call {
                        span: mint.span(),
                        callee: Box::new(Expr::Field {
                            span: mint.span(),
                            recv: Box::new(get),
                            name: Ident {
                                span: mint.span(),
                                name: "unwrap_or".to_owned(),
                            },
                        }),
                        args: vec![CallArg {
                            span: mint.span(),
                            name: None,
                            value: path_expr(SEED, mint.span()),
                        }],
                        trailing: None,
                        selection: None,
                    }
                };
                stmts.push(local(mint, &at, elem, false));
                let read = route_read(
                    item,
                    &at,
                    mint,
                    fresh,
                    item.span(),
                    &case.name.name,
                    "enum case",
                    driver,
                    fail,
                    diags,
                )?;
                stmts.extend(read.0);
                values.push(read.1);
            }
            values
                .into_iter()
                .map(|value| CallArg {
                    span: mint.span(),
                    name: None,
                    value,
                })
                .collect()
        },
    };
    stmts.push(expr_stmt(construction(args)));
    Some(BlockExpr {
        span: mint.span(),
        stmts,
        trailing_trivia: Vec::new(),
    })
}

/// Several payloaded cases' probe chain (the discriminator's decode
/// half): one probe per case in declaration order, each binding
/// `dec_member(v, "<case>")` and none-testing into the next probe, a
/// present member running that case's decode over it — the case's own
/// name is the only discriminator, so a wrong or missing key answers
/// `parse_err` at the chain's tail.
fn payload_probe(
    cases: &[&EnumCase],
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<Expr> {
    let mut chain = Expr::Block(BlockExpr {
        span: mint.span(),
        stmts: vec![expr_stmt(Expr::Return {
            span: mint.span(),
            expr: Some(Box::new(path_expr(fail, mint.span()))),
        })],
        trailing_trivia: Vec::new(),
    });
    for case in cases.iter().rev() {
        let member = fresh_binder(fresh, "k");
        let doc = path_expr("v", mint.span());
        let key = key_literal(mint, &case.name.name);
        let present = presenting_span(case.span, case.span, mint);
        let read = member_call_at(doc, "dec_member", present, vec![key], mint);
        let cond = Expr::Is {
            span: mint.span(),
            expr: Box::new(path_expr(&member, mint.span())),
            ty: Box::new(name_type(mint, "none")),
        };
        let decode = case_decode_arm(case, &member, mint, fresh, driver, fail, diags)?;
        let probe = Expr::If {
            span: mint.span(),
            cond: Box::new(cond),
            then: block_of(mint, chain),
            else_: Some(Box::new(Expr::Block(decode))),
        };
        chain = Expr::Block(BlockExpr {
            span: mint.span(),
            stmts: vec![local(mint, &member, read, false), expr_stmt(probe)],
            trailing_trivia: Vec::new(),
        });
    }
    Some(chain)
}

/// The unit cases' name chain over the string probe's binder:
/// `s == "c1" { c1 } else if ... else { parse_err }`, `None` when the
/// enum carries no unit case.
fn name_chain(decl: &EnumDecl, binder: &str, mint: &mut Mint<'_>, fail: &str) -> Option<Expr> {
    let names: Vec<&str> = decl
        .cases
        .iter()
        .filter(|case| matches!(case.payload, EnumPayload::None))
        .map(|case| case.name.name.as_str())
        .collect();
    if names.is_empty() {
        return None;
    }
    let mut chain = path_expr(fail, mint.span());
    for name in names.iter().rev() {
        let cond = Expr::Binary {
            span: mint.span(),
            op: BinaryOp::Eq,
            left: Box::new(path_expr(binder, mint.span())),
            right: Box::new(key_literal(mint, name)),
        };
        let case = path_expr(name, mint.span());
        let then = block_of(mint, case);
        chain = Expr::If {
            span: mint.span(),
            cond: Box::new(cond),
            then,
            else_: Some(Box::new(chain)),
        };
    }
    Some(chain)
}

/// One member's recursive decode staged as statements: the call bound,
/// the `is parse_err` narrow returning early, the binder answering.
fn member_decode(
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    call: Expr,
    fail: &str,
) -> (Vec<Stmt>, Expr) {
    let binder = fresh_binder(fresh, "r");
    let stmts = vec![
        local(mint, &binder, call, false),
        err_test(mint, &binder, fail),
    ];
    (stmts, path_expr(&binder, mint.span()))
}

/// `if <name> is none { return parse_err }` — the missing member's
/// refusal.
fn none_test(mint: &mut Mint<'_>, name: &str, fail: &str) -> Stmt {
    narrow_test(mint, name, "none", fail)
}

/// `if <name> is parse_err { return parse_err }` — the recursive
/// decode's wrong-shape refusal.
fn err_test(mint: &mut Mint<'_>, name: &str, fail: &str) -> Stmt {
    narrow_test(mint, name, "parse_err", fail)
}

fn narrow_test(mint: &mut Mint<'_>, name: &str, member: &str, fail: &str) -> Stmt {
    expr_stmt(Expr::If {
        span: mint.span(),
        cond: Box::new(Expr::Is {
            span: mint.span(),
            expr: Box::new(path_expr(name, mint.span())),
            ty: Box::new(name_type(mint, member)),
        }),
        then: BlockExpr {
            span: mint.span(),
            stmts: vec![expr_stmt(Expr::Return {
                span: mint.span(),
                expr: Some(Box::new(path_expr(fail, mint.span()))),
            })],
            trailing_trivia: Vec::new(),
        },
        else_: None,
    })
}

/// The struct walk's object guard: a bare `v.dec_object()?` statement
/// over the driver face, so a non-object document answers `parse_err`
/// whatever the fields read (an all-optional or empty target included).
fn guard_stmt(mint: &mut Mint<'_>) -> Stmt {
    let doc = path_expr("v", mint.span());
    let read = member_call(doc, "dec_object", Vec::new(), mint);
    expr_stmt(Expr::Try {
        span: mint.span(),
        expr: Box::new(read),
    })
}

/// The decode walk's shared failure binding: one `parse_err` at its
/// zero position (the decode reads already-decoded values, so no source
/// position exists to name), read by every early return and tail.
fn fail_local(mint: &mut Mint<'_>, name: &str) -> Stmt {
    let init = parse_err_expr(mint);
    local(mint, name, init, false)
}
