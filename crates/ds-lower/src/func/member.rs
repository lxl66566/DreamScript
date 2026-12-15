//! Per-shape instantiation of generic impl members: the plan
//! registration, the ONE Raw-word body, the shape-keyed instances, and
//! the discovery hooks that plan them.
//!
//! A generic impl's member body holds no table entry of its own. Every
//! call site entering it plans the body it needs before anything
//! lowers: an instance over the types the site's receiver solved for
//! the impl's head pattern, or the ONE Raw-word body where the site
//! still names a variable (a call from inside a body that lowers over
//! its variables' Raw words). A member whose runtime-evidence demands
//! some other body serves also keeps its ONE body planned at its own
//! declaration — the runtime form dispatches through evidence chains
//! whose objects name table entries, and the chain's entering site may
//! sit far from the member's own item, so the body plans where the
//! declaration guarantees it: the plan stays a pure function of the
//! trees, which is what the served splice pins. The exception is the
//! member whose body holds a per-instance `for comptime` loop: its ONE
//! shape refuses at emission unconditionally, so when the checker has
//! seeded a concrete expansion for the member the declaration plans
//! nothing — the demand defers, the runtime-evidence chains serve the
//! bodies the checked bound answers name (a per-shape instance by the
//! demand's answered shape, or the serving impl's own declared body),
//! and only a site still naming a variable plans the ONE body, whose
//! loop refuses at the seeding site's blame. A chain with no body to
//! name refuses at its bake.

use super::*;

/// Whether the member body keeps no lowerable ONE shape: it holds a
/// `for comptime` loop the once-check marked per-instance, whose
/// projected fields are a fact of each concrete entering shape, so the
/// ONE Raw-word body refuses at its own emission no matter what names
/// it.
pub(crate) fn member_body_is_per_instance_only(analyzed: &Analyzed, span: Span) -> bool {
    analyzed.checked.comptime_loops.iter().any(|(&at, info)| {
        info.per_instance.is_some()
            && at.file == span.file
            && at.start >= span.start
            && at.end <= span.end
    })
}

/// Whether the declaration-side demand plan defers for one generic
/// impl's member: the body holds a per-instance `for comptime` loop
/// (its ONE Raw-word shape refuses at emission no matter what names
/// it), and the checker seeded at least one concrete expansion for this
/// member — a dispatch site entered a shape, the per-shape bodies lower
/// for it, and the runtime-evidence chains answer at the seams that
/// read them. A member with no seeded shape keeps the declaration-side
/// plan: the ONE body is the only body the program holds, and its loop
/// refuses naming the transit door.
pub(crate) fn member_one_body_defers(
    analyzed: &Analyzed,
    impl_site: Span,
    member: &str,
    body: &BlockExpr,
) -> bool {
    let holds_loop = member_body_is_per_instance_only(analyzed, body.span);
    holds_loop
        && analyzed
            .checked
            .comptime_instance_loops
            .keys()
            .any(|(scope, ..)| {
                matches!(
                    scope,
                    ds_check::type_of::InstanceBody::Member { impl_site: site, member: name }
                        if *site == impl_site && name == member
                )
            })
}

/// The site key a member instance's entering sites look their target up
/// by: the impl item, the member, the receiver type, and the solved
/// clause's tail segment — the same handles the discovery planned the
/// instance over.
pub(crate) type MemberSiteKey = (Span, String, Ty, Rc<Vec<Ty>>);

/// One member body of a generic impl (a trait impl's or an inherent
/// one's): the body the entering sites instantiate.
pub(crate) struct GenericMember {
    /// The mangled ONE-body table name `<trait>#<target>#<member>`,
    /// plus the vocabulary `#name` of a named impl.
    pub(crate) name: String,
    /// The impl item's span: the identity the dispatch records key.
    pub(crate) impl_site: Span,
    /// The member's name.
    pub(crate) member: String,
    /// The impl's declared generic parameter names, in declaration
    /// order — the argument order instance keys and site lookups share.
    pub(crate) generics: Vec<String>,
    /// The member fn's own generic clause names, in declaration order:
    /// the variables the entering sites solve from the arguments behind
    /// the receiver, appended behind the head arguments at the instance
    /// key. A trait's declared default body declares none.
    pub(crate) clause: Vec<String>,
    /// The member's declared parameters, the `self` receiver among
    /// them: the body's declared shape.
    pub(crate) params: Rc<Vec<Param>>,
    /// The body block wrapped as the block expression the tail walk
    /// lowers.
    pub(crate) body: Rc<Expr>,
    /// The member declaration's own span: the key of its solved return.
    pub(crate) decl_span: Span,
    /// The body's runtime-evidence demands after the package-wide
    /// propagation, the same list for the ONE body and every instance.
    pub(crate) pairs: Rc<Vec<RuntimePair>>,
    /// The impl's declared bounds, by parameter name.
    pub(crate) bounds: Rc<HashMap<String, HashSet<TraitId>>>,
    /// The trait's definition when this member is a trait's declared
    /// default body (the per-shape story runs over the trait's `Self`
    /// variable and the trait's own generics): `None` for an impl's
    /// member.
    pub(crate) default_of: Option<DefId>,
}

/// Every type the checker recorded for one member body: the declared
/// parameters' binder facts, the solved return, then every expression
/// type, binder type, and call-site record inside the body's block span,
/// split the way [`BodyTypes`] documents.
fn member_body_types(analyzed: &Analyzed, generic: &GenericMember) -> BodyTypes {
    let span = generic.body.span();
    let inside = |at: Span| at.file == span.file && at.start >= span.start && at.end <= span.end;
    let mut out = BodyTypes::default();
    for param in generic.params.iter() {
        if let Some(fact) = analyzed.checked.binders.get(&param.name.span) {
            out.values.push(fact.ty);
        }
    }
    if let Some(&ret) = analyzed.decls.impl_fn_rets.get(&generic.decl_span) {
        out.values.push(ret);
    }
    instance::fill_body_types(analyzed, &inside, &mut out);
    out.sorted()
}

