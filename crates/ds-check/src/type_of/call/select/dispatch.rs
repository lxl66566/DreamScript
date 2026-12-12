//! The dispatch records one selected method leaves: the solved instance or
//! inherent method id, the member-instance seed, and the clause row it reads.

use super::super::super::*;

impl Bodies<'_> {
    /// The dispatch's one-word gate: a solved dispatch whose serving body
    /// stages a substituted type as its single Raw word refuses at the
    /// site's own span when that substitution spans more. Two seams the
    /// lowerer guards at its entering sites: the keyed union chain's
    /// receiver word — every trait member's chain stages the receiver as
    /// its one Tag word, so a covered union that certainly spans more
    /// refuses naming the member — and the generic body's element read,
    /// every member's face (a generic impl body, trait or inherent,
    /// staging its bound's substitution as the one word its element
    /// reads, binders, and nested dispatches carry). The width face
    /// decides the tier vocabulary the checker shares with the lowerer's
    /// shape walk; where it cannot decide, the gate keeps its feet off and
    /// the lowerer's own voice stays. Returns whether the site refused
    /// (the diagnostic is already pushed), so the caller records no
    /// dispatch and seeds no body — the lowering door is unreachable.
    pub(in crate::type_of) fn wide_dispatch_gate(
        &mut self,
        method: MethodId,
        recv: Ty,
        resolution: Option<&Resolution>,
        span: Span,
    ) -> bool {
        let member = self.package.method(method).name.clone();
        match &self.package.method(method).owner {
            MethodOwner::Trait(def) => {
                let Some(&trait_id) = self.decls.traits.get(def) else {
                    return false;
                };
                let resolved;
                let resolution = if let Some(resolution) = resolution {
                    resolution
                } else {
                    resolved = self.instance_resolution(trait_id, recv);
                    &resolved
                };
                match resolution {
                    Resolution::CoveredMembers(_) => {
                        // the keyed chain stages the receiver as its one
                        // word — the member-keyed tier's own floor, the
                        // keyed chain no per-instance re-seat serves, so
                        // the gate keeps its seat here
                        if super::width::spans_one_word(self.decls, recv) == Some(false) {
                            let diag = Diagnostic::error(
                                ErrorCode::TypeMismatch,
                                format!(
                                    "`{member}` over the union refuses: `{}` spans a tag word \
                                     beside its payload, more than the one word the dispatch \
                                     carries",
                                    self.decls.universe.render(recv)
                                ),
                            )
                            .with_primary(span, "the union spans more than one word")
                            .with_note(
                                "extract a member first (`unwrap_or` on an optional), or narrow \
                                 with `is` or a `match`",
                            );
                            self.diags.push(diag);
                            return true;
                        }
                        false
                    },
                    Resolution::Unique(instance) | Resolution::Covered(instance) => {
                        // the entered body answers its declared bounds
                        // over the receiver's substitution: each demanded
                        // bound's substituted type is what the nested
                        // dispatch stages as the serving body's one word
                        let Ok(conditions) = self
                            .decls
                            .instances
                            .conditions(*instance)
                            .map(<[Condition<Ty>]>::to_vec)
                        else {
                            return false;
                        };
                        if conditions.is_empty() {
                            return false;
                        }
                        let Some(&impl_site) = self.decls.instance_impls.get(instance) else {
                            return false;
                        };
                        let Ok(head) = self.decls.instances.head(*instance) else {
                            return false;
                        };
                        let Some(subst) = crate::instance_solve::pattern_substitution(
                            &self.decls.universe,
                            head,
                            recv,
                        ) else {
                            return false;
                        };
                        self.wide_member_demands(&member, impl_site, conditions, &subst, span)
                    },
                    _ => false,
                }
            },
            // a generic inherent impl's body answers its declared bounds
            // the same one-word way, every member's seat beside the trait
            // arm's
            MethodOwner::Inherent(_) => {
                let Some(&impl_site) = self.decls.inherent_impls.get(&method) else {
                    return false;
                };
                let Some(record) = self.decls.inherent_impl_bounds.get(&impl_site) else {
                    return false;
                };
                let conditions = record.conditions.clone();
                if conditions.is_empty() {
                    return false;
                }
                let Some(subst) = crate::instance_solve::pattern_substitution(
                    &self.decls.universe,
                    record.head,
                    recv,
                ) else {
                    return false;
                };
                self.wide_member_demands(&member, impl_site, conditions, &subst, span)
            },
        }
    }

    /// The demand reading both arms share: which of the entered body's
    /// declared bounds this dispatch actually demands. A bound is a
    /// demand exactly when the body dispatches over the variable — the
    /// recorded entries the lowerer's walk collects beside it. The
    /// compose-first ambient's bodies check with their records in
    /// scratch tables that never join this compile's map, so a bodied
    /// ambient member keeps its declared bounds as the demands (the
    /// ambient container family dispatches its element bound — the face
    /// the lowering door names); an ambient bodiless member stages
    /// nothing (the ord-routed sort stages the comparator word, never
    /// the element span); a written body reads its own recorded
    /// dispatches over the variable inside its spelling's span, and an
    /// impl with no spelling here keeps the declared bounds.
    fn wide_member_demands(
        &mut self,
        member: &str,
        impl_site: Span,
        conditions: Vec<Condition<Ty>>,
        subst: &[(TypeId, Vec<TypeId>)],
        span: Span,
    ) -> bool {
        let ambient_file = self.package.files().next();
        let demanded: Vec<Condition<Ty>> = if Some(impl_site.file) == ambient_file {
            let bodied = matches!(
                self.member_decl_at(impl_site, member),
                Some((_, MemberDecl::Impl { fn_decl, .. })) if fn_decl.body.is_some()
            );
            if bodied { conditions } else { Vec::new() }
        } else {
            let spelling = self.member_decl_at(impl_site, member);
            match spelling.as_ref() {
                Some((_, MemberDecl::Impl { fn_decl, .. })) => {
                    let body = fn_decl.body.as_ref();
                    conditions
                        .into_iter()
                        .filter(|condition| {
                            let members = self.decls.universe.members(condition.ty).to_vec();
                            let [bound_var] = members.as_slice() else {
                                return false;
                            };
                            let Some(var) = crate::instance_solve::var_param_name(
                                &self.decls.universe,
                                *bound_var,
                            ) else {
                                return false;
                            };
                            body.as_ref().is_some_and(|body| {
                                self.body_demands_bound(&var, condition.trait_id, body)
                            })
                        })
                        .collect()
                },
                _ => conditions,
            }
        };
        if demanded.is_empty() {
            return false;
        }
        self.wide_demands(&demanded, subst, span, member)
    }

    /// The free generic call's one-word gate, stood down for the
    /// substitutions the site concretizes: those enter the lowerer's
    /// per-instance copy route, whose static re-seat answers the body's
    /// bound dispatches, so the gate keeps no refusal of its own — the
    /// genuinely variable-named entering site keeps the lowerer's voice
    /// (the ONE body's staged word, the chain seat's guard). The demand
    /// scan stays: a wrapper body that never reads the variable as a
    /// value demanded nothing before and demands nothing now.
    pub(in crate::type_of) fn wide_free_call_gate(
        &mut self,
        def: DefId,
        sig: &FnSig,
        solved: &[Ty],
        span: Span,
    ) -> bool {
        let name = self.package.def(def).name.clone();
        let Some((_, lambda)) = fn_lambda(self.trees, self.package, def) else {
            return false;
        };
        for (param, &ty) in sig.generics.iter().zip(solved.iter()) {
            let Some(bound) = &param.bound else {
                continue;
            };
            let mut arms = Vec::new();
            self.bound_traits_with_supers(bound, &mut arms);
            let demanded = arms
                .iter()
                .any(|&trait_id| self.expr_demands_bound(&param.name, trait_id, lambda));
            // the belt's stand-down: a substitution the site concretizes
            // is the per-instance copy route's own — the lowerer plans a
            // per-instance body there and re-seats the body's bound
            // dispatches statically — so the wide substitution stops
            // refusing here, and a genuinely variable-named entering
            // site keeps the lowerer's voice (the ONE body's staged
            // word, the chain seat's own guard)
            if demanded
                && !names_no_variable(&self.decls.universe, ty)
                && super::width::spans_one_word(self.decls, ty) == Some(false)
            {
                self.error(
                    ErrorCode::TypeMismatch,
                    format!(
                        "the `{name}` call enters one generic body that stages the bound element \
                         as a single word; `{}` spans more than one word",
                        self.decls.universe.render(ty)
                    ),
                    span,
                    "the substituted span exceeds the staged word",
                );
                return true;
            }
        }
        false
    }

    /// Whether the written body demands the bound: the same face the
    /// lowerer's pair walk reads. A body-internal dispatch over a bare
    /// variable is the runtime-evidence form that records no solved
    /// call, so this walk reads the name resolutions and the checked
    /// receiver types beside the spelling instead of the solved-call
    /// table: a member-call site whose candidates carry the bound trait
    /// and whose receiver's checked type is the bound variable itself
    /// (the variable's own value word the dispatch stages), and the
    /// interpolation holes beside it whose hole record
    /// names a member of the bound trait and no solved dispatch rode
    /// the hole. The callee-demand face (a call into another generic
    /// body composing its demands here) stays the lowerer's own walk;
    /// this scan's skips keep the lowerer's voice.
    fn body_demands_bound(&self, var: &str, trait_id: TraitId, body: &BlockExpr) -> bool {
        body.stmts.iter().any(|stmt| match &stmt.kind {
            ds_parse::StmtKind::Local(local) => self.expr_demands_bound(var, trait_id, &local.init),
            ds_parse::StmtKind::Fn(f) => f
                .body
                .as_ref()
                .is_some_and(|nested| self.body_demands_bound(var, trait_id, nested)),
            ds_parse::StmtKind::Expr(expr) => self.expr_demands_bound(var, trait_id, expr),
        })
    }

    fn expr_demands_bound(&self, var: &str, trait_id: TraitId, e: &Expr) -> bool {
        match e {
            Expr::Literal { .. }
            | Expr::RawStr { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::FnType { .. }
            | Expr::Path { .. }
            | Expr::Invalid(_) => false,
            Expr::Spawn { body, .. } | Expr::Nursery { body, .. } | Expr::Defer { body, .. } => {
                self.block_demands_bound(var, trait_id, body)
            },
            Expr::Lambda { body, .. } => self.expr_demands_bound(var, trait_id, body),
            Expr::Str { parts, .. } => parts.iter().any(|part| match part {
                StrPart::Text { .. } => false,
                StrPart::Expr { span, expr } => {
                    self.hole_demands_bound(var, trait_id, *span, expr.span())
                        || self.expr_demands_bound(var, trait_id, expr)
                },
                StrPart::Ident { span, name } => {
                    self.hole_demands_bound(var, trait_id, *span, name.span)
                },
            }),
            Expr::Paren { inner, .. }
            | Expr::Try { expr: inner, .. }
            | Expr::Unary { expr: inner, .. }
            | Expr::Is { expr: inner, .. } => self.expr_demands_bound(var, trait_id, inner),
            Expr::Block(inner) => self.block_demands_bound(var, trait_id, inner),
            Expr::Struct { fields, .. } => fields.iter().any(|(_, value)| {
                value
                    .as_ref()
                    .is_some_and(|value| self.expr_demands_bound(var, trait_id, value))
            }),
            Expr::Tuple { items, .. } | Expr::List { items, .. } => items
                .iter()
                .any(|item| self.expr_demands_bound(var, trait_id, item)),
            Expr::Call {
                callee,
                args,
                trailing,
                ..
            } => {
                let demand = if let Expr::Field { recv, .. } = &**callee {
                    self.call_demands_bound(var, trait_id, callee, recv)
                        || self.expr_demands_bound(var, trait_id, recv)
                } else {
                    self.expr_demands_bound(var, trait_id, callee)
                };
                demand
                    || args
                        .iter()
                        .any(|arg| self.expr_demands_bound(var, trait_id, &arg.value))
                    || trailing
                        .as_ref()
                        .is_some_and(|block| self.expr_demands_bound(var, trait_id, block))
            },
            Expr::Field { recv, .. } | Expr::FieldKey { recv, .. } => {
                self.expr_demands_bound(var, trait_id, recv)
            },
            Expr::Index { recv, index, .. }
            | Expr::Binary {
                left: recv,
                right: index,
                ..
            }
            | Expr::Assign {
                left: recv,
                right: index,
                ..
            } => {
                self.expr_demands_bound(var, trait_id, recv)
                    || self.expr_demands_bound(var, trait_id, index)
            },
            Expr::MapApply { key, value, .. }
            | Expr::Range {
                start: key,
                end: value,
                ..
            } => {
                self.expr_demands_bound(var, trait_id, key)
                    || self.expr_demands_bound(var, trait_id, value)
            },
            Expr::If {
                cond, then, else_, ..
            } => {
                self.expr_demands_bound(var, trait_id, cond)
                    || self.block_demands_bound(var, trait_id, then)
                    || else_
                        .as_ref()
                        .is_some_and(|else_expr| self.expr_demands_bound(var, trait_id, else_expr))
            },
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.expr_demands_bound(var, trait_id, scrutinee)
                    || arms.iter().any(|arm| {
                        arm.guard
                            .as_ref()
                            .is_some_and(|guard| self.expr_demands_bound(var, trait_id, guard))
                            || self.expr_demands_bound(var, trait_id, &arm.body)
                    })
            },
            Expr::While { cond, body, .. } => {
                self.expr_demands_bound(var, trait_id, cond)
                    || self.block_demands_bound(var, trait_id, body)
            },
            Expr::For { iter, body, .. } => {
                self.expr_demands_bound(var, trait_id, iter)
                    || self.expr_demands_bound(var, trait_id, body)
            },
            Expr::Return { expr, .. } => expr
                .as_ref()
                .is_some_and(|inner| self.expr_demands_bound(var, trait_id, inner)),
        }
    }

    fn block_demands_bound(&self, var: &str, trait_id: TraitId, block: &BlockExpr) -> bool {
        self.body_demands_bound(var, trait_id, block)
    }

    /// One member-call site: the bound demands a word exactly when a
    /// candidate of the bound trait wins the name and the receiver's
    /// checked type is the bound variable itself — the staged receiver
    /// word the evidence chain carries.
    fn call_demands_bound(&self, var: &str, trait_id: TraitId, callee: &Expr, recv: &Expr) -> bool {
        let Expr::Field { name, .. } = callee else {
            return false;
        };
        // a type-keyed member call carries no receiver value, so no
        // frame variable demands an evidence word through it
        let Some(Res::Dot(DotRes::Methods { candidates })) = self.res.get(name.span) else {
            return false;
        };
        if !candidates.iter().any(|&method| {
            matches!(
                &self.package.method(method).owner,
                MethodOwner::Trait(def) if self.decls.traits.get(def) == Some(&trait_id)
            )
        }) {
            return false;
        }
        let Some(val) = self.expr_types.get(&recv.span()) else {
            return false;
        };
        let [only] = self.decls.universe.members(val.ty) else {
            return false;
        };
        self.bound_var_name(*only).is_some_and(|param| param == var)
    }

    /// One interpolation hole: the hole record names the dispatched
    /// member, and a hole a solved dispatch rode stages its own words —
    /// only the assumption form demands the evidence word.
    fn hole_demands_bound(
        &self,
        var: &str,
        trait_id: TraitId,
        part_span: Span,
        operand_span: Span,
    ) -> bool {
        let Some(&method) = self.hole_show_dispatches.get(&part_span) else {
            return false;
        };
        if self.trait_calls.contains_key(&part_span) || self.inherent_calls.contains_key(&part_span)
        {
            return false;
        }
        let MethodOwner::Trait(def) = &self.package.method(method).owner else {
            return false;
        };
        if self.decls.traits.get(def) != Some(&trait_id) {
            return false;
        }
        let Some(val) = self.expr_types.get(&operand_span) else {
            return false;
        };
        let [only] = self.decls.universe.members(val.ty) else {
            return false;
        };
        self.bound_var_name(*only).is_some_and(|param| param == var)
    }

    /// The written parameter name one single-atom receiver covers: the
    /// atom's own variable name alone. A receiver over a constructor
    /// application (`box[t]`, `list[t]`) stages the constructor's own
    /// Ref word, never the variable's value word, so it covers nothing;
    /// so do union receivers and variable-free atoms.
    fn bound_var_name(&self, atom: TypeId) -> Option<String> {
        crate::instance_solve::var_param_name(&self.decls.universe, atom)
    }

    /// The demand half of the gate: each demanded bound's substituted
    /// type is what the entered body's nested dispatch stages as the
    /// serving body's single Raw word, so a certainly-wide substitution
    /// under a demand refuses naming the type.
    fn wide_demands(
        &mut self,
        conditions: &[Condition<Ty>],
        subst: &[(TypeId, Vec<TypeId>)],
        span: Span,
        member: &str,
    ) -> bool {
        for condition in conditions {
            let members = self.decls.universe.members(condition.ty).to_vec();
            let [var] = members.as_slice() else {
                continue;
            };
            let Some((_, bound)) = subst.iter().find(|(bound_var, _)| bound_var == var) else {
                continue;
            };
            let target = self.decls.universe.set_ty(bound);
            // the stand-down twin: the receiver concretizes this bound's
            // substitution, so the per-instance copy route owns the seam
            // and the lowerer's re-seat answers it
            if !names_no_variable(&self.decls.universe, target)
                && super::width::spans_one_word(self.decls, target) == Some(false)
            {
                eprintln!(
                    "DBG wide-demands refuse target={} concrete={}",
                    self.decls.universe.render(target),
                    names_no_variable(&self.decls.universe, target)
                );
                let head = if member == "show" {
                    format!(
                        "the `show` dispatch renders through one generic body that stages the \
                         element as a single word; `{}` spans more than one word",
                        self.decls.universe.render(target)
                    )
                } else {
                    format!(
                        "the `{member}` dispatch enters one generic body that stages the bound \
                         element as a single word; `{}` spans more than one word",
                        self.decls.universe.render(target)
                    )
                };
                self.error(
                    ErrorCode::TypeMismatch,
                    head,
                    span,
                    "the substituted span exceeds the staged word",
                );
                return true;
            }
        }
        false
    }

    /// Records one selected method's solved dispatch at the call's own
    /// span. A trait survivor records the instance the environment
    /// resolved for the receiver's type — a containing head, a generic
    /// head that unifies under provable bounds, or a covering
    /// group of sibling branches whose representative names the shared
    /// impl item — where the solved instance is the declared one and
    /// the recorded receiver type carries the substitution; a cover from
    /// distinct heads records the per-member table its runtime dispatch
    /// reads. An inherent survivor records its
    /// method id (the lowerer resolves the impl item through it, and no
    /// instance exists). A site satisfied only through an in-scope
    /// assumption with no resolving instance records nothing — its
    /// dispatch is the runtime-resolved evidence form.
    pub(in crate::type_of) fn record_solved_dispatch(
        &mut self,
        method: MethodId,
        recv: Ty,
        resolution: Option<&Resolution>,
        span: Span,
    ) {
        if matches!(&self.package.method(method).owner, MethodOwner::Inherent(_)) {
            self.record_inherent_call(span, method);
            // A generic inherent impl's body dispatches on runtime
            // evidence: the site records the serving instance per
            // declared bound under the receiver's substitution — the
            // trait arm's per-bound record minus the instance word an
            // inherent impl never has.
            if let Some(&impl_site) = self.decls.inherent_impls.get(&method)
                && let Some(record) = self.decls.inherent_impl_bounds.get(&impl_site).cloned()
            {
                let bounds = self.inherent_evidence(record.head, &record.conditions, recv, span);
                if !bounds.is_empty() {
                    self.record_inherent_bounds(span, bounds);
                }
            }
            return;
        }
        let MethodOwner::Trait(def) = &self.package.method(method).owner else {
            return;
        };
        let Some(&trait_id) = self.decls.traits.get(def) else {
            return;
        };
        // The dot-call's selected resolution arrives from selection; the
        // other call spellings solve the pair here.
        let resolved;
        let resolution = if let Some(resolution) = resolution {
            resolution
        } else {
            resolved = self.instance_resolution(trait_id, recv);
            &resolved
        };
        match resolution {
            Resolution::Unique(instance) | Resolution::Covered(instance) => {
                let instance = *instance;
                // a generic impl's body dispatches on runtime evidence:
                // record the per-bound instances the substitution serves,
                // so the lowering side stages them without re-deriving types
                let mut supers: Vec<(TraitId, Vec<TraitId>)> = Vec::new();
                if let Ok(conditions) = self.decls.instances.conditions(instance) {
                    for cond in conditions {
                        supers.push((cond.trait_id, self.trait_supers_of(cond.trait_id)));
                    }
                }
                let bounds = crate::instance_solve::evidence_bounds(
                    &mut self.decls.universe,
                    &self.decls.instances,
                    instance,
                    recv,
                    &supers,
                );
                self.record_trait_call(span, TraitCall {
                    method,
                    trait_id,
                    instance,
                    impl_site: self.decls.instance_impls.get(&instance).copied(),
                    recv,
                    bounds,
                    member_table: None,
                });
            },
            Resolution::CoveredMembers(table) => {
                // The member-keyed cover has no one impl item for a
                // static call site to name: the per-member instances
                // dispatch on the value's live tag at runtime, so the
                // record carries the table the lowering bakes into a
                // keyed evidence chain. A cover names one row per
                // receiver member, so an empty table is a resolution no
                // well-formed cover produces and refuses here instead of
                // indexing a row that does not exist. The first row
                // stands in the field every record fills; `impl_site`
                // stays empty because no one impl item serves the union.
                let Some(&instance) = table.first() else {
                    self.error(
                        ErrorCode::InternalCheckError,
                        "internal checker error: a member-keyed cover carries no rows; report \
                         this compile as a bug"
                            .to_owned(),
                        span,
                        "empty member table",
                    );
                    return;
                };
                self.record_trait_call(span, TraitCall {
                    method,
                    trait_id,
                    instance,
                    impl_site: None,
                    recv,
                    bounds: Vec::new(),
                    member_table: Some(table.clone()),
                });
            },
            Resolution::Ambiguous(candidates) => {
                self.instance_ambiguity(trait_id, recv, candidates, span);
            },
            Resolution::None | Resolution::BoundUnsat { .. } => {},
        }
    }

    /// Seeds the member-instance site one selected dispatch enters: the
    /// declaring impl's solved head arguments (a trait's declared default
    /// body takes the receiver for `Self` plus its substituted trait
    /// arguments) followed by the member's own clause, the expansion
    /// worklist's member source. A monomorphic impl member, a site whose
    /// solved list still names a variable, and a member with an unsolved
    /// clause seed nothing — the body keeps its ONE shape.
    pub(in crate::type_of) fn seed_member_instance(
        &mut self,
        method: MethodId,
        recv: Ty,
        span: Span,
        sig: &FnSig,
        resolution: Option<&Resolution>,
    ) {
        let member = self.package.method(method).name.clone();
        let clause: Vec<Ty> = if sig.generics.is_empty() {
            Vec::new()
        } else {
            let Some(solved) = self.member_clause_at(span) else {
                return;
            };
            solved.clone()
        };
        let (impl_site, head_args) = match &self.package.method(method).owner {
            MethodOwner::Trait(def) => {
                let Some(&trait_id) = self.decls.traits.get(def) else {
                    return;
                };
                let instance = match resolution {
                    Some(resolution) => resolution.solved(),
                    None => self.instance_resolution(trait_id, recv).solved(),
                };
                let Some(instance) = instance else {
                    return;
                };
                let Some(&impl_site) = self.decls.instance_impls.get(&instance) else {
                    return;
                };
                // The solving impl's own spelled member serves the site: a
                // generic impl's spelling seeds its own body under the
                // solved head arguments, and a monomorphic impl's spelled
                // body keeps its ONE shape and seeds nothing. A bodiless
                // spelling, or no spelling at all, falls to the trait's
                // declared default body, keyed by the trait's own name
                // span.
                let spelled = self
                    .member_decl_at(impl_site, &member)
                    .and_then(|(_, decl)| match decl {
                        MemberDecl::Impl { imp, fn_decl } => Some((imp, fn_decl)),
                        MemberDecl::Trait { .. } => None,
                    });
                match spelled {
                    Some((imp, fn_decl)) if !imp.generics.is_empty() && fn_decl.body.is_some() => {
                        let Ok(head) = self.decls.instances.head(instance) else {
                            return;
                        };
                        let generics: Vec<String> =
                            imp.generics.iter().map(|p| p.name.name.clone()).collect();
                        let Some(args) = self.member_head_args(head, recv, &generics) else {
                            return;
                        };
                        (impl_site, args)
                    },
                    Some((_, fn_decl)) if fn_decl.body.is_some() => return,
                    _ => {
                        let Some(defaults) = self.decls.trait_member_defaults.get(def) else {
                            return;
                        };
                        if !defaults.iter().any(|name| name == &member) {
                            return;
                        }
                        let mut args = vec![recv];
                        if let Some(written) = self.decls.trait_impl_args.get(&impl_site) {
                            let Some(substituted) = crate::instance_solve::substituted_trait_args(
                                &mut self.decls.universe,
                                &self.decls.instances,
                                instance,
                                written,
                                recv,
                            ) else {
                                return;
                            };
                            for arg in substituted {
                                let Some(arg) = arg else {
                                    return;
                                };
                                args.push(arg);
                            }
                        }
                        // The declared default body walks `Self` plus the
                        // trait's own generics, and carries no clause of its
                        // own: a site short of either fact keeps the ONE body.
                        let declared = self.decls.trait_generics.get(def).map_or(0, Vec::len);
                        if args.len() != declared + 1 || !sig.generics.is_empty() {
                            return;
                        }
                        (self.package.def(*def).span, args)
                    },
                }
            },
            MethodOwner::Inherent(_) => {
                let Some(&impl_site) = self.decls.inherent_impls.get(&method) else {
                    return;
                };
                // A generic inherent impl records its head and bounds; a
                // monomorphic one plans no per-shape body.
                let Some(head) = self
                    .decls
                    .inherent_impl_bounds
                    .get(&impl_site)
                    .map(|record| record.head)
                else {
                    return;
                };
                let Some((_, MemberDecl::Impl { imp, fn_decl })) =
                    self.member_decl_at(impl_site, &member)
                else {
                    return;
                };
                if fn_decl.body.is_none() {
                    return;
                }
                let generics: Vec<String> =
                    imp.generics.iter().map(|p| p.name.name.clone()).collect();
                let Some(args) = self.member_head_args(head, recv, &generics) else {
                    return;
                };
                (impl_site, args)
            },
        };
        let mut args = head_args;
        args.extend(clause);
        if !args
            .iter()
            .all(|&ty| names_no_variable(&self.decls.universe, ty))
        {
            return;
        }
        self.record_site(span, InstanceBody::Member { impl_site, member }, args);
    }

    /// The impl's declared generic names bound by one receiver: the
    /// head pattern unified with the receiver, each name's bound members
    /// in declaration order. `None` when the head does not unify or a
    /// name stays unbound.
    fn member_head_args(&mut self, head: Ty, recv: Ty, generics: &[String]) -> Option<Vec<Ty>> {
        let subst = crate::instance_solve::pattern_substitution(&self.decls.universe, head, recv)?;
        let mut args = Vec::with_capacity(generics.len());
        for name in generics {
            let (_, members) = subst.iter().find(|(var, _)| {
                crate::instance_solve::var_param_name(&self.decls.universe, *var).as_deref()
                    == Some(name.as_str())
            })?;
            args.push(self.decls.universe.set_ty(members));
        }
        Some(args)
    }

    /// The clause row the site just recorded, read through the active
    /// record scope: a body-wide write, a written copy's row, or the
    /// expansion's own per-instance row.
    fn member_clause_at(&self, span: Span) -> Option<&Vec<Ty>> {
        match self.record_scope() {
            RecordScope::Body => self.member_call_clauses.get(&span),
            RecordScope::Written(path) => self
                .comptime_records
                .get(&(path, span))
                .and_then(|records| records.member_clause.as_ref()),
            RecordScope::Instance(body, args, path) => self
                .comptime_instance_records
                .get(&(body, args, path, span))
                .and_then(|records| records.member_clause.as_ref()),
        }
    }
}
