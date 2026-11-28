//! The decoder half: a bundle's names resolved onto the consumer's own
//! universe and tables. Every fact the producer addressed by name lands
//! on the declaration that answers it here, and a name nothing answers
//! (or two declarations both answer) refuses loud.

use super::*;

fn name_of(names: &[String], index: u32) -> Result<&str, RecordsError> {
    names
        .get(index as usize)
        .map(String::as_str)
        .ok_or(RecordsError::Decode(
            "a name index outside the bundle's table",
        ))
}

fn resolve_atom(universe: &Universe, names: &[String], index: u32) -> Result<TypeId, RecordsError> {
    let name = name_of(names, index)?;
    universe
        .atom_by_name(name)
        .ok_or_else(|| RecordsError::Unresolved {
            kind: "atom",
            name: name.to_owned(),
        })
}

fn resolve_trait(
    universe: &Universe,
    names: &[String],
    index: u32,
) -> Result<TraitId, RecordsError> {
    let name = name_of(names, index)?;
    universe
        .trait_by_name(name)
        .ok_or_else(|| RecordsError::Unresolved {
            kind: "trait",
            name: name.to_owned(),
        })
}

fn resolve_set(
    universe: &mut Universe,
    names: &[String],
    rows: &[u32],
) -> Result<Ty, RecordsError> {
    let mut members = Vec::with_capacity(rows.len());
    for &index in rows {
        members.push(resolve_atom(universe, names, index)?);
    }
    Ok(universe.set_ty(&members))
}

fn resolve_sets(
    universe: &mut Universe,
    names: &[String],
    rows: &[Vec<u32>],
) -> Result<Vec<Ty>, RecordsError> {
    rows.iter()
        .map(|row| resolve_set(universe, names, row))
        .collect()
}

fn resolve_def(package: &Package, names: &[String], index: u32) -> Result<DefId, RecordsError> {
    let name = name_of(names, index)?;
    let mut found = None;
    for (at, def) in package.defs().enumerate() {
        if def.name != name {
            continue;
        }
        if found.is_some() {
            return Err(RecordsError::Ambiguous {
                kind: "definition",
                name: name.to_owned(),
            });
        }
        found = Some(DefId::from_raw(
            u32::try_from(at).expect("def count fits u32"),
        ));
    }
    found.ok_or_else(|| RecordsError::Unresolved {
        kind: "definition",
        name: name.to_owned(),
    })
}

