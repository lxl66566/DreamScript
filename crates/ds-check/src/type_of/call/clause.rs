//! The generic-clause solver both call spellings share: the staged argument
//! slots, the two binding passes, the routed answers, and the site's record.

use super::super::*;

/// The spelling a clause solves at: a free call records the site's
/// instantiation (the lowering's body discovery) and names the extern whose
/// payload a spawned body may not carry across the fiber boundary; a member
/// call records its own clause row.
#[derive(Clone, Copy)]
pub(super) enum ClauseSite<'a> {
    Free { def: DefId, name: &'a str },
    Member,
}

impl Bodies<'_> {
    /// One call's generic clause: the staged slots walk twice — the
    /// non-lambda arguments bind variables structurally against their own
    /// parameter, then the lambda arguments check at their fn-typed
    /// parameter and their answers bind its return variables once every
    /// argument had its turn — and the return solves under the
    /// substitution. The spellings differ only in the staging: `fed` is the
    /// receiver a dot-call's free tier feeds the first parameter, `skip` the
    /// leading parameters a member signature already filled.
    pub(super) fn solve_clause(
        &mut self,
        site: ClauseSite<'_>,
        sig: &FnSig,
        fed: Option<&Expr>,
        skip: usize,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
    ) -> Val {
        let Some(slots) = self.arg_slots(fed, skip, args, trailing, &sig.params, span) else {
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        self.check_mut_window_args(&slots[skip..], &sig.params[skip..]);
        // The substitution (not a scope) carries the variables, so the
        // caller's in-scope variables never capture the callee's.
        let var_atoms: Vec<TypeId> = sig
            .generics
            .iter()
            .map(|p| self.mint_var(&p.name))
            .collect();
        let mut subst: FxHashMap<String, Ty> = FxHashMap::default();
        let assumption_mark = self.stage_clause_evidence(&sig.generics, &var_atoms);
        let slots = &slots[skip..];
        let params = &sig.params[skip..];
        // An explicit `str(v)` shares the interpolation hole's dispatch:
        // the proof below reads the first staged slot once pass one typed
        // it and records the operand's solved `show` at the call's span,
        // where the lowering stages the same member call.
        let str_site = match site {
            ClauseSite::Free { def, .. } => self.str_conversion(def, sig),
            ClauseSite::Member => false,
        };
        let mut str_operand: Option<Val> = None;
        // Pass one: non-lambda arguments bind variables structurally, then
        // check against the solved parameter type: a constructor mismatch
        // binds nothing silently otherwise.
        for (slot, param) in slots.iter().zip(params.iter()) {
            let (Some(arg), Some(param_ty)) = (slot, param.ty.as_ref()) else {
                continue;
            };
            if matches!(peel_paren(arg), Expr::Lambda { .. }) && matches!(param_ty, Type::Fn { .. })
            {
                continue;
            }
            // the expected type the arguments already solved carry — a
            // fully solved one only, so a label argument never hears
            // the position's own unsolved variable: a generic enum's
            // case construction inside the argument reads the solved
            // application from it, while this argument's own binding
            // still happens at its match below
            let pre_expected = self
                .solve_with(param_ty, &subst, &sig.generics)
                .filter(|ty| !self.has_free_vars(*ty));
            let arg_val = self.expr(arg, pre_expected);
            if str_site && str_operand.is_none() {
                str_operand = Some(arg_val);
            }
            if let ClauseSite::Free { name, .. } = site {
                let confined = self.refuse_nursery_failure_payload(name, arg_val, arg.span());
                self.gate_cancel_payload(name, arg_val, span, confined);
            }
            self.match_param(param_ty, arg_val.ty, &sig.generics, &mut subst);
            if let Some(expected) = self.solve_with(param_ty, &subst, &sig.generics) {
                self.expect_param_contains(arg_val, param_ty, expected, arg.span());
            }
        }
        if str_site && let Some(val) = str_operand {
            self.str_show_proof(val, span);
        }
        // Pass two: lambda arguments check against the fn-typed parameter,
        // and their result type binds the parameter's return variables. A
        // written return still carrying an unsolved variable is the
        // instantiation's inference hole: the lambda takes no return
        // expectation, its body infers its own answer, and the written
        // return unifies against that answer by first-order pattern match
        // — an application strips to its arguments and a variable binds
        // directly. General unification stays out: a variable the match
        // cannot reach binds nothing, and the settled check below names
        // the variable no argument fixed. A routed lambda waits for every
        // argument's binding turn before it is judged.
        let mut routed: Vec<(&Type, &Type, Val, Span)> = Vec::new();
        for (slot, param) in slots.iter().zip(params.iter()) {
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
                let written =
                    p.ty.clone()
                        .unwrap_or_else(|| name_type(&p.name.name, p.name.span));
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
                // A bare variable marks the return as the hole the body
                // solves, never an expectation its answer must meet.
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
            // The lambda's expectation cites the callee's written fn-typed
            // parameter when the lambda's own arity refuses.
            self.expected_ty_span = param.ty.as_ref().map(Type::span);
            let val = self.expr(arg, Some(expected_ty));
            self.expected_ty_span = None;
            if let Some(fn_ret) = fn_ret {
                // The lambda's own result type binds the parameter's
                // return variables, not the lambda's function type.
                let result = self.decompose_fn(val.ty).map_or(val.ty, |(_, ret)| ret);
                self.match_param(fn_ret, result, &sig.generics, &mut subst);
            }
            if let (true, Some(fn_ret)) = (inferred_ret, written_ret) {
                routed.push((param_ty, fn_ret, val, arg.span()));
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
        let ret = match sig.ret.as_ref() {
            Some(ret_ty) => self
                .solve_with(ret_ty, &subst, &sig.generics)
                .unwrap_or_else(|| self.empty()),
            None => self.unit(),
        };
        // The clause's solved types in declaration order. A routed lambda
        // that fixed nothing leaves holes in the substitution: no record
        // answers for the site and the callee's ONE body serves it.
        let mut solved = Vec::with_capacity(sig.generics.len());
        for param in &sig.generics {
            let Some(ty) = subst.get(&param.name) else {
                solved.clear();
                break;
            };
            solved.push(*ty);
        }
        if unsolved {
            solved.clear();
        }
        // The free call's one-word gate: a demanded bound's solved type
        // is what the callee's ONE body stages as its single Raw word,
        // so a certainly-wide substitution refuses at the call's own
        // span before any record answers the site. A refused site
        // records no bounds and no instantiation — the lowering door is
        // unreachable.
        if let ClauseSite::Free { def, .. } = site
            && !solved.is_empty()
            && self.wide_free_call_gate(def, sig, &solved, span)
        {
            self.assumptions.truncate(assumption_mark);
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        match site {
            ClauseSite::Free { def, .. } => {
                // A solved instantiation answers for its declared bounds:
                // every bound must hold for the solved type, through the
                // instance environment or an in-scope assumption (a caller
                // bound propagates that way). An empty solved type rides a
                // cascading argument error and skips the check. Each answered
                // bound records beside the call: the unique instance serving
                // the solved type (`None` when only an in-scope assumption
                // covers it — the runtime-resolved evidence form) plus the
                // solved type itself, the record the lowering pass stages the
                // body's evidence demands from.
                let mut call_bounds: GenericCallBounds = Vec::new();
                for ((index, param), &ty) in sig.generics.iter().enumerate().zip(solved.iter()) {
                    let mut arms = Vec::new();
                    if let Some(bound) = &param.bound {
                        self.bound_traits(bound, &mut arms);
                    }
                    for trait_id in arms.iter().copied() {
                        if self.decls.universe.is_empty(ty) {
                            continue;
                        }
                        let served = if self.trait_satisfied(trait_id, ty, span) {
                            self.instance_resolution(trait_id, ty).answer()
                        } else {
                            BoundAnswer::Frame
                        };
                        call_bounds.push((var_atoms[index], trait_id, served, ty));
                        // The super rows beside the arm: the bound
                        // activation licenses the whole supertrait set over
                        // the solved type — what the callee's demand walk
                        // collects — so the site answers a super demand
                        // exactly what the declaration's activation assumed.
                        // No second diagnosing gate: the arm's own spoke for
                        // the set, and an assumption-covered type answers the
                        // runtime form.
                        for super_id in self.trait_supers_of(trait_id) {
                            if arms.contains(&super_id) {
                                continue;
                            }
                            let served = self.instance_resolution(super_id, ty).answer();
                            call_bounds.push((var_atoms[index], super_id, served, ty));
                        }
                    }
                }
                if !call_bounds.is_empty() {
                    self.record_generic_bounds(span, call_bounds);
                }
                // Record the instantiation when every clause parameter
                // solved: the lowering pass mints the CALLG evidence words
                // from it. A partially-solved call is an inference failure
                // below and the lowerer rejects the missing record, never a
                // silent `any`.
                if !solved.is_empty() {
                    self.record_generic_call(def, span, solved);
                }
            },
            ClauseSite::Member => {
                // A member clause's declared bound must hold for its solved
                // type exactly as a free call's, answered per parameter that
                // solved. The answered bounds record beside the call too: the
                // lowering's evidence staging reads one row per demand, the
                // same record a free generic call's entering site stages.
                let mut call_bounds: GenericCallBounds = Vec::new();
                for (param, atom) in sig.generics.iter().zip(var_atoms.iter()) {
                    let Some(bound) = &param.bound else { continue };
                    let Some(ty) = subst.get(&param.name).copied() else {
                        continue;
                    };
                    if self.decls.universe.is_empty(ty) {
                        continue;
                    }
                    let mut arms = Vec::new();
                    self.bound_traits(bound, &mut arms);
                    for trait_id in arms.iter().copied() {
                        // An abandoned clause reports its inference failure
                        // alone: the bound gate below diagnoses on its
                        // own, never beside the failure it rides.
                        if solved.is_empty() {
                            continue;
                        }
                        let satisfied = self.trait_satisfied(trait_id, ty, span);
                        let served = if satisfied {
                            self.instance_resolution(trait_id, ty).answer()
                        } else {
                            BoundAnswer::Frame
                        };
                        call_bounds.push((*atom, trait_id, served, ty));
                        // The super rows beside the arm: the bound
                        // activation licenses the whole supertrait set over
                        // the solved type, the same rows a free call's site
                        // stages, no second diagnosing gate beside the
                        // arm's own.
                        for super_id in self.trait_supers_of(trait_id) {
                            if arms.contains(&super_id) {
                                continue;
                            }
                            let served = self.instance_resolution(super_id, ty).answer();
                            call_bounds.push((*atom, super_id, served, ty));
                        }
                    }
                }
                if !call_bounds.is_empty() {
                    self.record_generic_bounds(span, call_bounds);
                }
                // The site's solved clause records beside the call when
                // every clause parameter solved: the instantiation the
                // lowering's discovery keys the callee's per-shape body by.
                if !solved.is_empty() {
                    self.record_member_clause(span, solved);
                }
            },
        }
        // Unbound variables leaking into the result are inference failures:
        // no any fallback. The member set is read by index: reporting
        // mutates the checker, so no borrow of it stays open.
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
