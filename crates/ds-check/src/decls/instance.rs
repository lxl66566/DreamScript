//! Instance declaration: one impl item's head mints its instance row — the
//! generic head as variables, the declared bounds as conditions — after the
//! closure refuses an overlap with the instances already declared.

use super::*;

/// Records one generic inherent impl's solved head pattern and declared
/// bounds: minted variables, the solved head, and one condition per
/// declared bound — the same shapes the trait arm builds, so the two impl
/// forms read through the same machinery downstream. A bounds-free generic
/// impl records its head with no conditions: the head pattern is what a
/// call site's signature substitution and the type-keyed surface's
/// generic-impl refusal read, and an empty bound list stages nothing. A
/// head the type core cannot solve records nothing (the impl's own body
/// checking reports the target).
pub(super) fn declare_inherent_bounds(
    package: &Package,
    item: &Item,
    imp: &ImplDecl,
    decls: &mut Decls,
) {
    if imp.generics.is_empty() {
        return;
    }
    let mut vars = FxHashMap::default();
    for param in &imp.generics {
        // the same minting rule as the trait arm: a bare `$name` would
        // collide across impls (the universe is package-wide), so minted
        // variables carry the shared counter
        decls.var_counter += 1;
        let unique = format!("${}#{}", param.name.name, decls.var_counter);
        if let Ok(var) = decls.universe.declare_tag(&unique)
            && let Ok(ty) = decls.universe.atom_ty(var)
        {
            vars.insert(param.name.name.clone(), ty);
        }
    }
    let Some(head_expr) = conv_node(package, &imp.target, &vars, decls) else {
        return;
    };
    let Ok(head) = decls.universe.solve(&head_expr) else {
        return;
    };
    let mut conditions = Vec::new();
    for param in &imp.generics {
        let Some(bound) = &param.bound else { continue };
        for bound_trait in bound_traits(package, bound, decls) {
            let Some(&ty) = vars.get(&param.name.name) else {
                continue
            };
            conditions.push(Condition::new(bound_trait, ty));
        }
    }
    decls
        .inherent_impl_bounds
        .insert(item.span, InherentBounds { head, conditions });
}

/// Resolves an impl's trait reference to the underlying trait's def:
/// the name answers through the type namespace, then the link table,
/// and a type alias def follows the def its body names — an alias
/// carries no member rows of its own, so both the obligations walk and
/// the instance declaration read the trait the chain ends at. A body
/// that names no single path head misses, and a chain that cycles
/// answers none.
pub(crate) fn resolve_trait_def(package: &Package, decls: &Decls, name: &str) -> Option<DefId> {
    let def_for = |name: &str| {
        package
            .lookup_type(name)
            .or_else(|| package.foreign_type_def(name))
    };
    let mut def = def_for(name)?;
    let mut visited = FxHashSet::default();
    while package.def(def).kind == DefKind::TypeAlias {
        let (_, body) = decls.aliases.get(&def)?;
        let Type::Path { path, .. } = body else {
            return None;
        };
        let [only] = path.segments.as_slice() else {
            return None;
        };
        if !visited.insert(def) {
            return None;
        }
        def = def_for(&only.name)?;
    }
    Some(def)
}

