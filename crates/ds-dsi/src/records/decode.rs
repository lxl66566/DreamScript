//! The decoder half: a bundle's names resolved onto the consumer's own
//! universe and tables. Every fact the producer addressed by name lands
//! on the declaration that answers it here, and a name nothing answers
//! (or two declarations both answer) refuses loud. A cross-package
//! decode carries the body's parameter-name to variable-atom map, so
//! the producer's minted type variables land on the consumer's own —
//! the substitution the instance discovery later runs keys the same
//! atoms every decoded type carries.

use super::*;

/// One decode's context: the bundle's name table, the optional variable
/// map (absent over a same-universe round trip), and the consumer
/// tables the names resolve through.
pub(super) struct Ctx<'a> {
    names: &'a [String],
    /// The written parameter name to the consumer's variable atom.
    /// `Some` makes every `$`-spelled name resolve through it and
    /// nothing else, so a producer-internal variable the body's own
    /// parameters do not declare refuses instead of landing on a
    /// same-spelled atom this universe minted for something else.
    vars: Option<&'a VarMap>,
    universe: &'a mut Universe,
    package: &'a Package,
    env: &'a InstanceEnv,
}

impl<'a> Ctx<'a> {
    fn name(&self, index: u32) -> Result<&'a str, RecordsError> {
        self.names
            .get(index as usize)
            .map(String::as_str)
            .ok_or(RecordsError::Decode(
                "a name index outside the bundle's table",
            ))
    }
}

/// The written parameter name behind one minted-variable spelling
/// (`$t#7` names `t`), or `None` when the name is not a minted
/// variable.
fn var_param(name: &str) -> Option<&str> {
    let rest = name.strip_prefix('$')?;
    rest.split_once('#').map(|(param, _)| param)
}

fn resolve_atom(ctx: &Ctx, index: u32) -> Result<TypeId, RecordsError> {
    let name = ctx.name(index)?;
    if let Some(vars) = ctx.vars {
        if let Some(param) = var_param(name) {
            return vars
                .get(param)
                .copied()
                .ok_or_else(|| RecordsError::Unresolved {
                    kind: "type variable",
                    name: name.to_owned(),
                });
        }
        // A rendered compound atom (a fn signature, an application) may
        // carry the producer's variables inside its name: renormalize
        // every `$param#id` spelling onto this compile's own atoms and
        // answer the renamed one, which the checker's own minting of
        // the same compound interned under this compile's ids.
        if name.contains('$')
            && let Some(renamed) = rename_vars(name, vars, ctx.universe)
            && let Some(atom) = ctx.universe.atom_by_name(&renamed)
        {
            return Ok(atom);
        }
    }
    ctx.universe
        .atom_by_name(name)
        .ok_or_else(|| RecordsError::Unresolved {
            kind: "atom",
            name: name.to_owned(),
        })
}

/// Rewrites every `$param#id` token of one rendered atom name onto the
/// consumer's own atom for that parameter, answering `None` when any
/// token maps to nothing (the caller's own refusal names the seam).
fn rename_vars(name: &str, vars: &VarMap, universe: &Universe) -> Option<String> {
    let bytes = name.as_bytes();
    let mut out = String::with_capacity(name.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'$' {
            let ch = name[at..].chars().next()?;
            out.push(ch);
            at += ch.len_utf8();
            continue;
        }
        let rest = &name[at + 1..];
        let hash = rest.find('#')?;
        let param = &rest[..hash];
        let after = &rest[hash + 1..];
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits == 0 {
            let ch = name[at..].chars().next()?;
            out.push(ch);
            at += ch.len_utf8();
            continue;
        }
        let atom = *vars.get(param)?;
        // the consumer's own atom name carries its `$` already
        let renamed = universe.atom_decl(atom).ok()?.name.clone();
        out.push_str(&renamed);
        at += 1 + hash + 1 + digits;
    }
    Some(out)
}

fn resolve_trait(ctx: &Ctx, index: u32) -> Result<TraitId, RecordsError> {
    let name = ctx.name(index)?;
    ctx.universe
        .trait_by_name(name)
        .ok_or_else(|| RecordsError::Unresolved {
            kind: "trait",
            name: name.to_owned(),
        })
}

fn resolve_set(ctx: &mut Ctx, rows: &[u32]) -> Result<Ty, RecordsError> {
    let mut members = Vec::with_capacity(rows.len());
    for &index in rows {
        members.push(resolve_atom(ctx, index)?);
    }
    Ok(ctx.universe.set_ty(&members))
}

