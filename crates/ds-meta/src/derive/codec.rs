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

/// The walk-split threshold, in synthesized row statements: a codec
/// walk whose field rows mint more than this splits into helper members
/// (the encode walk consecutive field groups; the decode walk groups
/// beside the per-field fallbacks, [`DECODE_GROUP_ROWS`] pricing the
/// chunks), the entry body calling them in declaration order. The
/// frame ceiling is a lowering fact no expansion-time counter models —
/// the probe replays the exact row builder to count, and the threshold
/// is the conservative fraction. The measured row densities run from
/// three slots a row (flat int fields) past ten (nested-list fields,
/// a four-field `list[list[int]]` record's 24 rows already needing 259
/// slots) and keep rising with nesting depth (a two-field
/// `list[list[list[list[int]]]]` record's 12 rows cross the cap), so the
/// fraction must sit under the densest measured crossing: past 11 rows
/// every measured shape splits, and a walk whose true need the fraction
/// still misjudges refuses under the spanned DS4032 — the mechanism can
/// only split early, never miscompile.
const WALK_SPLIT_ROWS: usize = 11;

/// The decode group's chunk budget, in priced rows: a field's staged
/// rows plus one priced row per optional field, whose presence flag
/// rides the group tuple beside its plain value. Measured walls bound
/// it — a group helper's early exits stage the whole tuple width, so
/// a helper's frame grows quadratically in the fields it carries — and
/// the real ambient prices the dispatch staging fatter than any
/// hermetic probe face (the sixteen-priced-row flat group crossed at
/// 261 slots over the ambient where the hermetic one measured 239), so
/// the budget holds under the real face: the fourteen-priced-row flat
/// group lowers near 230 slots there, and the budget beside
/// [`DECODE_GROUP_FIELD_WIDTH`] keeps every reachable helper under the
/// cap.
const DECODE_GROUP_ROWS: usize = 14;

