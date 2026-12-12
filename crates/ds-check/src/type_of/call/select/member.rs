//! The member call itself: `Self` and the trait's generics bound at the
//! site, the argument walk the dispatch contracts, the deferred ambiguity's
//! refinement, and a member's own generic clause.

use super::super::{super::*, clause::ClauseSite};

/// A deferred ambiguity's argument walk: the staged slot values, which
/// parameters already solved, and the walked arguments.
type ArgWalk<'a> = (Vec<Option<Val>>, Vec<bool>, Vec<Option<&'a Expr>>);

impl Bodies<'_> {
    /// The `Self` a member call binds: the receiver's type, widened to the
    /// solving instance's written head when that head is closed and
    /// contains the receiver — the dispatched member body was checked
    /// over the written head, so its `Self`-typed parameters accept the
    /// head's whole member set and a case-narrowed receiver does not
    /// pins them to its own case. A generic written head keeps the
    /// receiver, which carries the call's substitution. The dot-call's
    /// selected resolution arrives from selection; the other call
    /// spellings solve the pair here.
    pub(in crate::type_of) fn self_binding(
        &self,
        method: MethodId,
        recv: Ty,
        resolution: Option<&Resolution>,
    ) -> Ty {
        let MethodOwner::Trait(def) = &self.package.method(method).owner else {
            return recv;
        };
        let Some(&trait_id) = self.decls.traits.get(def) else {
            return recv;
        };
        let resolved;
        let resolution = if let Some(resolution) = resolution {
            resolution
        } else {
            resolved = self.instance_resolution(trait_id, recv);
            &resolved
        };
        let (&Resolution::Unique(id) | &Resolution::Covered(id)) = resolution else {
            return recv;
        };
        let Ok(written) = self.decls.instances.written(id) else {
            return recv;
        };
        if self.decls.universe.contains(written, recv)
            && !crate::instance_solve::head_carries_vars(&self.decls.universe, written)
        {
            written
        } else {
            recv
        }
    }

    /// One selected method's call check: the member signature with `Self`
    /// bound through [`Self::self_binding`] and the trait's own generics
    /// bound through the dispatch's solved instance (the impl's trait
    /// reference rewritten against the receiver), so arguments check
    /// against the site's substitution — a generic parameter left free
    /// bound itself to any argument, accepting types the substitution
    /// does not cover. A value receiver passes through the
    /// same mut-window exclusivity gate as a free call's fed argument.
    /// The dot-call's selected resolution arrives from
    /// selection (the pair solved once there); the other call spellings
    /// pass `None` and solve here. A member-keyed cover's argument
    /// contract is the intersection over its covering rows: one static
    /// argument feeds whichever member the value carries at runtime, so
    /// it checks against every row's substituted parameter type. An `open`
    /// row set arrives from a gate that deferred an ambiguous receiver
    /// The applied `box[t]` receiver's held element type.
    pub(in crate::type_of) fn box_element(&self, ty: Ty) -> Option<Ty> {
        let def = self.package.lookup_type("box")?;
        let ctor = self.decls.atoms.get(&def).copied()?;
        let [atom] = self.decls.universe.members(ty) else {
            return None;
        };
        let decl = self.decls.universe.atom_decl(*atom).ok()?;
        let AtomKind::Apply(head, args) = &decl.kind else {
            return None;
        };
        if *head != ctor || args.len() != 1 {
            return None;
        }
        Some(args[0])
    }

    /// head: the arguments walk once, their types pick the serving face,
    /// and the call proceeds exactly as the refined face's own dispatch.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::type_of) fn member_call(
        &mut self,
        method: MethodId,
        sig: &FnSig,
        recv_ty: Ty,
        recv_expr: Option<&Expr>,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
        resolution: Option<&Resolution>,
        open: Option<&[InstanceId]>,
    ) -> Val {
        let self_ty = self.self_binding(method, recv_ty, resolution);
        let mut primary_self = self_ty;
        let mut vars = FxHashMap::from_iter([("Self".to_owned(), self_ty)]);
        let owner_trait = match &self.package.method(method).owner {
            MethodOwner::Trait(def) => Some((*def, self.decls.traits.get(def).copied())),
            MethodOwner::Inherent(_) => None,
        };
        // A member-keyed cover answers one instance per receiver member and
        // [`Resolution::solved`] names none of them: the trait's generics
        // bind per covering row, and one static argument feeds whichever
        // member the value carries at runtime, so every row keeps its own
        // substitution and its own `Self`.
        let mut rows: Vec<(FxHashMap<String, Ty>, Ty)> = Vec::new();
        // Whether the site's dispatch leaves any of the trait's declared
        // generics free for the call's arguments to bind: a solved
        // instance's substitution and a bound assumption stage what the
        // receiver names, and a generic the receiver head does not mention
        // stays open until the argument walk (a bare trait bound stages no
        // application at all). The member-keyed cover stays out: one
        // static argument feeds whichever row's member the value carries,
        // so its rows keep their own substitutions alone.
        let mut arg_open: Option<DefId> = None;
        if let Some((def, Some(trait_id))) = owner_trait {
            let resolved;
            let resolution = if let Some(resolution) = resolution {
                resolution
            } else {
                resolved = self.instance_resolution(trait_id, recv_ty);
                &resolved
            };
            if let Some(table) = resolution.member_table() {
                let members = self.decls.universe.members(recv_ty).to_vec();
                // The table stays index-aligned with the receiver's member
                // order: one row per member, the runtime dispatch's key. A
                // divergence is this checker's own bug, so the site refuses
                // instead of typing a row against the whole receiver.
                if table.len() != members.len() {
                    self.error(
                        ErrorCode::InternalCheckError,
                        format!(
                            "internal checker error: the member-keyed cover carries {} rows over \
                             a receiver with {} members; report this compile as a bug",
                            table.len(),
                            members.len(),
                        ),
                        span,
                        "misaligned member table",
                    );
                    return Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    };
                }
                for (index, &instance) in table.iter().enumerate() {
                    // the row's member body was checked over its own head,
                    // so its `Self` is the member this row serves
                    let row_self = self.decls.universe.set_ty(&[members[index]]);
                    let mut row = FxHashMap::from_iter([("Self".to_owned(), row_self)]);
                    for (name, ty) in self.trait_generic_bindings(def, instance, recv_ty) {
                        row.insert(name, ty);
                    }
                    if index == 0 {
                        vars = row;
                        primary_self = row_self;
                    } else {
                        rows.push((row, row_self));
                    }
                }
            } else if let Some(instance) = resolution.solved() {
                for (name, ty) in self.trait_generic_bindings(def, instance, recv_ty) {
                    vars.insert(name, ty);
                }
                arg_open = Some(def);
            } else if let Some(bound) = self.covering_assumption(trait_id, recv_ty) {
                // A generic impl body's dispatch over its own bound
                // variable: no instance serves the variable, so the bound's
                // trait application stages the trait's generics. A bare
                // bound (`[t: enc]`) stages none, so every application
                // generic arrives here free.
                for (name, ty) in self.bound_generic_bindings(def, &bound.args) {
                    vars.insert(name, ty);
                }
                arg_open = Some(def);
            }
        }
        // A generic inherent impl's head pattern binds its variables at
        // the call: the receiver unifies with the head, and each
        // variable's solved type substitutes into the member's written
        // signature (the trait branch's instance substitution mirrored
        // on the inherent side — a variable the head does not bind, or a
        // receiver it cannot unify with, leaves the written name to the
        // ordinary solver).
        if let Some(&impl_site) = self.decls.inherent_impls.get(&method)
            && let Some(record) = self.decls.inherent_impl_bounds.get(&impl_site).cloned()
            && let Some(pairs) = crate::instance_solve::pattern_substitution(
                &self.decls.universe,
                record.head,
                self_ty,
            )
        {
            for (var, members) in pairs {
                let Some(name) = crate::instance_solve::var_param_name(&self.decls.universe, var)
                else {
                    continue;
                };
                let ty = self.decls.universe.set_ty(&members);
                vars.insert(name, ty);
            }
        }
        self.type_vars.push(vars);
        // The receiver already filled the `self` parameter;
        // the remaining arguments feed the rest. A receiverless member
        // (the type-keyed surface) has no filled slot, so the written
        // arguments feed the whole signature. The receiver's own slot
        // types as the call's Self binding: the declaration leaves
        // `self` un-annotated, and every other un-annotated parameter
        // keeps its written spelling to the ordinary solver below.
        let skip = usize::from(sig.params.first().is_some_and(|p| p.name == "self"));
        let mut param_tys = self.member_param_tys(sig, skip, primary_self);
        // The covering rows' parameter types, each under its own
        // substitution: the argument walk intersects them.
        let mut row_param_tys: Vec<Vec<Option<Ty>>> = Vec::with_capacity(rows.len());
        for (bindings, row_self) in rows {
            self.type_vars.push(bindings);
            row_param_tys.push(self.member_param_tys(sig, skip, row_self));
            self.type_vars.pop();
        }
        // The site's solved parameter types, for the call-site staging
        // a dispatch through a body no planned def names reads (a linked
        // member's): recorded only when every parameter solves, so a
        // written type this site could not spell keeps the consuming
        // side's own fallback.
        if param_tys.iter().all(Option::is_some) {
            self.record_member_params(span, param_tys.iter().filter_map(|ty| *ty).collect());
        }
        // The member-keyed cover's per-row rows, the representative row
        // first: the lowering stages one argument set for whichever row
        // serves the value at runtime, so it reads every row's parameter
        // types and refuses a staged-layout disagreement.
        if param_tys
            .iter()
            .chain(row_param_tys.iter().flatten())
            .all(Option::is_some)
        {
            let mut per_row = Vec::with_capacity(row_param_tys.len() + 1);
            per_row.push(param_tys.iter().filter_map(|ty| *ty).collect());
            for row in &row_param_tys {
                per_row.push(row.iter().filter_map(|ty| *ty).collect());
            }
            if per_row.len() > 1 {
                self.record_member_param_rows(span, per_row);
            }
        }
        // The bounded channel's payload crosses to the receiving fiber:
        // a reference would name a foreign store's arena object there.
        let channel_payload = {
            let method = self.package.method(method);
            matches!(&method.owner, MethodOwner::Inherent(owner) if owner == "chan")
                && matches!(method.name.as_str(), "send" | "send_deadline")
        };
        if channel_payload && let Some(payload) = param_tys.last().copied().flatten() {
            self.refuse_reference_payload(payload, span, "the channel payload");
        }
        // The owning container's copied-out answer over a claimed held
        // value stages as a borrow: the hook fact belongs to the
        // container's object, and the answer reaches no past the
        // enclosing statement. Recording the call's span lets the `var`
        // binding and the var store refuse the reach extension at their
        // own spans — the unbox spelling moves the claim out whole-span
        // and stays free.
        let record = self.package.method(method);
        if matches!(&record.owner, MethodOwner::Inherent(owner) if owner == "box")
            && record.name == "get"
            && let Some(elem) = self.box_element(recv_ty)
            && crate::linearity::ty_claims_deinit(self.decls, elem)
        {
            self.borrowed_box_gets.insert(span);
        }
        // The receiver expression fills the `self` slot, so a `mut self`
        // member checks its exclusivity exactly like a free call's fed
        // `mut` argument: a dot-call on a `const` binding of a
        // copyable type rejects identically to the free-function
        // spelling. The static tier passes no receiver, so it skips. A
        // non-receiver `mut` parameter windows the caller's storage the
        // same way a free fn's does, so each argument walk gates that
        // tail after staging its slots.
        if skip == 1
            && let Some(recv) = recv_expr
        {
            self.check_mut_window_args(&[Some(recv)], &sig.params[..1]);
        }
        // The deferred ambiguity decides here: the arguments walk once
        // and their types bind the trait's declared generics, the rows
        // whose stored application disagrees with a binding drop, and a
        // sole survivor re-enters the flow as its own dispatch — record,
        // substitution, signature, return. A call the arguments decide
        // nothing for reports the ambiguity at its own span, as the
        // unresolved dispatch it is. A member with its own generic clause
        // never arrives (its callers keep the unresolved refusal).
        let mut walked: Option<ArgWalk<'_>> = None;
        let mut refined: Option<InstanceId> = None;
        if let Some(candidates) = open
            && let Some((def, Some(trait_id))) = owner_trait
        {
            if let Some(slots) = self.arg_slots(None, skip, args, trailing, &sig.params, span) {
                self.check_mut_window_args(&slots[skip..], &sig.params[skip..]);
                let checked =
                    self.check_slots(&slots[skip..], &sig.params[skip..], &param_tys[skip..]);
                let solved_then: Vec<bool> =
                    param_tys[skip..].iter().map(Option::is_some).collect();
                refined = self.refine_ambiguous(def, candidates, sig, &checked);
                if let Some(instance) = refined {
                    self.type_vars.pop();
                    let solved = Resolution::Unique(instance);
                    self.record_solved_dispatch(method, recv_ty, Some(&solved), span);
                    let self_ty = self.self_binding(method, recv_ty, Some(&solved));
                    let mut vars = FxHashMap::from_iter([("Self".to_owned(), self_ty)]);
                    for (name, ty) in self.trait_generic_bindings(def, instance, recv_ty) {
                        vars.insert(name, ty);
                    }
                    self.type_vars.push(vars);
                    param_tys = self.member_param_tys(sig, skip, self_ty);
                    if param_tys.iter().all(Option::is_some) {
                        self.record_member_params(
                            span,
                            param_tys.iter().filter_map(|ty| *ty).collect(),
                        );
                    }
                    walked = Some((checked, solved_then, slots));
                } else {
                    self.instance_ambiguity(trait_id, recv_ty, candidates, span);
                    self.type_vars.pop();
                    return Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    };
                }
            } else {
                // the arity refused on its own; the dispatch reports
                // as the unresolved ambiguity it stayed
                self.instance_ambiguity(trait_id, recv_ty, candidates, span);
                self.type_vars.pop();
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                };
            }
        }
        if !sig.generics.is_empty() {
            // A member's own generic clause solves through the solver both
            // call spellings share: the receiver and the impl's variables
            // are already bound (the `vars` push above), and the
            // signature's first parameter is the receiver slot it skipped.
            let val = self.solve_clause(ClauseSite::Member, sig, None, skip, args, trailing, span);
            self.type_vars.pop();
            return val;
        }
        if let Some((checked, solved_then, slots)) = &walked {
            // The containment checks the walk could not run: a
            // parameter whose written type only solves once the refined
            // substitution holds typed its argument without an
            // expectation.
            for (((slot, val), param_ty), solved_then) in slots[skip..]
                .iter()
                .zip(checked.iter())
                .zip(param_tys[skip..].iter())
                .zip(solved_then.iter())
            {
                if let (Some(arg), Some(val), Some(ty)) = (slot, *val, *param_ty)
                    && !*solved_then
                {
                    self.expect_contains(val, ty, arg.span(), "argument");
                }
            }
        } else if let Some(slots) = self.arg_slots(None, skip, args, trailing, &sig.params, span) {
            self.check_mut_window_args(&slots[skip..], &sig.params[skip..]);
            let walked = self.check_slots(&slots[skip..], &sig.params[skip..], &param_tys[skip..]);
            // The dispatch's free trait generics bind from the walked
            // arguments: the member's written parameter types match the
            // argument types structurally, each name the receiver's
            // substitution left free carries the argument its written
            // parameter names, and a call binding nothing keeps the walk
            // as it ran. The substitution's own parameter types re-solve
            // and the containment checks the walk could not run (the
            // parameters whose written types only solve once the binding
            // holds) fire after, exactly as the refined ambiguity's
            // re-entry does; the result then solves under the extended
            // scope instead of falling to unit.
            if let Some(def) = arg_open {
                let solved_then: Vec<bool> = param_tys.iter().map(Option::is_some).collect();
                if self.bind_free_generics_from_arguments(def, sig, skip, &walked) {
                    param_tys = self.member_param_tys(sig, skip, primary_self);
                    if param_tys.iter().all(Option::is_some) {
                        self.record_member_params(
                            span,
                            param_tys.iter().filter_map(|ty| *ty).collect(),
                        );
                    }
                    for (((slot, val), param_ty), solved_at_walk) in slots[skip..]
                        .iter()
                        .zip(walked.iter())
                        .zip(param_tys[skip..].iter())
                        .zip(solved_then.iter())
                    {
                        if let (Some(arg), Some(val), Some(ty)) = (slot, *val, *param_ty)
                            && !*solved_at_walk
                        {
                            self.expect_contains(val, ty, arg.span(), "argument");
                        }
                    }
                }
            }
            self.check_row_arguments(
                &slots[skip..],
                skip,
                &param_tys[skip..],
                &row_param_tys,
                &walked,
            );
        }
        let ret = sig
            .ret
            .as_ref()
            .and_then(|r| self.solve_here(r))
            .unwrap_or_else(|| self.unit());
        self.type_vars.pop();
        self.refuse_claiming_element_read(method, ret, recv_expr, span);
        if let Some(instance) = refined {
            // the refined site seeds like the callers do (their own seed
            // ran on the unresolved ambiguity)
            let solved = Resolution::Unique(instance);
            self.seed_member_instance(method, recv_ty, span, sig, Some(&solved));
        }
        Val {
            ty: ret,
            diverges: self.decls.universe.is_empty(ret),
            poisoned: false,
        }
    }

    /// The checked reads' claiming-element face: `list.get`/`map.get`
    /// answer `t | none` (`list.first` the same optional), the ok side
    /// re-spanning the element's own words under the miss tag — a
    /// deinit-carrying element's hook would fire at the read, before the
    /// caller ever sees the word. No copy-out or move-out member exists
    /// for a claiming element, so the read refuses here at the call's
    /// own span, naming the element type and pointing at the collection,
    /// and the lowering door stays unreachable (its DS4009 remains the
    /// backstop).
    fn refuse_claiming_element_read(
        &mut self,
        method: MethodId,
        ret: Ty,
        recv_expr: Option<&Expr>,
        span: Span,
    ) {
        let checked_read = {
            let method = self.package.method(method);
            matches!(
                &method.owner,
                MethodOwner::Inherent(owner)
                    if matches!(owner.as_str(), "list" | "map")
                        && matches!(method.name.as_str(), "get" | "first")
            )
        };
        if !checked_read || !crate::linearity::ty_carries_deinit_hook(self.decls, ret) {
            return;
        }
        let none = self.none_ty();
        let element = self.decls.universe.diff(ret, none);
        let element = if self.decls.universe.is_empty(element) { ret } else { element };
        let mut diag = Diagnostic::error(
            ErrorCode::LinearElementRead,
            format!(
                "the checked read takes its `{}` element out of the collection; a deinit-carrying \
                 element has no copy-out or move-out member, so the read cannot compose",
                self.decls.universe.render(element)
            ),
        )
        .with_primary(span, "claiming element read");
        if let Some(recv) = recv_expr {
            diag = diag.with_secondary(recv.span(), "the collection holds the element's one claim");
        }
        self.diags.push(diag);
    }

    /// One substitution's solved parameter types at a member call site:
    /// the written types solved under the active `type_vars`, the
    /// receiver slot typed by that substitution's own `Self`.
    fn member_param_tys(&mut self, sig: &FnSig, skip: usize, self_ty: Ty) -> Vec<Option<Ty>> {
        sig.params
            .iter()
            .enumerate()
            .map(|(index, param)| match param.ty.as_ref() {
                Some(ty) => self.solve_here(ty),
                None if index < skip => Some(self_ty),
                None => None,
            })
            .collect()
    }

    /// The argument contract of a member-keyed cover: one static argument
    /// feeds whichever member the value carries at runtime, so it must
    /// satisfy every covering row's substituted parameter type — a row's
    /// answer the representative row already refused stays silent, and
    /// the rows naming the same type check it once.
    fn check_row_arguments(
        &mut self,
        slots: &[Option<&Expr>],
        skip: usize,
        param_tys: &[Option<Ty>],
        rows: &[Vec<Option<Ty>>],
        walked: &[Option<Val>],
    ) {
        for (index, (slot, val)) in slots.iter().zip(walked.iter()).enumerate() {
            let (Some(arg), Some(val)) = (slot, val) else {
                continue;
            };
            let primary = param_tys.get(index).copied().flatten();
            if let Some(primary) = primary
                && !self.decls.universe.contains(primary, val.ty)
            {
                continue;
            }
            let mut checked: Vec<Ty> = primary.into_iter().collect();
            for row in rows {
                let Some(expected) = row.get(index + skip).copied().flatten() else {
                    continue;
                };
                if checked.contains(&expected) {
                    continue;
                }
                checked.push(expected);
                self.expect_contains(*val, expected, arg.span(), "argument");
            }
        }
    }

    /// The trait's own generics bound at one dispatch: the solved
    /// instance's impl spelling rewritten against the receiver, each
    /// declared name carrying its site type (a name the substitution
    /// leaves free carries none).
    fn trait_generic_bindings(
        &mut self,
        def: DefId,
        instance: InstanceId,
        recv_ty: Ty,
    ) -> Vec<(String, Ty)> {
        let Some(names) = self.decls.trait_generics.get(&def).cloned() else {
            return Vec::new();
        };
        // A linked row carries no local impl site: its application rides
        // the instance row itself, so the stored arguments are the
        // written ones this site rewrites against the receiver.
        let decl_args = match self.decls.instance_impls.get(&instance) {
            Some(&site) => match self.decls.trait_impl_args.get(&site).cloned() {
                Some(args) => args,
                None => return Vec::new(),
            },
            None => match self.decls.instances.trait_args(instance) {
                Ok(args) => args.to_vec(),
                Err(_) => return Vec::new(),
            },
        };
        let Some(substituted) = crate::instance_solve::substituted_trait_args(
            &mut self.decls.universe,
            &self.decls.instances,
            instance,
            &decl_args,
            recv_ty,
        ) else {
            return Vec::new();
        };
        names
            .iter()
            .zip(substituted)
            .filter_map(|(name, ty)| ty.map(|ty| (name.clone(), ty)))
            .collect()
    }

    /// The trait's declared generics bound by an in-scope bound's written
    /// application: each name carries the argument the bound spells, and a
    /// short list binds the common prefix alone.
    fn bound_generic_bindings(&self, def: DefId, args: &[Ty]) -> Vec<(String, Ty)> {
        let Some(names) = self.decls.trait_generics.get(&def) else {
            return Vec::new();
        };
        names.iter().cloned().zip(args.iter().copied()).collect()
    }

    /// Binds the dispatch's still-free trait generics from the walked
    /// arguments: the member's written parameter types match the argument
    /// types (the generic call's structural binding), each free name
    /// carrying the type its written parameter names, and a name the
    /// receiver's substitution already bound never rebinds — the walk
    /// checked that argument against the bound substitution, so the
    /// agreement already held or refused. An errored argument's empty type
    /// binds nothing, keeping the cascade under its root cause. The active
    /// scope extends in place; `true` when a name gained a binding, so the
    /// caller re-solves the substitution's own parameter types.
    fn bind_free_generics_from_arguments(
        &mut self,
        def: DefId,
        sig: &FnSig,
        skip: usize,
        walked: &[Option<Val>],
    ) -> bool {
        let names = self
            .decls
            .trait_generics
            .get(&def)
            .cloned()
            .unwrap_or_default();
        if names.is_empty() {
            return false;
        }
        let scope = self
            .type_vars
            .last()
            .expect("member_call pushed its substitution scope");
        let free: Vec<GenericParam> = names
            .iter()
            .filter(|name| !scope.contains_key(*name))
            .map(|name| GenericParam {
                name: name.clone(),
                span: sig
                    .params
                    .first()
                    .map_or(Span::new(FileId::new(0), 0, 0), |p| p.span),
                bound: None,
            })
            .collect();
        if free.is_empty() {
            return false;
        }
        let mut subst = FxHashMap::default();
        for (param, val) in sig.params.iter().skip(skip).zip(walked.iter()) {
            let (Some(written), Some(val)) = (&param.ty, val) else {
                continue;
            };
            if self.decls.universe.is_empty(val.ty) {
                continue;
            }
            self.match_param(written, val.ty, &free, &mut subst);
        }
        if subst.is_empty() {
            return false;
        }
        let mut scope = self
            .type_vars
            .pop()
            .expect("member_call pushed its substitution scope");
        scope.extend(subst);
        self.type_vars.push(scope);
        true
    }
}