fn resolve_sets(ctx: &mut Ctx, rows: &[Vec<u32>]) -> Result<Vec<Ty>, RecordsError> {
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(resolve_set(ctx, row)?);
    }
    Ok(out)
}

/// The value-namespace definition one use or callee resolved to: the
/// package's own declaration of the name, or a link-minted row beside
/// it. The namespace keeps one declaration per name (a second is the
/// redeclaration the checker refuses), so its own lookup is exact; a
/// linked member's minted rows live outside the namespace, and a name
/// both tiers answer is the ambiguity the refusal names.
fn resolve_def(ctx: &Ctx, index: u32) -> Result<DefId, RecordsError> {
    let name = ctx.name(index)?;
    let mut found = ctx.package.lookup_value(name);
    for (def, entry) in ctx.package.foreign() {
        if entry.name != name || !crate::encode::value_namespaced(ctx.package.def(*def).kind) {
            continue;
        }
        if found.is_some() {
            return Err(RecordsError::Ambiguous {
                kind: "definition",
                name: name.to_owned(),
            });
        }
        found = Some(*def);
    }
    found.ok_or_else(|| RecordsError::Unresolved {
        kind: "definition",
        name: name.to_owned(),
    })
}

/// The type-namespace definition one name use resolved to: the
/// consumer's own declaration (an enum case first, since a case label
/// claims no entry of the shared type namespace) when it owns the
/// name, the link table's foreign mint when the linked package does.
/// A label two namespaces both answer resolves type-first, the shared
/// namespace's own precedence, and a reserved package's ambient-shared
/// record names the consumer's own def — the same definition, never an
/// ambiguity; a label two declarations share in ONE namespace is the
/// ambiguity the refusal names.
fn resolve_type_def(ctx: &Ctx, index: u32) -> Result<DefId, RecordsError> {
    let name = ctx.name(index)?;
    let own = ctx.package.lookup_type(name);
    let case = own
        .is_none()
        .then(|| ctx.package.lookup_case(name))
        .flatten();
    let foreign = ctx.package.foreign_type_def(name);
    match (own.or(case), foreign) {
        (Some(def), None) | (None, Some(def)) => Ok(def),
        (Some(def), Some(shared)) if def == shared => Ok(def),
        (None, None) => Err(RecordsError::Unresolved {
            kind: "definition",
            name: name.to_owned(),
        }),
        _ => Err(RecordsError::Ambiguous {
            kind: "definition",
            name: name.to_owned(),
        }),
    }
}

fn resolve_method(ctx: &Ctx, row: &MethodRefData) -> Result<MethodId, RecordsError> {
    let name = ctx.name(row.name)?;
    let mut found = None;
    for (at, method) in ctx.package.methods().enumerate() {
        if method.name != name {
            continue;
        }
        let owner = match (&row.owner, &method.owner) {
            (MethodOwnerData::Trait(owner), MethodOwner::Trait(def)) => {
                ctx.name(*owner)? == ctx.package.def(*def).name
            },
            (MethodOwnerData::Inherent(owner), MethodOwner::Inherent(target)) => *owner == *target,
            _ => false,
        };
        if !owner {
            continue;
        }
        if found.is_some() {
            return Err(RecordsError::Ambiguous {
                kind: "method",
                name: name.to_owned(),
            });
        }
        found = Some(MethodId::from_raw(
            u32::try_from(at).expect("method count fits u32"),
        ));
    }
    found.ok_or_else(|| RecordsError::Unresolved {
        kind: "method",
        name: name.to_owned(),
    })
}

/// Whether one instance's stored head is the bundle's own atom-name set.
fn head_is(ctx: &Ctx, ty: Ty, expected: &[u32]) -> Result<bool, RecordsError> {
    let mut members: Vec<&str> = ctx
        .universe
        .members(ty)
        .iter()
        .map(|id| {
            ctx.universe
                .atom_decl(*id)
                .expect("every id has a decl")
                .name
                .as_str()
        })
        .collect();
    members.sort_unstable();
    members.dedup();
    let mut expected_names = Vec::with_capacity(expected.len());
    for &index in expected {
        expected_names.push(ctx.name(index)?);
    }
    expected_names.sort_unstable();
    expected_names.dedup();
    Ok(members == expected_names)
}

