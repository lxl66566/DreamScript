//! The instance discovery: the just-planned entries walked so every lambda and spawn site mints its
//! record and every generic entry plans the bodies its sites enter.

use super::*;

/// Collects one frame's runtime-evidence demands, in body order: every
/// trait-method call whose receiver's checked type is the body's own
/// bound type variable (the checker satisfied it through the body's
/// in-scope bound, so no solved instance records there), plus every
/// generic callee's own demands the site's record answers in the
/// runtime form (below). Value-site lambda and spawned subtrees stay
/// in — their demands ride the child's own entry words (a lambda's
/// capture block, a spawned child's entry argument area), staged from
/// this frame's evidence slots at the construction or spawn site.
/// The plan-time discovery: one item's just-planned entries walked in
/// order before any body lowers. Every lambda-value and spawn site mints
/// its record into the table, and every call entering a free generic fn
/// plans the body it enters — an instance over the site's solved shape,
/// or the ONE body where the site still names a variable. Each record
/// lands after the entry holding its site, so one item's block stays
/// contiguous and append-stable — and the ambient's prefix (items,
/// deinits, their records, and instances alike) is a pure function of the
/// ambient's own trees, the property the served splice pins its bytes
/// against. The walk that reaches a site reads the plan's answer instead
/// of planning, so discovery and lowering hold one truth; a site the walk
/// reaches with no plan answer is the drift the discovery and the walk's
/// routing disagree on, refused loud at the site.
pub(crate) fn discover_item(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    first: usize,
) -> Result<(), LowerError> {
    let last = plan.functions.len();
    for at in first..last {
        instance::walk_entry(
            plan,
            found,
            u32::try_from(at).expect("function index fits u32"),
        )?;
    }
    Ok(())
}

/// The discovery's shared inputs beyond the plan: the analyzed package,
/// the type lens the entering sites substitute under, and the structs
/// whose declaration carries a deinit (a deinit-carrying substitution
/// keys an instance by the struct itself).
pub(crate) struct Discovery<'a, 't> {
    pub(crate) analyzed: &'a Analyzed,
    pub(crate) types: &'t mut crate::types::Types<'a>,
    pub(crate) deinits: &'a HashSet<DefId>,
    /// The active `for comptime` copy path while the walk descends one
    /// copy's body, outer-to-inner copy indices; empty outside one.
    /// Every span-keyed record read routes through it: inside a copy
    /// the checker's facts live in the per-copy tables.
    pub(crate) comptime_path: Vec<u32>,
    /// The enclosing `for comptime` loops' (loop span, record binder
    /// span) pairs, innermost last: a record minted inside a copy
    /// inherits them, so the synthesized body resolves its record
    /// binder reads through the same loops the minting copy does.
    pub(crate) comptime_stack: Vec<(Span, Span)>,
    /// The per-instance expansion the walk descends (the walked fn's
    /// definition and solved arguments), set from the planned entry
    /// `walk_entry` lowers; `None` outside one.
    pub(crate) comptime_instance: Option<Rc<ds_check::type_of::InstanceScope>>,
}

/// The discovery walk's threaded context: the enclosing entry's table
/// index, its declared bounds, and the instantiation it lowers under —
/// the facts a nested record's own sites inherit, exactly as the
/// walking frame's state once fed the mint.
pub(in crate::func) struct MintCtx<'a> {
    pub(in crate::func) enclosing: u32,
    pub(in crate::func) bounds: Rc<HashMap<String, HashSet<TraitId>>>,
    pub(in crate::func) subst: Option<Rc<Subst>>,
    pub(in crate::func) res: &'a Resolutions,
    /// The replayed body this walk descends, when the walked entry is
    /// one of a linked generic fn's: the plan-side dispatch reads route
    /// its decoded bundle ahead of the analyzed tables.
    pub(in crate::func) replay: Option<&'a ReplayBody>,
}

/// The facts one minted record inherits from its site: the enclosing
/// entry, the declared bounds, the substitution, and the active `for
/// comptime` copy — the mint key's third component and the seed the
/// synthesized body's per-copy record reads start from.
pub(crate) struct MintScope {
    pub(super) enclosing: u32,
    pub(super) bounds: Rc<HashMap<String, HashSet<TraitId>>>,
    pub(super) subst: Option<Rc<Subst>>,
    pub(super) comptime_path: Vec<u32>,
    pub(super) comptime_stack: Vec<(Span, Span)>,
}

