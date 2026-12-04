//! The package-definition call: generic instantiation by structural argument matching,
//! literal-default omission, and the instantiation records.

use super::{super::*, clause::ClauseSite};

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
        // A generic call hands the whole spelling to the clause solver
        // before any staging here — the solver stages the slots itself,
        // so the site maps its arguments onto the signature once — the
        // dot-call's fed receiver filling slot zero.
        if !sig.generics.is_empty() {
            return self.solve_clause(
                ClauseSite::Free {
                    def,
                    name: &callee_name,
                },
                &sig,
                fed,
                0,
                args,
                trailing,
                span,
            );
        }
        // A comptime call's arguments name types: the type-value
        // reading opens for exactly these argument positions.
        let outer = self.comptime;
        self.comptime.args = sig
            .params
            .iter()
            .any(|p| matches!(p.mode, ds_parse::ParamMode::Comptime(_)));
        let slots = self.arg_slots(fed, 0, args, trailing, &sig.params, span);
        let Some(slots) = slots else {
            self.comptime = outer;
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        self.check_mut_window_args(&slots, &sig.params);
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
        Val {
            ty: ret,
            diverges: self.decls.universe.is_empty(ret),
            poisoned: false,
        }
    }
}