/// The impl's generic variables bound by one concrete receiver: the
/// head pattern unified against the receiver, each declared generic
/// parameter answered by the members it bound, in declaration order —
/// minted through the lens's own registry. `None` when the head does
/// not unify or a parameter stays unbound — the site keeps the ONE
/// body there.
fn member_args(
    found: &mut Discovery<'_, '_>,
    head: Ty,
    recv: Ty,
    generics: &[String],
) -> Option<Vec<Ty>> {
    let subst = ds_check::instance_solve::pattern_substitution(found.types.universe(), head, recv)?;
    let mut bound: Vec<Vec<TypeId>> = Vec::with_capacity(generics.len());
    for name in generics {
        let (_, members) = subst.iter().find(|(var, _)| {
            crate::shape::var_param_name(found.types.universe(), *var).as_deref()
                == Some(name.as_str())
        })?;
        bound.push(members.clone());
    }
    let mut args = Vec::with_capacity(bound.len());
    for members in &bound {
        args.push(found.types.set_of(members));
    }
    Some(args)
}

/// A trait default dispatch site's solved arguments: the receiver for
/// `Self`, then the impl's written trait arguments substituted through
/// the head-versus-receiver solving — a concrete argument names itself,
/// an impl's variable names what the receiver bound it to, and an
/// argument no receiver solving frees leaves the instance un-planned
/// (the ONE Raw-word body serves the site instead).
fn default_args(
    found: &mut Discovery<'_, '_>,
    tc: &TraitCall,
    impl_site: Span,
    recv: Ty,
) -> Option<Vec<Ty>> {
    let mut args = vec![recv];
    let Some(written) = found.analyzed.decls.trait_impl_args.get(&impl_site) else {
        return Some(args);
    };
    let env = &found.analyzed.decls.instances;
    let solved = ds_check::instance_solve::substituted_trait_args(
        found.types.universe_mut(),
        env,
        tc.instance,
        written,
        recv,
    )?;
    for arg in solved {
        args.push(arg?);
    }
    Some(args)
}

// how the site's solved arguments derive: an impl's member solves
// its generics from the head-versus-receiver pattern, a trait's
// declared default from the receiver for `Self` plus the impl's
// written trait arguments substituted through that same head
// solving
enum Site {
    Impl(Ty),
    Default { tc: TraitCall, impl_site: Span },
}