fn resolve_instance(ctx: &Ctx, row: &InstanceRefData) -> Result<InstanceId, RecordsError> {
    let trait_id = resolve_trait(ctx, row.trait_id)?;
    let trait_name = &ctx
        .universe
        .trait_decl(trait_id)
        .expect("registered traits exist")
        .name;
    let mut found = None;
    for id in ctx.env.of_trait(trait_id) {
        if ctx.env.name(id) != row.name.as_deref() {
            continue;
        }
        let stored = ctx
            .env
            .head(id)
            .map_err(|_| RecordsError::Decode("a missing instance head"))?;
        if !head_is(ctx, stored, &row.head)? {
            continue;
        }
        if found.is_some() {
            return Err(RecordsError::Ambiguous {
                kind: "instance",
                name: trait_name.clone(),
            });
        }
        found = Some(id);
    }
    found.ok_or_else(|| RecordsError::Unresolved {
        kind: "instance",
        name: trait_name.clone(),
    })
}

fn resolve_val(ctx: &mut Ctx, row: &ValData) -> Result<Val, RecordsError> {
    Ok(Val {
        ty: resolve_set(ctx, &row.ty)?,
        diverges: row.diverges,
        poisoned: row.poisoned,
    })
}

fn resolve_binder(ctx: &mut Ctx, row: &BinderData) -> Result<BinderFact, RecordsError> {
    Ok(BinderFact {
        copyable: row.copyable,
        ty: resolve_set(ctx, &row.ty)?,
        mutable: row.mutable,
    })
}

fn resolve_bounds(ctx: &mut Ctx, rows: &[BoundData]) -> Result<InherentCallBounds, RecordsError> {
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let answer = resolve_answer(ctx, &row.answer)?;
        out.push((
            resolve_atom(ctx, row.variable)?,
            resolve_trait(ctx, row.trait_id)?,
            answer,
        ));
    }
    Ok(out)
}

/// The checked form of one record bound's instance answer.
fn resolve_answer(
    ctx: &mut Ctx,
    row: &BoundAnswerData,
) -> Result<ds_check::BoundAnswer, RecordsError> {
    Ok(match row {
        BoundAnswerData::Frame => ds_check::BoundAnswer::Frame,
        BoundAnswerData::One(instance) => {
            ds_check::BoundAnswer::One(resolve_instance(ctx, instance)?)
        },
        BoundAnswerData::Members(table) => ds_check::BoundAnswer::Members(
            table
                .iter()
                .map(|instance| resolve_instance(ctx, instance))
                .collect::<Result<Vec<_>, _>>()?,
        ),
    })
}

fn resolve_generic_bounds(
    ctx: &mut Ctx,
    rows: &[GenericBoundData],
) -> Result<GenericCallBounds, RecordsError> {
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let answer = resolve_answer(ctx, &row.answer)?;
        out.push((
            resolve_atom(ctx, row.variable)?,
            resolve_trait(ctx, row.trait_id)?,
            answer,
            resolve_set(ctx, &row.ty)?,
        ));
    }
    Ok(out)
}

fn resolve_trait_call(ctx: &mut Ctx, row: &TraitCallData) -> Result<TraitCall, RecordsError> {
    Ok(TraitCall {
        method: resolve_method(ctx, &row.method)?,
        trait_id: resolve_trait(ctx, row.trait_id)?,
        instance: resolve_instance(ctx, &row.instance)?,
        impl_site: row.impl_site,
        recv: resolve_set(ctx, &row.recv)?,
        bounds: resolve_bounds(ctx, &row.bounds)?,
        // the member-keyed cover answers the checking compile's own walk
        // alone; a decoded bundle carries the representative row and no
        // table, so a linked body's cover keeps the lowering refusal
        member_table: None,
    })
}

fn resolve_store(ctx: &mut Ctx, row: &PlaceStoreData) -> Result<PlaceStore, RecordsError> {
    let mut steps = Vec::with_capacity(row.steps.len());
    for step in &row.steps {
        steps.push(match step {
            PlaceStepData::Field { name, ty } => PlaceStep::Field {
                name: name.clone(),
                ty: resolve_set(ctx, ty)?,
            },
            PlaceStepData::Index { native, elem } => PlaceStep::Index {
                native: match native {
                    StoreIndexData::List => StoreIndex::List,
                    StoreIndexData::Map => StoreIndex::Map,
                },
                elem: resolve_set(ctx, elem)?,
            },
        });
    }
    Ok(PlaceStore {
        binder: row.binder,
        root_ty: resolve_set(ctx, &row.root_ty)?,
        steps,
    })
}