/// Declares one impl's instances into the environment: mints variable
/// atoms for the generic parameters, converts the head (written unions
/// decompose inside `declare`), attaches trait bounds as conditions, and
/// maps coherence failures onto witness-carrying diagnostics. A failed
/// declaration leaves the environment unchanged; the impl's methods are
/// still body-checked (the checker works from the AST).
pub(super) fn declare_instance(
    package: &Package,
    item: &Item,
    imp: &ImplDecl,
    decls: &mut Decls,
    diags: &mut Vec<Diagnostic>,
) {
    let Some(trait_ref) = &imp.trait_ref else {
        declare_inherent_bounds(package, item, imp, decls);
        return;
    };
    let [trait_only] = trait_ref.path.segments.as_slice() else {
        return
    };
    // The trait reference resolves through the local type namespace
    // first, then the link table — a linked def rides no type_names
    // row — and a local alias follows to the trait it names, the same
    // route the obligations walk takes. A local impl of a linked trait
    // may shape ahead of the trait's late mint loop, so the missing id
    // forces the mint forward here — the same pull a written field
    // naming a linked type takes
    let Some(owner) = resolve_trait_def(package, decls, &trait_only.name) else {
        return;
    };
    let trait_id = match decls.traits.get(&owner) {
        Some(&trait_id) => trait_id,
        None if package.foreign().get(&owner).is_some() => {
            let Some(&trait_id) =
                force_linked(package, decls, owner).and_then(|()| decls.traits.get(&owner))
            else {
                return;
            };
            trait_id
        },
        None => return,
    };

    // The origin attribute's seal: a `#[sealed]` trait admits only its
    // declaring file's own impls. A linked trait's declaring file
    // belongs to the producer's compile and never matches a consumer
    // file, so every local impl of a linked sealed trait refuses here;
    // the producer's own impls ride its own compile and cross as its
    // own link rows.
    if let Some(seal) = decls.sealed_traits.get(&owner).copied()
        && (package.foreign().get(&owner).is_some()
            || package.def(owner).span.file != item.span.file)
    {
        diags.push(sealed_impl_diag(package, trait_only, owner, seal));
        return;
    }

    let mut vars = FxHashMap::default();
    for param in &imp.generics {
        // A bare `$name` would collide with every other impl naming its
        // parameter the same (the universe is package-wide), so minted
        // variables carry the shared counter.
        decls.var_counter += 1;
        let unique = format!("${}#{}", param.name.name, decls.var_counter);
        if let Ok(var) = decls.universe.declare_tag(&unique)
            && let Ok(ty) = decls.universe.atom_ty(var)
        {
            vars.insert(param.name.name.clone(), ty);
        }
    }

    let Some(head) = conv_node(package, &imp.target, &vars, decls) else {
        diags.push(conversion_refusal(
            "impl head",
            &imp.target,
            "the impl head",
        ));
        return;
    };

    let mut conditions = Vec::new();
    for param in &imp.generics {
        let Some(bound) = &param.bound else { continue };
        for bound_trait in bound_traits(package, bound, decls) {
            if let Some(&ty) = vars.get(&param.name.name)
                && let Some(&atom) = decls.universe.members(ty).first()
            {
                conditions.push(Condition::new(bound_trait, TypeExpr::atom(atom)));
            }
        }
    }

    // The trait reference's arguments, solved over the impl's minted
    // variables: the record a generic trait's default body reads to know
    // its own variables' substitution at a site entering through this
    // impl. A non-converting argument records nothing — the body check's
    // own trait-reference diagnostics own that shape, and the lowerer
    // refuses a missing record honestly.
    if !trait_ref.args.is_empty() {
        let mut solved_args = Vec::with_capacity(trait_ref.args.len());
        let mut solved_all = true;
        for arg in &trait_ref.args {
            let Some(solved) = conv_node(package, arg, &vars, decls)
                .and_then(|expr| decls.universe.solve(&expr).ok())
            else {
                solved_all = false;
                break;
            };
            solved_args.push(solved);
        }
        if solved_all {
            decls.trait_impl_args.insert(item.span, solved_args);
        }
    }

    // The impl's name moves the instance out of the default vocabulary:
    // coherence probes and call-site resolution run per slot, so a named
    // impl coexists with an unnamed one over the same head.
    let name = imp.name.as_ref().map(|n| Arc::from(n.name.as_str()));
    let mut written_args = Vec::with_capacity(trait_ref.args.len());
    for arg in &trait_ref.args {
        let Some(arg_expr) = conv_node(package, arg, &vars, decls) else {
            diags.push(conversion_refusal(
                "impl trait argument",
                arg,
                "the impl trait argument",
            ));
            return;
        };
        written_args.push(arg_expr);
    }

    // The membership gate reads the declared bounds before the
    // declaration consumes them: an unconditional declaration is the
    // only one whose branches record trait members.
    let memberships = conditions.is_empty();
    let decl = InstanceDecl::new(trait_id, head)
        .with_name(name)
        .with_trait_args(written_args)
        .with_conditions(conditions);
    match decls.instances.declare(&mut decls.universe, &decl) {
        Ok(ids) => {
            for id in &ids {
                decls.instance_impls.insert(*id, item.span);
            }
            // The supertrait obligations settle once every instance,
            // local and linked, stands: the entries carry each branch's
            // own solved head and kept bounds.
            for id in &ids {
                let Ok(branch_head) = decls.instances.head(*id) else {
                    continue;
                };
                let Ok(kept) = decls.instances.conditions(*id) else {
                    continue;
                };
                decls.impl_super_obligations.push(SuperObligation {
                    item: item.span,
                    trait_def: owner,
                    head: branch_head,
                    assumptions: kept
                        .iter()
                        .map(|cond| crate::instance_solve::Assumption {
                            trait_id: cond.trait_id,
                            ty: cond.ty,
                            args: Vec::new(),
                        })
                        .collect(),
                    branches: ids.clone(),
                    memberships,
                });
            }
        },
        Err(err) => diags.push(instance_diag(&decls.universe, &err, item, &imp.target)),
    }
}