/// One dispatch site the checker solved onto a generic impl's member
/// body: the instance over the site's solved shape — the receiver's
/// head solving plus the member's own clause when the call's checker
/// row solved every clause parameter — or the ONE Raw-word body where
/// the solved list still names a variable. The decision reads the
/// written receiver and the solved clause types, never the lens
/// alone: an instance body serves shapes the entering sites' chain
/// words tell apart at runtime, so a body's own sites bake no shape a
/// shared instance could disagree with — a variable-written receiver
/// keeps the ONE body and its slot pass-through whatever the enclosing
/// instantiation solved. A body pushed here walks at once, so its own
/// sites and mints plan inside the entry holding this site. Answers
/// whether a body planned: where it did not, the caller runs
/// [`enter_assumption_site`] for the seats the checker's records miss.
pub(super) fn enter_member_site(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    ctx: &MintCtx<'_>,
    call_span: Span,
    recv_span: Option<Span>,
) -> Result<bool, LowerError> {
    let analyzed = found.analyzed;
    // The dispatch records, the copy-routed read: inside a `for
    // comptime` copy the checker's facts live in the per-copy tables,
    // the active expansion's instance records first, and inside a
    // replayed body in the decoded bundle.
    let copy_record = copy_record_at(
        &analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        call_span,
    );
    let replayed = ctx.replay;
    let trait_call = copy_record
        .and_then(|rec| rec.trait_call.clone())
        .or_else(|| {
            replayed
                .and_then(|replay| replay.records.trait_calls.get(&call_span))
                .cloned()
        })
        .or_else(|| analyzed.checked.trait_calls.get(&call_span).cloned());
    // The member-keyed covered dispatch stages its keyed chain at the
    // call site, and every chain entry names the member's ONE body, so
    // those bodies plan here beside the site (a no-op for a monomorphic
    // member, whose declared row already holds).
    if let Some(tc) = &trait_call
        && let Some(table) = &tc.member_table
    {
        let member = analyzed.package.method(tc.method).name.clone();
        for instance in table {
            let Some(&impl_site) = analyzed.decls.instance_impls.get(instance) else {
                continue;
            };
            let Some(generic) = plan.generic_member(impl_site, &member) else {
                continue;
            };
            let (index, planned) = plan.member_one_body(analyzed, &generic);
            plan.note_one_body_seed(index, call_span);
            if planned {
                instance::walk_seeded_body(plan, found, index, call_span)?;
            }
        }
        // the keyed serving copies beside the ONE bodies: a union whose
        // span exceeds the one Tag word dispatches through per-member
        // copies claiming the staged span whole — the lowering's keyed
        // rows name them by the same (instance, member, layout) key
        let recv = match &ctx.subst {
            Some(subst) => found.types.substitute(subst, tc.recv, call_span)?,
            None => tc.recv,
        };
        plan_keyed_covers(plan, found, tc.method, table, recv, call_span)?;
        return Ok(true);
    }
    let (generic, recv, site) = if let Some(tc) = trait_call
        && let Some(impl_site) = tc.impl_site
    {
        let member = analyzed.package.method(tc.method).name.clone();
        if let Some(generic) = plan.generic_member(impl_site, &member) {
            let head = analyzed
                .decls
                .instances
                .head(tc.instance)
                .map_err(|_| mismatch("a trait instance head"))?;
            (generic, tc.recv, Site::Impl(head))
        } else if let MethodOwner::Trait(def) = analyzed.package.method(tc.method).owner
            && let Some(generic) = plan.generic_default(def, &member)
        {
            // the solving impl spells no member: the trait's declared
            // default body serves the site, its `Self` variable the
            // receiver instantiates
            (generic, tc.recv, Site::Default {
                tc: tc.clone(),
                impl_site,
            })
        } else {
            return Ok(false);
        }
    } else if let Some(method) = copy_record
        .and_then(|rec| rec.inherent_call)
        .or_else(|| {
            replayed
                .and_then(|replay| replay.records.inherent_calls.get(&call_span))
                .copied()
        })
        .or_else(|| analyzed.checked.inherent_calls.get(&call_span).copied())
        && let Some(&impl_site) = analyzed.decls.inherent_impls.get(&method)
    {
        let member = analyzed.package.method(method).name.clone();
        let Some(generic) = plan.generic_member(impl_site, &member) else {
            return Ok(false);
        };
        let Some(record) = analyzed.decls.inherent_impl_bounds.get(&impl_site) else {
            return Ok(false);
        };
        let Some(recv) = recv_span
            .and_then(|span| {
                copy_record
                    .and_then(|rec| rec.val)
                    .or_else(|| {
                        replayed
                            .and_then(|replay| replay.records.expr_types.get(&span))
                            .copied()
                    })
                    .or_else(|| analyzed.checked.expr_types.get(&span).copied())
            })
            .map(|val| val.ty)
        else {
            // no receiver value (a type-keyed static call): the site
            // carries no shape to instantiate over — the ONE body the
            // declaration-side planning may hold, else the lowering's
            // honest refusal
            let (index, planned) = plan.member_one_body(analyzed, &generic);
            plan.note_one_body_seed(index, call_span);
            if planned {
                instance::walk_seeded_body(plan, found, index, call_span)?;
            }
            return Ok(true);
        };
        (generic, recv, Site::Impl(record.head))
    } else {
        return Ok(false);
    };
    // The walking entry's own instantiation resolves the receiver's
    // variables first: a per-shape body's member sites lower over the
    // substituted receiver, so the body they enter keys that shape. A
    // shared ONE body carries no substitution, so its site keeps the
    // written variable and the ONE body.
    let recv = match &ctx.subst {
        Some(subst) => found.types.substitute(subst, recv, call_span)?,
        None => recv,
    };
    let universe = found.types.universe();
    let concrete = !crate::types::has_variables(universe, recv);
    let (index, planned) = if concrete {
        // The site's solved clause, the copy-routed read (the free
        // call's solved-argument row mirrored): the types may name the
        // walking body's own variables, so the entering entry's
        // substitution resolves them first. A clause segment still
        // naming a variable keeps the ONE body; a site no row covers
        // stays the head-only instance.
        let clause = copy_record
            .and_then(|rec| rec.member_clause.clone())
            .or_else(|| {
                analyzed
                    .checked
                    .member_call_clauses
                    .get(&call_span)
                    .cloned()
            });
        let clause = match (&ctx.subst, clause) {
            (Some(subst), Some(solved)) => Some(
                solved
                    .iter()
                    .map(|&ty| found.types.substitute(subst, ty, call_span))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            (None, Some(solved)) => Some(solved),
            (_, None) => None,
        };
        let head_solved = match &site {
            Site::Impl(head) => member_args(found, *head, recv, &generic.generics),
            Site::Default { tc, impl_site } => default_args(found, tc, *impl_site, recv),
        };
        match head_solved {
            Some(mut args) => {
                let clause_ready = clause.as_ref().is_some_and(|solved| {
                    solved
                        .iter()
                        .all(|&ty| !crate::types::has_variables(found.types.universe(), ty))
                });
                if clause.is_some() && !clause_ready {
                    plan.member_one_body(analyzed, &generic)
                } else {
                    if let Some(solved) = clause {
                        args.extend(solved);
                    }
                    plan.member_instance(found, &generic, &args, recv, call_span)?
                }
            },
            None => plan.member_one_body(analyzed, &generic),
        }
    } else {
        plan.member_one_body(analyzed, &generic)
    };
    plan.note_one_body_seed(index, call_span);
    if planned {
        instance::walk_seeded_body(plan, found, index, call_span)?;
    }
    Ok(true)
}

/// The assumption seats the checker's records miss: a dot-call whose
/// receiver is the walking body's own bound variable satisfied through
/// that bound records no solved dispatch, so the recorded arm never
/// fires for it. Under a per-instance copy the lens concretizes the
/// written receiver, the serving impl answers live (the same resolve
/// the copy's re-seated dispatch makes at lowering), and the serving
/// generic member's per-shape body plans here under the key the
/// re-seat reads — the substituted element then stages its whole
/// width on that body. The width floor gates the plan: a substitution
/// whose span is one Raw word keeps the ONE body's own route (the
/// evidence chains serve it soundly today), and only the seat the
/// one-word boundary refuses plans the wider serving body. A
/// monomorphic serving member plans nothing (its declared body
/// serves); a covered-union answer plans nothing (the keyed tier and
/// its one-Tag-word floor answer the seat); and the ONE body's walk
/// carries no substitution, so it plans nothing and the one-Raw-word
/// belt stays honest for genuinely variable seats.
pub(super) fn enter_assumption_site(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    ctx: &MintCtx<'_>,
    callee: &Expr,
    call_span: Span,
) -> Result<(), LowerError> {
    let Expr::Field { recv, name, .. } = callee else {
        return Ok(());
    };
    // the ONE body's walk carries no substitution: its written variable
    // keeps the runtime seat
    let Some(subst) = &ctx.subst else {
        return Ok(());
    };
    let Some(Res::Dot(DotRes::Methods { candidates })) = ctx.res.get(name.span) else {
        return Ok(());
    };
    // the written receiver, the copy-routed read: the seat the
    // lowering's Runtime decision and its re-seat read stand on this
    // type
    let written = copy_record_at(
        &found.analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        recv.span(),
    )
    .and_then(|rec| rec.val)
    .or_else(|| {
        ctx.replay
            .and_then(|replay| replay.records.expr_types.get(&recv.span()))
            .copied()
    })
    .or_else(|| found.analyzed.checked.expr_types.get(&recv.span()).copied())
    .map(|val| val.ty);
    let Some(written) = written else {
        return Ok(());
    };
    // the seat the Runtime decision reads is the bare variable: a
    // constructor over it is a transitive demand, never a dispatch
    let param = {
        let universe = found.types.universe();
        let [only] = universe.members(written) else {
            return Ok(());
        };
        crate::shape::var_param_name(universe, *only)
    };
    let Some(param) = param else {
        return Ok(());
    };
    // the member the name resolves to, owned by a trait the walking
    // body's own bound names: none or ambiguous keeps the seat to the
    // lowering's own voice
    let serving: Vec<(MethodId, TraitId)> = candidates
        .iter()
        .filter_map(|&method| {
            let MethodOwner::Trait(def) = found.analyzed.package.method(method).owner else {
                return None;
            };
            let trait_id = *found.analyzed.decls.traits.get(&def)?;
            ctx.bounds
                .get(&param)
                .is_some_and(|traits| traits.contains(&trait_id))
                .then_some((method, trait_id))
        })
        .collect();
    let [(method, trait_id)] = serving.as_slice() else {
        return Ok(());
    };
    let lensed = found.types.substitute(subst, written, call_span)?;
    if crate::types::has_variables(found.types.universe(), lensed) {
        return Ok(());
    }
    let member = found.analyzed.package.method(*method).name.clone();
    let answer = ds_check::instance_solve::resolve(
        found.types.universe(),
        &found.analyzed.decls.instances,
        &[],
        *trait_id,
        lensed,
        None,
    );
    // the covered union answer anticipates the keyed serving copies: a
    // span past the one Tag word dispatches through per-member copies
    // claiming the staged span whole, and the re-seat's Covered arm
    // names them at lowering. A one-Tag-word union keeps the slot belt
    // (the landed keyed tier answers it through the staged word).
    if let ds_check::instance_solve::BoundAnswer::Members(table) = answer.answer() {
        let wide = {
            let mut shapes = Shapes::new(found.analyzed, &*found.types, HashSet::new());
            shapes
                .member_words(found.types.universe().members(lensed))
                .is_ok_and(|words| words.len() > 1)
        };
        if wide {
            plan_keyed_covers(plan, found, *method, &table, lensed, call_span)?;
        }
        return Ok(());
    }
    let ds_check::instance_solve::BoundAnswer::One(instance) = answer.answer() else {
        return Ok(());
    };
    // the absorbed-union answer anticipates the keyed serving copies the
    // same way a Members answer does: a generic head serving a
    // multi-atom union per member (the containment test telling the
    // shapes apart) decomposes to one row per member, the live tag
    // picking each application's own copy
    let absorbed_table = {
        let universe = found.types.universe();
        let members = universe.members(lensed);
        if members.len() <= 1 {
            None
        } else {
            let head = found
                .analyzed
                .decls
                .instances
                .head(instance)
                .map_err(|_| mismatch("a trait instance head"))?;
            (!universe.contains(head, lensed)).then(|| vec![instance; members.len()])
        }
    };
    if let Some(table) = absorbed_table {
        plan_keyed_covers(plan, found, *method, &table, lensed, call_span)?;
        return Ok(());
    }
    let Some(&impl_site) = found.analyzed.decls.instance_impls.get(&instance) else {
        return Ok(());
    };
    let Some(generic) = plan.generic_member(impl_site, &member) else {
        return Ok(());
    };
    let head = found
        .analyzed
        .decls
        .instances
        .head(instance)
        .map_err(|_| mismatch("an assumption seat's instance head"))?;
    let Some(mut args) = member_args(found, head, lensed, &generic.generics) else {
        return Ok(());
    };
    // the width floor gates the anticipation: a substitution the ONE
    // body's own route serves (its span one Raw word, the evidence
    // chains carrying the entering shape's own answer) keeps that
    // route — the seat the one-word boundary refuses (the staged span
    // exceeding it, the exact guard the re-seat fires) is the seat
    // this lift owns
    let wide = {
        let mut shapes = Shapes::new(found.analyzed, &*found.types, HashSet::new());
        shapes
            .member_words(found.types.universe().members(lensed))
            .is_ok_and(|words| words.len() > 1)
    };
    if !wide {
        return Ok(());
    }
    // the solved clause, the same record the re-seat's key reads (a
    // segment still naming a variable keeps the seat to the ONE body)
    let clause = copy_record_at(
        &found.analyzed.checked,
        found.comptime_instance.as_deref(),
        &found.comptime_path,
        call_span,
    )
    .and_then(|rec| rec.member_clause.clone())
    .or_else(|| {
        found
            .analyzed
            .checked
            .member_call_clauses
            .get(&call_span)
            .cloned()
    });
    // the function's top unwrapped `ctx.subst` into `subst`, so the
    // substitution is always the entering body's own
    let clause = match clause {
        Some(solved) => Some(
            solved
                .iter()
                .map(|&ty| found.types.substitute(subst, ty, call_span))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        None => None,
    };
    if let Some(solved) = &clause {
        let universe = found.types.universe();
        if solved
            .iter()
            .any(|&ty| crate::types::has_variables(universe, ty))
        {
            return Ok(());
        }
        args.extend(solved.iter().copied());
    }
    let (index, planned) = plan.member_instance(found, &generic, &args, lensed, call_span)?;
    plan.note_one_body_seed(index, call_span);
    if planned {
        instance::walk_seeded_body(plan, found, index, call_span)?;
    }
    Ok(())
}

/// The declared member body one keyed mono copy mirrors, cloned out of
/// the plan entry (the planner holds `&mut Plan`, so the source's facts
/// come out as owned handles).
fn plan_impl_body_source(
    plan: &Plan,
    impl_site: Span,
    member: &str,
) -> Result<PlannedFn, LowerError> {
    let Some(&index) = plan.impl_index.get(&(impl_site, member.to_owned())) else {
        return Err(LowerError::internal(
            "the covered member's declared body did not plan; the walk and the discovery disagree",
        ));
    };
    Ok(plan.functions()[index as usize].clone())
}

/// The keyed serving copies one covered dispatch's discovery anticipates:
/// per (serving instance, member atom), a shape-keyed copy of the
/// member's body whose receiver claims the union's whole staged span.
/// The copy memo keys by the member's claimed field offsets beside the
/// union's span words, so equal layouts share one body and the
/// lowering's keyed row names it by the same key. A one-Tag-word union
/// plans nothing (the landed keyed tier answers it), a linked member's
/// row plans nothing (the lowering's lookup misses and refuses naming
/// the seam), and a member whose own generics the covering head does
/// not bind plans nothing for the same reason.
pub(super) fn plan_keyed_covers(
    plan: &mut Plan,
    found: &mut Discovery<'_, '_>,
    method: MethodId,
    table: &[InstanceId],
    recv: Ty,
    site: Span,
) -> Result<(), LowerError> {
    let analyzed = found.analyzed;
    let members = found.types.universe().members(recv).to_vec();
    if table.len() != members.len() {
        return Ok(());
    }
    // the span words decide the tier: a one-Tag-word union keeps the
    // landed keyed route verbatim
    let mut probe = Shapes::new(analyzed, &*found.types, HashSet::new());
    let Ok(words) = probe.words(recv) else {
        return Ok(());
    };
    if words.len() <= 1 {
        return Ok(());
    }
    let member = analyzed.package.method(method).name.clone();
    for (instance, atom) in table.iter().zip(members.iter()) {
        let Some(&impl_site) = analyzed.decls.instance_impls.get(instance) else {
            continue;
        };
        let atom_ty = found.types.set_of(&[*atom]);
        let (index, planned) = if let Some(generic) = plan.generic_member(impl_site, &member) {
            let head = analyzed
                .decls
                .instances
                .head(*instance)
                .map_err(|_| mismatch("a covered member's instance head"))?;
            let Some(args) = member_args(found, head, atom_ty, &generic.generics) else {
                continue;
            };
            plan.member_keyed_instance(found, *instance, &generic, &args, *atom, recv, site)?
        } else if plan.impl_body(impl_site, &member).is_some() {
            plan.member_keyed_mono(found, *instance, impl_site, &member, *atom, recv)?
        } else {
            continue;
        };
        plan.note_one_body_seed(index, site);
        if planned {
            instance::walk_seeded_body(plan, found, index, site)?;
        }
    }
    Ok(())
}

impl Plan {
    /// Records one generic impl's member body: it holds no table entry
    /// of its own until a site enters it or a runtime-evidence demand
    /// names its member.
    pub(crate) fn register_generic_member(&mut self, generic: GenericMember) {
        self.generic_members.insert(
            (generic.impl_site, generic.member.clone()),
            Rc::new(generic),
        );
    }

    /// Records one trait's declared default body: the per-shape story
    /// runs over the trait's `Self` variable, keyed by the trait's own
    /// span the same way an impl's member keys by its item span, so the
    /// shared instance tables address both stories alike.
    pub(crate) fn register_generic_default(
        &mut self,
        trait_def: DefId,
        trait_span: Span,
        generic: GenericMember,
        one_body: u32,
    ) {
        let member = generic.member.clone();
        self.generic_defaults
            .insert((trait_def, member.clone()), Rc::new(generic));
        self.impl_index.insert((trait_span, member), one_body);
    }

    /// The registered generic default one trait spells for a member.
    pub(crate) fn generic_default(
        &self,
        trait_def: DefId,
        member: &str,
    ) -> Option<Rc<GenericMember>> {
        self.generic_defaults
            .get(&(trait_def, member.to_owned()))
            .cloned()
    }

    /// The registered generic member one impl item spells, `None` for a
    /// monomorphic impl's member.
    pub(crate) fn generic_member(
        &self,
        impl_site: Span,
        member: &str,
    ) -> Option<Rc<GenericMember>> {
        self.generic_members
            .get(&(impl_site, member.to_owned()))
            .cloned()
    }

    /// The instance one entering site solved for, when the plan's
    /// discovery planned it: the lowering's target lookup, keyed by the
    /// receiver type the site's lens reads and the solved clause's tail
    /// segment — the same handle and row the discovery substituted and
    /// recorded.
    pub(crate) fn member_target(
        &self,
        impl_site: Span,
        member: &str,
        recv: Ty,
        clause: Rc<Vec<Ty>>,
    ) -> Option<u32> {
        self.member_instance_args
            .get(&(impl_site, member.to_owned(), recv, clause))
            .copied()
    }

    /// The generic member's ONE Raw-word body, pushed when no site
    /// entered it yet: the body a call site still naming a variable
    /// targets, and the body every runtime-evidence chain names.
    pub(crate) fn member_one_body(
        &mut self,
        analyzed: &Analyzed,
        generic: &GenericMember,
    ) -> (u32, bool) {
        if let Some(&index) = self
            .impl_index
            .get(&(generic.impl_site, generic.member.clone()))
        {
            return (index, false);
        }
        let ret = analyzed
            .decls
            .impl_fn_rets
            .get(&generic.decl_span)
            .copied()
            .expect("a registered member body carries a solved return");
        (self.push_member_one_body(generic, ret), true)
    }

    /// Pushes one generic member's ONE body: its declared parameters
    /// may sit over the impl's own type variables (one Raw word each —
    /// the runtime kind is the caller's fact), and the entering call
    /// sites stage its runtime-evidence demands as trailing words,
    /// exactly a free generic fn's ONE body.
    fn push_member_one_body(&mut self, generic: &GenericMember, ret: Ty) -> u32 {
        let index = self.push_fn(PlannedFn {
            decl: Some(Rc::new(DeclFn {
                params: Rc::clone(&generic.params),
                body: Rc::clone(&generic.body),
            })),
            ret: Some(ret),
            evidence: Rc::clone(&generic.pairs),
            bounds: Rc::clone(&generic.bounds),
            free_generic: true,
            ..PlannedFn::skeleton(generic.name.clone(), Rc::clone(&generic.body))
        });
        self.impl_index
            .insert((generic.impl_site, generic.member.clone()), index);
        index
    }

    /// The instance of one generic member over the solved argument
    /// types: the body lowered over that shape — the impl head's
    /// arguments plus the member's own clause segment — shared with
    /// every site whose solved list takes the same shape, the site
    /// lookup keyed by the receiver type and the clause's tail segment.
    /// The pushed body carries the expansion scope the checker seeded
    /// for the same site (the impl item plus the member name, and the
    /// same solved argument types), so its per-instance copies read the
    /// instance tables the checker's member walk wrote. `site` is the
    /// entering call's span, which a substitution refusal names.
    fn member_instance(
        &mut self,
        found: &mut Discovery<'_, '_>,
        generic: &Rc<GenericMember>,
        args: &[Ty],
        recv: Ty,
        site: Span,
    ) -> Result<(u32, bool), LowerError> {
        let key_args: MemberSiteKey = (
            generic.impl_site,
            generic.member.clone(),
            recv,
            Rc::new(args[generic.generics.len()..].to_vec()),
        );
        if let Some(&index) = self.member_instance_args.get(&key_args) {
            return Ok((index, false));
        }
        let body = self.member_body_types(found.analyzed, generic);
        let mut_vars = member_vars(found.analyzed, generic, args);
        let subst = found.types.subst(mut_vars);
        for &ty in body.iter() {
            found.types.substitute(&subst, ty, site)?;
        }
        // The expansion scope the checker seeded for this site: the same
        // impl item plus member name and the same solved argument types
        // it walked the member body under, so the per-instance copies,
        // their dispatch rows, and their bound rows answer this body.
        let scope = ds_check::type_of::InstanceBody::Member {
            impl_site: generic.impl_site,
            member: generic.member.clone(),
        };
        let key = instance::instance_key(
            self,
            found,
            &subst,
            &body,
            generic.body.span(),
            &generic.body,
            Some(&(scope.clone(), args)),
            None,
        )?;
        let key = instance::reseat_key(key, &generic.pairs, args, &found.analyzed.decls.universe);
        let mut planned = false;
        let index = if let Some(&index) =
            self.member_instances
                .get(&(generic.impl_site, generic.member.clone(), Rc::clone(&key)))
        {
            index
        } else {
            let count = self
                .member_instances
                .keys()
                .filter(|(site, member, _)| *site == generic.impl_site && *member == generic.member)
                .count();
            if count >= instance::MAX_INSTANCES_OF_ONE_BODY {
                return Err(LowerError::unsupported(
                    generic.body.span(),
                    "a generic impl member instantiating itself without end",
                    "its body enters itself over an argument shape that keeps growing; name a \
                     fixed shape at some depth of the recursion",
                ));
            }
            let substituted = |ty: Ty| {
                if let Some(hit) = found.types.substituted(&subst, ty) {
                    return Ok(hit);
                }
                // a type naming no substituted variable is itself —
                // the substitution mints nothing for it — while one
                // naming a variable the head pattern never bound is
                // the belt this loud refusal owns
                if subst.mentions(found.types.universe(), ty) {
                    return Err(LowerError::unsupported(
                        generic.body.span(),
                        "a generic impl member's signature",
                        "the discovery substituted every recorded type but this one; report the \
                         construct",
                    ));
                }
                Ok(ty)
            };
            let mut params = Vec::with_capacity(generic.params.len());
            for param in generic.params.iter() {
                let fact = found
                    .analyzed
                    .checked
                    .binders
                    .get(&param.name.span)
                    .copied()
                    .expect("a planned member body carries checked parameter facts");
                params.push(substituted(fact.ty)?);
            }
            let ret = substituted(
                found
                    .analyzed
                    .decls
                    .impl_fn_rets
                    .get(&generic.decl_span)
                    .copied()
                    .expect("a planned member body carries a solved return"),
            )?;
            let name = self.instance_name(found, &generic.name, &key);
            let index = self.push_fn(PlannedFn {
                decl: Some(Rc::new(DeclFn {
                    params: Rc::clone(&generic.params),
                    body: Rc::clone(&generic.body),
                })),
                ret: Some(ret),
                evidence: Rc::clone(&generic.pairs),
                bounds: Rc::clone(&generic.bounds),
                instance: Some(Rc::new(Instance {
                    params: params.into(),
                })),
                subst: Some(subst),
                comptime_instance: Some(Rc::new((scope, Rc::new(args.to_vec())))),
                ..PlannedFn::skeleton(name, Rc::clone(&generic.body))
            });
            self.member_instances
                .insert((generic.impl_site, generic.member.clone(), key), index);
            if generic.default_of.is_some() {
                self.default_instances.insert(index);
            }
            planned = true;
            index
        };
        self.member_instance_args.insert(key_args, index);
        Ok((index, planned))
    }

    /// The relay layout one keyed serving copy keys by: the covered
    /// union's span words and the served member's claimed field
    /// (offset, span) pairs. Two unions agreeing on both run the same
    /// relayed code and share one copy; first-fit region allocation
    /// gives the same atom different offsets under different member
    /// orders, so the offsets ride the key.
    fn keyed_layout(
        found: &Discovery<'_, '_>,
        atom: TypeId,
        union: Ty,
    ) -> Result<Rc<KeyedLayout>, LowerError> {
        let mut probe = Shapes::new(found.analyzed, &*found.types, HashSet::new());
        let shape = probe.shape(union)?;
        let Shape::Union(u) = &*shape else {
            return Err(mismatch("a keyed serving copy's union layout"));
        };
        let member = u
            .member(atom)
            .ok_or_else(|| mismatch("a keyed serving copy's member layout"))?;
        Ok(Rc::new(KeyedLayout {
            words: u.words.clone(),
            fields: member
                .fields
                .iter()
                .map(|field| (field.word, field.slots.clone()))
                .collect(),
        }))
    }

    /// The keyed serving copy of one generic member body: the per-shape
    /// instance the covering row solves, its receiver parameter claiming
    /// the covered union's whole staged span instead of the member's
    /// own. Shares one body with every covered seat whose row instance,
    /// member atom, and relay layout agree; the body's own reads stay
    /// member-keyed (the written types the lens substitutes to the
    /// member atom) and the place walk re-spans them onto the union's
    /// claimed offsets — the narrowed-binder vocabulary on a parameter.
    fn member_keyed_instance(
        &mut self,
        found: &mut Discovery<'_, '_>,
        instance: InstanceId,
        generic: &Rc<GenericMember>,
        args: &[Ty],
        atom: TypeId,
        union: Ty,
        site: Span,
    ) -> Result<(u32, bool), LowerError> {
        let layout = Self::keyed_layout(found, atom, union)?;
        if let Some(&index) = self.member_keyed.get(&(instance, atom, Rc::clone(&layout))) {
            return Ok((index, false));
        }
        let body = self.member_body_types(found.analyzed, generic);
        let mut_vars = member_vars(found.analyzed, generic, args);
        let subst = found.types.subst(mut_vars);
        for &ty in body.iter() {
            found.types.substitute(&subst, ty, site)?;
        }
        // the expansion scope the checker seeded for the member's own
        // walk: the copy reads the same per-instance tables the plain
        // instance does
        let scope = ds_check::type_of::InstanceBody::Member {
            impl_site: generic.impl_site,
            member: generic.member.clone(),
        };
        let key = instance::instance_key(
            self,
            found,
            &subst,
            &body,
            generic.body.span(),
            &generic.body,
            Some(&(scope.clone(), args)),
            None,
        )?;
        let key = instance::reseat_key(key, &generic.pairs, args, &found.analyzed.decls.universe);
        let mut planned = false;
        let index =
            if let Some(&index) = self.member_keyed.get(&(instance, atom, Rc::clone(&layout))) {
                index
            } else {
                let substituted = |ty: Ty| {
                    if let Some(hit) = found.types.substituted(&subst, ty) {
                        return Ok(hit);
                    }
                    if subst.mentions(found.types.universe(), ty) {
                        return Err(LowerError::unsupported(
                            generic.body.span(),
                            "a generic impl member's signature",
                            "the discovery substituted every recorded type but this one; report \
                             the                          construct",
                        ));
                    }
                    Ok(ty)
                };
                let mut params = Vec::with_capacity(generic.params.len());
                for param in generic.params.iter() {
                    let fact = found
                        .analyzed
                        .checked
                        .binders
                        .get(&param.name.span)
                        .copied()
                        .expect("a planned member body carries checked parameter facts");
                    params.push(substituted(fact.ty)?);
                }
                // the relay: the receiver claims the staged union span
                // whole, the member's own words riding the layout's offsets
                params[0] = union;
                let ret = substituted(
                    found
                        .analyzed
                        .decls
                        .impl_fn_rets
                        .get(&generic.decl_span)
                        .copied()
                        .expect("a planned member body carries a solved return"),
                )?;
                let name = self.instance_name(found, &generic.name, &key);
                let index = self.push_fn(PlannedFn {
                    decl: Some(Rc::new(DeclFn {
                        params: Rc::clone(&generic.params),
                        body: Rc::clone(&generic.body),
                    })),
                    ret: Some(ret),
                    evidence: Rc::clone(&generic.pairs),
                    bounds: Rc::clone(&generic.bounds),
                    instance: Some(Rc::new(Instance {
                        params: params.into(),
                    })),
                    subst: Some(subst),
                    comptime_instance: Some(Rc::new((scope, Rc::new(args.to_vec())))),
                    relay: Some(Rc::new(union)),
                    ..PlannedFn::skeleton(name, Rc::clone(&generic.body))
                });
                self.member_keyed
                    .insert((instance, atom, Rc::clone(&layout)), index);
                planned = true;
                index
            };
        Ok((index, planned))
    }

    /// The keyed serving copy of one monomorphic member body: the
    /// declared entry mirrored, its receiver claiming the covered
    /// union's whole staged span. Same sharing rule as the generic
    /// copy.
    fn member_keyed_mono(
        &mut self,
        found: &mut Discovery<'_, '_>,
        instance: InstanceId,
        impl_site: Span,
        member: &str,
        atom: TypeId,
        union: Ty,
    ) -> Result<(u32, bool), LowerError> {
        let layout = Self::keyed_layout(found, atom, union)?;
        if let Some(&index) = self.member_keyed.get(&(instance, atom, Rc::clone(&layout))) {
            return Ok((index, false));
        }
        let source = plan_impl_body_source(self, impl_site, member)?;
        let decl = source.decl.clone().expect("a declared member body");
        let evidence = Rc::clone(&source.evidence);
        let bounds = Rc::clone(&source.bounds);
        let ret = source
            .ret
            .expect("a declared member body carries a solved return");
        let mut params = Vec::with_capacity(decl.params.len());
        for param in decl.params.iter() {
            let fact = found
                .analyzed
                .checked
                .binders
                .get(&param.name.span)
                .copied()
                .expect("a planned member body carries checked parameter facts");
            params.push(fact.ty);
        }
        // the relay: the receiver claims the staged union span whole
        params[0] = union;
        let body = Rc::clone(&decl.body);
        let mut name = format!("{}@keyed", source.name);
        let mut ordinal = 0u32;
        while self.taken_names.contains(&name) {
            ordinal += 1;
            name = format!("{}@keyed{ordinal}", source.name);
        }
        let index = self.push_fn(PlannedFn {
            decl: Some(decl),
            ret: Some(ret),
            evidence,
            bounds,
            instance: Some(Rc::new(Instance {
                params: params.into(),
            })),
            relay: Some(Rc::new(union)),
            ..PlannedFn::skeleton(name, body)
        });
        self.member_keyed
            .insert((instance, atom, Rc::clone(&layout)), index);
        Ok((index, true))
    }

    /// One generic member's recorded types, collected once per member.
    fn member_body_types(&mut self, analyzed: &Analyzed, generic: &GenericMember) -> Rc<BodyTypes> {
        if let Some(types) = self
            .member_types
            .get(&(generic.impl_site, generic.member.clone()))
        {
            return Rc::clone(types);
        }
        let types = Rc::new(member_body_types(analyzed, generic));
        self.member_types.insert(
            (generic.impl_site, generic.member.clone()),
            Rc::clone(&types),
        );
        types
    }

    /// Whether any body's runtime-evidence demands name this member of
    /// this trait: a demand's chain names the serving body under some
    /// instance of the trait, and the site baking the chain may sit in
    /// any item, so the member's ONE body plans at its own declaration.
    /// An inherent member is never demanded (a demand names a trait
    /// member alone), so its ONE body plans at its entering sites only.
    pub(crate) fn member_is_demanded(
        &self,
        trait_name: &str,
        member: &str,
        analyzed: &Analyzed,
    ) -> bool {
        let Some(def) = analyzed.package.lookup_type(trait_name) else {
            return false;
        };
        let Some(&trait_id) = analyzed.decls.traits.get(&def) else {
            return false;
        };
        for pairs in self.demands.pairs.values() {
            for pair in pairs.iter() {
                let method = analyzed.package.method(pair.method);
                if method.name != member {
                    continue;
                }
                if let MethodOwner::Trait(def) = &method.owner
                    && analyzed.decls.traits.get(def) == Some(&trait_id)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Whether any body of one impl member planned — the ONE body or a
    /// per-shape instance: the native-routing readers' check, so a
    /// generic impl's bodied member never falls through to the native
    /// its impl shadowed on a site whose discovery planned an instance
    /// alone.
    pub(crate) fn member_planned(&self, impl_site: Span, member: &str) -> bool {
        if self
            .impl_index
            .contains_key(&(impl_site, member.to_owned()))
        {
            return true;
        }
        self.member_instance_args
            .keys()
            .any(|(site, name, ..)| *site == impl_site && name == member)
    }

    /// Plans one named generic member's ONE body at its own declaration,
    /// when a runtime-evidence demand names the member.
    pub(crate) fn member_one_body_named(
        &mut self,
        analyzed: &Analyzed,
        impl_site: Span,
        member: &str,
    ) {
        if let Some(generic) = self.generic_member(impl_site, member) {
            self.member_one_body(analyzed, &generic);
        }
    }
}

/// The member body's variable atoms to the solved argument types. An
/// impl's member binds two segments by written name — the instance
/// head's registration minting and the body's own checking minting
/// are distinct atom sets, so the name alone bridges them: the
/// receiver's fact carries the impl's own variable atoms as the
/// body's checking minted them, and the member fn's clause mints in
/// the body's scope on top of them, shadowing a same-named impl
/// generic inside the written signature — so an atom outside the
/// receiver's set belongs to the clause, and the two segments share
/// atoms by name alone. The clause's variables bind positionally
/// behind the head segment; a trait's declared default body runs the
/// same story over the trait's own `Self` variable and declares no
/// clause, binding every argument by name against the declared list.
fn member_vars(analyzed: &Analyzed, generic: &GenericMember, args: &[Ty]) -> HashMap<TypeId, Ty> {
    let universe = &analyzed.decls.universe;
    let mut vars = HashMap::new();
    if generic.default_of.is_some() {
        for param in generic.params.iter() {
            let Some(fact) = analyzed.checked.binders.get(&param.name.span) else {
                continue;
            };
            bind_vars(analyzed, fact.ty, generic, args, &[], &mut vars);
        }
        if let Some(&ret) = analyzed.decls.impl_fn_rets.get(&generic.decl_span) {
            bind_vars(analyzed, ret, generic, args, &[], &mut vars);
        }
        return vars;
    }
    // the impl's own variable atoms, as the body's checking minted
    // them: the receiver's fact holds the head pattern's atoms, the
    // clause's mintings never occur in it
    let mut head_atoms: Vec<TypeId> = Vec::new();
    if let Some(param) = generic
        .params
        .iter()
        .find(|param| param.name.name == "self")
        && let Some(fact) = analyzed.checked.binders.get(&param.name.span)
    {
        instance::walk_ty(universe, fact.ty, &mut head_atoms, &collect_head);
    }
    for param in generic.params.iter() {
        let Some(fact) = analyzed.checked.binders.get(&param.name.span) else {
            continue;
        };
        bind_vars(analyzed, fact.ty, generic, args, &head_atoms, &mut vars);
    }
    if let Some(&ret) = analyzed.decls.impl_fn_rets.get(&generic.decl_span) {
        bind_vars(analyzed, ret, generic, args, &head_atoms, &mut vars);
    }
    vars
}

/// One type's atom walk under the two-segment binding.
fn bind_vars(
    analyzed: &Analyzed,
    ty: Ty,
    generic: &GenericMember,
    args: &[Ty],
    head_atoms: &[TypeId],
    vars: &mut HashMap<TypeId, Ty>,
) {
    let universe = &analyzed.decls.universe;
    let mut state = VarBind {
        universe,
        generic,
        args,
        head_atoms,
        vars,
    };
    instance::walk_ty(universe, ty, &mut state, &bind_var);
}

/// The two-segment binding walk's state: the declared segments and the
/// impl head's atoms, over the vars map the visits fill.
struct VarBind<'a> {
    universe: &'a ds_check::Universe,
    generic: &'a GenericMember,
    args: &'a [Ty],
    head_atoms: &'a [TypeId],
    vars: &'a mut HashMap<TypeId, Ty>,
}

/// Binds one atom against the two segments: a declared default's atom
/// names a trait variable and binds at its declared position, an impl
/// member's atom the receiver's set holds names an impl generic and
/// binds at its declared position, and every other named atom belongs
/// to the member's own clause, binding positionally behind the head
/// segment.
fn bind_var(atom: TypeId, state: &mut VarBind<'_>) {
    let Some(name) = crate::shape::var_param_name(state.universe, atom) else {
        return;
    };
    let in_head = state.generic.default_of.is_some() || state.head_atoms.contains(&atom);
    let segment = if in_head {
        state
            .generic
            .generics
            .iter()
            .position(|param| *param == name)
            .and_then(|at| state.args.get(at))
    } else {
        state
            .generic
            .clause
            .iter()
            .position(|param| *param == name)
            .and_then(|at| state.args.get(state.generic.generics.len() + at))
    };
    if let Some(&arg) = segment {
        state.vars.insert(atom, arg);
    }
}

/// Collects one atom into the head set, its first visit only.
fn collect_head(atom: TypeId, out: &mut Vec<TypeId>) {
    if !out.contains(&atom) {
        out.push(atom);
    }
}

impl FnLower<'_, '_, '_> {
    /// The dispatch target of one call site onto a generic impl's member
    /// body: the per-shape instance the site's receiver and solved
    /// clause picked, or the ONE Raw-word body a site still naming a
    /// variable enters — the same target the plan's discovery planned,
    /// so a miss is the walk and the discovery disagreeing on the site.
    pub(in crate::func) fn member_dispatch_target(
        &self,
        generic: &Rc<GenericMember>,
        recv: Ty,
        call: Span,
    ) -> Result<u32, LowerError> {
        let universe = self.universe();
        let concrete = !crate::types::has_variables(universe, recv);
        let target = if concrete {
            // the site's solved clause through the lens: the same tail
            // segment the discovery appended behind the head arguments,
            // an unrecorded clause reading the empty segment a
            // head-only instance keys
            let clause = self.member_call_clause(call)?.unwrap_or_default();
            self.plan
                .member_target(generic.impl_site, &generic.member, recv, Rc::new(clause))
        } else {
            None
        };
        target
            .or_else(|| self.plan.impl_body(generic.impl_site, &generic.member))
            .ok_or_else(|| {
                LowerError::internal(
                    "the plan's discovery planned no body for this member dispatch into a generic \
                     impl body; the walk and the discovery disagree",
                )
            })
    }
}