fn resolve_loop(ctx: &mut Ctx, row: &ComptimeLoopData) -> Result<ComptimeLoop, RecordsError> {
    let tys = resolve_sets(ctx, &row.tys)?;
    let per_instance = match &row.per_instance {
        Some(ty) => Some(resolve_set(ctx, ty)?),
        None => None,
    };
    Ok(ComptimeLoop {
        fields: row.fields.clone(),
        tags: row.tags.clone(),
        tys,
        per_instance,
        binder: row.binder,
    })
}

fn resolve_copy(ctx: &mut Ctx, row: &CopyRecordsData) -> Result<CopyRecords, RecordsError> {
    let mut out = CopyRecords::default();
    if let Some(val) = &row.val {
        out.val = Some(resolve_val(ctx, val)?);
    }
    if let Some(binder) = &row.binder {
        out.binder = Some(resolve_binder(ctx, binder)?);
    }
    if let Some(sets) = &row.generic_call {
        out.generic_call = Some(resolve_sets(ctx, sets)?);
    }
    if let Some(call) = &row.trait_call {
        out.trait_call = Some(resolve_trait_call(ctx, call)?);
    }
    if let Some(ty) = &row.is_test {
        out.is_test = Some(resolve_set(ctx, ty)?);
    }
    if let Some(store) = &row.place_store {
        out.place_store = Some(resolve_store(ctx, store)?);
    }
    if let Some(sets) = &row.member_params {
        out.member_params = Some(resolve_sets(ctx, sets)?);
    }
    if let Some(sets) = &row.member_clause {
        out.member_clause = Some(resolve_sets(ctx, sets)?);
    }
    if let Some(ty) = &row.handler_handled {
        out.handler_handled = Some(resolve_set(ctx, ty)?);
    }
    if let Some(method) = &row.inherent_call {
        out.inherent_call = Some(resolve_method(ctx, method)?);
    }
    if let Some(method) = &row.hole_show {
        out.hole_show = Some(resolve_method(ctx, method)?);
    }
    if let Some(atom) = row.directed_tag {
        out.directed_tag = Some(resolve_atom(ctx, atom)?);
    }
    if let Some(bounds) = &row.generic_bounds {
        out.generic_bounds = Some(resolve_generic_bounds(ctx, bounds)?);
    }
    if let Some(bounds) = &row.inherent_bounds {
        out.inherent_bounds = Some(resolve_bounds(ctx, bounds)?);
    }
    Ok(out)
}

fn resolve_scope(
    ctx: &mut Ctx,
    row: &InstanceScopeData,
) -> Result<ds_check::type_of::InstanceScope, RecordsError> {
    let args = resolve_sets(ctx, &row.args)?;
    // Only the Fn arm crosses the artifact; a member row never reaches
    // the encoder, so the bundle never carries one.
    Ok((
        ds_check::type_of::InstanceBody::Fn(resolve_def(ctx, row.def)?),
        std::rc::Rc::new(args),
    ))
}

fn resolve_res_row(ctx: &mut Ctx, row: &ResRowData) -> Result<Res, RecordsError> {
    Ok(match row {
        ResRowData::Def { name, type_ns } => Res::Def(if *type_ns {
            resolve_type_def(ctx, *name)?
        } else {
            resolve_def(ctx, *name)?
        }),
        ResRowData::Local { bind } => Res::Local { bind: *bind },
        ResRowData::TraitMethod(method) => Res::TraitMethod(resolve_method(ctx, method)?),
        ResRowData::Dot(dot) => Res::Dot(match dot {
            DotResRowData::Free { func, fed_param } => DotRes::Free {
                func: resolve_def(ctx, *func)?,
                fed_param: usize::try_from(*fed_param)
                    .map_err(|_| RecordsError::Decode("a fed parameter outside usize"))?,
            },
            DotResRowData::Methods { candidates } => DotRes::Methods {
                candidates: candidates
                    .iter()
                    .map(|method| resolve_method(ctx, method))
                    .collect::<Result<Vec<_>, RecordsError>>()?,
            },
            DotResRowData::Static { candidates } => DotRes::Static {
                candidates: candidates
                    .iter()
                    .map(|method| resolve_method(ctx, method))
                    .collect::<Result<Vec<_>, RecordsError>>()?,
            },
            DotResRowData::Module { func } => DotRes::Module {
                func: resolve_def(ctx, *func)?,
            },
            DotResRowData::Field => DotRes::Field,
        }),
        ResRowData::Handler => Res::Handler,
        ResRowData::Module(alias) => {
            let name = ctx.name(*alias)?;
            let module =
                ctx.package
                    .module_by_alias(name)
                    .ok_or_else(|| RecordsError::Unresolved {
                        kind: "module alias",
                        name: name.to_owned(),
                    })?;
            Res::Module(module)
        },
    })
}