impl MintCtx<'_> {
    /// The mint scope this site mints under.
    pub(super) fn scope(&self, found: &Discovery<'_, '_>) -> MintScope {
        MintScope {
            enclosing: self.enclosing,
            bounds: self.bounds.clone(),
            subst: self.subst.clone(),
            comptime_path: found.comptime_path.clone(),
            comptime_stack: found.comptime_stack.clone(),
        }
    }
}

/// The runtime-evidence demands one minted record's body stages: empty
/// outside a bounds-carrying body, the propagated pairs inside one — the
/// same rule the minting walk applied at the site.
pub(super) fn mint_evidence(
    plan: &Plan,
    analyzed: &Analyzed,
    ctx: &MintCtx,
    body: &Expr,
) -> Rc<Vec<RuntimePair>> {
    if ctx.bounds.is_empty() {
        return Rc::new(Vec::new());
    }
    Rc::new(runtime_pairs(
        analyzed,
        ctx.res,
        ctx.replay,
        &ctx.bounds,
        body,
        &plan.demands,
    ))
}

/// The spawned child's answer type: the body's checked value, the
/// spawn's own type where the body diverges or answers nothing — the
/// same derivation the spawning walk applied at the site.
pub(super) fn spawn_return(
    analyzed: &Analyzed,
    replay: Option<&ReplayBody>,
    instance: Option<&ds_check::type_of::InstanceScope>,
    path: &[u32],
    span: Span,
    body: &BlockExpr,
) -> Option<Ty> {
    let at = |span: Span| {
        copy_record_at(&analyzed.checked, instance, path, span)
            .and_then(|rec| rec.val)
            .or_else(|| {
                replay
                    .and_then(|replay| replay.records.expr_types.get(&span))
                    .copied()
            })
            .or_else(|| analyzed.checked.expr_types.get(&span).copied())
    };
    let answer = at(body.span);
    let usable = answer
        .is_some_and(|val| !val.diverges && !analyzed.decls.universe.members(val.ty).is_empty());
    if usable {
        return answer.map(|val| val.ty);
    }
    at(span).map(|val| val.ty)
}

/// The enclosing bindings one lambda or spawned block captures, as the
/// body lowering them reads the types: under an instantiation each
/// capture's type is the substituted one, and inside a `for comptime`
/// copy the fact comes from the copy's own record.
pub(super) fn captures_under(
    found: &mut Discovery<'_, '_>,
    subst: Option<&Rc<Subst>>,
    lambda: &Expr,
    res: &Resolutions,
    replay: Option<&ReplayBody>,
) -> Result<Vec<(Span, Ty)>, LowerError> {
    let binder_ty = |span: Span| binder_ty_at(found, replay, span);
    let captures = collect_captures(lambda, res, &binder_ty);
    let Some(subst) = subst else {
        return Ok(captures);
    };
    captures
        .into_iter()
        .map(|(span, ty)| Ok((span, found.types.substitute(subst, ty, span)?)))
        .collect()
}

/// One binder's declared type as the plan-side walks read it: a
/// copy-local binding's fact lives in the per-copy tables, the
/// body-wide table holding the rest. A `for comptime` record binder
/// declares no runtime word — its uses project a member constant — so
/// it never joins a capture list.
pub(super) fn binder_ty_at(
    found: &Discovery<'_, '_>,
    replay: Option<&ReplayBody>,
    span: Span,
) -> Option<Ty> {
    if found
        .comptime_stack
        .iter()
        .any(|(_, binder)| *binder == span)
    {
        return None;
    }
    copy_record_at(
        &found.analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        span,
    )
    .and_then(|rec| rec.binder)
    .or_else(|| {
        replay
            .and_then(|replay| replay.records.binders.get(&span))
            .copied()
    })
    .or_else(|| found.analyzed.checked.binders.get(&span).copied())
    .map(|fact| fact.ty)
}

/// Whether the checked walk marked the span a block-local `fn`'s own
/// name: the replay-routed read beside the analyzed table.
pub(super) fn self_fns_contains(
    found: &Discovery<'_, '_>,
    replay: Option<&ReplayBody>,
    span: Span,
) -> bool {
    replay.is_some_and(|replay| replay.records.self_fns.contains(&span))
        || found.analyzed.checked.self_fns.contains(&span)
}

