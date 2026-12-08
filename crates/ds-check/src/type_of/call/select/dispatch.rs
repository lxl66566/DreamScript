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
    /// the show dispatch's own face (the render staging the interpolation
    /// hole and the written show call serve through). The width face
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
                        // the keyed chain stages the receiver as its one word
                        if super::width::spans_one_word(self.decls, recv) == Some(false) {
                            self.error(
                                ErrorCode::TypeMismatch,
                                format!(
                                    "the `{member}` dispatch's keyed union chain stages the \
                                     receiver as a single word; `{}` spans a tag word beside its \
                                     payload",
                                    self.decls.universe.render(recv)
                                ),
                                span,
                                "the union's span exceeds the staged word",
                            );
                            return true;
                        }
                        false
                    },
                    Resolution::Unique(instance) | Resolution::Covered(instance)
                        if member == "show" =>
                    {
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
                        // The demand reads the body's own dispatches
                        // where their records live: a bound is a demand
                        // exactly when the body dispatches over the
                        // variable — the recorded entries the lowerer's
                        // walk collects beside it. The compose-first
                        // ambient's bodies check with their records in
                        // scratch tables that never join this compile's
                        // map, so its declared bounds are the demands
                        // (the ambient container family dispatches its
                        // element bound — the face the lowering door
                        // names); an impl with no spelling here keeps
                        // the same reading.
                        let ambient_file = self.package.files().next();
                        let demanded: Vec<Condition<Ty>> = if Some(impl_site.file) == ambient_file {
                            conditions
                        } else {
                            let spelling = self.member_decl_at(impl_site, "show");
                            match spelling.as_ref() {
                                Some((_, MemberDecl::Impl { fn_decl, .. })) => {
                                    let member = fn_decl.span;
                                    conditions
                                        .iter()
                                        .filter(|condition| {
                                            let members =
                                                self.decls.universe.members(condition.ty).to_vec();
                                            let [bound_var] = members.as_slice() else {
                                                return false;
                                            };
                                            self.trait_calls.iter().any(|(site, call)| {
                                                site.file == member.file
                                                    && site.start >= member.start
                                                    && site.end <= member.end
                                                    && self.decls.universe.members(call.recv)
                                                        == [*bound_var]
                                            })
                                        })
                                        .cloned()
                                        .collect()
                                },
                                _ => conditions,
                            }
                        };
                        if demanded.is_empty() {
                            return false;
                        }
                        self.wide_show_demands(&demanded, &subst, span)
                    },
                    _ => false,
                }
            },
            // a generic inherent impl's body answers its declared bounds
            // the same one-word way; the seat stays the show dispatch's
            // own, the free-generic seam its own card
            MethodOwner::Inherent(_) if member == "show" => {
                let Some(&impl_site) = self.decls.inherent_impls.get(&method) else {
                    return false;
                };
                let Some(record) = self.decls.inherent_impl_bounds.get(&impl_site) else {
                    return false;
                };
                let conditions = record.conditions.clone();
                let head = record.head;
                let Some(subst) =
                    crate::instance_solve::pattern_substitution(&self.decls.universe, head, recv)
                else {
                    return false;
                };
                self.wide_show_demands(&conditions, &subst, span)
            },
            // a generic inherent body over another member keeps the
            // lowerer's own voice
            MethodOwner::Inherent(_) => false,
        }
    }

    /// The demand half of the gate: each demanded bound's substituted
    /// type is what the entered body's nested dispatch stages as the
    /// serving body's single Raw word, so a certainly-wide substitution
    /// under a demand refuses naming the type.
    fn wide_show_demands(
        &mut self,
        conditions: &[Condition<Ty>],
        subst: &[(TypeId, Vec<TypeId>)],
        span: Span,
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
            if super::width::spans_one_word(self.decls, target) == Some(false) {
                self.error(
                    ErrorCode::TypeMismatch,
                    format!(
                        "the `show` dispatch renders through one generic body that stages the \
                         element as a single word; `{}` spans more than one word",
                        self.decls.universe.render(target)
                    ),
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
                let bounds = crate::instance_solve::evidence_bounds(
                    &mut self.decls.universe,
                    &self.decls.instances,
                    instance,
                    recv,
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
