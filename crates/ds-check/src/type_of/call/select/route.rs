//! The call spellings' routing: the qualified member call and the dot-call
//! tiers over the resolution record, the field tier and its refused reading
//! included.

use ds_diag::Suggestion;

use super::super::super::*;
use crate::type_of::place::FieldLookup;

impl Bodies<'_> {
    pub(in crate::type_of) fn qualified_call(
        &mut self,
        method: MethodId,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
        selection: Option<&Ident>,
    ) -> Val {
        let Some(sig) = self.member_sig(method) else {
            self.error(
                ErrorCode::UnresolvedName,
                "the qualified member has no registered signature".to_owned(),
                span,
                "no signature",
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
        let trait_id = match &self.package.method(method).owner {
            MethodOwner::Trait(def) => self.decls.traits.get(def).copied(),
            MethodOwner::Inherent(_) => None,
        };
        let Some(recv) = args.first() else {
            self.error(
                ErrorCode::ArityMismatch,
                "the qualified member needs its receiver as the first argument".to_owned(),
                span,
                "missing receiver",
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        let recv_val = self.expr(&recv.value, None);
        // A selection narrows the gate and the dispatch to one vocabulary
        // slot, the resolution solved once and handed to the record and
        // the member call; the unselected spelling keeps the default
        // vocabulary's gate and resolution.
        let mut selected = None;
        let mut open: Option<Vec<InstanceId>> = None;
        if let Some(trait_id) = trait_id {
            if let Some(selection) = selection {
                let resolution =
                    self.instance_in_slot(trait_id, recv_val.ty, Some(selection.name.as_str()));
                match resolution {
                    Resolution::Unique(_)
                    | Resolution::Covered(_)
                    | Resolution::CoveredMembers(_) => selected = Some(resolution),
                    // Several applied faces serve the selected slot: the
                    // call's own arguments decide before the ambiguity
                    // errors (a member with its own generic clause keeps
                    // the unresolved refusal — its solving reads the
                    // written clause, not the trait's substitution).
                    Resolution::Ambiguous(ref candidates) if sig.generics.is_empty() => {
                        open = Some(candidates.clone());
                        selected = Some(resolution);
                    },
                    Resolution::Ambiguous(candidates) => {
                        self.instance_ambiguity(trait_id, recv_val.ty, &candidates, span);
                        for arg in args.iter().skip(1) {
                            self.expr(&arg.value, None);
                        }
                        return Val {
                            ty: self.empty(),
                            diverges: false,
                            poisoned: false,
                        };
                    },
                    Resolution::None => {
                        self.unknown_selection(trait_id, recv_val.ty, selection, span);
                        for arg in args.iter().skip(1) {
                            self.expr(&arg.value, None);
                        }
                        return Val {
                            ty: self.empty(),
                            diverges: false,
                            poisoned: false,
                        };
                    },
                    Resolution::BoundUnsat { bound, target, .. } => {
                        self.report_bound_miss(trait_id, bound, &target, span);
                        for arg in args.iter().skip(1) {
                            self.expr(&arg.value, None);
                        }
                        return Val {
                            ty: self.empty(),
                            diverges: false,
                            poisoned: false,
                        };
                    },
                }
            } else {
                let mut open_here = None;
                if !self.trait_satisfied_deferring(trait_id, recv_val.ty, span, &mut open_here) {
                    for arg in args.iter().skip(1) {
                        self.expr(&arg.value, None);
                    }
                    return Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    };
                }
                open = open_here.filter(|_| sig.generics.is_empty());
            }
        } else if let Some(selection) = selection {
            self.selection_without_dispatch(
                selection,
                span,
                "the qualified member is inherent, not a trait dispatch",
            );
        }
        let selected = selected.as_ref();
        // A deferred ambiguity records inside the member call, over the
        // face the arguments refine to.
        if trait_id.is_some() && open.is_none() {
            if self.wide_dispatch_gate(method, recv_val.ty, selected, span) {
                for arg in args.iter().skip(1) {
                    self.expr(&arg.value, None);
                }
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                };
            }
            self.record_solved_dispatch(method, recv_val.ty, selected, span);
        }
        let val = self.member_call(
            method,
            &sig,
            recv_val.ty,
            Some(&recv.value),
            &args[1..],
            trailing,
            span,
            selected,
            open.as_deref(),
        );
        self.seed_member_instance(method, recv_val.ty, span, &sig, selected);
        val
    }

    pub(in crate::type_of) fn dot_call(
        &mut self,
        callee: &Expr,
        recv: &Expr,
        name: &Ident,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
        selection: Option<&Ident>,
    ) -> Val {
        // A bare type name as the receiver takes the type-keyed tier: its
        // own impl members claim the spelling, and no value form feeds the
        // receiver. A tag or case name with no recorded member keeps its
        // constructor-value reading, so the ordinary tiers below type it;
        // every other type has no value reading even when the resolver
        // already reported the missing member, so the static path owns the
        // receiver and the poison silences the cascade.
        if let Some((def, recv_span, written)) = self.type_keyed_receiver(recv) {
            let recorded_static = matches!(
                self.res.get(name.span),
                Some(Res::Dot(DotRes::Static { .. }))
            );
            let value_reading = matches!(self.package.def(def).kind, DefKind::Tag | DefKind::Case);
            if recorded_static || !value_reading {
                if let Some(selection) = selection {
                    self.selection_without_dispatch(
                        selection,
                        span,
                        "the type-keyed call dispatches an inherent member, not a trait instance",
                    );
                }
                return self.static_member_call(
                    def,
                    recv_span,
                    written.as_ref(),
                    name,
                    args,
                    trailing,
                    span,
                );
            }
        }
        let Some(res) = self.res.get(name.span).cloned() else {
            // The resolution pass already reported the root cause (no
            // name behind the dot); the empty result must not cascade
            // into downstream empty-intersection errors. The flag sets
            // last — a nested solve_here would wipe it (solve_here
            // clears the flag it reads).
            self.expr(recv, None);
            for arg in args {
                self.expr(&arg.value, None);
            }
            self.solve_reported = true;
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        match res {
            Res::Handler => {
                if let Some(selection) = selection {
                    self.selection_without_dispatch(
                        selection,
                        span,
                        "the handler form dispatches through no trait instance",
                    );
                }
                self.err_ok(recv, &name.name, args, span)
            },
            Res::Dot(DotRes::Free { func, fed_param }) => {
                // The receiver feeds the recorded parameter; only
                // parameter 0 exists (capability parameters have no
                // syntax yet). The free tier keeps the preference, but a
                // free fn whose first parameter cannot contain the
                // receiver's type never claims the call: the registered
                // method candidates serve it
                // instead, so a member and a same-named free fn coexist
                // over disjoint receivers.
                if fed_param == 0 {
                    let candidates: Vec<MethodId> =
                        self.package.method_candidates(&name.name).collect();
                    if !candidates.is_empty() {
                        let recv_val = self.expr(recv, None);
                        if !self.free_fn_takes_receiver(func, recv_val.ty) {
                            return self.method_select_typed(
                                callee,
                                recv,
                                recv_val,
                                name,
                                &candidates,
                                args,
                                trailing,
                                span,
                                selection,
                            );
                        }
                        if let Some(selection) = selection {
                            self.selection_without_dispatch(
                                selection,
                                span,
                                "the free function serves this call, not a trait instance",
                            );
                        }
                        return self.call_def(func, Some(recv), args, trailing, span);
                    }
                    // No member claims the name: the receiver's own
                    // fn-typed field answers before the free fn — whose
                    // first parameter cannot contain the receiver —
                    // refuses the call as an extra argument. A free fn
                    // that can take the receiver keeps winning.
                    let recv_val = self.expr(recv, None);
                    if recv_val.poisoned {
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
                    if !self.free_fn_takes_receiver(func, recv_val.ty)
                        && let Some(val) =
                            self.field_call_site(callee, recv_val.ty, name, args, trailing, span)
                    {
                        if let Some(selection) = selection {
                            self.selection_without_dispatch(
                                selection,
                                span,
                                "a field call dispatches through no trait instance",
                            );
                        }
                        return val;
                    }
                }
                if let Some(selection) = selection {
                    self.selection_without_dispatch(
                        selection,
                        span,
                        "the free function serves this call, not a trait instance",
                    );
                }
                // The resolver pins the fed parameter to 0: capability
                // parameters have no syntax yet. A nonzero tier would
                // reach this fallthrough with the receiver untyped — its
                // diagnostics and staged facts silently gone — so the
                // precondition refuses loudly instead of dropping them.
                if fed_param != 0 {
                    self.expr(recv, None);
                    for arg in args {
                        self.expr(&arg.value, None);
                    }
                    if let Some(tail) = trailing {
                        self.expr(tail, None);
                    }
                    self.error(
                        ErrorCode::InferenceFailed,
                        "the dot-call's fed tier types no receiver; capability parameters have no \
                         syntax, so the resolver pins the fed parameter to 0"
                            .to_owned(),
                        span,
                        "unreachable fed tier",
                    );
                    return Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: true,
                    };
                }
                self.call_def(func, Some(recv), args, trailing, span)
            },
            Res::Dot(DotRes::Module { func }) => {
                // A module-qualified call: the linked function takes
                // the written arguments alone — no receiver word stages —
                // and types exactly like the bare call of the bound name.
                if let Some(selection) = selection {
                    self.selection_without_dispatch(
                        selection,
                        span,
                        "the module-qualified function dispatches through no trait instance",
                    );
                }
                self.call_def(func, None, args, trailing, span)
            },
            Res::Dot(DotRes::Methods { candidates }) => self.method_select(
                callee,
                recv,
                name,
                &candidates,
                args,
                trailing,
                span,
                selection,
            ),
            Res::Dot(DotRes::Field) => {
                // The field tier: no free function and no member answered
                // the name, so the receiver's fn-typed field decides — the
                // call is the indirect call of the field's word, the
                // receiver no argument. Any other receiver takes the
                // refused reading, whose diagnostic moved here with the
                // tier (the miss is only known once the receiver's type
                // declined the field reading).
                if let Some(selection) = selection {
                    self.selection_without_dispatch(
                        selection,
                        span,
                        "a field call dispatches through no trait instance",
                    );
                }
                let recv_val = self.expr(recv, None);
                if recv_val.poisoned {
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
                if let Some(val) =
                    self.field_call_site(callee, recv_val.ty, name, args, trailing, span)
                {
                    val
                } else {
                    self.report_dot_name_miss(name);
                    for arg in args {
                        self.expr(&arg.value, None);
                    }
                    if let Some(tail) = trailing {
                        self.expr(tail, None);
                    }
                    Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    }
                }
            },
            _ => {
                self.error(
                    ErrorCode::InferenceFailed,
                    format!("`{}` does not name a callable", name.name),
                    name.span,
                    "not callable",
                );
                self.expr(recv, None);
                for arg in args {
                    self.expr(&arg.value, None);
                }
                Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                }
            },
        }
    }

    /// The field tier behind the dot: the receiver's single-struct type
    /// carries a field of the name and the call is the indirect call of
    /// the field's word — the receiver is no argument (a field holds a
    /// plain callable, unlike a method member), the field's fn type
    /// validating the written arguments through the ordinary indirect
    /// call. The field read's checked type records at the callee's own
    /// span and the call records in `field_calls` — the lowering's
    /// authority for the record-over-tier routing. `None` answers the
    /// miss (no field of the name); an unsolved field type refuses at
    /// the field's own spelling, the same words the value access keeps.
    pub(in crate::type_of) fn field_call_site(
        &mut self,
        callee: &Expr,
        recv_ty: Ty,
        name: &Ident,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
    ) -> Option<Val> {
        match self.lookup_field(recv_ty, name) {
            FieldLookup::NotAStruct | FieldLookup::Missing => None,
            FieldLookup::Unsolved => {
                if !self.take_solve_reported() {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "field `{}` does not solve; {DECLARED_TYPE_ACTION}",
                            name.name
                        ),
                        self.solve_span.unwrap_or(name.span),
                        "unsolvable field type",
                    );
                }
                Some(Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                })
            },
            FieldLookup::Found(ty) => {
                let field_val = Val {
                    ty,
                    diverges: false,
                    poisoned: false,
                };
                self.record_val(callee.span(), field_val);
                self.field_calls.insert(span);
                Some(self.indirect_call(field_val, args, trailing, span))
            },
        }
    }

    /// The refused reading of a dot-call name the field tier also
    /// missed: the resolution pass's own wording, moved here with the
    /// field tier — no diagnostic fires at resolution, where the
    /// receiver's type is unknown, and this is the one place the miss
    /// is certain.
    pub(in crate::type_of) fn report_dot_name_miss(&mut self, name: &Ident) {
        let mut diag = Diagnostic::error(
            ErrorCode::UnresolvedName,
            format!("no name `{}` behind the dot", name.name),
        )
        .with_primary(name.span, "not a free function, not a method")
        .with_note("tried free functions first, then trait and inherent methods");
        if let Some(near) = nearest(&name.name, self.package.callable_candidates()) {
            diag = diag.with_suggestion(Suggestion::Replace {
                span: name.span,
                with: near,
            });
        }
        self.diags.push(diag);
    }
}