fn resolve_method(
    package: &Package,
    names: &[String],
    row: &MethodRefData,
) -> Result<MethodId, RecordsError> {
    let name = name_of(names, row.name)?;
    let mut found = None;
    for (at, method) in package.methods().enumerate() {
        if method.name != name {
            continue;
        }
        let owner = match (&row.owner, &method.owner) {
            (MethodOwnerData::Trait(owner), MethodOwner::Trait(def)) => {
                name_of(names, *owner)? == package.def(*def).name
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
fn head_is(
    universe: &Universe,
    names: &[String],
    ty: Ty,
    expected: &[u32],
) -> Result<bool, RecordsError> {
    let mut members: Vec<&str> = universe
        .members(ty)
        .iter()
        .map(|id| {
            universe
                .atom_decl(*id)
                .expect("every id has a decl")
                .name
                .as_str()
        })
        .collect();
    members.sort_unstable();
    members.dedup();
    let expected: Vec<&str> = expected
        .iter()
        .map(|index| name_of(names, *index))
        .collect::<Result<Vec<_>, RecordsError>>()?;
    Ok(members == expected)
}

fn resolve_instance(
    universe: &Universe,
    names: &[String],
    env: &InstanceEnv,
    row: &InstanceRefData,
) -> Result<InstanceId, RecordsError> {
    let trait_id = resolve_trait(universe, names, row.trait_id)?;
    let trait_name = &universe
        .trait_decl(trait_id)
        .expect("registered traits exist")
        .name;
    let mut found = None;
    for id in env.of_trait(trait_id) {
        if env.name(id) != row.name.as_deref() {
            continue;
        }
        let stored = env
            .head(id)
            .map_err(|_| RecordsError::Decode("a missing instance head"))?;
        if !head_is(universe, names, stored, &row.head)? {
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

fn resolve_val(
    universe: &mut Universe,
    names: &[String],
    row: &ValData,
) -> Result<Val, RecordsError> {
    Ok(Val {
        ty: resolve_set(universe, names, &row.ty)?,
        diverges: row.diverges,
        poisoned: row.poisoned,
    })
}

fn resolve_binder(
    universe: &mut Universe,
    names: &[String],
    row: &BinderData,
) -> Result<BinderFact, RecordsError> {
    Ok(BinderFact {
        copyable: row.copyable,
        ty: resolve_set(universe, names, &row.ty)?,
        mutable: row.mutable,
    })
}

fn resolve_bounds(
    universe: &mut Universe,
    names: &[String],
    env: &InstanceEnv,
    rows: &[BoundData],
) -> Result<InherentCallBounds, RecordsError> {
    rows.iter()
        .map(|row| {
            Ok((
                resolve_atom(universe, names, row.variable)?,
                resolve_trait(universe, names, row.trait_id)?,
                row.instance
                    .as_ref()
                    .map(|instance| resolve_instance(universe, names, env, instance))
                    .transpose()?,
            ))
        })
        .collect()
}

fn resolve_generic_bounds(
    universe: &mut Universe,
    names: &[String],
    env: &InstanceEnv,
    rows: &[GenericBoundData],
) -> Result<GenericCallBounds, RecordsError> {
    rows.iter()
        .map(|row| {
            Ok((
                resolve_atom(universe, names, row.variable)?,
                resolve_trait(universe, names, row.trait_id)?,
                row.instance
                    .as_ref()
                    .map(|instance| resolve_instance(universe, names, env, instance))
                    .transpose()?,
                resolve_set(universe, names, &row.ty)?,
            ))
        })
        .collect()
}

fn resolve_trait_call(
    universe: &mut Universe,
    names: &[String],
    package: &Package,
    env: &InstanceEnv,
    row: &TraitCallData,
) -> Result<TraitCall, RecordsError> {
    Ok(TraitCall {
        method: resolve_method(package, names, &row.method)?,
        trait_id: resolve_trait(universe, names, row.trait_id)?,
        instance: resolve_instance(universe, names, env, &row.instance)?,
        impl_site: row.impl_site,
        recv: resolve_set(universe, names, &row.recv)?,
        bounds: resolve_bounds(universe, names, env, &row.bounds)?,
    })
}

fn resolve_store(
    universe: &mut Universe,
    names: &[String],
    row: &PlaceStoreData,
) -> Result<PlaceStore, RecordsError> {
    let mut steps = Vec::with_capacity(row.steps.len());
    for step in &row.steps {
        steps.push(match step {
            PlaceStepData::Field { name, ty } => PlaceStep::Field {
                name: name.clone(),
                ty: resolve_set(universe, names, ty)?,
            },
            PlaceStepData::Index { native, elem } => PlaceStep::Index {
                native: match native {
                    StoreIndexData::List => StoreIndex::List,
                    StoreIndexData::Map => StoreIndex::Map,
                },
                elem: resolve_set(universe, names, elem)?,
            },
        });
    }
    Ok(PlaceStore {
        binder: row.binder,
        root_ty: resolve_set(universe, names, &row.root_ty)?,
        steps,
    })
}

fn resolve_loop(
    universe: &mut Universe,
    names: &[String],
    row: &ComptimeLoopData,
) -> Result<ComptimeLoop, RecordsError> {
    Ok(ComptimeLoop {
        fields: row.fields.clone(),
        tags: row.tags.clone(),
        tys: resolve_sets(universe, names, &row.tys)?,
        per_instance: match &row.per_instance {
            Some(ty) => Some(resolve_set(universe, names, ty)?),
            None => None,
        },
        binder: row.binder,
    })
}

fn resolve_copy(
    universe: &mut Universe,
    names: &[String],
    package: &Package,
    env: &InstanceEnv,
    row: &CopyRecordsData,
) -> Result<CopyRecords, RecordsError> {
    let mut out = CopyRecords::default();
    if let Some(val) = &row.val {
        out.val = Some(resolve_val(universe, names, val)?);
    }
    if let Some(binder) = &row.binder {
        out.binder = Some(resolve_binder(universe, names, binder)?);
    }
    if let Some(sets) = &row.generic_call {
        out.generic_call = Some(resolve_sets(universe, names, sets)?);
    }
    if let Some(call) = &row.trait_call {
        out.trait_call = Some(resolve_trait_call(universe, names, package, env, call)?);
    }
    if let Some(ty) = &row.is_test {
        out.is_test = Some(resolve_set(universe, names, ty)?);
    }
    if let Some(store) = &row.place_store {
        out.place_store = Some(resolve_store(universe, names, store)?);
    }
    if let Some(sets) = &row.member_params {
        out.member_params = Some(resolve_sets(universe, names, sets)?);
    }
    if let Some(sets) = &row.member_clause {
        out.member_clause = Some(resolve_sets(universe, names, sets)?);
    }
    if let Some(ty) = &row.handler_handled {
        out.handler_handled = Some(resolve_set(universe, names, ty)?);
    }
    if let Some(method) = &row.inherent_call {
        out.inherent_call = Some(resolve_method(package, names, method)?);
    }
    if let Some(method) = &row.hole_show {
        out.hole_show = Some(resolve_method(package, names, method)?);
    }
    if let Some(atom) = row.directed_tag {
        out.directed_tag = Some(resolve_atom(universe, names, atom)?);
    }
    if let Some(bounds) = &row.generic_bounds {
        out.generic_bounds = Some(resolve_generic_bounds(universe, names, env, bounds)?);
    }
    if let Some(bounds) = &row.inherent_bounds {
        out.inherent_bounds = Some(resolve_bounds(universe, names, env, bounds)?);
    }
    Ok(out)
}

fn resolve_scope(
    universe: &mut Universe,
    names: &[String],
    package: &Package,
    row: &InstanceScopeData,
) -> Result<ds_check::type_of::InstanceScope, RecordsError> {
    Ok((
        resolve_def(package, names, row.def)?,
        std::rc::Rc::new(resolve_sets(universe, names, &row.args)?),
    ))
}

/// Resolves one decoded payload onto the consumer's tables: every row
/// lands in its table under the same span the producer recorded.
pub(super) fn resolve(
    data: &RecordsData,
    universe: &mut Universe,
    package: &Package,
    env: &InstanceEnv,
) -> Result<BodyRecords, RecordsError> {
    let names = &data.names;
    let mut out = BodyRecords::default();
    for row in &data.expr_types {
        out.expr_types
            .insert(row.at, resolve_val(universe, names, &row.val)?);
    }
    for row in &data.binders {
        out.binders
            .insert(row.at, resolve_binder(universe, names, &row.binder)?);
    }
    out.self_fns = data.self_fns.iter().copied().collect();
    out.field_calls = data.field_calls.iter().copied().collect();
    for row in &data.generic_calls {
        out.generic_calls
            .insert(row.at, resolve_sets(universe, names, &row.sets)?);
    }
    for row in &data.member_call_params {
        out.member_call_params
            .insert(row.at, resolve_sets(universe, names, &row.sets)?);
    }
    for row in &data.member_call_clauses {
        out.member_call_clauses
            .insert(row.at, resolve_sets(universe, names, &row.sets)?);
    }
    for row in &data.call_params {
        out.call_params
            .insert(row.at, resolve_sets(universe, names, &row.sets)?);
    }
    for row in &data.trait_calls {
        out.trait_calls.insert(
            row.at,
            resolve_trait_call(universe, names, package, env, &row.call)?,
        );
    }
    for row in &data.inherent_calls {
        out.inherent_calls
            .insert(row.at, resolve_method(package, names, &row.method)?);
    }
    for row in &data.method_selections {
        out.method_selections
            .insert(row.at, resolve_method(package, names, &row.method)?);
    }
    for row in &data.inherent_call_bounds {
        out.inherent_call_bounds
            .insert(row.at, resolve_bounds(universe, names, env, &row.bounds)?);
    }
    for row in &data.generic_call_bounds {
        out.generic_call_bounds.insert(
            row.at,
            resolve_generic_bounds(universe, names, env, &row.bounds)?,
        );
    }
    for row in &data.is_tests {
        out.is_tests
            .insert(row.at, resolve_set(universe, names, &row.ty)?);
    }
    for row in &data.directed_tags {
        out.directed_tags
            .insert(row.at, resolve_atom(universe, names, row.atom)?);
    }
    for row in &data.handler_handled {
        out.handler_handled
            .insert(row.at, resolve_set(universe, names, &row.set)?);
    }
    for row in &data.place_stores {
        out.place_stores
            .insert(row.at, resolve_store(universe, names, &row.store)?);
    }
    for row in &data.comptime_records {
        out.comptime_records.insert(
            (row.path.clone(), row.at),
            resolve_copy(universe, names, package, env, &row.records)?,
        );
    }
    for row in &data.comptime_loops {
        out.comptime_loops
            .insert(row.at, resolve_loop(universe, names, &row.looped)?);
    }
    for row in &data.comptime_instance_records {
        out.comptime_instance_records.insert(
            (
                resolve_def(package, names, row.scope.def)?,
                std::rc::Rc::new(resolve_sets(universe, names, &row.scope.args)?),
                row.path.clone(),
                row.at,
            ),
            resolve_copy(universe, names, package, env, &row.records)?,
        );
    }
    for row in &data.comptime_instance_loops {
        out.comptime_instance_loops.insert(
            (
                resolve_def(package, names, row.scope.def)?,
                std::rc::Rc::new(resolve_sets(universe, names, &row.scope.args)?),
                row.at,
            ),
            resolve_loop(universe, names, &row.looped)?,
        );
    }
    for row in &data.comptime_nested_loops {
        let scope = match &row.scope {
            Some(scope) => Some(resolve_scope(universe, names, package, scope)?),
            None => None,
        };
        out.comptime_nested_loops.insert(
            (scope, row.path.clone(), row.at),
            resolve_loop(universe, names, &row.looped)?,
        );
    }
    Ok(out)
}