/// The settle walk over the recorded impl obligations: every instance,
/// the shape pass's own and the linked rows', now stands, so each
/// entry's supertraits resolve over the full declared set. An unmet
/// obligation refuses at the impl item, naming the supertrait and the
/// head, and shadows the impl's rows — its evidence withdrawn. A
/// satisfied unconditional branch extends its head's membership
/// through the supers transitively: the widened set face the is-tests
/// and trait-typed holes read.
///
/// The walk scores to a fixed point before anything finalizes: a
/// shadow can turn another entry's serving instance into a miss (the
/// transitive chain, the deepest link first unmet only after the link
/// before it withdrew), so every pass that shadows re-scores all
/// entries; a pass that shadows nothing settles the whole batch.
pub(crate) fn settle_super_obligations(
    package: &Package,
    decls: &mut Decls,
    diags: &mut Vec<Diagnostic>,
) {
    let entries = std::mem::take(&mut decls.impl_super_obligations);
    let mut missed = vec![false; entries.len()];
    loop {
        let mut shadowed_any = false;
        for (index, ob) in entries.iter().enumerate() {
            if missed[index] || first_unmet_super(package, decls, ob).is_none() {
                continue;
            }
            missed[index] = true;
            shadowed_any = true;
            for id in &ob.branches {
                decls.instances.shadow(*id);
            }
        }
        if !shadowed_any {
            break;
        }
    }
    for ob in &entries {
        if let Some(name) = first_unmet_super(package, decls, ob) {
            diags.push(super_obligation_diag(package, decls, ob, &name));
            continue;
        }
        if !ob.memberships {
            continue;
        }
        let supers = super_ids_of(package, decls, ob.trait_def);
        let members = decls.universe.members(ob.head).to_vec();
        for atom in members {
            for &super_id in &supers {
                let _ = decls.universe.impl_trait(super_id, atom);
            }
        }
    }
}

/// The entry's first unmet supertrait, naming it for the refusal: each
/// recorded super resolves through the type namespace and the alias
/// chain, then the resolution proves an instance over the branch's own
/// head under the branch's kept bounds. Shadowing only ever removes
/// servers, so a miss stays a miss and the re-score terminates.
fn first_unmet_super(package: &Package, decls: &Decls, ob: &SuperObligation) -> Option<String> {
    let names = decls.trait_supers.get(&ob.trait_def)?.clone();
    for name in names {
        let Some(super_def) = resolve_trait_def(package, decls, &name) else {
            continue;
        };
        let Some(&super_id) = decls.traits.get(&super_def) else {
            continue;
        };
        if !crate::instance_solve::resolve(
            &decls.universe,
            &decls.instances,
            &ob.assumptions,
            super_id,
            ob.head,
            None,
        )
        .satisfied()
        {
            return Some(name);
        }
    }
    None
}

/// The def one trait id resolves back to: the reverse lookup the
/// id-keyed supers walks need (the bound records and the instance rows
/// carry ids, the supers table is def-keyed).
pub(crate) fn def_of_trait(decls: &Decls, trait_id: TraitId) -> Option<DefId> {
    decls
        .traits
        .iter()
        .find(|(_, id)| **id == trait_id)
        .map(|(def, _)| *def)
}

/// The transitive supertrait ids of one trait def: the recorded names
/// resolve breadth-first over the supers table, cycles impossible (the
/// declaration refuses them). Shared by the settle walk's membership
/// widening, the trait walk's scoped assumptions, and the lowering
/// side's bounds mirror (through `Analyzed::trait_super_ids`).
pub(crate) fn super_ids_of(package: &Package, decls: &Decls, trait_def: DefId) -> Vec<TraitId> {
    let mut out = Vec::new();
    let mut seen = FxHashSet::default();
    let mut stack = vec![trait_def];
    while let Some(current) = stack.pop() {
        let Some(names) = decls.trait_supers.get(&current) else {
            continue;
        };
        for name in names.clone() {
            let Some(next) = resolve_trait_def(package, decls, &name) else {
                continue;
            };
            if !seen.insert(next) {
                continue;
            }
            stack.push(next);
            if let Some(&id) = decls.traits.get(&next) {
                out.push(id);
            }
        }
    }
    out
}

