//! The member call itself: `Self` and the trait's generics bound at the
//! site, the argument walk the dispatch contracts, the deferred ambiguity's
//! refinement, and a member's own generic clause.

use super::super::super::*;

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
    /// pass `None` and solve here. An `open` row set arrives from a gate
    /// that deferred an ambiguous receiver head: the arguments walk
    /// once, their types pick the serving face, and the call proceeds
    /// exactly as the refined face's own dispatch.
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
        let mut vars = FxHashMap::from_iter([("Self".to_owned(), self_ty)]);
        let owner_trait = match &self.package.method(method).owner {
            MethodOwner::Trait(def) => Some((*def, self.decls.traits.get(def).copied())),
            MethodOwner::Inherent(_) => None,
        };
        if let Some((def, Some(trait_id))) = owner_trait {
            match match resolution {
                Some(resolution) => Resolution::solved(resolution),
                None => self.instance_resolution(trait_id, recv_ty).solved(),
            } {
                Some(instance) => {
                    for (name, ty) in self.trait_generic_bindings(def, instance, recv_ty) {
                        vars.insert(name, ty);
                    }
                },
                // A generic impl body's dispatch over its own bound
                // variable: no instance serves the variable, so the bound's
                // trait application stages the trait's generics.
                None => {
                    if let Some(bound) = self.covering_assumption(trait_id, recv_ty) {
                        for (name, ty) in self.bound_generic_bindings(def, &bound.args) {
                            vars.insert(name, ty);
                        }
                    }
                },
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
        let mut param_tys = Vec::with_capacity(sig.params.len());
        for (index, param) in sig.params.iter().enumerate() {
            param_tys.push(match param.ty.as_ref() {
                Some(t) => self.solve_here(t),
                None if index < skip => Some(self_ty),
                None => None,
            });
        }
        // The site's solved parameter types, for the call-site staging
        // a dispatch through a body no planned def names reads (a linked
        // member's): recorded only when every parameter solves, so a
        // written type this site could not spell keeps the consuming
        // side's own fallback.
        if param_tys.iter().all(Option::is_some) {
            self.record_member_params(span, param_tys.iter().filter_map(|ty| *ty).collect());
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
                    param_tys = Vec::with_capacity(sig.params.len());
                    for (index, param) in sig.params.iter().enumerate() {
                        param_tys.push(match param.ty.as_ref() {
                            Some(t) => self.solve_here(t),
                            None if index < skip => Some(self_ty),
                            None => None,
                        });
                    }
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
            // A member's own generic clause solves at its call sites like
            // a free fn's: the receiver and the impl's variables are
            // already bound (the `vars` push above), so only the clause
            // mints here — the call's own solving feeds the written
            // signature's remaining names.
            let val = self.member_call_generics(sig, skip, args, trailing, span);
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
            self.check_slots(&slots[skip..], &sig.params[skip..], &param_tys[skip..]);
        }
        let ret = sig
            .ret
            .as_ref()
            .and_then(|r| self.solve_here(r))
            .unwrap_or_else(|| self.unit());
        self.type_vars.pop();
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

    /// One member call over a signature carrying its own generic
    /// clause: the free-fn call's solving mirrored onto the member —
    /// non-lambda arguments bind variables structurally, lambda
    /// arguments check against their fn-typed parameter binding the
    /// return variables, the return solves under the substitution. The
    /// solved clause records beside the call — the site's instantiation
    /// the lowering's discovery keys the callee's per-shape body by,
    /// every parameter solved or no record (an unsolved site keeps the
    /// callee's ONE body); a declared bound on the clause still refuses
    /// here when the solved type carries no serving instance.
    pub(in crate::type_of) fn member_call_generics(
        &mut self,
        sig: &FnSig,
        skip: usize,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
    ) -> Val {
        let var_atoms: Vec<TypeId> = sig
            .generics
            .iter()
            .map(|p| self.mint_var(&p.name))
            .collect();
        let mut subst: FxHashMap<String, Ty> = FxHashMap::default();
        let assumption_mark = self.stage_clause_evidence(&sig.generics, &var_atoms);
        let slots = self.arg_slots(None, skip, args, trailing, &sig.params, span);
        if let Some(slots) = &slots {
            self.check_mut_window_args(&slots[skip..], &sig.params[skip..]);
        }
        // Pass one: non-lambda arguments bind variables structurally,
        // then check against the solved parameter type.
        if let Some(slots) = &slots {
            for (slot, param) in slots[skip..].iter().zip(sig.params[skip..].iter()) {
                let (Some(arg), Some(param_ty)) = (slot, param.ty.as_ref()) else {
                    continue;
                };
                if matches!(peel_paren(arg), Expr::Lambda { .. })
                    && matches!(param_ty, Type::Fn { .. })
                {
                    continue;
                }
                // The expectations the earlier arguments already solved,
                // exactly the free call's: a generic enum's case
                // construction inside the argument reads its application
                // from them while a partly solved position stays silent.
                let pre_expected = self
                    .solve_with(param_ty, &subst, &sig.generics)
                    .filter(|ty| !self.has_free_vars(*ty));
                let arg_val = self.expr(arg, pre_expected);
                self.match_param(param_ty, arg_val.ty, &sig.generics, &mut subst);
                if let Some(expected) = self.solve_with(param_ty, &subst, &sig.generics) {
                    self.expect_param_contains(arg_val, param_ty, expected, arg.span());
                }
            }
        }
        // Pass two: lambda arguments check against the fn-typed
        // parameter, their result type binding the parameter's return
        // variables — the routed-answer settling included, exactly the
        // free call's.
        let mut routed: Vec<(&Type, &Type, Val, Span)> = Vec::new();
        if let Some(slots) = &slots {
            for (slot, param) in slots[skip..].iter().zip(sig.params[skip..].iter()) {
                let Some(
                    param_ty @ Type::Fn {
                        params: fn_params,
                        ret: fn_ret,
                        ..
                    },
                ) = &param.ty
                else {
                    continue;
                };
                let Some(arg) = slot else { continue };
                if !matches!(peel_paren(arg), Expr::Lambda { .. }) {
                    continue;
                }
                let mut param_tys = Vec::with_capacity(fn_params.len());
                for p in fn_params {
                    let written = p.ty.clone().unwrap_or_else(|| name_type(&p.name.name));
                    let solved = self.solve_with(&written, &subst, &sig.generics);
                    param_tys.push(match solved {
                        Some(ty) => ty,
                        None => self.fresh_var(&p.name.name),
                    });
                }
                let written_ret = fn_ret.as_ref();
                let mut expected_ret = written_ret
                    .and_then(|r| self.solve_with(r, &subst, &sig.generics))
                    .unwrap_or_else(|| self.empty());
                let inferred_ret = self.has_hole(expected_ret);
                if inferred_ret {
                    expected_ret = self.fresh_var("ret");
                }
                let params_boxed: Box<[Ty]> = param_tys.into();
                let expected_ty = self
                    .decls
                    .universe
                    .fn_atom(&params_boxed, expected_ret)
                    .ok()
                    .and_then(|a| self.decls.universe.atom_ty(a).ok())
                    .unwrap_or_else(|| self.empty());
                self.expected_ty_span = param.ty.as_ref().map(Type::span);
                let val = self.expr(arg, Some(expected_ty));
                self.expected_ty_span = None;
                if let Some(fn_ret) = fn_ret {
                    let result = self.decompose_fn(val.ty).map_or(val.ty, |(_, ret)| ret);
                    self.match_param(fn_ret, result, &sig.generics, &mut subst);
                }
                if let (true, Some(fn_ret)) = (inferred_ret, written_ret) {
                    routed.push((param_ty, fn_ret, val, arg.span()));
                }
            }
        }
        let mut unsolved = false;
        for (param_ty, written_ret, val, arg_span) in routed {
            unsolved |= self.settle_routed_return(
                param_ty,
                written_ret,
                val,
                arg_span,
                &sig.generics,
                &subst,
                span,
            );
        }
        let ret = sig
            .ret
            .as_ref()
            .and_then(|r| self.solve_with(r, &subst, &sig.generics))
            .unwrap_or_else(|| self.unit());
        // A declared bound on the clause must hold for the solved type,
        // exactly a free call's; an unsolved clause generic is the
        // inference failure below.
        for param in &sig.generics {
            let Some(bound) = &param.bound else { continue };
            let Some(ty) = subst.get(&param.name).copied() else {
                continue;
            };
            if self.decls.universe.is_empty(ty) {
                continue;
            }
            let mut arms = Vec::new();
            self.bound_traits(bound, &mut arms);
            for trait_id in arms {
                self.trait_satisfied(trait_id, ty, span);
            }
        }
        // The site's solved clause records beside the call when every
        // clause parameter solved: the instantiation the lowering's
        // discovery keys the callee's per-shape body by. A routed lambda
        // that fixed nothing leaves holes in the substitution — no
        // record, and the callee's ONE body serves the site (the free
        // call's record discipline mirrored).
        let mut solved_clause = Vec::with_capacity(sig.generics.len());
        for param in &sig.generics {
            let Some(ty) = subst.get(&param.name) else {
                solved_clause.clear();
                break;
            };
            solved_clause.push(*ty);
        }
        if unsolved {
            solved_clause.clear();
        }
        if !solved_clause.is_empty() {
            self.record_member_clause(span, solved_clause);
        }
        // Unbound variables leaking into the result are inference
        // failures: no any fallback.
        let ret_len = self.decls.universe.members(ret).len();
        for index in 0..ret_len {
            let atom = self.decls.universe.members(ret)[index];
            if let Some(pos) = var_atoms.iter().position(|v| *v == atom) {
                self.error(
                    ErrorCode::InferenceFailed,
                    format!(
                        "cannot infer `{}` from this call's arguments",
                        sig.generics[pos].name
                    ),
                    span,
                    "unbound type variable",
                );
            }
        }
        self.assumptions.truncate(assumption_mark);
        Val {
            ty: ret,
            diverges: self.decls.universe.is_empty(ret),
            poisoned: unsolved,
        }
    }
}