/// Whether this call site inlines its last lambda argument instead of
/// staging it as a hosted callable: the `.err`/`.ok` handlers and the
/// extraction family's lambda-taking members (`unwrap_or_else`,
/// `map_err`) lower the lambda's body at the call site, so the lambda
/// node itself never mints. The routing reads the same resolution rows
/// and declaration tables the call walk reads.
pub(super) fn inlines_lambda_arg(
    found: &Discovery<'_, '_>,
    plan: &Plan,
    res: &Resolutions,
    replay: Option<&ReplayBody>,
    callee: &Expr,
    call_span: Span,
) -> bool {
    if let Expr::Field { name, .. } = callee
        && matches!(res.get(name.span), Some(Res::Handler))
    {
        return true;
    }
    let def = match callee {
        Expr::Path { span, .. } => match res.get(*span) {
            Some(Res::Def(def)) => Some(*def),
            _ => None,
        },
        Expr::Field { name, .. } => match res.get(name.span) {
            Some(Res::Dot(DotRes::Free { func, fed_param: 0 }))
                if !member_routed(found, replay, call_span) =>
            {
                Some(*func)
            },
            Some(Res::Dot(DotRes::Module { func })) => Some(*func),
            _ => None,
        },
        _ => None,
    };
    extraction_lambda_taker(found.analyzed, plan, def)
}

/// Whether `def` is the extraction family's lambda-taking shape: the
/// compiler-wired @std identity, the two-parameter generic signature,
/// and the member whose handler runs on the handled side.
pub(super) fn extraction_lambda_taker(
    analyzed: &Analyzed,
    plan: &Plan,
    def: Option<DefId>,
) -> bool {
    let Some(def) = def else {
        return false;
    };
    let std_shape = match analyzed.package.foreign().get(&def) {
        Some(entry) => entry.std,
        None => plan.index_of(def).is_none(),
    };
    if !std_shape {
        return false;
    }
    let Some(sig) = analyzed.decls.fns.get(&def) else {
        return false;
    };
    if sig.generics.is_empty() || sig.params.len() != 2 {
        return false;
    }
    matches!(
        Extraction::of_name(&analyzed.package.def(def).name),
        Some(Extraction::UnwrapOrElse | Extraction::MapErr)
    )
}

/// The copy record at one span for the plan-side walks: inside an
/// active `for comptime` copy the checker's facts live in the
/// per-copy tables — the active expansion's instance records first,
/// the once-check's copies second, each walking the path's prefixes
/// longest-first after its exact row so a record read inside a nested
/// copy answers the innermost enclosing copy that declared it. The
/// lowering's own lens reads the same precedence, so the plan and the
/// walk hold one truth.
pub(in crate::func) fn copy_record_at<'a>(
    checked: &'a ds_check::type_of::Checked,
    instance: Option<&ds_check::type_of::InstanceScope>,
    path: &[u32],
    span: Span,
) -> Option<&'a ds_check::type_of::CopyRecords> {
    if path.is_empty() {
        return None;
    }
    if let Some((body, args)) = instance {
        if let Some(rec) = checked.comptime_instance_records.get(&(
            body.clone(),
            Rc::clone(args),
            path.to_vec(),
            span,
        )) {
            return Some(rec);
        }
        for depth in (0..path.len() - 1).rev() {
            if let Some(rec) = checked.comptime_instance_records.get(&(
                body.clone(),
                Rc::clone(args),
                path[..=depth].to_vec(),
                span,
            )) {
                return Some(rec);
            }
        }
    }
    if let Some(rec) = checked.comptime_records.get(&(path.to_vec(), span)) {
        return Some(rec);
    }
    for depth in (0..path.len() - 1).rev() {
        if let Some(rec) = checked
            .comptime_records
            .get(&(path[..=depth].to_vec(), span))
        {
            return Some(rec);
        }
    }
    None
}

/// The record binder's span one `for comptime` pattern binds: the
/// loop stack's second component, the same span the lowering's copy
/// walk pushes. A destructuring pattern binds no record (the checker and
/// the lowering refuse it there), so the loop's own span stands in.
pub(super) fn loop_binder_span(pat: &Pattern, loop_span: Span) -> Span {
    match pat {
        Pattern::Binding { span, .. } => *span,
        _ => loop_span,
    }
}