/// The unmet supertrait obligation's refusal at the impl item: the same
/// code a call site's missing instance renders, the obligation being
/// that call's proof moved to the declaration door.
fn super_obligation_diag(
    package: &Package,
    decls: &Decls,
    ob: &SuperObligation,
    super_name: &str,
) -> Diagnostic {
    let trait_name = package.def(ob.trait_def).name.clone();
    Diagnostic::error(
        ErrorCode::UnsatisfiedConstraint,
        format!(
            "no instance of `{super_name}` for `{}`: the `{trait_name}` impl needs each \
             supertrait implemented over its own head",
            decls.universe.render(ob.head)
        ),
    )
    .with_primary(ob.item, "impl missing a supertrait instance")
}

/// The conversion door's refusal: a negated constraint names a set the
/// type core checks, but the dispatch carries no complement set, so that
/// class refuses apart from a spelling naming no atom at all.
fn conversion_refusal(subject: &str, target: &Type, label: &str) -> Diagnostic {
    let message = if negates_constraint(target) {
        format!(
            "{subject} `{}` negates a constraint; the impl door converts no complement set, so \
             spell the type without `~`",
            render_type(target)
        )
    } else {
        format!(
            "{subject} `{}` names no type the impl door checks; spell a declared type or a set \
             over declared types",
            render_type(target)
        )
    };
    Diagnostic::error(ErrorCode::TypeMismatch, message).with_primary(target.span(), label)
}

/// Renders a coherence failure as one diagnostic naming the written head,
/// the intersecting earlier head, and the witness value type; the
/// corpus's golden rejection pins this render.
pub(super) fn instance_diag(
    universe: &Universe,
    err: &crate::Error,
    item: &Item,
    target: &Type,
) -> Diagnostic {
    match err {
        crate::Error::InstanceOverlap {
            head_a, witness, ..
        } => Diagnostic::error(
            ErrorCode::InstanceOverlap,
            format!(
                "instance head `{}` intersects the `{}` instance; witness value type `{}`",
                render_type(target),
                universe.render(*head_a),
                universe.render_witness(witness)
            ),
        )
        .with_primary(target.span(), "overlapping head")
        .with_note(format!(
            "the earlier instance's head covers `{}`; two instances of one trait must be pairwise \
             disjoint",
            universe.render(*head_a)
        )),
        crate::Error::ConditionCycle { .. } => Diagnostic::error(
            ErrorCode::ConditionCycle,
            "a conditional instance's conditions reach back to itself",
        )
        .with_primary(item.span, "cyclic instance"),
        crate::Error::EmptyInstanceHead(_) => Diagnostic::error(
            ErrorCode::EmptyInstanceHead,
            "an instance head denotes the empty type",
        )
        .with_primary(target.span(), "empty head"),
        crate::Error::TupleDistributionCap { tuple, cap, .. } => Diagnostic::error(
            ErrorCode::TupleDistributionCap,
            format!(
                "the impl head's tuple `{tuple}` distributes into more than {cap} combinations; \
                 narrow the head's tuple elements to declared sets"
            ),
        )
        .with_primary(target.span(), "tuple head"),
        _ => internal_instance_diag(
            "the impl's instance refused a head the declaration walk had accepted",
            Some((item.span, "rejected impl")),
        ),
    }
}

/// The invariant face of the instance declaration doors: a typed error
/// through which the type core refuses a head the declaration walk had
/// already accepted reached a door with no refusal of its own. A site
/// stays the primary span when the door knows one, and the message asks
/// for a bug report instead of naming the type core's internal ids.
pub(super) fn internal_instance_diag(detail: &str, at: Option<(Span, &str)>) -> Diagnostic {
    let message = format!("internal checker error: {detail}; report this compile as a bug");
    let diag = Diagnostic::error(ErrorCode::InternalCheckError, message);
    match at {
        Some((span, label)) => diag.with_primary(span, label),
        None => diag,
    }
}