/// Resolves one decoded payload onto the consumer's tables: every row
/// lands in its table under the same span the producer recorded.
pub(super) fn resolve(
    data: &RecordsData,
    universe: &mut Universe,
    package: &Package,
    env: &InstanceEnv,
    vars: Option<&VarMap>,
) -> Result<BodyRecords, RecordsError> {
    let mut ctx = Ctx {
        names: &data.names,
        vars,
        universe,
        package,
        env,
    };
    let mut out = BodyRecords::default();
    for row in &data.expr_types {
        out.expr_types
            .insert(row.at, resolve_val(&mut ctx, &row.val)?);
    }
    for row in &data.binders {
        out.binders
            .insert(row.at, resolve_binder(&mut ctx, &row.binder)?);
    }
    out.self_fns = data.self_fns.iter().copied().collect();
    out.field_calls = data.field_calls.iter().copied().collect();
    for row in &data.generic_calls {
        out.generic_calls
            .insert(row.at, resolve_sets(&mut ctx, &row.sets)?);
    }
    for row in &data.member_call_params {
        out.member_call_params
            .insert(row.at, resolve_sets(&mut ctx, &row.sets)?);
    }
    for row in &data.member_call_clauses {
        out.member_call_clauses
            .insert(row.at, resolve_sets(&mut ctx, &row.sets)?);
    }
    for row in &data.call_params {
        out.call_params
            .insert(row.at, resolve_sets(&mut ctx, &row.sets)?);
    }
    for row in &data.trait_calls {
        out.trait_calls
            .insert(row.at, resolve_trait_call(&mut ctx, &row.call)?);
    }
    for row in &data.inherent_calls {
        out.inherent_calls
            .insert(row.at, resolve_method(&ctx, &row.method)?);
    }
    for row in &data.method_selections {
        out.method_selections
            .insert(row.at, resolve_method(&ctx, &row.method)?);
    }
    for row in &data.hole_show {
        out.hole_show
            .insert(row.at, resolve_method(&ctx, &row.method)?);
    }
    for row in &data.inherent_call_bounds {
        out.inherent_call_bounds
            .insert(row.at, resolve_bounds(&mut ctx, &row.bounds)?);
    }
    for row in &data.generic_call_bounds {
        out.generic_call_bounds
            .insert(row.at, resolve_generic_bounds(&mut ctx, &row.bounds)?);
    }
    for row in &data.is_tests {
        out.is_tests.insert(row.at, resolve_set(&mut ctx, &row.ty)?);
    }
    for row in &data.directed_tags {
        out.directed_tags
            .insert(row.at, resolve_atom(&ctx, row.atom)?);
    }
    for row in &data.handler_handled {
        out.handler_handled
            .insert(row.at, resolve_set(&mut ctx, &row.set)?);
    }
    for row in &data.place_stores {
        out.place_stores
            .insert(row.at, resolve_store(&mut ctx, &row.store)?);
    }
    for row in &data.resolutions {
        out.resolutions
            .push((row.at, resolve_res_row(&mut ctx, &row.res)?));
    }
    for row in &data.comptime_records {
        out.comptime_records.insert(
            (row.path.clone(), row.at),
            resolve_copy(&mut ctx, &row.records)?,
        );
    }
    for row in &data.comptime_loops {
        out.comptime_loops
            .insert(row.at, resolve_loop(&mut ctx, &row.looped)?);
    }
    for row in &data.comptime_instance_records {
        let scope = resolve_scope(&mut ctx, &row.scope)?;
        out.comptime_instance_records.insert(
            (scope.0, scope.1, row.path.clone(), row.at),
            resolve_copy(&mut ctx, &row.records)?,
        );
    }
    for row in &data.comptime_instance_loops {
        let scope = resolve_scope(&mut ctx, &row.scope)?;
        out.comptime_instance_loops.insert(
            (scope.0, scope.1, row.at),
            resolve_loop(&mut ctx, &row.looped)?,
        );
    }
    for row in &data.comptime_nested_loops {
        let scope = match &row.scope {
            Some(scope) => Some(resolve_scope(&mut ctx, scope)?),
            None => None,
        };
        out.comptime_nested_loops.insert(
            (scope, row.path.clone(), row.at),
            resolve_loop(&mut ctx, &row.looped)?,
        );
    }
    Ok(out)
}
