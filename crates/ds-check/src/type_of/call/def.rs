//! The package-definition call: generic instantiation by structural argument matching,
//! literal-default omission, and the instantiation records.

use super::super::*;

impl Bodies<'_> {
    /// Calls one package function by definition: instantiates generics by
    /// structural argument matching (one-body generics); named arguments
    /// fill their parameter's slot and literal-only defaults cover
    /// omissions.
    pub(super) fn call_def(
        &mut self,
        def: DefId,
        fed: Option<&Expr>,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
    ) -> Val {
        let Some(sig) = self.decls.fns.get(&def).cloned() else {
            // The callee resolved in the value namespace, so it can
            // be a plain const or var binding (a dot-call's free tier); a
            // call against it is a call-shape error with the receiver and
            // every argument walked, never a silently empty type.
            let name = self.package.def(def).name.clone();
            self.error(
                ErrorCode::InferenceFailed,
                format!("`{name}` is a value binding, not a function"),
                span,
                "not callable",
            );
            if let Some(recv) = fed {
                self.expr(recv, None);
            }
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        // The extraction family types by rule against the checked
        // receiver, never through generic inference: an inferred `t?`
        // parameter would bind a plain `t` receiver, and the fallback's
        // width meeting must be diagnosed, not assumed.
        if let Some(kind) = self.extraction_kind(def, &sig) {
            return self.extraction_call(kind, fed, args, trailing, span);
        }
        // The reflection builtins are comptime-context-only: their
        // answers read the compile-time reflection tables, so a call
        // outside a comptime function's body refuses here — the wiring
        // is by name, the builtin admission criterion.
        let callee_name = self.package.def(def).name.clone();
        if matches!(callee_name.as_str(), "fields" | "type_name") && !self.comptime.ctx {
            self.error(
                ErrorCode::ComptimeValueOutside,
                format!(
                    "`{callee_name}` answers reflection at compile time only; call it inside a \
                     comptime function"
                ),
                span,
                "reflection outside comptime",
            );
            if let Some(recv) = fed {
                self.expr(recv, None);
            }
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        let slots = self.arg_slots(fed, 0, args, trailing, &sig.params, span);
        let Some(slots) = slots else {
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        self.check_mut_window_args(&slots, &sig.params);
        // A comptime call's arguments name types: the type-value
        // reading opens for exactly these argument positions.
        let outer = self.comptime;
        self.comptime.args = sig
            .params
            .iter()
            .any(|p| matches!(p.mode, ds_parse::ParamMode::Comptime(_)));
        if sig.generics.is_empty() {
            let mut param_tys = Vec::with_capacity(sig.params.len());
            for param in &sig.params {
                if let Some(solved) = param.ty.as_ref().and_then(|t| self.solve_here(t)) {
                    param_tys.push(Some(solved));
                } else {
                    if !self.take_solve_reported() {
                        self.error(
                            ErrorCode::InferenceFailed,
                            "a parameter type does not solve; annotate it".to_owned(),
                            span,
                            "unannotated parameter",
                        );
                    }
                    param_tys.push(None);
                }
            }
            // The site's solved parameter types for the call-site
            // staging's widening family: recorded when every parameter
            // solves, so a union parameter's argument re-spans into the
            // parameter's whole region whatever member the caller wrote.
            if param_tys.iter().all(Option::is_some) {
                self.call_params
                    .insert(span, param_tys.iter().filter_map(|ty| *ty).collect());
            }
            let ret = sig
                .ret
                .as_ref()
                .and_then(|r| self.solve_here(r))
                .unwrap_or_else(|| self.unit());
            self.check_slots(&slots, &sig.params, &param_tys);
            self.comptime = outer;
            return Val {
                ty: ret,
                diverges: self.decls.universe.is_empty(ret),
                poisoned: false,
            };
        }
        self.comptime = outer;
        // Generic: mint fresh variables, bind non-lambda arguments by
        // structural matching, check lambda arguments against their
        // fn-typed parameters (binding return variables), then solve the
        // return under the substitution. The substitution (not a scope)
        // carries the variables, so the caller's in-scope variables never
        // capture the callee's.
        let var_atoms: Vec<TypeId> = sig
            .generics
            .iter()
            .map(|p| self.mint_var(&p.name))
            .collect();
        let mut subst: FxHashMap<String, Ty> = FxHashMap::default();
        let assumption_mark = self.stage_clause_evidence(&sig.generics, &var_atoms);
        // Pass one: non-lambda arguments bind variables structurally,
        // then check against the solved parameter type: a
        // constructor mismatch binds nothing silently otherwise.
        for (slot, param) in slots.iter().zip(sig.params.iter()) {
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
            self.refuse_nursery_failure_payload(&callee_name, arg_val, arg.span());
            self.match_param(param_ty, arg_val.ty, &sig.generics, &mut subst);
            if let Some(expected) = self.solve_with(param_ty, &subst, &sig.generics) {
                self.expect_param_contains(arg_val, param_ty, expected, arg.span());
            }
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
        for (slot, param) in slots.iter().zip(sig.params.iter()) {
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
        // Record the instantiation when every generic parameter solved:
        // the lowering pass mints the CALLG evidence words from it.
        // A partially-solved call is an inference failure below and the
        // lowerer rejects the missing record, never a silent `any`.
        let mut solved = Vec::with_capacity(sig.generics.len());
        for param in &sig.generics {
            let Some(ty) = subst.get(&param.name) else {
                solved.clear();
                break;
            };
            solved.push(*ty);
        }
        // A routed lambda that fixed nothing leaves holes in the
        // substitution: no record and no bound proof answers for it.
        if unsolved {
            solved.clear();
        }
        // A solved instantiation answers for its declared bounds:
        // every bound must hold for the solved type, through the
        // instance environment or an in-scope assumption (a caller
        // bound propagates that way). An empty solved type rides a
        // cascading argument error and skips the check. Each answered
        // bound records beside the call: the unique instance serving the
        // solved type (`None` when only an in-scope assumption covers
        // it — the runtime-resolved evidence form) plus the solved type
        // itself, the record the lowering pass stages the body's
        // evidence demands from.
        let mut call_bounds: GenericCallBounds = Vec::new();
        for ((index, param), &ty) in sig.generics.iter().enumerate().zip(solved.iter()) {
            let mut arms = Vec::new();
            if let Some(bound) = &param.bound {
                self.bound_traits(bound, &mut arms);
            }
            for trait_id in arms {
                if self.decls.universe.is_empty(ty) {
                    continue;
                }
                let served = if self.trait_satisfied(trait_id, ty, span) {
                    self.instance_resolution(trait_id, ty).solved()
                } else {
                    None
                };
                call_bounds.push((var_atoms[index], trait_id, served, ty));
            }
        }
        if !call_bounds.is_empty() {
            self.record_generic_bounds(span, call_bounds);
        }
        if !solved.is_empty() {
            self.record_generic_call(def, span, solved);
        }
        // Unbound variables leaking into the result are inference
        // failures: no any fallback. The member set is read by index:
        // reporting mutates the checker, so no borrow of it stays open.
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