/// The copy count of the `for comptime` loop at `span` under the
/// enclosing copy path `parent`, the same precedence the lowering's
/// `comptime_loop_info` reads: a nested `fields(f.type)` projection
/// first, then the active expansion's instance record, then the
/// once-check's table. `None` walks the body once with no copy path — a
/// per-instance loop at a body lowering over its own variables, whose
/// facts no plan record carries (the lowering refuses the loop loudly
/// there).
pub(super) fn loop_copy_count(
    checked: &ds_check::type_of::Checked,
    instance: Option<&ds_check::type_of::InstanceScope>,
    parent: &[u32],
    span: Span,
) -> Option<usize> {
    let scope = instance.map(|(body, args)| (body.clone(), Rc::clone(args)));
    if let Some(info) = checked
        .comptime_nested_loops
        .get(&(scope, parent.to_vec(), span))
    {
        return Some(info.fields.len());
    }
    if let Some((body, args)) = instance
        && let Some(info) =
            checked
                .comptime_instance_loops
                .get(&(body.clone(), Rc::clone(args), span))
    {
        return Some(info.fields.len());
    }
    let info = checked.comptime_loops.get(&span)?;
    if info.per_instance.is_some() {
        return None;
    }
    Some(info.fields.len())
}

/// The plan-side dispatch reads over the active copy view: a
/// copy-local site's records are per-copy facts the body-wide tables
/// never hold.
fn copy_trait_call(
    found: &Discovery<'_, '_>,
    replay: Option<&ReplayBody>,
    span: Span,
) -> Option<TraitCall> {
    copy_record_at(
        &found.analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        span,
    )
    .and_then(|rec| rec.trait_call.clone())
    .or_else(|| {
        replay
            .and_then(|replay| replay.records.trait_calls.get(&span))
            .cloned()
    })
    .or_else(|| found.analyzed.checked.trait_calls.get(&span).cloned())
}

fn copy_inherent_call(
    found: &Discovery<'_, '_>,
    replay: Option<&ReplayBody>,
    span: Span,
) -> Option<MethodId> {
    copy_record_at(
        &found.analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        span,
    )
    .and_then(|rec| rec.inherent_call)
    .or_else(|| {
        replay
            .and_then(|replay| replay.records.inherent_calls.get(&span))
            .copied()
    })
    .or_else(|| found.analyzed.checked.inherent_calls.get(&span).copied())
}

fn copy_hole_show(
    found: &Discovery<'_, '_>,
    replay: Option<&ReplayBody>,
    span: Span,
) -> Option<MethodId> {
    copy_record_at(
        &found.analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        span,
    )
    .and_then(|rec| rec.hole_show)
    .or_else(|| {
        replay
            .and_then(|replay| replay.records.hole_show.get(&span))
            .copied()
    })
    .or_else(|| {
        found
            .analyzed
            .checked
            .hole_show_dispatches
            .get(&span)
            .copied()
    })
}

/// Whether the checker routed one dot-call onto the member tier: a
/// trait or inherent dispatch record answers at the call span (the
/// copy's own record inside a copy, the decoded bundle's inside a
/// replayed body). The free-tier fallback reads the same test, so a
/// routed dot-call never plans a free fn body.
pub(in crate::func) fn member_routed(
    found: &Discovery<'_, '_>,
    replay: Option<&ReplayBody>,
    call_span: Span,
) -> bool {
    copy_trait_call(found, replay, call_span).is_some()
        || copy_inherent_call(found, replay, call_span).is_some()
}