/// The sealed-trait refusal at the local declaration door: the
/// trait's `#[sealed]` origin attribute admits only the declaring
/// file's own impls. A linked trait's declaring file sits in the
/// producer's compile, so every impl this compile declares is a third
/// party's; a local trait's foreign-file impl stays outside the
/// declaration's own file. The message names the trait and the seal.
pub(super) fn sealed_impl_diag(
    package: &Package,
    trait_name: &Ident,
    owner: DefId,
    seal: Span,
) -> Diagnostic {
    let reason = if package.foreign().get(&owner).is_some() {
        "the trait is sealed, so only its declaring package's own impls are admitted; this compile \
         links the trait from its origin"
    } else {
        "the trait is sealed, so its impls live beside the declaration; this impl sits in another \
         file of the same package"
    };
    Diagnostic::error(
        ErrorCode::SealedImplRefused,
        format!("impl `{}` refuses: {reason}", trait_name.name),
    )
    .with_primary(trait_name.span, "impl of a sealed trait")
    .with_secondary(seal, "declared sealed here")
}

/// The registered method id of one trait member.
pub(super) fn member_id(package: &Package, trait_def: DefId, name: &str) -> Option<MethodId> {
    package
        .method_candidates(name)
        .find(|&id| package.method(id).owner == MethodOwner::Trait(trait_def))
}

/// One trait member's registered signature and declaring span: the
/// signature an impl member must agree with, and the site an agreement
/// diagnostic points back to.
pub(crate) fn trait_member_sig(
    package: &Package,
    decls: &Decls,
    trait_def: DefId,
    name: &str,
) -> Option<(Arc<FnSig>, Span)> {
    let method = member_id(package, trait_def, name)?;
    let sig = decls.members.get(&method)?.clone();
    Some((sig, package.method(method).span))
}

/// Every name a binding pattern binds, through the shared binder walker.
pub(super) fn pattern_names(pat: &Pattern) -> Vec<String> {
    crate::pattern::pattern_binders(pat)
        .into_iter()
        .map(|(_, name)| name.to_owned())
        .collect()
}

/// The declared name of an item, for package lookup. Locals never route
/// here: they register one entry per pattern binder (see `reserve_local`).
pub(super) fn item_name(item: &Item) -> &str {
    match &item.kind {
        ItemKind::Import(_) | ItemKind::Impl(_) | ItemKind::Local(_) | ItemKind::Platform(_) => "",
        ItemKind::Fn(f) | ItemKind::ExternFn(f) => f.name.name.as_str(),
        ItemKind::Struct(s) => s.name.name.as_str(),
        ItemKind::Enum(e) => e.name.name.as_str(),
        ItemKind::Tag(t) => t.name.name.as_str(),
        ItemKind::TypeAlias(a) => a.name.name.as_str(),
        ItemKind::Trait(t) => t.name.name.as_str(),
    }
}

#[cfg(test)]
mod tests {
    use ds_diag::Files;
    use ds_parse::parse;

    use super::*;

    /// A typed error no declaration door answers renders under the
    /// checker's own code, keeps the impl span, and never leaks the type
    /// core's internal wording.
    #[test]
    fn a_typed_error_no_door_answers_renders_the_internal_face() {
        let mut files = Files::new();
        let file = files.add_source(
            "probe.ds",
            "tag int\ntrait t {\n  fn f(self) -> int\n}\nimpl t for int {\n  fn f(self) -> int { \
             0 }\n}\n",
        );
        let ast = parse(&files, file).expect("the probe parses");
        let item = ast
            .blocks
            .iter()
            .flat_map(|block| &block.items)
            .find(|item| matches!(item.kind, ItemKind::Impl(_)))
            .expect("one impl declaration");
        let ItemKind::Impl(imp) = &item.kind else {
            unreachable!("the found item is the impl declaration")
        };
        let diag = instance_diag(
            &Universe::new(),
            &crate::Error::DuplicateName("int".to_owned()),
            item,
            &imp.target,
        );
        assert_eq!(diag.code, ErrorCode::InternalCheckError);
        let primary = diag
            .labels
            .iter()
            .find(|label| label.style == ds_diag::LabelStyle::Primary)
            .expect("the impl site stays primary");
        assert_eq!(primary.span, item.span);
        assert!(
            diag.message.starts_with("internal checker error: "),
            "{}",
            diag.message
        );
        assert!(
            diag.message.ends_with("; report this compile as a bug"),
            "{}",
            diag.message
        );
        assert!(
            !diag.message.contains("already declared"),
            "the type core's wording never renders: {}",
            diag.message
        );

        // The closure pass holds no single declaration site, so its face
        // renders bare instead of inventing one.
        let bare = internal_instance_diag(
            "the closed instance set refused a row the declarations had accepted",
            None,
        );
        assert_eq!(bare.code, ErrorCode::InternalCheckError);
        assert!(bare.labels.is_empty(), "the closure pass knows no site");
    }
}