/// A field whose staged walk prices wider than this never rides a
/// group tuple: its route density rises with list nesting, and its
/// own per-field helper answers the field alone — the small answer
/// union that always lowers.
const DECODE_GROUP_FIELD_WIDTH: usize = 8;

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
    let (name, generics, body, helpers): (&Ident, &[TypeParam], Vec<Stmt>, Vec<FnDecl>) =
        match &item.kind {
            ItemKind::Struct(decl) => {
                let fields: Vec<&FieldDecl> = struct_fields(&decl.members);
                let params: Vec<String> =
                    decl.generics.iter().map(|p| p.name.name.clone()).collect();
                if !checked_fields(&fields, &params, &family, driver, linear, diags) {
                    return Vec::new();
                }
                let mut fresh = 0;
                // The walk-split probe, the decode side's mirror: the exact
                // row builder replays per field over a throwaway ledger, and
                // past the conservative fraction the entry hands each
                // consecutive field group to its own helper — the helper
                // setting its members into the map window it receives and
                // handing it back — so the entry stages the map, the seed and
                // one call per group beside the object answer instead of
                // every field's writer.
                let widths = probe(mint, |probe_mint| {
                    fields
                        .iter()
                        .map(|field| {
                            member_row(
                                field,
                                &path_expr("a0", probe_mint.span()),
                                "m0",
                                probe_mint,
                                &mut 0,
                                driver,
                                &mut Vec::new(),
                            )
                            .map_or(usize::MAX, |rows| rows.len())
                        })
                        .collect::<Vec<_>>()
                });
                if widths.iter().sum::<usize>() > WALK_SPLIT_ROWS {
                    let seed = doc_seed_local(mint, driver);
                    let map = fresh_binder(&mut fresh, "m");
                    let empty = map_empty(mint, driver);
                    let mut stmts = vec![seed, local(mint, &map, empty, true)];
                    let groups = encode_groups(&widths);
                    for (group_index, group) in groups.iter().enumerate() {
                        let mut args =
                            vec![path_expr(&map, mint.span()), path_expr(SEED, mint.span())];
                        for &field_index in group {
                            args.push(field_read("v", &fields[field_index].name, mint));
                        }
                        // The window hands the map back: the call passes
                        // the map binder's own reference, and the helper's
                        // `set` rows over a shared reference copy on write,
                        // so the entry keeps the returned window — a bare
                        // call statement would drop the group's members
                        // with the copy.
                        let window = static_call(
                            mint,
                            &decl.name.name,
                            &encode_group_name(driver, group_index),
                            args,
                        );
                        stmts.push(assign(mint, &map, window));
                    }
                    let mut helpers = Vec::with_capacity(groups.len());
                    for (group_index, group) in groups.iter().enumerate() {
                        let Some(helper) =
                            encode_group_helper(driver, group_index, group, &fields, mint, diags)
                        else {
                            return Vec::new();
                        };
                        helpers.push(helper);
                    }
                    let map_read = path_expr(&map, mint.span());
                    let seed_read = path_expr(SEED, mint.span());
                    stmts.push(expr_stmt(member_call(
                        seed_read,
                        "enc_object",
                        vec![map_read],
                        mint,
                    )));
                    (&decl.name, &decl.generics, stmts, helpers)
                } else {
                    let seed = doc_seed_local(mint, driver);
                    let map = fresh_binder(&mut fresh, "m");
                    let empty = map_empty(mint, driver);
                    let mut stmts = vec![seed, local(mint, &map, empty, true)];
                    let sources = fields
                        .iter()
                        .map(|field| (*field, field_read("v", &field.name, mint)))
                        .collect::<Vec<_>>();
                    let Some(rows) = member_rows(&sources, &map, mint, &mut fresh, driver, diags)
                    else {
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
                    (&decl.name, &decl.generics, stmts, Vec::new())
                }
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
                (&decl.name, &decl.generics, body, Vec::new())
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
    let mut walk = impl_item(
        attr,
        name,
        generics,
        encode_member(mint, driver),
        body,
        mint,
    );
    append_helpers(&mut walk, helpers);
    vec![
        walk,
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
    let (name, generics, body, helpers): (&Ident, &[TypeParam], Vec<Stmt>, Vec<FnDecl>) =
        match &item.kind {
            ItemKind::Struct(decl) => {
                let fields: Vec<&FieldDecl> = struct_fields(&decl.members);
                let params: Vec<String> =
                    decl.generics.iter().map(|p| p.name.name.clone()).collect();
                if !checked_fields(&fields, &params, &family, driver, linear, diags) {
                    return Vec::new();
                }
                // the shared failure value: one construction feeds every
                // none-test's early return (the per-site spelling would
                // mint a fresh payload span per field, past the frame slot
                // cap on wide targets); the seed beside it feeds every
                // element default the same way
                let fail = fresh_binder(&mut 0, "f");
                // The walk-split probe: the frame ceiling is a lowering
                // fact no expansion-time counter models, so the exact row
                // builder replays over a throwaway ledger and the row count
                // decides. Under the threshold the single body mints exactly
                // as before; past it the entry hands each consecutive field
                // group to its own helper — the fields' rows move whole into
                // it (spans, fail seed, reader order), the group answering
                // its decoded values as one tuple the entry peels through a
                // match — so the entry stages one binder per group beside
                // the construction instead of every field's reader.
                let split = probe(mint, |probe_mint| {
                    match field_rows(
                        &fields,
                        "v",
                        probe_mint,
                        &mut 0,
                        driver,
                        &fail,
                        &mut Vec::new(),
                        "",
                    ) {
                        Some((rows, _)) => rows.len() > WALK_SPLIT_ROWS,
                        None => true,
                    }
                });
                if split {
                    let Some((stmts, helpers)) =
                        split_decode_struct(&decl.name, &fields, driver, &fail, mint, diags)
                    else {
                        return Vec::new();
                    };
                    (&decl.name, &decl.generics, stmts, helpers)
                } else {
                    let mut stmts = vec![
                        fail_local(mint, &fail),
                        doc_seed_local(mint, driver),
                        guard_stmt(mint),
                    ];
                    let Some((rows, literal)) =
                        field_rows(&fields, "v", mint, &mut 0, driver, &fail, diags, "")
                    else {
                        return Vec::new();
                    };
                    stmts.extend(rows);
                    stmts.push(expr_stmt(Expr::Struct {
                        span: mint.span(),
                        path: minted_path(&decl.name.name, mint),
                        fields: literal,
                    }));
                    (&decl.name, &decl.generics, stmts, Vec::new())
                }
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
                (&decl.name, &decl.generics, body, Vec::new())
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
    let mut walk = impl_item(
        attr,
        name,
        generics,
        decode_member(mint, driver),
        body,
        mint,
    );
    append_helpers(&mut walk, helpers);
    vec![
        walk,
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

/// The split helpers mint past the identifier grammar: a space joins
/// the family and the part label (`to_json g0`, `from_json f1`), a
/// separator no declaration can carry (`ident` admits letters, digits
/// and underscore alone), so a user member named like a minted helper
/// (`from_json_g0`) never collides and the checker's duplicate-method
/// refusal stays a user-conflict report.
fn encode_group_name(driver: &str, index: usize) -> String {
    format!("to_{driver} g{index}")
}

/// The decode group helper's minted name; see [`encode_group_name`].
fn decode_group_name(driver: &str, index: usize) -> String {
    format!("from_{driver} g{index}")
}

/// The fallback field helper's minted name; see [`encode_group_name`].
fn decode_field_name(driver: &str, index: usize) -> String {
    format!("from_{driver} f{index}")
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
    for (field, source) in fields {
        stmts.extend(member_row(field, source, map, mint, fresh, driver, diags)?);
    }
    Some(stmts)
}

/// One field's encode row: a required field's `set` through the face,
/// an optional field's presence narrow with the set inside. The
/// single-body walk and the split walk's group helpers share it, so a
/// field's rows mint the same nodes whichever form carries them.
#[allow(clippy::too_many_arguments)]
fn member_row(
    field: &FieldDecl,
    source: &Expr,
    map: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<Vec<Stmt>> {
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
        Some(vec![
            local(mint, &binder, source.clone(), false),
            presence_narrow(mint, &binder, &inner_name, set),
        ])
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
        let mut stmts = rows;
        let present = presenting_span(field.span, field.span, mint);
        stmts.push(member_set(present, mint, map, key, value));
        Some(stmts)
    }
}

/// The wide decode walk's split form: the entry keeps the shared fail
/// seed and the object guard, then hands each consecutive field group
/// to its own helper (`from_<driver> g<n>`) whose answer is the group's
/// decoded field values as one tuple — a required field one element,
/// an optional field its presence flag beside its plain value — and
/// the entry peels each answer through a match whose tuple pattern
/// binds the elements into the group's vars (a `?` kept set over a
/// tuple member has no in-place payload word, and a member read
/// through an is-narrowed union binder disagrees with the runtime
/// layout, so the match binding is the one sound peel). The match's
/// catchall sets the shared group flag, and the entry answers the
/// construction inside one condition's then-block — the flag beside
/// the fallback fields' membership tests — with the chain's else the
/// entry's single early return. A field the grouped form cannot carry
/// (a route priced past the group ceiling, a type spelling no zero for
/// its var, a lone required field spelling no one-element tuple) keeps
/// the landed per-field helper: the raw call answer behind the
/// membership chain, an optional through the typed `?` binding. Each
/// helper carries its fields' rows whole — the member reads, the
/// none-tests, the value routes, the fields' presenting spans — so an
/// error inside a helper names the user's field, the reads run in
/// declaration order, and every early return answers the same
/// `parse_err` construction the single body would. The helpers carry
/// no deinit claims: the codec families refuse a `~Copyable` part at
/// the attribute, so every decoded value is copyable data moving
/// through the construction exactly once.
#[allow(clippy::too_many_lines)] // every row mints in presentation order; extraction would reorder the minted spans
fn split_decode_struct(
    name: &Ident,
    fields: &[&FieldDecl],
    driver: &str,
    fail: &str,
    mint: &mut Mint<'_>,
    diags: &mut Vec<Diagnostic>,
) -> Option<(Vec<Stmt>, Vec<FnDecl>)> {
    // The priced row widths over a throwaway ledger: each field's
    // staged rows plus one per optional field, pricing the flag the
    // group tuple carries beside the plain value.
    let widths = probe(mint, |probe_mint| {
        fields
            .iter()
            .map(|field| {
                field_row(
                    field,
                    "v",
                    probe_mint,
                    &mut 0,
                    driver,
                    fail,
                    false,
                    &mut Vec::new(),
                    "",
                )
                .map_or(usize::MAX, |(rows, _)| {
                    rows.len() + usize::from(is_optional_field(field))
                })
            })
            .collect::<Vec<_>>()
    });
    let groupable: Vec<bool> = fields
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let plain = match paren_free(&field.ty) {
                Type::Optional { inner, .. } => inner.as_ref(),
                other => other,
            };
            widths[index] <= DECODE_GROUP_FIELD_WIDTH && decode_group_dummy_kind(plain)
        })
        .collect();
    let (groups, fallbacks) = decode_groups(&groupable, &widths, fields);
    // The failure carrier is a var: the peel arms below store the
    // group's or fallback's own composed parse_err into it (the first
    // failure winning, the reads running in declaration order), and
    // the single exit answers its final value.
    let fail_ty = name_type(mint, "parse_err");
    let fail_seed = parse_err_expr(mint);
    let mut stmts = vec![
        local_typed(mint, fail, fail_ty, fail_seed),
        guard_stmt(mint),
    ];
    // The groups' shared presence flag: every catchall sets it, and the
    // exit tests it beside the fallback checks — the entry's single
    // early return keeps its one exit's widening.
    let bad = fresh_binder(&mut 0, "bad");
    let int_ty = name_type(mint, "int");
    let zero = int_answer(mint, "0");
    stmts.push(local_typed(mint, &bad, int_ty, zero));
    // The grouped fields' vars and optional flags, declaration order:
    // the match arms assign into them, the construction reads them.
    for (index, field) in fields.iter().enumerate() {
        if !groupable[index] || fallbacks.contains(&index) {
            continue;
        }
        let val = format!("a{index}");
        let plain = match paren_free(&field.ty) {
            Type::Optional { inner, .. } => inner.as_ref(),
            other => other,
        };
        let var_ty = minted_type(plain, mint);
        let dummy = decode_group_dummy(plain, mint)?;
        stmts.push(local_typed(mint, &val, var_ty, dummy));
        if is_optional_field(field) {
            let flag = format!("b{index}");
            let int_ty = name_type(mint, "int");
            let one = int_answer(mint, "1");
            stmts.push(local_typed(mint, &flag, int_ty, one));
        }
    }
    // One call and one tuple-pattern match per group, in group order:
    // the raw answer binder dies behind its match, the pattern's
    // bindings are the peel the lowering stages soundly, and the
    // catchall — the answer naming no tuple member — sets the flag.
    for (group_index, group) in groups.iter().enumerate() {
        let binder = format!("u{group_index}");
        let arg = path_expr("v", mint.span());
        let call = static_call(
            mint,
            &name.name,
            &decode_group_name(driver, group_index),
            vec![arg],
        );
        stmts.push(local(mint, &binder, call, false));
        let mut pats: Vec<Pattern> = Vec::new();
        let mut sets: Vec<Stmt> = Vec::new();
        for &field_index in group {
            let q = format!("q{field_index}");
            if is_optional_field(fields[field_index]) {
                let w = format!("w{field_index}");
                let flag_read = path_expr(&q, mint.span());
                let val_read = path_expr(&w, mint.span());
                let into_flag = format!("b{field_index}");
                let into_val = format!("a{field_index}");
                pats.push(binding_pattern(mint, &q));
                pats.push(binding_pattern(mint, &w));
                sets.push(assign(mint, &into_flag, flag_read));
                sets.push(assign(mint, &into_val, val_read));
            } else {
                let read = path_expr(&q, mint.span());
                let into_val = format!("a{field_index}");
                pats.push(binding_pattern(mint, &q));
                sets.push(assign(mint, &into_val, read));
            }
        }
        // The failure side: the entry's single exit answers the var
        // fail, so one group's peel arm transfers its composed failure
        // into it (the reconstruction prices a branch a group, and the
        // wide flat entries the split serves sit against the cap — the
        // first group carries the transfer, the later groups keep the
        // shared flag-only catchall, their fields' failures answering
        // position-only at the entry). The tuple arm is the one sound
        // peel's success side; the arms exhaust the answer union.
        let mut arms = vec![MatchArm {
            span: mint.span(),
            pat: Pattern::Tuple {
                span: mint.span(),
                pats,
                trailing_comma: false,
            },
            ann: None,
            guard: None,
            body: Expr::Block(BlockExpr {
                span: mint.span(),
                stmts: sets,
                trailing_trivia: Vec::new(),
            }),
        }];
        if group_index == 0 {
            let peel_pos = format!("p{group_index}");
            let peel_path = format!("h{group_index}");
            let kept_args = vec![
                CallArg {
                    span: mint.span(),
                    name: Some(Ident {
                        span: mint.span(),
                        name: "pos".to_owned(),
                    }),
                    value: path_expr(&peel_pos, mint.span()),
                },
                CallArg {
                    span: mint.span(),
                    name: Some(Ident {
                        span: mint.span(),
                        name: "path".to_owned(),
                    }),
                    value: path_expr(&peel_path, mint.span()),
                },
            ];
            let kept = parse_err_call(mint, kept_args);
            let one = int_answer(mint, "1");
            let mut fail_arms_stmts = Vec::new();
            let cond = Expr::Binary {
                span: mint.span(),
                op: BinaryOp::Eq,
                left: Box::new(path_expr(&bad, mint.span())),
                right: Box::new(int_answer(mint, "0")),
            };
            fail_arms_stmts.push(expr_stmt(Expr::If {
                span: mint.span(),
                cond: Box::new(cond),
                then: BlockExpr {
                    span: mint.span(),
                    stmts: vec![assign(mint, fail, kept)],
                    trailing_trivia: Vec::new(),
                },
                else_: None,
            }));
            fail_arms_stmts.push(assign(mint, &bad, one));
            arms.push(MatchArm {
                span: mint.span(),
                pat: err_peel_pattern(mint, &peel_pos, &peel_path),
                ann: None,
                guard: None,
                body: Expr::Block(BlockExpr {
                    span: mint.span(),
                    stmts: fail_arms_stmts,
                    trailing_trivia: Vec::new(),
                }),
            });
        } else {
            let one = int_answer(mint, "1");
            arms.push(MatchArm {
                span: mint.span(),
                pat: Pattern::Wildcard(mint.span()),
                ann: None,
                guard: None,
                body: Expr::Block(BlockExpr {
                    span: mint.span(),
                    stmts: vec![assign(mint, &bad, one)],
                    trailing_trivia: Vec::new(),
                }),
            });
        }
        stmts.push(expr_stmt(Expr::Match {
            span: mint.span(),
            scrutinee: Box::new(path_expr(&binder, mint.span())),
            arms,
        }));
    }
    // The fields the grouped form cannot carry keep the landed
    // per-field shape, declaration order: the raw call answer behind
    // the membership chain, an optional through the typed `?` binding
    // (a narrowed call answer keeps the wider answer span's layout, so
    // the raw binder's store into the union field refuses at the M3
    // contract, the typed binder stores plain).
    let mut checks: Vec<Expr> = Vec::new();
    for &index in &fallbacks {
        let field = fields[index];
        let binder = format!("r{index}");
        let arg = path_expr("v", mint.span());
        let member = decode_field_name(driver, index);
        let call = static_call(mint, &name.name, &member, vec![arg]);
        let answer = minted_type(&field.ty, mint);
        if is_optional_field(field) {
            let try_span = mint.span();
            stmts.push(local_typed(mint, &binder, answer, Expr::Try {
                span: try_span,
                expr: Box::new(call),
            }));
        } else {
            stmts.push(local(mint, &binder, call, false));
            // The helper's own composed member path transfers into the
            // var fail at statement position (the first failure
            // winning); the membership check stays in the exit
            // condition, its narrow the construction's reads need.
            let transfer_cond = Expr::Is {
                span: mint.span(),
                expr: Box::new(path_expr(&binder, mint.span())),
                ty: Box::new(name_type(mint, "parse_err")),
            };
            let kept_pos = member_read(mint, &binder, "pos");
            let kept_path = member_read(mint, &binder, "path");
            let kept_args = vec![
                CallArg {
                    span: mint.span(),
                    name: Some(Ident {
                        span: mint.span(),
                        name: "pos".to_owned(),
                    }),
                    value: kept_pos,
                },
                CallArg {
                    span: mint.span(),
                    name: Some(Ident {
                        span: mint.span(),
                        name: "path".to_owned(),
                    }),
                    value: kept_path,
                },
            ];
            let kept = parse_err_call(mint, kept_args);
            let inner_cond = Expr::Binary {
                span: mint.span(),
                op: BinaryOp::Eq,
                left: Box::new(path_expr(&bad, mint.span())),
                right: Box::new(int_answer(mint, "0")),
            };
            let one = int_answer(mint, "1");
            stmts.push(expr_stmt(Expr::If {
                span: mint.span(),
                cond: Box::new(transfer_cond),
                then: BlockExpr {
                    span: mint.span(),
                    stmts: vec![
                        expr_stmt(Expr::If {
                            span: mint.span(),
                            cond: Box::new(inner_cond),
                            then: BlockExpr {
                                span: mint.span(),
                                stmts: vec![assign(mint, fail, kept)],
                                trailing_trivia: Vec::new(),
                            },
                            else_: None,
                        }),
                        assign(mint, &bad, one),
                    ],
                    trailing_trivia: Vec::new(),
                },
                else_: None,
            }));
            checks.push(is_test(mint, &binder, answer));
        }
    }
    // One early return feeds the whole entry: the group flag beside the
    // fallback checks in one condition, the construction answering in
    // its then-block, so the frame carries one exit's widening beside
    // the guard's. The helpers run unconditionally in declaration
    // order; they are pure reads over the document, so the entry
    // answers the same shared `parse_err` construction whatever field
    // failed first.
    let mut cond = Expr::Binary {
        span: mint.span(),
        op: BinaryOp::Eq,
        left: Box::new(path_expr(&bad, mint.span())),
        right: Box::new(int_answer(mint, "0")),
    };
    for check in &checks {
        cond = Expr::Binary {
            span: mint.span(),
            op: BinaryOp::And,
            left: Box::new(cond),
            right: Box::new(check.clone()),
        };
    }
    let mut literal = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        let init = if groupable[index] && !fallbacks.contains(&index) {
            if is_optional_field(field) {
                let flag_read = path_expr(&format!("b{index}"), mint.span());
                let zero = int_answer(mint, "0");
                let cond = Expr::Binary {
                    span: mint.span(),
                    op: BinaryOp::Eq,
                    left: Box::new(flag_read),
                    right: Box::new(zero),
                };
                let val_read = path_expr(&format!("a{index}"), mint.span());
                let then = block_of(mint, val_read);
                let absent = path_expr("none", mint.span());
                let els = block_of(mint, absent);
                Expr::If {
                    span: mint.span(),
                    cond: Box::new(cond),
                    then,
                    else_: Some(Box::new(Expr::Block(els))),
                }
            } else {
                path_expr(&format!("a{index}"), mint.span())
            }
        } else {
            path_expr(&format!("r{index}"), mint.span())
        };
        literal.push((
            Ident {
                span: mint.span(),
                name: field.name.name.clone(),
            },
            Some(init),
        ));
    }
    let construction = Expr::Struct {
        span: mint.span(),
        path: minted_path(&name.name, mint),
        fields: literal,
    };
    stmts.push(expr_stmt(branch(mint, cond, construction, fail)));
    let mut helpers = Vec::with_capacity(groups.len() + fallbacks.len());
    for (group_index, group) in groups.iter().enumerate() {
        helpers.push(decode_group_helper(
            driver,
            group_index,
            group,
            fields,
            mint,
            diags,
        )?);
    }
    for &index in &fallbacks {
        helpers.push(decode_field_helper(
            driver,
            index,
            fields[index],
            mint,
            diags,
        )?);
    }
    Some((stmts, helpers))
}

/// One binding pattern over a minted name: the pattern and its
/// identifier share one span (the use records key by the identifier's,
/// the lowering's binder table by the pattern's — the parsed shape's
/// own coincidence the mint must keep).
fn binding_pattern(mint: &mut Mint<'_>, tag: &str) -> Pattern {
    let span = mint.span();
    Pattern::Binding {
        span,
        name: Ident {
            span,
            name: tag.to_owned(),
        },
    }
}

/// Whether the field's written type spells an optional.
fn is_optional_field(field: &FieldDecl) -> bool {
    matches!(paren_free(&field.ty), Type::Optional { .. })
}

/// Whether the plain value's type spells the zero construction the
/// grouped form stages as its var's initial value and its optional's
/// `unwrap_or` argument: the unsuffixed int literal's `int`, the empty
/// string, and the empty list. Every other shape — the width atoms
/// (`byte`, `u32`: the literal contract refuses their suffix, and the
/// unsuffixed literal is an `int`, never contained), a float, a bool,
/// a char, bytes, a member-typed value — keeps its per-field helper,
/// the landed small-union form.
fn decode_group_dummy_kind(ty: &Type) -> bool {
    let Type::Path { path, args, .. } = paren_free(ty) else {
        return false;
    };
    let [only] = path.segments.as_slice() else {
        return false;
    };
    match args.as_slice() {
        [] => matches!(only.name.as_str(), "int" | "string"),
        [one] if only.name == "list" => true,
        _ => false,
    }
}

/// The zero construction itself, keyed like [`decode_group_dummy_kind`].
fn decode_group_dummy(ty: &Type, mint: &mut Mint<'_>) -> Option<Expr> {
    let Type::Path { path, args, .. } = paren_free(ty) else {
        return None;
    };
    let [only] = path.segments.as_slice() else {
        return None;
    };
    match args.as_slice() {
        [] if only.name == "int" => Some(int_answer(mint, "0")),
        [] if only.name == "string" => Some(key_literal(mint, "")),
        [one] if only.name == "list" => {
            let element = bracket_arg(one, mint).ok()?;
            let callee = Expr::Index {
                span: mint.span(),
                recv: Box::new(path_expr("list", mint.span())),
                index: Box::new(element),
            };
            Some(Expr::Call {
                span: mint.span(),
                callee: Box::new(callee),
                args: Vec::new(),
                trailing: None,
                selection: None,
            })
        },
        _ => None,
    }
}

/// Chunks the groupable fields into consecutive decode groups, each
/// group's priced rows at or under the budget; a field priced past the
/// lone-field ceiling stays its own per-field helper (marked
/// ungroupable ahead of the walk), and a lone required field falls
/// back at every chunk boundary — its one-element tuple would spell a
/// paren (a lone optional field keeps its group, the flag riding
/// beside the plain value).
fn decode_groups(
    groupable: &[bool],
    widths: &[usize],
    fields: &[&FieldDecl],
) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut fallbacks: Vec<usize> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut total: usize = 0;
    for index in 0..fields.len() {
        if !groupable[index] {
            flush_group(&mut current, &mut groups, &mut fallbacks, fields);
            total = 0;
            fallbacks.push(index);
            continue;
        }
        if !current.is_empty() && total + widths[index] > DECODE_GROUP_ROWS {
            flush_group(&mut current, &mut groups, &mut fallbacks, fields);
            total = 0;
        }
        current.push(index);
        total += widths[index];
    }
    flush_group(&mut current, &mut groups, &mut fallbacks, fields);
    (groups, fallbacks)
}

/// Settles the run under construction: a lone required field falls
/// back (no one-element tuples), a lone optional field keeps its
/// two-element group, everything wider groups.
fn flush_group(
    current: &mut Vec<usize>,
    groups: &mut Vec<Vec<usize>>,
    fallbacks: &mut Vec<usize>,
    fields: &[&FieldDecl],
) {
    match current.as_slice() {
        [] => {},
        [only] if is_optional_field(fields[*only]) => groups.push(std::mem::take(current)),
        [only] => {
            fallbacks.push(*only);
            current.clear();
        },
        _ => groups.push(std::mem::take(current)),
    }
}

/// One decode group's helper: `fn from_<driver> g<n>(v: <driver>) ->
/// (elems...) | parse_err`, its body the group's fields' rows whole —
/// the member reads, the none-tests, the value routes — answering the
/// tuple of decoded values, an optional field contributing its
/// presence flag beside its plain value (the carrier's presence narrow
/// clears the flag, and `unwrap_or` against the field's zero fills the
/// plain value absence leaves). The tuple answer keeps every helper's
/// early return staging the tuple width — the quadratic wall the
/// chunk budget prices — and the entry's match is the one sound peel.
fn decode_group_helper(
    driver: &str,
    index: usize,
    group: &[usize],
    fields: &[&FieldDecl],
    mint: &mut Mint<'_>,
    diags: &mut Vec<Diagnostic>,
) -> Option<FnDecl> {
    let fresh = &mut 0;
    let fail = fresh_binder(fresh, "f");
    // the seed beside the fail binding: the list routes' missing-element
    // reads unwrap against it, the single body's own discipline
    let seed = doc_seed_local(mint, driver);
    let mut body = vec![fail_local(mint, &fail), seed];
    let mut elems: Vec<Type> = Vec::new();
    let mut items: Vec<Expr> = Vec::new();
    for &field_index in group {
        let field = fields[field_index];
        // the group helper's answer union carries the tuple, never the
        // field's own scalar, so the routes keep the mono body's `?`
        // spellings (staged=false): a `?` only self-peels where every
        // member already propagates into the enclosing return union
        let (rows, value) = field_row(field, "v", mint, fresh, driver, &fail, false, diags, "")?;
        body.extend(rows);
        if let Type::Optional { inner, .. } = paren_free(&field.ty) {
            let carrier = fresh_binder(fresh, "o");
            body.push(local(mint, &carrier, value, false));
            let flag = fresh_binder(fresh, "b");
            let int_ty = name_type(mint, "int");
            let one = int_answer(mint, "1");
            body.push(local_typed(mint, &flag, int_ty, one));
            body.push(flag_narrow(mint, &carrier, &flag));
            let plain = fresh_binder(fresh, "p");
            let dummy = decode_group_dummy(inner, mint)?;
            let unwrap = member_call(
                path_expr(&carrier, mint.span()),
                "unwrap_or",
                vec![dummy],
                mint,
            );
            body.push(local(mint, &plain, unwrap, false));
            elems.push(name_type(mint, "int"));
            elems.push(minted_type(inner, mint));
            items.push(path_expr(&flag, mint.span()));
            items.push(path_expr(&plain, mint.span()));
        } else {
            elems.push(minted_type(&field.ty, mint));
            items.push(value);
        }
    }
    let span = mint.span();
    let tuple = Type::Tuple { span, items: elems };
    let err = name_type(mint, "parse_err");
    let ret = Type::Union {
        span,
        left: Box::new(tuple),
        right: Box::new(err),
    };
    body.push(expr_stmt(Expr::Tuple {
        span: mint.span(),
        items,
        trailing_comma: false,
    }));
    let params = vec![borrowed_param(mint, "v", driver)];
    Some(helper_fn(mint, HelperMember {
        fn_name: decode_group_name(driver, index),
        params,
        ret,
        body,
    }))
}

/// The optional carrier's presence flag narrow: `match <carrier> {
/// none => {} _ => { <flag> = 0 } }` — absence leaves the flag set,
/// presence clears it, the statement position the value routes' early
/// returns need.
fn flag_narrow(mint: &mut Mint<'_>, carrier: &str, flag: &str) -> Stmt {
    let none_span = mint.span();
    let arms = vec![
        MatchArm {
            span: mint.span(),
            pat: Pattern::Binding {
                span: none_span,
                name: Ident {
                    span: none_span,
                    name: "none".to_owned(),
                },
            },
            ann: None,
            guard: None,
            body: Expr::Block(BlockExpr {
                span: mint.span(),
                stmts: Vec::new(),
                trailing_trivia: Vec::new(),
            }),
        },
        MatchArm {
            span: mint.span(),
            pat: Pattern::Wildcard(mint.span()),
            ann: None,
            guard: None,
            body: Expr::Block(BlockExpr {
                span: mint.span(),
                stmts: {
                    let zero = int_answer(mint, "0");
                    vec![assign(mint, flag, zero)]
                },
                trailing_trivia: Vec::new(),
            }),
        },
    ];
    expr_stmt(Expr::Match {
        span: mint.span(),
        scrutinee: Box::new(path_expr(carrier, mint.span())),
        arms,
    })
}

/// `if (<cond>) { <answer> } else { return <fail> }` — the split entry's
/// one check: the then-block answers the construction, the else-block is
/// the entry's single early return.
fn branch(mint: &mut Mint<'_>, cond: Expr, answer: Expr, fail: &str) -> Expr {
    Expr::If {
        span: mint.span(),
        cond: Box::new(cond),
        then: BlockExpr {
            span: mint.span(),
            stmts: vec![expr_stmt(answer)],
            trailing_trivia: Vec::new(),
        },
        else_: Some(Box::new(Expr::Block(BlockExpr {
            span: mint.span(),
            stmts: vec![expr_stmt(Expr::Return {
                span: mint.span(),
                expr: Some(Box::new(path_expr(fail, mint.span()))),
            })],
            trailing_trivia: Vec::new(),
        }))),
    }
}

/// `(<name> is <ty>)` — one decoded value's membership test in the
/// entry's check chain, the tested type the field's own minted type.
fn is_test(mint: &mut Mint<'_>, name: &str, ty: Type) -> Expr {
    Expr::Is {
        span: mint.span(),
        expr: Box::new(path_expr(name, mint.span())),
        ty: Box::new(ty),
    }
}

/// One fallback field's decode helper: `fn from_<driver> f<i>(v:
/// <driver>) -> <field> | parse_err`, its body the field's own rows —
/// the member read off the document, the required member's none-test,
/// the value route — answering the decoded value, with one shared fail
/// seed for the early returns. Minted for the fields the grouped form
/// cannot carry (a route priced past the group ceiling, a type
/// spelling no zero for its var): the small answer union — the field
/// alone beside parse_err — always lowers, whatever nesting the route
/// carries. An optional field's answer union carries the field's own
/// members beside parse_err, so the route's `?` spellings self-peel
/// inside it: the optional arms run their wrong-shape refusals at
/// statement position over the bound value instead (the staged-narrow
/// discipline the nested-derive route always used). The name is the
/// driver's own member spelling plus the field's declaration index:
/// stable across compilations, never a table index.
fn decode_field_helper(
    driver: &str,
    index: usize,
    field: &FieldDecl,
    mint: &mut Mint<'_>,
    diags: &mut Vec<Diagnostic>,
) -> Option<FnDecl> {
    let field_ty = minted_type(&field.ty, mint);
    let err = name_type(mint, "parse_err");
    let ret = Type::Union {
        span: mint.span(),
        left: Box::new(field_ty),
        right: Box::new(err),
    };
    let fresh = &mut 0;
    let fail = fresh_binder(fresh, "f");
    // the seed beside the fail binding: the list routes' missing-element
    // reads unwrap against it, the single body's own discipline
    let seed = doc_seed_local(mint, driver);
    let mut body = vec![fail_local(mint, &fail), seed];
    let (rows, value) = field_row(field, "v", mint, fresh, driver, &fail, true, diags, "")?;
    body.extend(rows);
    body.push(expr_stmt(value));
    let params = vec![borrowed_param(mint, "v", driver)];
    Some(helper_fn(mint, HelperMember {
        fn_name: decode_field_name(driver, index),
        params,
        ret,
        body,
    }))
}

/// Chunks the fields into consecutive helper groups, each group's rows
/// at or under the threshold (a lone field over it stays its own
/// group; if the lowering crosses inside such a helper it refuses
/// spanned at the field's own rows, the honest boundary the single
/// body would have met).
fn encode_groups(widths: &[usize]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut total: usize = 0;
    for (index, width) in widths.iter().enumerate() {
        if !current.is_empty() && total.saturating_add(*width) > WALK_SPLIT_ROWS {
            groups.push(std::mem::take(&mut current));
            total = 0;
        }
        current.push(index);
        total = total.saturating_add(*width);
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

/// One encode group's helper: `fn to_<driver> g<n>(mut m: map[string,
/// <driver>], d0: <driver>, a0: T0, ...) -> map[string, <driver>]`,
/// its body setting the group's members into the map window it
/// receives — each row keyed and presented at its own field's written
/// span — and handing the map back. The value parameters ride the
/// fields' minted types; the entry passes the field reads, so the
/// helper never spells the receiver itself.
fn encode_group_helper(
    driver: &str,
    index: usize,
    group: &[usize],
    fields: &[&FieldDecl],
    mint: &mut Mint<'_>,
    diags: &mut Vec<Diagnostic>,
) -> Option<FnDecl> {
    let ret = map_type(mint, driver);
    let window = map_type(mint, driver);
    let mut_span = mint.span();
    let mut params = vec![
        typed_param(mint, ParamMode::Mut(mut_span), "m0", window),
        borrowed_param(mint, SEED, driver),
    ];
    for (slot, &field_index) in group.iter().enumerate() {
        let field_ty = minted_type(&fields[field_index].ty, mint);
        params.push(typed_param(
            mint,
            ParamMode::Borrow,
            &format!("a{slot}"),
            field_ty,
        ));
    }
    let fresh = &mut 0;
    let map = fresh_binder(fresh, "m");
    let sources = group
        .iter()
        .enumerate()
        .map(|(slot, &field_index)| {
            (
                fields[field_index],
                path_expr(&format!("a{slot}"), mint.span()),
            )
        })
        .collect::<Vec<_>>();
    let rows = member_rows(&sources, &map, mint, fresh, driver, diags)?;
    let mut body = rows;
    body.push(expr_stmt(path_expr(&map, mint.span())));
    Some(helper_fn(mint, HelperMember {
        fn_name: encode_group_name(driver, index),
        params,
        ret,
        body,
    }))
}

/// The map type the encode helpers set into: `map[string, <driver>]`.
fn map_type(mint: &mut Mint<'_>, driver: &str) -> Type {
    let span = mint.span();
    Type::Path {
        span,
        path: minted_path("map", mint),
        args: vec![name_type(mint, "string"), name_type(mint, driver)],
        delim: Delim::Bracket,
    }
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
/// The member path a decode route composes its failures under: a
/// mint-time literal (cloning shares no name use) or a runtime
/// composition (the list routes' index segments riding a loop's const
/// copy) whose nodes mint fresh per embed site — a shared node would
/// key two resolutions into one span.
#[derive(Clone)]
enum WalkPath {
    Key(String),
    Runtime {
        prefix: Box<WalkPath>,
        index: String,
    },
}

impl WalkPath {
    /// Fresh nodes per embed: the runtime composition re-mints its
    /// `str` call and concat chain at every site it answers under.
    fn expr(&self, mint: &mut Mint<'_>) -> Expr {
        match self {
            WalkPath::Key(key) => key_literal(mint, key),
            WalkPath::Runtime { prefix, index } => {
                let head = prefix.expr(mint);
                index_path(mint, &head, index)
            },
        }
    }
}

fn field_rows(
    fields: &[&FieldDecl],
    source: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
    prefix: &str,
) -> Option<(Vec<Stmt>, Vec<FieldRow>)> {
    let mut stmts = Vec::with_capacity(fields.len() * 2);
    let mut literal = Vec::with_capacity(fields.len());
    for field in fields {
        let (rows, value) = field_row(
            field, source, mint, fresh, driver, fail, false, diags, prefix,
        )?;
        stmts.extend(rows);
        literal.push((
            Ident {
                span: mint.span(),
                name: field.name.name.clone(),
            },
            Some(value),
        ));
    }
    Some((stmts, literal))
}

/// The member segment joining the path so far: the parent's own path,
/// or the key alone at the walk's root.
fn join_key(prefix: &str, key: &str) -> String {
    if prefix.is_empty() { key.to_owned() } else { format!("{prefix}.{key}") }
}

/// One field's decode rows and its decoded value: the member read off
/// the document named `source`, the required member's none-test naming
/// the field's own composed member path, the value route keyed by the
/// field's type over the same path. `prefix` is the path the field
/// sits under (an enum case key, empty at a struct walk's root). The
/// single-body walk and the split walk's per-field helper share it, so
/// a field's rows mint the same nodes whichever form carries them.
#[allow(clippy::too_many_arguments)]
fn field_row(
    field: &FieldDecl,
    source: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    fail: &str,
    staged: bool,
    diags: &mut Vec<Diagnostic>,
    prefix: &str,
) -> Option<(Vec<Stmt>, Expr)> {
    let member = fresh_binder(fresh, "m");
    let source_read = path_expr(source, mint.span());
    let key = key_literal(mint, &field.name.name);
    let present = presenting_span(field.span, field.span, mint);
    let read = member_call_at(source_read, "dec_member", present, vec![key], mint);
    let key_path = join_key(prefix, &field.name.name);
    let path = WalkPath::Key(key_path.clone());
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
        staged,
        diags,
        &path,
    )?;
    // The none-test mints after the route so the route's own
    // presenting claims scan the field's extent before the narrow's
    // extra spans walk the allocator past the member's name bytes; the
    // statement order is unchanged (the narrow sits between the member
    // binding and the route rows).
    let mut stmts = vec![local(mint, &member, read, false)];
    if is_optional_field(field) {
        stmts.extend(value.0);
    } else {
        let narrow = keyed_none_test(mint, &member, &key_path);
        stmts.push(narrow);
        stmts.extend(value.0);
    }
    Some((stmts, value.1))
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
/// `source`, every failure naming the member or index it sat under
/// (`path`, the composed member path so far): a scalar reads through
/// its reader bound behind the keyed narrow, a bare-name or
/// application type dispatches its own `from_<driver>` member (the
/// `is parse_err` narrow joining the inner walk's own path under
/// `path`, since the `?` kept-set assumes word payloads); a list reads
/// the array then walks one element per position into a fresh
/// accumulator, a `t?` element narrowing at its push (the presence
/// narrow over the per-element binder, absence contributing nothing —
/// to_json's mirror); an optional reads absence as `none` and presence
/// through its inner route — a list inner through the
/// statement-position member row (to_json's mirror, since the array
/// walk's statements spell no value-position else that carries them).
/// Every other shape refuses at the attribute.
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
    staged: bool,
    diags: &mut Vec<Diagnostic>,
    path: &WalkPath,
) -> Option<(Vec<Stmt>, Expr)> {
    match ty {
        Type::Paren { inner, .. } => route_read(
            inner, source, mint, fresh, span, part, what, driver, fail, staged, diags, path,
        ),
        Type::Optional { inner, .. } => {
            if let Type::Path {
                path: inner_path,
                args,
                ..
            } = paren_free(inner)
                && inner_path.segments.len() == 1
                && inner_path.segments[0].name == "list"
                && let [element] = args.as_slice()
            {
                return optional_list_row(
                    element, ty, source, mint, fresh, span, part, what, driver, fail, diags, path,
                );
            }
            let binder = fresh_binder(fresh, "o");
            let (els, staged_narrow) =
                optional_else(inner, source, mint, span, part, what, driver, staged, diags)?;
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
                // statement position over the bound optional, joining
                // the inner failure's own path under this route's.
                stmts.push(join_err_test(mint, &binder, path, fresh));
            }
            Some((stmts, path_expr(&binder, mint.span())))
        },
        Type::Path {
            path: ty_path,
            args,
            ..
        } => {
            let [only] = ty_path.segments.as_slice() else {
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
                    // The reader's own failure names no member, so the
                    // keyed narrow answers this route's composed path
                    // whole; the bound value answering the construction
                    // keeps the statement-narrow discipline.
                    let source_read = path_expr(source, mint.span());
                    let read = member_call(source_read, scalar_reader(scalar), Vec::new(), mint);
                    let binder = fresh_binder(fresh, "r");
                    let narrow = keyed_err_test(mint, &binder, path);
                    let stmts = vec![local(mint, &binder, read, false), narrow];
                    return Some((stmts, path_expr(&binder, mint.span())));
                }
                // The recursive composition: the field's own type
                // decodes through its own `from_<driver>` member, a type
                // carrying none failing at the synthesized call with
                // the standard missing-member diagnostic.
                let recv = path_expr(&only.name, mint.span());
                let present = presenting_span(span, span, mint);
                let call = type_keyed_decode(mint, &recv, source, driver, present);
                return Some(member_decode(mint, fresh, call, path));
            }
            if only.name == "list"
                && let [element] = args.as_slice()
            {
                return list_read(
                    element, source, mint, fresh, span, part, what, driver, fail, diags, path,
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
            Some(member_decode(mint, fresh, call, path))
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
    staged: bool,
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
            // The split helper's own answer union carries the optional
            // field's members beside parse_err, so a `?` over
            // `int | parse_err` self-peels there (every member already
            // propagates); the staged narrow refuses the wrong shape at
            // statement position over the bound optional instead. The
            // single body and the enum arms keep the `?`: their answer
            // unions carry no scalar member, and the peeled read is
            // what the construction's argument store lowers.
            if staged {
                return Some((read, true));
            }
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
    path: &WalkPath,
) -> Option<(Vec<Stmt>, Expr)> {
    let binder = fresh_binder(fresh, "o");
    let inner = fresh_binder(fresh, "j");
    let (rows, value) = list_read(
        element, &inner, mint, fresh, span, part, what, driver, fail, diags, path,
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
    path: &WalkPath,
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
    let array_call = member_call_at(
        array_source,
        "dec_array",
        presenting_span(span, span, mint),
        Vec::new(),
        mint,
    );
    // The array read stays a `?` peel: the loop body's reads need the
    // array's peeled type, and the checker's refinements clear at loop
    // entry, so a pre-loop narrow could not carry them. The array's own
    // wrong shape answers the reader's parse_err (position-only, a
    // failure naming no member of its own); the elements compose their
    // member paths below.
    let read_array = Expr::Try {
        span: mint.span(),
        expr: Box::new(array_call),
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
    // The element's own path: the route's path with the loop index
    // attached (`key[i]`), composed at runtime off the const copy the
    // affine discipline lets a loop body capture.
    let element_index = fresh_binder(fresh, "c");
    let index_read = path_expr(&index, mint.span());
    let mut loop_body = vec![
        local(mint, &at, elem, false),
        local(mint, &element_index, index_read, false),
    ];
    let element_path = WalkPath::Runtime {
        prefix: Box::new(path.clone()),
        index: element_index,
    };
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
            false,
            diags,
            &element_path,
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
            element,
            &at,
            mint,
            fresh,
            span,
            part,
            what,
            driver,
            fail,
            false,
            diags,
            &element_path,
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
                only, "v", mint, &mut fresh, driver, fail, diags, "",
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
/// `prefix` is the member path the payload sits under (the case's own
/// name keying it among several payloads, empty for the sole payloaded
/// case's bare shape), composing every payload failure site's path.
#[allow(clippy::too_many_arguments)]
fn case_decode_arm(
    case: &EnumCase,
    source: &str,
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    driver: &str,
    fail: &str,
    diags: &mut Vec<Diagnostic>,
    prefix: &str,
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
                prefix,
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
                let item_path = WalkPath::Key(join_key_tuple(prefix, index));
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
                    false,
                    diags,
                    &item_path,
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
        let decode = case_decode_arm(
            case,
            &member,
            mint,
            fresh,
            driver,
            fail,
            diags,
            &case.name.name,
        )?;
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

/// The tuple payload item's composed member path: the case's own key
/// with the position attached (`Case[2]`, bare `[2]` for a sole
/// payloaded case's bare shape).
fn join_key_tuple(prefix: &str, index: usize) -> String {
    if prefix.is_empty() { format!("[{index}]") } else { format!("{prefix}[{index}]") }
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
/// the `is parse_err` narrow joining the inner failure's own member
/// path under this walk's key, the binder answering.
fn member_decode(
    mint: &mut Mint<'_>,
    fresh: &mut usize,
    call: Expr,
    path: &WalkPath,
) -> (Vec<Stmt>, Expr) {
    let binder = fresh_binder(fresh, "r");
    let narrow = join_err_test(mint, &binder, path, fresh);
    let stmts = vec![local(mint, &binder, call, false), narrow];
    (stmts, path_expr(&binder, mint.span()))
}

/// `if <name> is none { return parse_err(pos: 0, path: "<key>") }` —
/// the missing member's refusal naming the member it sat under.
fn keyed_none_test(mint: &mut Mint<'_>, name: &str, key_path: &str) -> Stmt {
    let answer = parse_err_at(mint, key_path);
    narrow_return(mint, name, "none", answer)
}

/// `if <name> is parse_err { return parse_err(pos: <name>.pos, path:
/// <path>) }` — the reader-backed route's refusal: the reader's own
/// failure names no member, so the walk's composed path is the whole
/// answer.
fn keyed_err_test(mint: &mut Mint<'_>, name: &str, path: &WalkPath) -> Stmt {
    let pos_read = member_read(mint, name, "pos");
    let composed = path.expr(mint);
    let args = vec![
        CallArg {
            span: mint.span(),
            name: Some(Ident {
                span: mint.span(),
                name: "pos".to_owned(),
            }),
            value: pos_read,
        },
        CallArg {
            span: mint.span(),
            name: Some(Ident {
                span: mint.span(),
                name: "path".to_owned(),
            }),
            value: composed,
        },
    ];
    let answer = parse_err_call(mint, args);
    narrow_return(mint, name, "parse_err", answer)
}

/// `if <name> is parse_err { const <prefix> = <path>; return
/// parse_err(pos: <name>.pos, path: if <name>.path == "" { <prefix> }
/// else { <prefix> + "." + <name>.path }) }` — the inner walk's
/// composed member path joined under this walk's key; the empty inner
/// path joining bare (a document-shape failure names no member of its
/// own). The prefix rides one local so a runtime composition (the
/// list routes' index segments) mints its `str` call exactly once —
/// two embeds would clone the use node and key two resolutions into
/// one span.
fn join_err_test(mint: &mut Mint<'_>, name: &str, path: &WalkPath, fresh: &mut usize) -> Stmt {
    let prefix = fresh_binder(fresh, "p");
    let prefix_composed = path.expr(mint);
    let prefix_local = local(mint, &prefix, prefix_composed, false);
    let cond_left = member_read(mint, name, "path");
    let dotted_right = member_read(mint, name, "path");
    let dot = key_literal(mint, ".");
    let prefix_read = path_expr(&prefix, mint.span());
    let dotted_head = add_expr(mint, prefix_read, dot);
    let dotted = add_expr(mint, dotted_head, dotted_right);
    let bare = path_expr(&prefix, mint.span());
    let empty = key_literal(mint, "");
    let composed = Expr::If {
        span: mint.span(),
        cond: Box::new(Expr::Binary {
            span: mint.span(),
            op: BinaryOp::Eq,
            left: Box::new(cond_left),
            right: Box::new(empty),
        }),
        then: block_of(mint, bare),
        else_: Some(Box::new(Expr::Block(block_of(mint, dotted)))),
    };
    let pos_read = member_read(mint, name, "pos");
    let args = vec![
        CallArg {
            span: mint.span(),
            name: Some(Ident {
                span: mint.span(),
                name: "pos".to_owned(),
            }),
            value: pos_read,
        },
        CallArg {
            span: mint.span(),
            name: Some(Ident {
                span: mint.span(),
                name: "path".to_owned(),
            }),
            value: composed,
        },
    ];
    let answer = parse_err_call(mint, args);
    let ret = expr_stmt(Expr::Return {
        span: mint.span(),
        expr: Some(Box::new(answer)),
    });
    expr_stmt(Expr::If {
        span: mint.span(),
        cond: Box::new(Expr::Is {
            span: mint.span(),
            expr: Box::new(path_expr(name, mint.span())),
            ty: Box::new(name_type(mint, "parse_err")),
        }),
        then: BlockExpr {
            span: mint.span(),
            stmts: vec![prefix_local, ret],
            trailing_trivia: Vec::new(),
        },
        else_: None,
    })
}

/// `if <name> is <member> { return <answer> }` — the decode walk's
/// early-exit narrow, the statement position the value routes need.
fn narrow_return(mint: &mut Mint<'_>, name: &str, member: &str, answer: Expr) -> Stmt {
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
                expr: Some(Box::new(answer)),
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