/// The pre-order discovery walk itself.
pub(in crate::func) fn discover_expr(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    ctx: &MintCtx,
    e: &Expr,
) -> Result<(), LowerError> {
    match e {
        Expr::Lambda { generics, body, .. } => {
            if !generics.is_empty() {
                return Ok(()); // the walk refuses a generic lambda value; nothing inside it lowers
            }
            let evidence = mint_evidence(plan, found.analyzed, ctx, body);
            let captures = captures_under(found, ctx.subst.as_ref(), e, ctx.res, ctx.replay)?;
            let index = plan.push_lambda(ctx.scope(found), e, Rc::new(captures), evidence);
            let nested = MintCtx {
                enclosing: index,
                bounds: ctx.bounds.clone(),
                subst: ctx.subst.clone(),
                res: ctx.res,
                replay: ctx.replay,
            };
            discover_expr(plan, found, &nested, body)?;
        },
        Expr::Spawn { span, body } => {
            let Some(ret) = spawn_return(
                found.analyzed,
                ctx.replay,
                found.comptime_instance.as_deref(),
                &found.comptime_path,
                *span,
                body,
            ) else {
                return Ok(()); // no checked answer: the walk's own refusal owns the site
            };
            let ret = match &ctx.subst {
                Some(subst) => found.types.substitute(subst, ret, *span)?,
                None => ret,
            };
            let evidence = mint_evidence(plan, found.analyzed, ctx, &Expr::Block(body.clone()));
            let captures = captures_under(
                found,
                ctx.subst.as_ref(),
                &Expr::Block(body.clone()),
                ctx.res,
                ctx.replay,
            )?;
            let index = plan.push_spawn(ctx.scope(found), e, Rc::new(captures), ret, evidence);
            let nested = MintCtx {
                enclosing: index,
                bounds: ctx.bounds.clone(),
                subst: ctx.subst.clone(),
                res: ctx.res,
                replay: ctx.replay,
            };
            discover_block(plan, found, &nested, body)?;
        },
        Expr::Call {
            span,
            callee,
            args,
            trailing,
            ..
        } => {
            let inlines = inlines_lambda_arg(found, plan, ctx.res, ctx.replay, callee, *span);
            // A call entering a free generic fn plans the body it enters
            // before anything lowers: the instance over the site's solved
            // shape, or the ONE body of a site still naming a variable.
            instance::enter_site(plan, found, ctx, callee, *span)?;
            // A dispatch the checker solved onto a generic impl's member
            // body plans that body the same way: an instance over the
            // receiver's solved shape, the ONE body where the site still
            // names a variable. An interpolation hole's implicit `show`
            // dispatch carries its records at the hole's own span, so the
            // text arm below feeds those sites here too.
            let recv_span = match &**callee {
                Expr::Field { recv, .. } => Some(recv.span()),
                _ => None,
            };
            if !member::enter_member_site(plan, found, ctx, *span, recv_span)? {
                // The seats the checker's records miss: a bound-variable
                // receiver satisfied through the walking body's own bound.
                // Under a per-instance copy the serving member's per-shape
                // body plans here, and the copy's re-seated dispatch
                // enters it; the ONE body's walk plans nothing.
                member::enter_assumption_site(plan, found, ctx, callee, *span)?;
            }
            // The callee first, in the receiver-first order the walk
            // stages its arguments: a dot-call's receiver holds whole
            // call shapes (the fluent spelling `xs.map(f).len()`), and
            // the lambdas and spawns inside them mint here exactly
            // where the walk lowers them — callee shapes the walk
            // refuses (a computed callee) lower no module, so their
            // records never reach a table. A plain path callee holds no
            // value: a bound extern called directly keeps no callable
            // word, so the callee position never mints its stub.
            discover_callee(plan, found, ctx, callee)?;
            let mut effective: Vec<&Expr> = args.iter().map(|arg| &arg.value).collect();
            if let Some(block) = trailing {
                effective.push(block);
            }
            let last_inlined = inlines
                && effective
                    .last()
                    .is_some_and(|arg| matches!(arg, Expr::Lambda { .. }));
            for (at, arg) in effective.iter().enumerate() {
                if last_inlined && at + 1 == effective.len() {
                    if let Expr::Lambda { body, .. } = arg {
                        discover_expr(plan, found, ctx, body)?;
                    }
                } else {
                    discover_expr(plan, found, ctx, arg)?;
                }
            }
        },
        Expr::Paren { inner, .. }
        | Expr::Unary { expr: inner, .. }
        | Expr::Is { expr: inner, .. }
        | Expr::Try { expr: inner, .. } => discover_expr(plan, found, ctx, inner)?,
        Expr::Binary { left, right, .. }
        | Expr::Range {
            start: left,
            end: right,
            ..
        }
        | Expr::Assign { left, right, .. } => {
            discover_expr(plan, found, ctx, left)?;
            discover_expr(plan, found, ctx, right)?;
        },
        Expr::Str { parts, .. } => {
            for part in parts {
                if let StrPart::Expr { expr, .. } = part {
                    discover_expr(plan, found, ctx, expr)?;
                }
                // An interpolation hole's implicit `show` dispatch is a
                // member site the checker recorded at the hole's own span:
                // plan the body it enters like any call site.
                let hole_span = match part {
                    StrPart::Expr { span, .. } | StrPart::Ident { span, .. } => Some(*span),
                    StrPart::Text { .. } => None,
                };
                if let Some(hole_span) = hole_span
                    && copy_hole_show(found, ctx.replay, hole_span).is_some()
                {
                    let recv_span = match part {
                        StrPart::Expr { expr, .. } => Some(expr.span()),
                        StrPart::Ident { name, .. } => Some(name.span),
                        StrPart::Text { .. } => None,
                    };
                    member::enter_member_site(plan, found, ctx, hole_span, recv_span)?;
                }
            }
        },
        Expr::Struct { fields, .. } => {
            for (_, value) in fields {
                if let Some(value) = value {
                    discover_expr(plan, found, ctx, value)?;
                }
            }
        },
        Expr::Tuple { items, .. } | Expr::List { items, .. } => {
            for item in items {
                discover_expr(plan, found, ctx, item)?;
            }
        },
        Expr::Field { recv, .. } => discover_expr(plan, found, ctx, recv)?,
        Expr::FieldKey { recv, name, .. } => {
            discover_expr(plan, found, ctx, recv)?;
            discover_expr(plan, found, ctx, name)?;
        },
        Expr::Index { recv, index, .. } => {
            discover_expr(plan, found, ctx, recv)?;
            discover_expr(plan, found, ctx, index)?;
        },
        Expr::MapApply { key, value, .. } => {
            discover_expr(plan, found, ctx, key)?;
            discover_expr(plan, found, ctx, value)?;
        },
        Expr::If {
            cond, then, else_, ..
        } => {
            discover_expr(plan, found, ctx, cond)?;
            discover_block(plan, found, ctx, then)?;
            if let Some(else_) = else_ {
                discover_expr(plan, found, ctx, else_)?;
            }
        },
        Expr::Match {
            scrutinee, arms, ..
        } => {
            discover_expr(plan, found, ctx, scrutinee)?;
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    discover_expr(plan, found, ctx, guard)?;
                }
                discover_expr(plan, found, ctx, &arm.body)?;
            }
        },
        Expr::While { cond, body, .. } => {
            discover_expr(plan, found, ctx, cond)?;
            discover_block(plan, found, ctx, body)?;
        },
        Expr::For {
            span,
            pat,
            iter,
            body,
            comptime,
            ..
        } => {
            discover_expr(plan, found, ctx, iter)?;
            // The comptime expansion loop descends one copy per
            // projected field, the copy path keying every record read
            // inside — the same expansion the lowering runs, so a
            // copy-local site plans the body it enters from the copy's
            // own records. A per-instance loop at a body lowering over
            // its own variables walks once: its facts are a
            // per-instance record no plan carries there.
            if *comptime
                && let Some(copies) =
                    loop_copy_count(
                        &found.analyzed.checked,
                        found.comptime_instance.as_deref(),
                        &found.comptime_path,
                        *span,
                    )
            {
                let binder = loop_binder_span(pat, *span);
                for index in 0..copies {
                    found
                        .comptime_path
                        .push(u32::try_from(index).expect("copy index fits u32"));
                    found.comptime_stack.push((*span, binder));
                    discover_expr(plan, found, ctx, body)?;
                    found.comptime_stack.pop();
                    found.comptime_path.pop();
                }
                return Ok(());
            }
            discover_expr(plan, found, ctx, body)?;
        },
        Expr::Return { expr, .. } => {
            if let Some(expr) = expr {
                discover_expr(plan, found, ctx, expr)?;
            }
        },
        Expr::Nursery { body, .. } | Expr::Defer { body, .. } => {
            discover_block(plan, found, ctx, body)?;
        },
        Expr::Block(block) => discover_block(plan, found, ctx, block)?,
        Expr::Path { path, .. } => {
            // A value-used bound extern mints its callable-value stub at
            // the plan seam: one synthetic one-CALL entry per extern,
            // every value site's plain function word naming it. The
            // mint keys by the extern's definition, so a repeated site
            // shares the record — the same one-truth discipline the
            // lambda mint keeps.
            if let Some((def, span)) = bound_value_def(found, ctx, path) {
                mint_bound_stub(plan, found, ctx, def, span);
            }
        },
        Expr::Literal { .. }
        | Expr::RawStr { .. }
        | Expr::FnType { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        // a conversion placeholder mints nothing
        | Expr::Invalid(_) => {},
    }
    Ok(())
}

