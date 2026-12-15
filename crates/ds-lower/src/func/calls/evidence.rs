//! Trait-dispatch evidence: which serving body answers a call, the chain
//! the frame stages for it, the member resolvers, and the staged evidence
//! words.

use super::*;

/// The serving body one chain row names: the instance's own impl item
/// plans a local body, while a linked row (no span tie lives in this
/// compile) names the linked dep module's own member body.
enum Served {
    /// The local impl member's or trait default's planned body.
    Local { func: u32, by_instance: bool },
    /// The linked dep entry's position beside the member body's index
    /// in the linked module's own table.
    Dep { position: u32, func: u32 },
}

impl FnLower<'_, '_, '_> {
    /// Stages one generic call's evidence words: the receiver's
    /// builtin instance — one statically-resolved instance reference,
    /// an i64 pool constant — staged on the overlay after the real
    /// arguments, one word per entry of the callee's constraint list.
    /// The checker's recorded instantiation must agree with the
    /// constraint count; a receiver no covered instance names, or one
    /// outside the callee's implemented set, is a lowering error,
    /// never a runtime misdispatch. The minted instance comes back for
    /// the result shape's instance-keyed word kind. `defer` registers
    /// the staged types without emitting the Kimm stores — the tail
    /// transfer path re-stages every word past the exit claims, and a
    /// claim's overlay window would clobber words staged before it.
    // the inputs are the call's identity, the staging vec, and both
    // routing flags: one flat list where each parameter names a fact
    #[allow(clippy::too_many_arguments)]
    pub(in crate::func) fn stage_generic_evidence(
        &mut self,
        generic: &'static GenericNative,
        def: DefId,
        span: Span,
        call: Span,
        staged: &mut Vec<SlotType>,
        receiver_ty: Option<Ty>,
        defer: bool,
        member_routed: bool,
    ) -> Result<BuiltinInstance, LowerError> {
        let sig = self
            .analyzed
            .decls
            .fns
            .get(&def)
            .ok_or_else(|| mismatch("a generic callee signature"))?;
        // a member-routed native (`xs.get(i)`, `m.get(k)`) carries no
        // free-call instantiation record: the member's checked resolution
        // is the instantiation's authority, and only the declared arity
        // matters here — the instance word derives from the receiver's
        // own type below
        if member_routed {
            if sig.generics.len() != usize::from(generic.evidence) {
                return Err(LowerError::unsupported(
                    span,
                    "a generic call",
                    "the builtin's evidence arity disagrees with the declaration's generics",
                ));
            }
        } else {
            let instantiations = self.generic_call(call)?.ok_or_else(|| {
                LowerError::unsupported(
                    span,
                    "a generic call",
                    "the checker recorded no full instantiation for it",
                )
            })?;
            if instantiations.len() != sig.generics.len()
                || instantiations.len() != usize::from(generic.evidence)
            {
                return Err(LowerError::unsupported(
                    span,
                    "a generic call",
                    "the builtin's evidence arity disagrees with the declaration's generics",
                ));
            }
        }
        let receiver = receiver_ty.ok_or_else(|| mismatch("a generic call's receiver"))?;
        let instance = self.shapes.builtin_instance(receiver).ok_or_else(|| {
            LowerError::unsupported(
                span,
                "a generic call",
                "no builtin instance covers the receiver's type; string, bytes, the list and map \
                 constructors, and the int and float scalars are the covered ones",
            )
        })?;
        if !generic.instances.contains(&instance) {
            return Err(LowerError::unsupported(
                span,
                "a generic call",
                "the builtin's one body implements no instance of the receiver's type",
            ));
        }
        self.guard_staged_count(staged.len() + usize::from(generic.evidence))?;
        for _ in 0..generic.evidence {
            if !defer {
                let kidx = self.pool(Constant::I64(instance as i64));
                self.emit(Op::Kimm {
                    dst: Slot::overlay(u8::try_from(staged.len()).expect("overlay word fits u8")),
                    kidx,
                });
            }
            staged.push(SlotType::I64);
        }
        Ok(instance)
    }

    /// A method-call site's solved dispatch: the impl body's
    /// function-table index plus the instance id the checker recorded at
    /// the call's own span. An inherent survivor resolves through its
    /// own record below, and a site satisfied only through an in-scope
    /// assumption records no instance — the latter refuses naming the
    /// seam it waits on.
    pub(in crate::func) fn resolve_method_dispatch(
        &mut self,
        call: Span,
        what: Span,
        recv: Option<&Expr>,
        candidates: &[MethodId],
    ) -> Result<TraitDispatch, LowerError> {
        let inherent_only = candidates.iter().all(|&method| {
            matches!(
                self.analyzed.package.method(method).owner,
                MethodOwner::Inherent(_)
            )
        }) && !candidates.is_empty();
        if let Some(method) = self.inherent_call(call) {
            return self.resolve_inherent_method(method, call, what, recv);
        }
        let Some(tc) = self.trait_call(call)? else {
            // A bound-variable receiver inside a generic body: the
            // checker satisfied the call through the body's own bound
            // (an in-scope assumption), so no instance records here —
            // dispatch resolves at runtime through the evidence slot the
            // call site entering this body staged. The decision reads the
            // body's written type, not the lensed one: an instance serves
            // the same runtime evidence word whatever the site solved,
            // and a statically-resolved dispatch would need an instance
            // record the body's own checking never minted.
            if let Some(recv) = recv
                && let Ok(val) = self.written_val(recv.span())
                && let [var] = self.members(val.ty)
                && self.shapes.is_var_atom(*var)
                && let Some(param) = crate::shape::var_param_name(self.universe(), *var)
            {
                let matching: Vec<(MethodId, u8)> = self
                    .evidence
                    .iter()
                    .filter(|((pair_var, method), _)| {
                        pair_var == &param && candidates.contains(method)
                    })
                    .map(|((_, method), slot)| (*method, *slot))
                    .collect();
                return match matching.as_slice() {
                    [(method, slot)] => {
                        // the re-seat first: inside a per-instance copy
                        // the lens concretizes the written variable, and
                        // the serving body dispatches statically
                        if let Some(dispatch) =
                            self.reseated_bound_dispatch(recv, *method, call, what)?
                        {
                            return Ok(dispatch);
                        }
                        Ok(TraitDispatch::Runtime {
                            slot: *slot,
                            method: *method,
                        })
                    },
                    [] => Err(LowerError::unsupported(
                        what,
                        "a trait-method call on a bound type variable",
                        "this body carries no runtime evidence slot for the member (the body \
                         demands no such pair, or the frame is outside the evidence seam); the \
                         seam covers generic bodies, their lambdas, and their spawned children",
                    )),
                    _ => Err(LowerError::unsupported(
                        what,
                        "a trait-method call on a bound type variable",
                        "the member name is ambiguous across the variable's bounds; qualify the \
                         trait",
                    )),
                };
            }
            return Err(LowerError::unsupported(
                what,
                if inherent_only { "an inherent method call" } else { "a trait-method call" },
                if inherent_only {
                    "the checker recorded no solved inherent dispatch for this site; report the \
                     construct"
                } else {
                    "the checker recorded no solved instance for this site (a bound-type receiver \
                     outside its generic impl body)"
                },
            ));
        };
        let member = self.analyzed.package.method(tc.method).name.clone();
        // A member-keyed cover names no one impl item: the site bakes
        // the checker's per-member table and lets the VM pick the serving
        // body by the receiver's live tag. The check runs before the
        // linked and impl-site tiers, both of which would otherwise read
        // the representative row as a callee.
        if tc.member_table.is_some() {
            return Ok(TraitDispatch::Covered { call: tc });
        }
        // a linked impl owns no impl item in this compile: the solved
        // instance's member links address the linked module directly,
        // the same transfer a linked free fn's call takes. An impl
        // spelling no member falls through — the trait's declared
        // default serves it, exactly like a local omission's site
        if let Some(link) = self.analyzed.decls.linked_impls.get(&tc.instance)
            && let Some(func) = link.member(&member)
        {
            if matches!(self.comptime, ComptimeRun::Slice(_)) {
                return Err(Self::comptime_member_refusal(what));
            }
            return Ok(TraitDispatch::Foreign {
                position: link.position,
                func,
                call: tc,
                default_body: false,
            });
        }
        if let Some(impl_site) = tc.impl_site {
            // a generic impl's member body holds no unconditional table
            // entry: the site's receiver through the lens picked the body
            // the plan's discovery planned — the per-shape instance a
            // concrete receiver solved, or the ONE Raw-word body a
            // receiver still naming a variable enters (a shared ONE body
            // carries no substitution, so the lens leaves its variable
            // written; a per-shape body's key pins the receiver's
            // precise type)
            if let Some(generic) = self.plan.generic_member(impl_site, &member) {
                let index = self.member_dispatch_target(&generic, tc.recv, call)?;
                return Ok(TraitDispatch::Static { index, call: tc });
            }
            if let Some(index) = self.plan.impl_body(impl_site, &member) {
                return Ok(TraitDispatch::Static { index, call: tc });
            }
            // A defaulted member is omittable exactly because the
            // trait's declaration carries the dispatch target: an impl
            // spelling no member dispatches into the declared default
            // body, the same per-shape story an impl's generic member
            // runs (the written receiver picks the instance, a variable
            // one the ONE Raw-word body — whose Raw `Self` claims the
            // receiver's single runtime word), the evidence demands
            // trailing the true arguments and the solved instance word
            // trailing them.
            if let MethodOwner::Trait(def) = self.analyzed.package.method(tc.method).owner
                && let Some(generic) = self.plan.generic_default(def, &member)
            {
                let index = self.member_dispatch_target(&generic, tc.recv, call)?;
                return Ok(TraitDispatch::Static { index, call: tc });
            }
            if let MethodOwner::Trait(def) = self.analyzed.package.method(tc.method).owner
                && let Some(index) = self.plan.default_body(def, &member)
            {
                return Ok(TraitDispatch::Static { index, call: tc });
            }
        }
        // The linked trait's declared default body: the linked mirror
        // of the plan's own table above, serving a solving impl that
        // spells no member — a linked impl owns no impl item here, and
        // a local impl of the minted trait plans no default of its
        // own, so this link is the only remaining dispatch target
        if let MethodOwner::Trait(def) = self.analyzed.package.method(tc.method).owner
            && let Some(link) = self.analyzed.decls.linked_trait_defaults.get(&def)
            && let Some(func) = link.member(&member)
        {
            if matches!(self.comptime, ComptimeRun::Slice(_)) {
                return Err(Self::comptime_member_refusal(what));
            }
            return Ok(TraitDispatch::Foreign {
                position: link.position,
                func,
                call: tc,
                default_body: true,
            });
        }
        Err(LowerError::unsupported(
            what,
            "a trait-method call",
            "the solving impl's body did not plan (no body, no solved return, or a shape over its \
             own type variables), and the trait's declared default body is not linked here; \
             report the construct",
        ))
    }

    /// The comptime slice's linked member-call refusal: the slice plans
    /// nothing outside its own module, so a linked body — an impl
    /// member's or a trait's declared default — keeps the local member
    /// call's own door.
    pub(in crate::func) fn comptime_member_refusal(what: Span) -> LowerError {
        LowerError::unsupported(
            what,
            "a call from a comptime function",
            "a comptime function may call the pure builtins and other comptime functions this \
             round; a runtime helper is the slice seam",
        )
    }

    /// The native seam a bodiless ambient collection member routes to:
    /// `list`'s `get`/`push`/`concat` and `map`'s `get`/`set` declare no
    /// ds body
    /// (an element-carrying generic member body has no static word kind),
    /// so the call lowers exactly like the native's own retired free
    /// spelling — the receiver feeding the first argument, with the
    /// [`crate::native::ambient_member_seam`] routing and its staging
    /// marks. A member
    /// with a ds body (the `keys` shape, or a user impl's own body)
    /// lowers that body.
    pub(in crate::func) fn native_member_def(&self, call: Span) -> Option<NativeMember> {
        let method = self.inherent_call(call)?;
        let MethodOwner::Inherent(target) = &self.analyzed.package.method(method).owner else {
            return None;
        };
        let member = self.analyzed.package.method(method).name.as_str();
        let seam = crate::native::ambient_member_seam(target, member)?;
        let (native, window, element_first) = (seam.native, seam.window, seam.element_first);
        let &impl_site = self.analyzed.decls.inherent_impls.get(&method)?;
        if self.plan.member_planned(impl_site, member) {
            return None;
        }
        let def = self.analyzed.package.lookup_value(native)?;
        Some(NativeMember {
            def,
            window,
            element_first,
        })
    }

    /// Whether one inherent call site names the ambient's bodiless
    /// `sort` member: the comparator-routed sort has no plain native
    /// seam (the call stages the solved ord instance's compare body as
    /// the callable word), so the member site lowers through the sort
    /// path's own staging over the checker's inherent bound record.
    pub(in crate::func) fn sort_member_site(&self, call: Span) -> bool {
        let Some(method) = self.inherent_call(call) else {
            return false;
        };
        let method_decl = self.analyzed.package.method(method);
        if method_decl.name != "sort"
            || !matches!(
                method_decl.owner,
                MethodOwner::Inherent(ref target) if target == "list"
            )
        {
            return false;
        }
        let Some(&impl_site) = self.analyzed.decls.inherent_impls.get(&method) else {
            return false;
        };
        !self.plan.member_planned(impl_site, "sort")
    }

    pub(in crate::func) fn resolve_inherent_method(
        &self,
        method: MethodId,
        call: Span,
        what: Span,
        recv: Option<&Expr>,
    ) -> Result<TraitDispatch, LowerError> {
        // A linked member body addresses the linked module directly
        // (the type-keyed receiver seam): the method id's member link
        // names the dep position and the table index, the same transfer
        // a linked free fn's call takes
        if let Some(link) = self.analyzed.decls.linked_inherent.get(&method) {
            if matches!(self.comptime, ComptimeRun::Slice(_)) {
                return Err(Self::comptime_member_refusal(what));
            }
            return Ok(TraitDispatch::InherentForeign {
                position: link.position,
                func: link.func,
                method,
            });
        }
        let Some(&impl_site) = self.analyzed.decls.inherent_impls.get(&method) else {
            return Err(LowerError::unsupported(
                what,
                "an inherent method call",
                "the impl item owning the method is missing from the declaration tables; report \
                 the construct",
            ));
        };
        let member = self.analyzed.package.method(method).name.clone();
        // a generic impl's member body holds no unconditional table
        // entry: the site's receiver through the lens picked the body the
        // plan's discovery planned — the per-shape instance a concrete
        // receiver solved, or the ONE Raw-word body a receiver still
        // naming a variable enters (a shared ONE body carries no
        // substitution, so the lens leaves its variable written). A
        // type-keyed static call carries no receiver value, so its
        // site keeps the ONE body the declaration-side planning holds.
        if let Some(generic) = self.plan.generic_member(impl_site, &member) {
            let Some(val) = recv.and_then(|recv| self.val(recv.span()).ok()) else {
                let Some(index) = self.plan.impl_body(impl_site, &member) else {
                    return Err(LowerError::internal(
                        "the plan's discovery planned no body for this inherent method call site; \
                         the walk and the discovery disagree",
                    ));
                };
                return Ok(TraitDispatch::Inherent {
                    index,
                    bounds: self
                        .analyzed
                        .checked
                        .inherent_call_bounds
                        .get(&call)
                        .cloned()
                        .unwrap_or_default(),
                    method,
                });
            };
            let index = self.member_dispatch_target(&generic, val.ty, call)?;
            return Ok(TraitDispatch::Inherent {
                index,
                bounds: self
                    .analyzed
                    .checked
                    .inherent_call_bounds
                    .get(&call)
                    .cloned()
                    .unwrap_or_default(),
                method,
            });
        }
        let Some(index) = self.plan.impl_body(impl_site, &member) else {
            return Err(LowerError::internal(
                "an inherent method's impl body did not plan (no body, no solved return, or a \
                 shape over its own type variables)",
            ));
        };
        let bounds = self
            .analyzed
            .checked
            .inherent_call_bounds
            .get(&call)
            .cloned()
            .unwrap_or_default();
        Ok(TraitDispatch::Inherent {
            index,
            bounds,
            method,
        })
    }

    /// The trait one evidence pair's member belongs to: the walk's key
    /// into the checker's per-site bound records.
    pub(in crate::func) fn pair_trait_id(
        &self,
        pair: &RuntimePair,
        what: &'static str,
        span: Span,
    ) -> Result<TraitId, LowerError> {
        let method = self.analyzed.package.method(pair.method);
        let MethodOwner::Trait(def) = method.owner else {
            return Err(LowerError::unsupported(
                span,
                what,
                "the body's member call did not resolve to a trait member; report the construct",
            ));
        };
        self.analyzed
            .decls
            .traits
            .get(&def)
            .copied()
            .ok_or_else(|| {
                LowerError::unsupported(
                    span,
                    what,
                    "the member's trait is missing from the declaration tables",
                )
            })
    }

    /// The runtime form's evidence word for one pair: this site's
    /// substitution is its own frame's, so the receiver's single
    /// variable peels to the frame's written parameter name and the
    /// pair's slot word — the chain object's index — reads verbatim
    /// from the frame's evidence slots.
    pub(in crate::func) fn slot_evidence(
        &self,
        recv: Ty,
        pair: &RuntimePair,
        what: &'static str,
        span: Span,
    ) -> Result<Vec<EvidenceSrc>, LowerError> {
        let universe = self.universe();
        let [only] = universe.members(recv) else {
            return Err(LowerError::unsupported(
                span,
                what,
                "the receiver unions members across branches; per-branch runtime evidence has no \
                 single serving body",
            ));
        };
        let Some(param) = peeled_param(universe, *only) else {
            return Err(LowerError::unsupported(
                span,
                what,
                "the receiver's type carries no type variable of this body, so the demand keys no \
                 frame evidence slot",
            ));
        };
        let Some(&slot) = self.evidence.get(&(param, pair.method)) else {
            return Err(LowerError::unsupported(
                span,
                what,
                "this frame carries no runtime-evidence slot for the member (a demand the walk \
                 does not collect); the evidence seam covers generic bodies, their lambdas, and \
                 their spawned children",
            ));
        };
        Ok(vec![EvidenceSrc::Slot(slot)])
    }

    /// The evidence-chain object one statically-resolved demand resolves
    /// to: the serving member body's function-table index for
    /// `method` over the substitution `start` names, plus one tail chain
    /// per the serving body's own evidence demands — each demand's own
    /// member and substituted type, walked recursively. The staged word
    /// a site enters this chain through carries the object's table
    /// index; a nested runtime dispatch reads its frame's slot word,
    /// resolves the object, dispatches into `func`, and stages the tail
    /// objects' indices as the body's trailing evidence parameters — so
    /// depth is table-bounded, never frame-bounded, and a body may
    /// demand several or different members (one tail chain each).
    ///
    /// The walk memoizes its states (member, instance, substitution): a
    /// repeated state shares its entry, which is also the termination
    /// story — a cyclic demand graph builds a cyclic table the
    /// dispatches walk lazily, one hop per call.
    /// `recv` is the demand's answered type at the entry level (the
    /// substituted solved type the staging site holds): the per-instance
    /// serving lookup reads it, and the chain's own recursion passes
    /// `None` — a deeper level's substituted members carry no handle,
    /// and such a member keeps its ONE body or refuses honestly.
    pub(in crate::func) fn chain_for(
        &mut self,
        method: MethodId,
        instance: InstanceId,
        start: Option<&[TypeId]>,
        recv: Option<Ty>,
        what: &'static str,
        span: Span,
    ) -> Result<u32, LowerError> {
        let universe = self.universe();
        let env = &self.analyzed.decls.instances;
        let key = (method, instance, start.map(<[TypeId]>::to_vec));
        if let Some(&index) = self.plan.chain_memo.get(&key) {
            return Ok(index);
        }
        // the serving body's home: the instance's own impl item plans a
        // local body, while a linked row (no span tie lives here) names
        // the linked dep module's member body — the chain row takes the
        // dep-target form and the dispatch resolves the crossing, the
        // consumer-side mirror of the static Foreign dispatch
        let served =
            if let Some(impl_site) = self.analyzed.decls.instance_impls.get(&instance).copied() {
                let (func, by_instance) = self.serving_body(impl_site, method, recv, what, span)?;
                Served::Local { func, by_instance }
            } else if let Some(link) = self.analyzed.decls.linked_impls.get(&instance) {
                let member_name = self.analyzed.package.method(method).name.clone();
                let Some(func) = link.member(&member_name) else {
                    return Err(LowerError::unsupported(
                        span,
                        what,
                        "the linked serving impl spells no body for the member, and its trait's \
                         default bodies cross no evidence seam; report the construct",
                    ));
                };
                Served::Dep {
                    position: link.position,
                    func,
                }
            } else {
                return Err(LowerError::unsupported(
                    span,
                    what,
                    "the serving instance's impl item is missing from the declaration tables",
                ));
            };
        let (func, dep) = match &served {
            Served::Local { func, by_instance } => {
                // the one-word instantiation boundary: the ONE Raw-word
                // body is entered by a nested dispatch that stages the
                // bound variable's single runtime word, so a substitution
                // spanning more must refuse at this entering site, where
                // the type is concrete. A per-shape instance serving
                // instead claims the answered type's whole span as its
                // receiver — exactly the words the dispatching frame
                // stages for its own static receiver type — so the wider
                // shape rides it and only the ONE body keeps the guard.
                if !by_instance && let Some(members) = start {
                    self.guard_one_word_instantiation(members, what, span)?;
                }
                // the chain is a baked route to the serving body under
                // this instance: the internal-exercise fact the link
                // layering reads (a linked row's dispatch marks nothing —
                // the row's own producer recorded the fact, and a
                // consumer's index space names no row of it)
                (*func, None)
            },
            Served::Dep { position, func } => (*func, Some(*position)),
        };
        if matches!(served, Served::Local { .. }) {
            self.plan.mark_exercised(instance.index());
        }
        // reserve the entry before the recursion so a cyclic demand
        // graph closes over it
        let index = u32::try_from(self.plan.chains.len()).expect("chain table fits u32");
        self.plan.chains.push(ds_mod::EvidenceChain {
            func,
            dep,
            next: Vec::new(),
            keyed: Vec::new(),
        });
        self.plan.chain_memo.insert(key, index);
        // a dep row's tail list stays empty: the linked body's own
        // evidence demands live in the linked module, and the impl-fact
        // walk crosses evidence-free member bodies alone, so the row
        // names a direct body with nothing staged behind the arguments
        let pairs = match &served {
            Served::Local { func, .. } => self.plan.functions()[*func as usize].evidence.clone(),
            Served::Dep { .. } => Rc::new(Vec::new()),
        };
        let mut next = Vec::with_capacity(pairs.len());
        if !pairs.is_empty() {
            if self.plan.is_default_body(func) {
                // the serving body is a trait's declared default: every
                // demand keys by the trait's own variables and resolves
                // under the substitution this level entered with — a
                // self-recursive demand closes onto this very entry
                // through the memo, so a cyclic demand graph still
                // builds a cyclic table
                for pair in pairs.iter() {
                    next.push(self.default_pair_chain(method, instance, start, pair, what, span)?);
                }
            } else {
                let Some(members) = start else {
                    return Err(LowerError::unsupported(
                        span,
                        what,
                        "the transitive serving body's own bound is not resolvable at this site; \
                         report the construct",
                    ));
                };
                for pair in pairs.iter() {
                    let pair_trait = self.pair_trait_id(pair, what, span)?;
                    // the serving body's own demand variable names the
                    // next bound: the serving impl declares it, so its
                    // conditions key by that written name
                    let Some((next_members, Some(next_instance))) =
                        ds_check::instance_solve::evidence_step(
                            universe,
                            env,
                            instance,
                            members,
                            Some(pair.var.as_str()),
                            pair_trait,
                        )
                    else {
                        return Err(LowerError::unsupported(
                            span,
                            what,
                            "the element type's transitive bound has no unique serving instance \
                             at this site; runtime evidence resolves one body per bound",
                        ));
                    };
                    // the same boundary one level down: the next link's
                    // serving body receives this substitution as its
                    // receiver
                    self.guard_one_word_instantiation(&next_members, what, span)?;
                    next.push(self.chain_for(
                        pair.method,
                        next_instance,
                        Some(&next_members),
                        None,
                        what,
                        span,
                    )?);
                }
            }
        }
        self.plan.chains[index as usize].next = next;
        Ok(index)
    }

    /// One demand pair's chain inside a trait's declared default body,
    /// over the member whose default body serves this level, the
    /// instance whose impl enters it, and the receiver member set the
    /// body runs with: a `Self`-keyed pair re-serves the receiver under
    /// the same instance (the entry `chain_for` builds for the called
    /// member — the memo closes a self-recursive demand onto its own
    /// entry), while a pair over the trait's own generic variable
    /// resolves through the argument the impl's trait reference spells
    /// for it: a concrete argument names the substituted type itself,
    /// an impl-variable argument names a variable this receiver binds,
    /// the impl's own declared bound on it carrying the next level
    /// exactly as the generic-impl branch's step.
    pub(in crate::func) fn default_pair_chain(
        &mut self,
        method: MethodId,
        instance: InstanceId,
        start: Option<&[TypeId]>,
        pair: &RuntimePair,
        what: &'static str,
        span: Span,
    ) -> Result<u32, LowerError> {
        // the receiver stages as the default body's `Self` variable's
        // single Raw word, so the one-word instantiation boundary guards
        // it here (the tail level re-guards what its own chain_for entry
        // already checked)
        if let Some(members) = start {
            self.guard_one_word_instantiation(members, what, span)?;
        }
        let universe = self.universe();
        let env = &self.analyzed.decls.instances;
        if pair.var == "Self" {
            // the member's owner trait decides the route: the entering
            // trait re-serves the receiver under the same instance (the
            // memo closing a self-recursive demand onto its own entry),
            // while a supertrait's member resolves the super instance
            // over the entering instance's substitution — the settle
            // walk's own query over the same tables, so the run answers
            // exactly what the declaration's proof proved
            let MethodOwner::Trait(entry_def) = self.analyzed.package.method(method).owner else {
                return Err(LowerError::unsupported(
                    span,
                    what,
                    "the declared default body's member did not resolve to a trait; report the \
                     construct",
                ));
            };
            let pair_trait = self.pair_trait_id(pair, what, span)?;
            if self.analyzed.decls.traits.get(&entry_def) != Some(&pair_trait) {
                if !self
                    .analyzed
                    .trait_super_ids(entry_def)
                    .contains(&pair_trait)
                {
                    return Err(LowerError::unsupported(
                        span,
                        what,
                        "the demanded member's trait binds the receiver neither through the \
                         entering trait nor its supertraits; report the construct",
                    ));
                }
                let owned;
                let recv: &[TypeId] = if let Some(members) = start {
                    members
                } else {
                    let Ok(head) = env.head(instance) else {
                        return Err(LowerError::unsupported(
                            span,
                            what,
                            "the entering instance's head is missing from the declaration tables",
                        ));
                    };
                    owned = universe.members(head).to_vec();
                    &owned
                };
                let Some((next_members, next_instance)) =
                    ds_check::instance_solve::super_evidence_step(
                        universe, env, instance, recv, pair_trait,
                    )
                else {
                    return Err(LowerError::unsupported(
                        span,
                        what,
                        "the supertrait's member has no unique serving instance over the entering \
                         instance's substitution at this site; runtime evidence resolves one body \
                         per bound",
                    ));
                };
                return self.chain_for(
                    pair.method,
                    next_instance,
                    Some(&next_members),
                    None,
                    what,
                    span,
                );
            }
            return self.chain_for(pair.method, instance, start, None, what, span);
        }
        let trait_id = self.pair_trait_id(pair, what, span)?;
        // the default body's trait, and the argument its impl substitutes
        // for the demanded generic (positional over the declaration's
        // own generics)
        let MethodOwner::Trait(def) = self.analyzed.package.method(method).owner else {
            return Err(LowerError::unsupported(
                span,
                what,
                "the declared default body's member did not resolve to a trait; report the \
                 construct",
            ));
        };
        let generics = self.analyzed.decls.trait_generics.get(&def);
        let impl_site = self.analyzed.decls.instance_impls.get(&instance).copied();
        let arg = generics
            .and_then(|names| names.iter().position(|name| name == &pair.var))
            .zip(impl_site.and_then(|site| self.analyzed.decls.trait_impl_args.get(&site)))
            .and_then(|(position, args)| args.get(position).copied());
        let Some(arg) = arg else {
            return Err(LowerError::unsupported(
                span,
                what,
                "the trait variable's substitution is missing from the impl's trait reference at \
                 this site; report the construct",
            ));
        };
        let members = universe.members(arg);
        // the argument is the impl's own variable: this receiver binds
        // it, and the impl's declared bound on it carries the next level
        if let [only] = members
            && let Some(var) = crate::shape::var_param_name(universe, *only)
        {
            let Some(recv) = start else {
                return Err(LowerError::unsupported(
                    span,
                    what,
                    "the trait variable maps to the impl's own variable, whose substitution this \
                     site does not carry; report the construct",
                ));
            };
            let Some((next_members, Some(next_instance))) = ds_check::instance_solve::evidence_step(
                universe,
                env,
                instance,
                recv,
                Some(var.as_str()),
                trait_id,
            ) else {
                return Err(LowerError::unsupported(
                    span,
                    what,
                    "the impl's own bound on the trait variable's substitution has no unique \
                     serving instance at this site; runtime evidence resolves one body per bound",
                ));
            };
            // the same boundary one level down: the next link's serving
            // body receives this substitution as its receiver
            self.guard_one_word_instantiation(&next_members, what, span)?;
            return self.chain_for(
                pair.method,
                next_instance,
                Some(&next_members),
                None,
                what,
                span,
            );
        }
        // the argument is concrete: it names the substituted type itself
        if !members
            .iter()
            .any(|&atom| carries_a_var(universe, atom, None))
        {
            let Some(next_instance) =
                ds_check::instance_solve::resolve(universe, env, &[], trait_id, arg, None).solved()
            else {
                return Err(LowerError::unsupported(
                    span,
                    what,
                    "the trait variable's substituted type has no serving instance at this site; \
                     runtime evidence resolves one body per bound",
                ));
            };
            self.guard_one_word_instantiation(members, what, span)?;
            return self.chain_for(pair.method, next_instance, Some(members), None, what, span);
        }
        Err(LowerError::unsupported(
            span,
            what,
            "the trait variable substitutes to a compound type over the impl's variables, a shape \
             this seam resolves per variable alone; report the construct",
        ))
    }

    /// The Runtime seat's static re-seat inside a per-instance copy: the
    /// written receiver names the frame's own bound variable and the
    /// lens concretizes it, so the serving instance the package declares
    /// answers under that substitution and the site dispatches its body
    /// directly — the sort seam's lens resolve generalized from native
    /// seams to member calls. A receiver the lens never binds (the ONE
    /// body a variable-named site enters, the generic view) keeps the
    /// runtime seat: the ONE contract stages the bound element as its
    /// single Raw word, and the wide belt stays honest there. A serving
    /// member whose per-shape body never planned keeps the ONE body only
    /// while the substitution spans that one word; a wider one refuses
    /// at the site's own span.
    fn reseated_bound_dispatch(
        &mut self,
        recv: &Expr,
        method: MethodId,
        call: Span,
        what: Span,
    ) -> Result<Option<TraitDispatch>, LowerError> {
        let written = self.written_val(recv.span())?.ty;
        let lensed = self.val(recv.span())?.ty;
        if crate::types::has_variables(self.universe(), lensed) {
            return Ok(None);
        }
        // the lens substituted the written variable: this body is a
        // per-instance copy whose pair words staged dead, so a bound no
        // instance serves must refuse here — a runtime slot kept behind
        // it would read the dead sentinel
        let lens_bound = lensed != written;
        let MethodOwner::Trait(def) = &self.analyzed.package.method(method).owner else {
            return Ok(None);
        };
        let Some(&trait_id) = self.analyzed.decls.traits.get(def) else {
            return Ok(None);
        };
        let instance = match ds_check::instance_solve::resolve(
            self.universe(),
            &self.analyzed.decls.instances,
            &[],
            trait_id,
            lensed,
            None,
        )
        .answer()
        {
            // the covered union receiver rides the landed keyed seat: the
            // first row stands in the field, the table dispatches on the
            // value's live tag, and the staging's one-Tag-word floor
            // keeps its guard
            ds_check::instance_solve::BoundAnswer::Members(table) => {
                let Some(&first) = table.first() else {
                    return Err(mismatch("the covered union's member table"));
                };
                return Ok(Some(TraitDispatch::Covered {
                    call: TraitCall {
                        method,
                        trait_id,
                        instance: first,
                        impl_site: None,
                        recv: lensed,
                        bounds: Vec::new(),
                        member_table: Some(table),
                    },
                }));
            },
            ds_check::instance_solve::BoundAnswer::One(instance) => {
                // A generic head absorbing a multi-atom union member-wise
                // names one row for every application (the row serves
                // each member under its own unification, the containment
                // test telling the shapes apart): the keyed table
                // decomposes, the live tag picking each application's own
                // serving copy. A spelled containment head keeps the
                // Static route.
                let members = self.members(lensed);
                if members.len() > 1 {
                    let head = self
                        .analyzed
                        .decls
                        .instances
                        .head(instance)
                        .map_err(|_| mismatch("a trait instance head"))?;
                    if !self.universe().contains(head, lensed) {
                        return Ok(Some(TraitDispatch::Covered {
                            call: TraitCall {
                                method,
                                trait_id,
                                instance,
                                impl_site: None,
                                recv: lensed,
                                bounds: Vec::new(),
                                member_table: Some(vec![instance; members.len()]),
                            },
                        }));
                    }
                }
                instance
            },
            // the bound answers no instance at this receiver: a lens-bound
            // seat refuses at its own span (its frame's slot word staged
            // dead), while an unsubstituted receiver keeps the runtime
            // seat whose slots the entering sites staged alive
            ds_check::instance_solve::BoundAnswer::Frame => {
                if lens_bound {
                    return Err(LowerError::unsupported(
                        what,
                        "a bound dispatch over the copy's substituted element",
                        "the substituted type's bound has no unique serving instance at this                          site; runtime evidence resolves one body per bound",
                    ));
                }
                return Ok(None);
            },
        };
        let member = self.analyzed.package.method(method).name.clone();
        let Some(&impl_site) = self.analyzed.decls.instance_impls.get(&instance) else {
            return Ok(None);
        };
        // the serving body: the per-shape instance the discovery planned
        // under the lensed receiver, or the monomorphic member body —
        // both claim the substituted span whole. A generic member whose
        // per-shape body never planned falls to its ONE Raw-word body,
        // and a trait's declared default claims `Self` as one Raw word:
        // a substitution wider than that word refuses here, the same
        // boundary chain_for guards at its own entries.
        let index = if let Some(generic) = self.plan.generic_member(impl_site, &member) {
            let clause = self.member_call_clause(call)?.unwrap_or_default();
            if let Some(index) =
                self.plan
                    .member_target(generic.impl_site, &member, lensed, Rc::new(clause))
            {
                index
            } else {
                let Some(index) = self.plan.impl_body(impl_site, &member) else {
                    return Ok(None);
                };
                self.guard_one_word_instantiation(
                    self.members(lensed),
                    "a re-seated bound dispatch",
                    what,
                )?;
                index
            }
        } else if let Some(index) = self.plan.impl_body(impl_site, &member) {
            index
        } else if let Some(index) = self.plan.default_body(*def, &member) {
            self.guard_one_word_instantiation(
                self.members(lensed),
                "a re-seated bound dispatch",
                what,
            )?;
            index
        } else {
            return Ok(None);
        };
        let bounds = self.reseated_bounds(instance, lensed);
        self.plan.mark_exercised(instance.index());
        Ok(Some(TraitDispatch::Static {
            index,
            call: TraitCall {
                method,
                trait_id,
                instance,
                impl_site: Some(impl_site),
                recv: lensed,
                bounds,
                member_table: None,
            },
        }))
    }

    /// The re-seated dispatch's per-bound evidence record: the serving
    /// instance's declared bounds answered under the lensed receiver —
    /// the per-bound record a checker-recorded dispatch carries, rebuilt
    /// at the seat the checker's expansion left in scratch. A bound the
    /// step cannot answer keeps no row, its staging refusing honestly
    /// rather than guessing one instance.
    fn reseated_bounds(&self, instance: InstanceId, recv: Ty) -> InherentCallBounds {
        let Ok(conditions) = self.analyzed.decls.instances.conditions(instance) else {
            return Vec::new();
        };
        let universe = self.universe();
        let members = universe.members(recv);
        let mut out = Vec::new();
        for cond in conditions {
            let [var] = universe.members(cond.ty) else {
                continue;
            };
            let Some(param) = crate::shape::var_param_name(universe, *var) else {
                continue;
            };
            let Some((_, Some(next))) = ds_check::instance_solve::evidence_step(
                universe,
                &self.analyzed.decls.instances,
                instance,
                members,
                Some(param.as_str()),
                cond.trait_id,
            ) else {
                continue;
            };
            out.push((
                *var,
                cond.trait_id,
                ds_check::instance_solve::BoundAnswer::One(next),
            ));
        }
        out
    }

    /// The body one baked chain names, with whether the per-shape
    /// instance served it: the impl's spelled body — the member's ONE
    /// Raw-word form when the declaration planned it — or, when the impl
    /// spells no member, the trait's declared default body (the member
    /// is omittable exactly because the declaration carries the dispatch
    /// target). A member whose ONE body never planned — its body holds a
    /// per-instance `for comptime` loop, so the declaration-side demand
    /// deferred — serves its chain with the head-only per-shape instance
    /// the entering sites planned, keyed by the demand's answered
    /// receiver: the chain reaches the runtime dispatch only under that
    /// answer's own shape, the instance reads the same checker-seeded
    /// rows and stages the same evidence pairs the ONE body would, and
    /// its
    /// receiver claims the answered type's whole span.
    pub(in crate::func) fn serving_body(
        &self,
        impl_site: Span,
        method: MethodId,
        recv: Option<Ty>,
        what: &'static str,
        span: Span,
    ) -> Result<(u32, bool), LowerError> {
        let method = self.analyzed.package.method(method);
        if let Some(index) = self.plan.impl_body(impl_site, &method.name) {
            return Ok((index, false));
        }
        if let MethodOwner::Trait(def) = method.owner
            && let Some(index) = self.plan.default_body(def, &method.name)
        {
            return Ok((index, false));
        }
        if let Some(recv) = recv
            && let Some(index) =
                self.plan
                    .member_target(impl_site, &method.name, recv, Rc::new(Vec::new()))
        {
            return Ok((index, true));
        }
        // A member whose body holds a per-instance `for comptime` loop
        // plans no ONE body for the demand (the declaration-side gate
        // defers), and no per-shape instance answers this demand's
        // answered shape: the runtime-evidence form has no body to name,
        // so the chain refuses naming the loop rather than a planning
        // gap.
        if let Some(generic) = self.plan.generic_member(impl_site, &method.name)
            && member_body_is_per_instance_only(self.analyzed, generic.body.span())
        {
            return Err(LowerError::unsupported(
                span,
                what,
                "the serving impl member's body holds a per-instance `for comptime` loop, so no \
                 ONE Raw-word body plans for the runtime-evidence demand; a concrete entering \
                 shape must serve the dispatch statically",
            ));
        }
        Err(LowerError::unsupported(
            span,
            what,
            "the element type's serving impl body did not plan; report the construct",
        ))
    }

    /// Whether one decomposed branch instance's head mentions a minted
    /// variable of the written name anywhere in its shape: per-branch
    /// solving keeps a branch's condition only for the variables its
    /// own head mentions, so a demand keyed by a name the entering
    /// branch never carries is unreachable in it — the narrowing the
    /// demanding code sits under cannot hold there. A missing head
    /// consults nothing and keeps the honest refusal.
    pub(in crate::func) fn branch_mentions_var(&self, instance: InstanceId, want: &str) -> bool {
        let Ok(head) = self.analyzed.decls.instances.head(instance) else {
            return true;
        };
        let universe = self.universe();
        universe
            .members(head)
            .iter()
            .any(|&atom| carries_a_var(universe, atom, Some(want)))
    }

    /// The staged evidence words a call site entering a generic impl body
    /// stages for one of the body's demands: the checker-recorded bounds
    /// of this call site's solved dispatch answer the pair's bound — a
    /// concrete answer walks the serving chain (the chain start
    /// substituting the entered instance's variable with the receiver
    /// this site hands the body, read through the lens), and a `None`
    /// answer (the site sits inside a generic body whose substitution is
    /// that frame's own) reads the frame's evidence slots, keyed by the
    /// written receiver the record names — the slot the entering site
    /// staged into this frame, the same word under an instantiation.
    pub(in crate::func) fn evidence_words(
        &mut self,
        pair: &RuntimePair,
        bounds: &InherentCallBounds,
        site: EvidenceSite,
        what: &'static str,
        span: Span,
    ) -> Result<Vec<EvidenceSrc>, LowerError> {
        let EvidenceSite {
            entered,
            inherent_site,
            recv,
            written_recv,
        } = site;
        let trait_id = self.pair_trait_id(pair, what, span)?;
        let universe = self.universe();
        // the recorded bounds key by the declaration's own minted variable;
        // the written parameter name bridges the two mintings
        let entry = bounds.iter().find(|(var, bound, _)| {
            crate::shape::var_param_name(universe, *var).as_deref() == Some(pair.var.as_str())
                && *bound == trait_id
        });
        let Some((_, _, served)) = entry else {
            // a demand whose variable the entering branch's head never
            // mentions: per-branch solving kept no condition for it, so
            // the demanding code sits under a narrowing that branch
            // cannot satisfy — the site stages the dead sentinel, a
            // chain word naming no object that a dispatch reads only if
            // the unreachable narrowing ever ran, trapping loudly there.
            // A union receiver (branches solving the variable
            // differently) and a head that does mention the variable
            // keep the honest refusal below.
            if let Some(instance) = entered
                && !self.branch_mentions_var(instance, &pair.var)
                && recv.is_some_and(|recv| self.members(recv).len() == 1)
            {
                return Ok(vec![EvidenceSrc::Dead]);
            }
            return Err(LowerError::unsupported(
                span,
                what,
                "the element type's bound has no unique serving instance at this site (or the \
                 receiver is a union across branches); runtime evidence resolves one body per \
                 bound",
            ));
        };
        let Some(recv) = written_recv else {
            return Err(LowerError::unsupported(
                span,
                what,
                "the site's receiver type is missing; report the construct",
            ));
        };
        match served {
            // the runtime form: this site's substitution is its own frame's
            ds_check::instance_solve::BoundAnswer::Frame => {
                self.slot_evidence(recv, pair, what, span)
            },
            ds_check::instance_solve::BoundAnswer::One(instance) => {
                let start =
                    self.demand_start(pair, trait_id, recv, entered, inherent_site, span)?;
                Ok(vec![EvidenceSrc::Const(self.chain_for(
                    pair.method,
                    *instance,
                    Some(&start),
                    Some(recv),
                    what,
                    span,
                )?)])
            },
            ds_check::instance_solve::BoundAnswer::Members(table) => {
                let members =
                    self.demand_start(pair, trait_id, recv, entered, inherent_site, span)?;
                // the belt floor first: the keyed word is sound only
                // while the union's span is one Tag word, so a wider
                // target refuses here exactly where a one-instance
                // demand's chain would
                self.guard_one_word_instantiation(&members, what, span)?;
                let index = self.member_chain_for(pair.method, table, &members, what, span)?;
                Ok(vec![EvidenceSrc::Const(index)])
            },
        }
    }

    /// The substituted target member set one demand's chain start reads:
    /// the entered instance's own bound on the pair's variable,
    /// substituted with the receiver this site entered the body with. The
    /// member-keyed form reads the same set for its per-member pairing,
    /// so the two answers cannot disagree about the members.
    fn demand_start(
        &self,
        pair: &RuntimePair,
        trait_id: TraitId,
        recv: Ty,
        entered: Option<InstanceId>,
        inherent_site: Option<Span>,
        span: Span,
    ) -> Result<Vec<TypeId>, LowerError> {
        let universe = self.universe();
        let env = &self.analyzed.decls.instances;
        let start = match (entered, inherent_site) {
            (Some(entered), _) => {
                Self::chain_start(universe, env, entered, recv, &pair.var, trait_id)
            },
            (None, Some(site)) => self
                .analyzed
                .decls
                .inherent_impl_bounds
                .get(&site)
                .and_then(|record| {
                    ds_check::instance_solve::inherent_evidence_step(
                        universe,
                        env,
                        record.head,
                        &record.conditions,
                        universe.members(recv),
                        Some(pair.var.as_str()),
                        trait_id,
                    )
                })
                .map(|(target, _)| target),
            (None, None) => None,
        };
        start.ok_or_else(|| {
            LowerError::unsupported(
                span,
                "a demand's substituted target",
                "the site's receiver names no substituted type for the pair's variable; report \
                 the construct",
            )
        })
    }

    /// The member-keyed chain table one covered-union demand stages: per
    /// member, the serving instance's own chain (the same baked route a
    /// one-instance demand stages), keyed by the member atom's
    /// module-wide tag id — the runtime dispatch reads the receiver's
    /// live tag word and continues at the picked entry's chain. The
    /// caller guards the one-word boundary first, so every member's
    /// receiver is the one Tag word the entering site staged.
    fn member_chain_for(
        &mut self,
        method: MethodId,
        table: &[InstanceId],
        members: &[TypeId],
        what: &'static str,
        span: Span,
    ) -> Result<u32, LowerError> {
        if table.len() != members.len() {
            return Err(LowerError::unsupported(
                span,
                what,
                "the member-keyed bound answer names a different member count than the \
                 substituted target; report the construct",
            ));
        }
        let mut keyed = Vec::with_capacity(members.len());
        for (instance, member) in table.iter().zip(members.iter()) {
            let chain = self.chain_for(method, *instance, Some(&[*member]), None, what, span)?;
            let tag = self.shapes.tag_id(*member)?;
            keyed.push((tag, chain));
        }
        let index = u32::try_from(self.plan.chains.len()).expect("chain table fits u32");
        self.plan.chains.push(ds_mod::EvidenceChain {
            func: 0,
            dep: None,
            next: Vec::new(),
            keyed,
        });
        Ok(index)
    }

    /// The sentinel callee of one member-keyed covered dispatch at a
    /// static site: the checker's per-member table baked into a keyed
    /// chain object, with the chain index stored in a caller word the
    /// VM dispatch reads. The receiver the dispatch keys on is the
    /// call's first staged argument, so the site itself stages no
    /// evidence word past the chain's riders. A union spanning past the
    /// one Tag word takes the keyed serving tier — per member, the
    /// serving copy whose receiver claims the staged span whole (the
    /// discovery planned them; the row names the copy and the relayed
    /// reads ride the member_fields offsets) — while the one-Tag-word
    /// tier keeps the landed route verbatim.
    pub(in crate::func) fn covered_dispatch_target(
        &mut self,
        call: &TraitCall,
        span: Span,
    ) -> Result<Callee, LowerError> {
        let members = self.members(call.recv).to_vec();
        let Some(table) = call.member_table.as_deref() else {
            return Err(LowerError::internal(
                "the covered dispatch carries no member table; the record and the resolver \
                 disagree",
            ));
        };
        let union_words = self.shapes.words(call.recv)?;
        let index = if union_words.len() > 1 {
            let mut keyed = Vec::with_capacity(members.len());
            for (instance, atom) in table.iter().zip(members.iter()) {
                let tag = self.shapes.tag_id(*atom)?;
                let chain = self.keyed_member_chain(call, *instance, *atom, span)?;
                keyed.push((tag, chain));
            }
            let index = u32::try_from(self.plan.chains.len()).expect("chain table fits u32");
            self.plan.chains.push(ds_mod::EvidenceChain {
                func: 0,
                dep: None,
                next: Vec::new(),
                keyed,
            });
            index
        } else {
            // the one-Tag-word floor stays the honest face for anything
            // the keyed serving tier does not answer
            self.guard_one_word_instantiation(&members, "a member-keyed union dispatch", span)?;
            self.member_chain_for(
                call.method,
                table,
                &members,
                "a member-keyed union dispatch",
                span,
            )?
        };
        let word = self.temp_word(SlotType::I64)?;
        let kidx = self.pool(Constant::I64(i64::from(index)));
        self.emit(Op::Kimm {
            dst: Slot::body(word),
            kidx,
        });
        Ok(Callee::Evidence(word))
    }

    /// One covered member's keyed serving chain at a wide union seat:
    /// the serving copy the discovery planned (its receiver claiming
    /// the staged span whole), the copy's own evidence demands resolved
    /// as the tail chains — the same per-row walk the ONE-body route
    /// runs, the relayed receiver the only difference. The tail links
    /// keep the one-word boundary verbatim: a demand's own serving body
    /// receives the demand's one Raw word, the ONE-body belt's own
    /// envelope.
    fn keyed_member_chain(
        &mut self,
        call: &TraitCall,
        instance: InstanceId,
        atom: TypeId,
        span: Span,
    ) -> Result<u32, LowerError> {
        let what = "a member-keyed union dispatch";
        let layout = self.keyed_layout_of(call.recv, atom)?;
        let Some(func) = self.plan.member_keyed_target(instance, atom, &layout) else {
            return Err(LowerError::unsupported(
                span,
                what,
                "the covered member's serving body crosses no keyed serving copy here (a linked \
                 member body, a trait's declared default, or a member whose own generics the \
                 covering head does not bind); the container face waits on that seam",
            ));
        };
        let key = (call.method, instance, atom, Rc::clone(&layout));
        if let Some(&index) = self.plan.keyed_chain_memo.get(&key) {
            return Ok(index);
        }
        self.plan.mark_exercised(instance.index());
        // reserve the entry before the recursion so a cyclic demand
        // graph closes over it
        let index = u32::try_from(self.plan.chains.len()).expect("chain table fits u32");
        self.plan.chains.push(ds_mod::EvidenceChain {
            func,
            dep: None,
            next: Vec::new(),
            keyed: Vec::new(),
        });
        self.plan.keyed_chain_memo.insert(key, index);
        let pairs = self.plan.functions()[func as usize].evidence.clone();
        let mut next = Vec::with_capacity(pairs.len());
        for pair in pairs.iter() {
            let pair_trait = self.pair_trait_id(pair, what, span)?;
            let Some((next_members, Some(next_instance))) = ds_check::instance_solve::evidence_step(
                self.universe(),
                &self.analyzed.decls.instances,
                instance,
                &[atom],
                Some(pair.var.as_str()),
                pair_trait,
            ) else {
                return Err(LowerError::unsupported(
                    span,
                    what,
                    "the covered member's transitive bound has no unique serving instance at this \
                     site; runtime evidence resolves one body per bound",
                ));
            };
            // the same boundary one level down: the next link's serving
            // body receives this substitution as its receiver
            self.guard_one_word_instantiation(&next_members, what, span)?;
            next.push(self.chain_for(
                pair.method,
                next_instance,
                Some(&next_members),
                None,
                what,
                span,
            )?);
        }
        self.plan.chains[index as usize].next = next;
        Ok(index)
    }

    /// The relay layout one covered member's copy keys by, from this
    /// site's own shapes: the substituted union's span words and the
    /// member's claimed field offsets — the key the discovery planned
    /// the copy under.
    fn keyed_layout_of(&mut self, union: Ty, atom: TypeId) -> Result<Rc<KeyedLayout>, LowerError> {
        let shape = self.shapes.shape(union)?;
        let Shape::Union(u) = &*shape else {
            return Err(mismatch("a keyed union's layout"));
        };
        let member = u
            .member(atom)
            .ok_or_else(|| mismatch("a keyed union member's layout"))?;
        Ok(Rc::new(KeyedLayout {
            words: u.words.clone(),
            fields: member
                .fields
                .iter()
                .map(|field| (field.word, field.slots.clone()))
                .collect(),
        }))
    }

    /// A member-keyed cover's staged parameter types: the checker's
    /// per-row record, whose rows must agree on every parameter's word
    /// layout — one static argument set feeds whichever row serves the
    /// value at runtime, so no single staged span covers two rows that
    /// disagree. The representative row's types drive the site's union
    /// re-span.
    pub(in crate::func) fn covered_member_params(
        &mut self,
        span: Span,
        recv: Ty,
    ) -> Result<Option<Vec<Ty>>, LowerError> {
        let Some(rows) = self.member_call_param_rows(span)? else {
            return Ok(None);
        };
        let Some((representative, further)) = rows.split_first() else {
            return Ok(None);
        };
        for row in further {
            // the receiver stages the covered union's whole span for
            // every row alike, so the agreement contract runs over the
            // true arguments alone
            for (agreed, staged) in representative.iter().zip(row.iter()).skip(1) {
                if self.shapes.words(*agreed)? == self.shapes.words(*staged)? {
                    continue;
                }
                return Err(LowerError::unsupported(
                    span,
                    "a member-keyed dispatch's argument",
                    "one static argument feeds whichever covering row serves the value at \
                     runtime, so every row stages the parameter into the same words; the rows \
                     disagree, and no single staged span satisfies both",
                ));
            }
        }
        let mut staged = representative.clone();
        if staged.is_empty() {
            return Ok(None);
        }
        staged[0] = recv;
        Ok(Some(staged))
    }

    /// The staged evidence words a call into a generic impl member's
    /// body stages for one of the body's demands: a demand on the
    /// member's own clause parameter reads the call's generic-bound row
    /// — the per-bound row a free generic body's entering site stages,
    /// one answered bound per clause parameter — and every other demand
    /// (the impl head's variables, a trait reference's arguments) reads
    /// the dispatch's own per-bound record.
    pub(in crate::func) fn member_evidence_words(
        &mut self,
        pair: &RuntimePair,
        dispatch_bounds: &InherentCallBounds,
        site: EvidenceSite,
        call: Span,
        what: &'static str,
        span: Span,
    ) -> Result<Vec<EvidenceSrc>, LowerError> {
        let trait_id = self.pair_trait_id(pair, what, span)?;
        let clause = self.written_generic_call_bounds(call);
        let from_clause = clause.as_ref().is_some_and(|record| {
            record.iter().any(|(var, bound, ..)| {
                crate::shape::var_param_name(self.universe(), *var).as_deref()
                    == Some(pair.var.as_str())
                    && *bound == trait_id
            })
        });
        match clause {
            Some(record) if from_clause => self.free_evidence_words(pair, &record, what, span),
            _ => self.evidence_words(pair, dispatch_bounds, site, what, span),
        }
    }

    /// The staged evidence words a call into a free generic fn's body
    /// stages for one of the body's demands: the checker's
    /// per-call record answers the pair's bound under this site's own
    /// substitution — a concrete answer stages the serving chain
    /// object, and a `None` answer (the substitution is the calling
    /// frame's own variable) reads the frame's evidence area for the
    /// pair, keyed by the written variable the record names (an
    /// instantiation stages the same slot the entering site staged into
    /// the frame's trailing evidence parameters, so the written form —
    /// never the lensed one — keys it).
    pub(in crate::func) fn free_evidence_words(
        &mut self,
        pair: &RuntimePair,
        record: &GenericCallBounds,
        what: &'static str,
        span: Span,
    ) -> Result<Vec<EvidenceSrc>, LowerError> {
        let trait_id = self.pair_trait_id(pair, what, span)?;
        let universe = self.universe();
        let Some((_, _, served, solved)) = record.iter().find(|(var, bound, ..)| {
            crate::shape::var_param_name(universe, *var).as_deref() == Some(pair.var.as_str())
                && *bound == trait_id
        }) else {
            return Err(LowerError::unsupported(
                span,
                what,
                "the call site recorded no bound answer for the parameter; report the construct",
            ));
        };
        match served {
            // the runtime form: this site's substitution is its own
            // frame's, and the demand keys by the WRITTEN variable the
            // record names — never the lens-substituted type, which
            // would erase the variable an instantiated body still keys
            // by
            ds_check::instance_solve::BoundAnswer::Frame => {
                self.slot_evidence(*solved, pair, what, span)
            },
            // the chain start is the solved type itself under this frame's
            // substitution (a concrete site's solved type names nothing to
            // substitute): the demand's variable takes it at this site, and
            // the first tail chain serves the body the serving instance's
            // own head re-substitutes it into
            ds_check::instance_solve::BoundAnswer::One(instance) => {
                let solved = self
                    .shapes
                    .subst(*solved)
                    .map_err(|err| err.respanned(span))?;
                let start = self.members(solved).to_vec();
                Ok(vec![EvidenceSrc::Const(self.chain_for(
                    pair.method,
                    *instance,
                    Some(&start),
                    Some(solved),
                    what,
                    span,
                )?)])
            },
            ds_check::instance_solve::BoundAnswer::Members(table) => {
                let solved = self
                    .shapes
                    .subst(*solved)
                    .map_err(|err| err.respanned(span))?;
                let members = self.members(solved).to_vec();
                // the belt floor first, exactly like the instance form's
                // staging: the keyed word covers the one-Tag-word tier
                // alone
                self.guard_one_word_instantiation(&members, what, span)?;
                let index = self.member_chain_for(pair.method, table, &members, what, span)?;
                Ok(vec![EvidenceSrc::Const(index)])
            },
        }
    }

    /// The one-hop chain-start substitution: the instance's declared
    /// bound on the pair's variable, solved for the receiver this site
    /// hands the body.
    pub(in crate::func) fn chain_start(
        universe: &ds_check::Universe,
        env: &ds_check::instance::InstanceEnv,
        instance: InstanceId,
        recv: Ty,
        var: &str,
        trait_id: TraitId,
    ) -> Option<Vec<TypeId>> {
        ds_check::instance_solve::evidence_step(
            universe,
            env,
            instance,
            universe.members(recv),
            Some(var),
            trait_id,
        )
        .map(|(target, _)| target)
    }

    /// Emits one dispatch site's evidence words into the overlay span at
    /// the recorded staged index: a constant word per Kimm store, a frame
    /// word per Mov — neither counted, neither a binder.
    pub(in crate::func) fn stage_member_evidence(&mut self, words: &[EvidenceSrc], at: usize) {
        for (offset, word) in words.iter().enumerate() {
            let dst = Slot::overlay(u8::try_from(at + offset).expect("overlay word fits u8"));
            match word {
                EvidenceSrc::Const(index) => {
                    let kidx = self.pool(Constant::I64(i64::from(*index)));
                    self.emit(Op::Kimm { dst, kidx });
                },
                EvidenceSrc::Slot(slot) => {
                    self.emit(Op::Mov {
                        dst,
                        src: Slot::body(*slot),
                    });
                },
                EvidenceSrc::Dead => {
                    let kidx = self.pool(Constant::I64(DEAD_CHAIN));
                    self.emit(Op::Kimm { dst, kidx });
                },
            }
        }
    }

    pub(in crate::func) fn resolve_callee(
        &self,
        def: DefId,
        span: Span,
        call_span: Span,
    ) -> Result<Callee, LowerError> {
        // A declared free generic fn answers its entering site first: an
        // instance over the site's solved argument types (the same key
        // the plan's discovery planned by), the ONE Raw-word body where
        // the site's vector still names a variable (a call from inside a
        // body that itself lowers over its variables). Neither found is
        // the walk and the discovery disagreeing on the site — refused
        // here, because a walk-time plan would break the served splice.
        if self.plan.generic_fn(def).is_some() {
            let solved = self.generic_call(call_span)?.unwrap_or_default();
            let concrete = !solved.is_empty()
                && solved
                    .iter()
                    .all(|ty| !crate::types::has_variables(self.universe(), *ty));
            let target = if concrete {
                self.plan.instance_target(def, &solved)
            } else {
                self.plan.index_of(def)
            };
            return match target {
                Some(index) => Ok(Callee::Local(index)),
                None => Err(LowerError::internal(
                    "the plan's discovery planned no body for this call into a free generic fn; \
                     the walk and the discovery disagree",
                )),
            };
        }
        if let Some(index) = self.plan.index_of(def) {
            return Ok(Callee::Local(index));
        }
        // an import-bound def is a linked package's function: the
        // check comes ahead of the native fallback so a linked function
        // never silently answers as a same-named native
        if let Some(link) = self.analyzed.decls.foreign_links.get(&def) {
            return Ok(Callee::Foreign {
                def: Some(def),
                position: link.position,
                func: link.func,
            });
        }
        // a bound extern's declaration names an artifact: the call
        // resolves through the graph's fold — the artifact's exported
        // symbols in enumeration order, the same table the run installs
        // as the artifact's native module — ahead of the compiler-wired
        // native fallback, so a same-named builtin never shadows a
        // declared bind
        if let Some(bind) = self
            .analyzed
            .decls
            .fns
            .get(&def)
            .and_then(|sig| sig.bind.clone())
        {
            return self.bound_callee(def, &bind, span);
        }
        let name = self.analyzed.package.def(def).name.clone();
        if let Some(native) = crate::native::lookup(&name) {
            return Ok(Callee::Builtin(native));
        }
        if let Some(sig) = self.analyzed.decls.fns.get(&def)
            && !sig.generics.is_empty()
        {
            if let Some(generic) = crate::native::lookup_generic(&name) {
                // a fixed-staged descriptor stages exactly one word per
                // declared parameter, so a signature carrying fewer
                // parameters than the contract stages names a seam the
                // free-generic path cannot lower: the ord-routed sort's
                // spelling carries no comparator, its callable staged
                // from the solved ord instance at the ambient's own call
                // sites alone
                if generic.staging == Staging::Fixed && generic.params.len() != sig.params.len() {
                    return Err(LowerError::unsupported(
                        span,
                        "a generic callee",
                        "the builtin's fixed staging covers more words than the spelling's \
                         parameters carry; the comparator-routed sort lowers at the ambient's own \
                         call sites alone, and a module-local declaration of the name has no \
                         lowering",
                    ));
                }
                return Ok(Callee::Generic(generic));
            }
            return Err(LowerError::unsupported(
                span,
                "a generic callee",
                "the generic body did not plan (an extern, `var`-bound, or bodiless generic fn \
                 lowers nothing), so no dispatch reaches it",
            ));
        }
        // the comptime slice carries only comptime functions: a call
        // into the package's runtime half refuses here, naming the seam —
        // a linked package's body included, the slice planning nothing
        // outside its own module
        if matches!(self.comptime, ComptimeRun::Slice(_)) {
            return Err(LowerError::unsupported(
                span,
                "a call from a comptime function",
                "a comptime function may call the pure builtins and other comptime functions this \
                 round; a runtime helper is the slice seam",
            ));
        }
        Err(LowerError::unsupported(
            span,
            "a callee",
            "extern non-builtin and method callees are outside the contract",
        ))
    }

    /// Resolves one bound extern's declaration: the bind target
    /// names an artifact the graph resolved, the extern's name a symbol
    /// its installed library exports — the FuncRef addressing the
    /// artifact's native module at the symbol's enumeration index. The
    /// signature must be the marshaling slice's own shape (the scalar
    /// words, a `string`/`bytes` parameter's call-scoped pair, an opaque
    /// handle's one key word, a nominal struct whose fields are all GP
    /// words within the two-eightbyte envelope (its one-word shape the
    /// scalar encoding, its two-word shape the wide return byte), the
    /// same pair a `string`/`bytes` return answers, the one word an
    /// opaque handle return answers, and the absent word a unit return
    /// rides, any
    /// C-word arity — within the fast-path envelope the enumerated
    /// transmute serves the call, past it libffi's CIF path does, a pair
    /// counting two words); anything richer refuses here naming the seam,
    /// before any run starts.
    pub(in crate::func) fn bound_callee(
        &self,
        def: DefId,
        bind: &str,
        span: Span,
    ) -> Result<Callee, LowerError> {
        let sig = self
            .analyzed
            .decls
            .fns
            .get(&def)
            .expect("a bound callee reads the signature that named its target");
        let name = self.analyzed.package.def(def).name.clone();
        let refuse = |reason: String| LowerError::ForeignBind {
            span,
            name: name.clone(),
            reason,
        };
        let Some(symbols) = self.analyzed.artifacts.get(bind) else {
            return Err(refuse(format!(
                "the resolved graph declares no [artifacts] entry `{bind}`; declare the library \
                 in ds.pkg, or run the source as a package — externs bind only package-pinned \
                 libraries"
            )));
        };
        let Some(index) = symbols.iter().position(|symbol| *symbol == name) else {
            return Err(refuse(format!(
                "artifact `{bind}` exports no `{name}`; `ds bind` reports the exported spellings"
            )));
        };
        if !sig.generics.is_empty() {
            // permanent: per-shape C symbols would need a mangling
            // convention — the entanglement the charter rejects — so the
            // honest spelling is one monomorphic extern per shape
            return Err(refuse(
                "a C symbol has no generic body, permanently: per-shape symbols would need a \
                 mangling convention, and none exists to spell; declare one extern per shape"
                    .to_owned(),
            ));
        }
        for param in &sig.params {
            let Some(ty) = &param.ty else {
                return Err(refuse(
                    "an inferred parameter has no written marshaling word; write the int, bool, \
                     float, string, or bytes annotation"
                        .to_owned(),
                ));
            };
            // the handle parameter's mode splits the claim: a borrow keeps
            // the passing binding's claim — the C side reads the opaque key
            // and closes nothing — while a `move` hands the resource over,
            // the staged claim spending at the call (the consuming-argument
            // staging) and the foreign side owning the one close
            if self.marshal_word(ty).is_none() {
                return Err(refuse(
                    "the C-ABI marshaling slice rules int, bool, float, string, and bytes \
                     parameters beside an opaque handle (a ~Copyable struct with one int field \
                     and its deinit) and beside a nominal struct whose fields are all GP words \
                     within the two-eightbyte envelope; a union parameter refuses permanently — \
                     the C ABI spells no cross-language tag convention, so a bodied fn wrapping \
                     the plain extern owns the tag — and an aggregate past the two-eightbyte \
                     envelope is the memory-class tier's own"
                        .to_owned(),
                ));
            }
        }
        // a unit return rides the absent word, a scalar return its own
        // word, a `string`/`bytes` return the pair the callee answers
        // (the interpreter copies it into its own heap, the callee keeping
        // its buffer), an opaque handle its one key word (the callee
        // hands the resource over, so the receiving binding's deinit owns
        // it), and a GP aggregate its field words within the envelope;
        // every other return names the seam
        if let Some(ret) = &sig.ret
            && self.bound_ret_word(ret).is_none()
        {
            return Err(refuse(
                "the C-ABI marshaling slice answers one scalar word, a string or bytes (pointer, \
                 length) pair, an opaque handle (a ~Copyable struct with one int field and its \
                 deinit), a nominal struct whose fields are all GP words within the two-eightbyte \
                 envelope, or none (a unit return rides the absent word); a union return refuses \
                 permanently — the C ABI spells no cross-language tag convention, so a bodied fn \
                 wrapping the plain extern owns the tag (the reserved-sentinel t? return is the \
                 only reopen path, demand-gated) — and an aggregate past the two-eightbyte \
                 envelope is the hidden-return-pointer tier's own"
                    .to_owned(),
            ));
        }
        Ok(Callee::Bound {
            def,
            index: u32::try_from(index).expect("the export enumeration fits u32"),
        })
    }
}
