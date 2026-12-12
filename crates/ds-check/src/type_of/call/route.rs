//! The `Call` form's per-kind routing: the dot-call, the constructor and map doors, the path legs,
//! and the indirect fallback.

use super::super::*;

impl Bodies<'_> {
    pub(in crate::type_of) fn call(&mut self, e: &Expr, expected: Option<Ty>) -> Val {
        let Expr::Call {
            callee,
            args,
            trailing,
            selection,
            span,
        } = e
        else {
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        let callee = peel_paren(callee);
        let selection = selection.as_ref();
        // Member and generic dispatch inside a `for comptime` copy
        // checks and records like any site: the record writers route
        // per-copy, and the plan-side demand and discovery walks read
        // the active copy's tables, so the dispatch lowers from the
        // copy's own records.
        if let Expr::Field { recv, name, .. } = callee {
            return self.dot_call(
                callee,
                recv,
                name,
                args,
                trailing.as_deref(),
                *span,
                selection,
            );
        }
        // A generic enum case's bracketed constructor `slot::filled[int](x)`:
        // the bracket argument names the head's application, so the case
        // constructs over it rather than the position's union.
        if let Expr::Index { recv, index, .. } = callee
            && let Some(val) = self.applied_case_bracket_call(
                recv,
                index,
                args,
                trailing.as_deref(),
                *span,
                expected,
            )
        {
            if let Some(selection) = selection {
                self.selection_without_dispatch(
                    selection,
                    *span,
                    "a constructor application dispatches through no trait instance",
                );
            }
            return val;
        }
        // A generic-application constructor `list[t]()`: the callee
        // head resolves in the type namespace.
        if let Expr::Index { recv, index, .. } = callee
            && let Some(val) = self.ctor_apply_call(recv, index, args, trailing.as_deref(), *span)
        {
            if let Some(selection) = selection {
                self.selection_without_dispatch(
                    selection,
                    *span,
                    "a constructor application dispatches through no trait instance",
                );
            }
            return val;
        }
        // The map constructor `map[k, v]()`: the head resolved
        // in the type namespace.
        if let Expr::MapApply {
            head, key, value, ..
        } = callee
        {
            if let Some(selection) = selection {
                self.selection_without_dispatch(
                    selection,
                    *span,
                    "a map constructor dispatches through no trait instance",
                );
            }
            return self.map_ctor_call(head, key, value, args, trailing.as_deref(), *span);
        }
        if let Expr::Path { path, .. } = callee {
            match path.segments.as_slice() {
                [only] => {
                    if let Some(Res::Def(def)) = self.res.get(only.span) {
                        let def = *def;
                        if let Some(selection) = selection {
                            self.selection_without_dispatch(
                                selection,
                                *span,
                                "the callee is a package definition, not a trait dispatch",
                            );
                        }
                        if self.decls.fns.contains_key(&def) {
                            let val = self.call_def(def, None, args, trailing.as_deref(), *span);
                            return self.spawn_cancel_refines(def, val);
                        }
                        // A minted case constructs by call form; a
                        // bare case falls through to the tag error below.
                        if let Some(case) = self.decls.cases.get(&def)
                            && !matches!(case.payload, EnumPayload::None)
                        {
                            return self.case_call(
                                def,
                                only,
                                args,
                                trailing.as_deref(),
                                *span,
                                expected,
                            );
                        }
                        // A payloaded tag constructs by call form too: the
                        // same named-field slots over its own struct shape.
                        if self.package.def(def).kind == DefKind::Tag
                            && self.decls.structs.contains_key(&def)
                        {
                            return self.case_call(
                                def,
                                only,
                                args,
                                trailing.as_deref(),
                                *span,
                                expected,
                            );
                        }
                        if self.decls.structs.contains_key(&def)
                            || self.decls.atoms.contains_key(&def)
                        {
                            self.error(
                                ErrorCode::InferenceFailed,
                                format!(
                                    "`{}` is a type; construct structs with `name {{ ... }}` and \
                                     tags by name",
                                    only.name
                                ),
                                only.span,
                                "type called as a function",
                            );
                            for arg in args {
                                self.expr(&arg.value, None);
                            }
                            return Val {
                                ty: self.empty(),
                                diverges: false,
                                poisoned: false,
                            };
                        }
                        let callee_val = self.def_value(def, only.span, None);
                        return self.indirect_call(callee_val, args, trailing.as_deref(), *span);
                    }
                },
                [_head, method] => {
                    if let Some(Res::TraitMethod(method_id)) = self.res.get(method.span) {
                        return self.qualified_call(
                            *method_id,
                            args,
                            trailing.as_deref(),
                            *span,
                            selection,
                        );
                    }
                    // The qualified label's call form: a payloaded
                    // tag or case constructs through the same case-call
                    // door as the bare spelling; a unit label keeps the
                    // bare-case refusal there.
                    if let Some(Res::Def(def)) = self.res.get(method.span)
                        && matches!(self.package.def(*def).kind, DefKind::Tag | DefKind::Case)
                    {
                        let def = *def;
                        let payloaded = self
                            .decls
                            .cases
                            .get(&def)
                            .is_some_and(|case| !matches!(case.payload, EnumPayload::None))
                            || self.decls.structs.contains_key(&def);
                        if let Some(selection) = selection {
                            self.selection_without_dispatch(
                                selection,
                                *span,
                                "the qualified label is a constructor, not a trait dispatch",
                            );
                        }
                        if payloaded {
                            return self.case_call(
                                def,
                                method,
                                args,
                                trailing.as_deref(),
                                *span,
                                expected,
                            );
                        }
                        self.error(
                            ErrorCode::InferenceFailed,
                            format!("`{}` is a bare label; it constructs by name", method.name),
                            method.span,
                            "unit label called as a function",
                        );
                        return Val {
                            ty: self.empty(),
                            diverges: false,
                            poisoned: false,
                        };
                    }
                },
                _ => {},
            }
        }
        if let Some(selection) = selection {
            self.selection_without_dispatch(
                selection,
                *span,
                "an indirect callee dispatches through no trait instance",
            );
        }
        let callee_val = self.expr(callee, None);
        self.indirect_call(callee_val, args, trailing.as_deref(), *span)
    }

    pub(super) fn indirect_call(
        &mut self,
        callee: Val,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
    ) -> Val {
        // The same named-argument gate the slot-mapped calls carry: the
        // value callee's spelling drops names into positional slots,
        // which the lowering refuses on every function call.
        if let Some(first) = args.iter().find(|arg| arg.name.is_some()) {
            let name = first
                .name
                .as_ref()
                .expect("the find matched a named argument");
            self.error(
                ErrorCode::TypeMismatch,
                "named arguments fill an enum case's payload only; a function call takes its \
                 arguments positionally"
                    .to_owned(),
                name.span,
                "named argument on a function call",
            );
            for arg in args {
                self.expr(&arg.value, None);
            }
            if let Some(tail) = trailing {
                self.expr(tail, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        }
        let Some((param_tys, ret)) = self.decompose_fn(callee.ty) else {
            // A poisoned callee already reported; "not callable" on top of
            // it would be a cascade. The arguments still walk.
            if callee.poisoned {
                for arg in args {
                    self.expr(&arg.value, None);
                }
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: true,
                };
            }
            self.error(
                ErrorCode::InferenceFailed,
                format!(
                    "`{}` is not callable; expected one function type",
                    self.decls.universe.render(callee.ty)
                ),
                span,
                "not a function",
            );
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        let mut all: Vec<&Expr> = args.iter().map(|a| &a.value).collect();
        if let Some(tail) = trailing {
            all.push(tail);
        }
        let params: Vec<Option<Ty>> = param_tys.iter().copied().map(Some).collect();
        self.check_args(&all, &params, span);
        Val {
            ty: ret,
            diverges: self.decls.universe.is_empty(ret),
            poisoned: false,
        }
    }
}