/// The descent over one call's callee expression: `discover_expr`
/// except a plain path never mints a callable-value stub — the callee
/// position is the direct call's own, no word the runtime half stages.
pub(in crate::func) fn discover_callee(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    ctx: &MintCtx,
    callee: &Expr,
) -> Result<(), LowerError> {
    if matches!(callee, Expr::Path { .. }) {
        return Ok(());
    }
    discover_expr(plan, found, ctx, callee)
}

/// The bound extern one plain path's value use names: the resolved
/// definition whose signature declares a bind target. `None` for every
/// other name — and for the path in a callee position, which the call
/// arm's descent never reaches here.
fn bound_value_def(found: &Discovery<'_, '_>, ctx: &MintCtx, path: &Path) -> Option<(DefId, Span)> {
    let last = path.segments.last()?;
    let Res::Def(def) = ctx.res.get(last.span)? else {
        return None;
    };
    found
        .analyzed
        .decls
        .fns
        .get(def)
        .filter(|sig| sig.bind.is_some())
        .map(|_| (*def, last.span))
}

/// Mints one bound extern's callable-value stub, the walk's plan-side
/// answer: the first value site pushes the entry, every later one
/// shares it. The signature comes from the site's own checked fn type
/// (the checker records no def type for a bodiless extern); a site
/// whose type names no function keeps today's refusal at its lowering.
fn mint_bound_stub(
    plan: &mut Plan,
    found: &Discovery<'_, '_>,
    ctx: &MintCtx,
    def: DefId,
    site: Span,
) {
    if plan.bound_stub_of(def).is_some() {
        return;
    }
    let site_ty = copy_record_at(
        &found.analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        site,
    )
    .and_then(|rec| rec.val)
    .or_else(|| {
        ctx.replay
            .and_then(|replay| replay.records.expr_types.get(&site))
            .copied()
    })
    .or_else(|| found.analyzed.checked.expr_types.get(&site).copied())
    .map(|val| val.ty);
    let Some(site_ty) = site_ty else {
        return;
    };
    let Some((params, ret)) = fn_sig_of(&found.analyzed.decls.universe, site_ty) else {
        return;
    };
    let name = format!("{}$stub", found.analyzed.package.def(def).name);
    plan.push_bound_stub(def, name, site, Rc::from(params), ret);
}

/// One block's statements, in source order.
pub(super) fn discover_block(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    ctx: &MintCtx,
    block: &BlockExpr,
) -> Result<(), LowerError> {
    for stmt in &block.stmts {
        discover_stmt(plan, found, ctx, stmt)?;
    }
    Ok(())
}

/// One statement: a binding's initializer or an expression.
pub(super) fn discover_stmt(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    ctx: &MintCtx,
    stmt: &Stmt,
) -> Result<(), LowerError> {
    match &stmt.kind {
        StmtKind::Local(local) => discover_expr(plan, found, ctx, &local.init),
        // A block-local `fn` mints at its declaration's span inside the
        // entry holding the statement, the lambda-value site's own
        // discipline; its captures skip the declaration's own name (that
        // one is the fn's frame identity, never a capture of itself).
        StmtKind::Fn(f) => {
            if !f.generics.is_empty() {
                return Ok(()); // the statement's walk refuses the generic fn value; nothing inside it lowers
            }
            let Some(synth) = Expr::fn_decl_lambda(f) else {
                return Ok(()); // the grammar keeps a statement's body present
            };
            let evidence = mint_evidence(plan, found.analyzed, ctx, &synth);
            let mut captures =
                captures_under(found, ctx.subst.as_ref(), &synth, ctx.res, ctx.replay)?;
            captures.retain(|(bind, _)| !self_fns_contains(found, ctx.replay, *bind));
            let index = plan.push_lambda(ctx.scope(found), &synth, Rc::new(captures), evidence);
            let nested = MintCtx {
                enclosing: index,
                bounds: ctx.bounds.clone(),
                subst: ctx.subst.clone(),
                res: ctx.res,
                replay: ctx.replay,
            };
            // the descent enters the synthesized body directly: routing
            // it through the lambda arm would mint the record twice
            let Expr::Lambda { body, .. } = &synth else {
                unreachable!("the fn statement's synth is a lambda shape");
            };
            discover_expr(plan, found, &nested, body)?;
            Ok(())
        },
        StmtKind::Expr(expr) => discover_expr(plan, found, ctx, expr),
    }
}
