//! The one call staging walk: the callee-class dispatch (`call_impl`),
//! the native member's argument order, and the staged span's moves
//! into the overlay.

use super::*;

impl FnLower<'_, '_, '_> {
    /// The argument order one native-routed member call stages: the
    /// receiver first, the written arguments behind it — an
    /// `element_first` member's native takes the receiver at its
    /// second parameter (cons: the element ahead of the list `Ref`,
    /// the free spelling's own order, its evidence word naming the
    /// element's instance).
    fn member_native_args<'x>(
        recv: &'x Expr,
        args: &'x [CallArg],
        member: NativeMember,
    ) -> Vec<&'x Expr> {
        if !member.element_first {
            return std::iter::once(recv)
                .chain(args.iter().map(|arg| &arg.value))
                .collect();
        }
        let mut staged: Vec<&Expr> = Vec::with_capacity(args.len() + 1);
        if let Some(first) = args.first() {
            staged.push(&first.value);
        }
        staged.push(recv);
        staged.extend(args.iter().skip(1).map(|arg| &arg.value));
        staged
    }

    pub(in crate::func) fn call_value(&mut self, e: &Expr, ty: Ty) -> Result<Place, LowerError> {
        self.call_impl(e, ty, false)
    }

    // One staging walk covers every callee class; extracting the tail or
    // native arms would re-thread the staged span and evidence state.
    #[allow(clippy::too_many_lines)]
    pub(in crate::func) fn call_impl(
        &mut self,
        e: &Expr,
        ty: Ty,
        tail: bool,
    ) -> Result<Place, LowerError> {
        let Expr::Call {
            callee,
            args,
            trailing,
            selection: _,
            span,
        } = e
        else {
            return Err(mismatch("a call"));
        };
        // the call's own span is the trait-dispatch table's key (the
        // checker records the solved instance there); the callee-shape
        // destructure below rebinds `span` to the callee path's own
        let call_span = *span;
        // A minted case constructor takes named arguments; named
        // arguments on functions are outside the lowered surface. A
        // payloaded tag constructs through the same call form.
        // the label span answers for the bare and the qualified
        // `type::label` spellings alike (the resolver records the def at
        // the tail segment)
        let case_ctor = match callee.as_ref() {
            Expr::Path { path, .. } => {
                let label = path.segments.last().map(|segment| segment.span);
                match label.and_then(|span| self.res().get(span)) {
                    Some(Res::Def(def)) => {
                        if let Some(case) = self.analyzed.decls.cases.get(def)
                            && !matches!(case.payload, EnumPayload::None)
                        {
                            Some(*def)
                        } else if self.analyzed.package.def(*def).kind == ds_check::DefKind::Tag
                            && self.analyzed.decls.structs.contains_key(def)
                        {
                            Some(*def)
                        } else {
                            None
                        }
                    },
                    _ => None,
                }
            },
            // A generic enum case's bracketed constructor
            // `slot::filled[int](x)`: the case path sits under the
            // application's bracket argument, so the label's def is the
            // call's construction door.
            Expr::Index { recv, .. } => match recv.as_ref() {
                Expr::Path { path, .. } => {
                    let label = path.segments.last().map(|segment| segment.span);
                    match label.and_then(|span| self.res().get(span)) {
                        Some(Res::Def(def)) if self.analyzed.decls.cases.contains_key(def) => {
                            Some(*def)
                        },
                        _ => None,
                    }
                },
                _ => None,
            },
            _ => None,
        };
        for arg in args {
            if arg.name.is_some() && case_ctor.is_none() {
                return Err(LowerError::unsupported(
                    arg.span,
                    "a named argument",
                    "named arguments are not in the M3 contract",
                ));
            }
        }
        // A value-space callee (`fs[0](x)`, a call result): its checked
        // type is the function, so the computed-callee path reads it
        // below; the type-application constructors keep their own route.
        let callee_fn_typed = self
            .val(callee.span())
            .is_ok_and(|val| fn_sig_of(self.universe(), val.ty).is_some());
        // A generic-application constructor `list[t]()`: the
        // bracketed callee head resolved in the type namespace.
        if let Expr::Index { recv, .. } = &**callee
            && !callee_fn_typed
        {
            // a generic enum case's bracketed constructor constructs
            // through the case door over the call's checked type
            if let Some(case_def) = case_ctor {
                return self.case_value_for(args, ty, case_def, *span);
            }
            return self.ctor_call(recv, args, *span);
        }
        // The map constructor `map[k, v]()`: the two-argument
        // application of the map struct.
        if let Expr::MapApply { .. } = &**callee
            && !callee_fn_typed
        {
            return self.map_ctor_call(args);
        }
        // A bodiless ambient collection member (`xs.get(i)`, `xs.push(x)`,
        // `xs.concat(ys)`, `m.get(k)`, `m.set(k, v)`) routes to its native
        // seam through the
        // free-callee path below: the receiver feeds the first argument,
        // exactly like the retired free spelling's own call. `push`/`set`
        // additionally re-answer the receiver after the native's unit word
        // (the member's answer is the collection itself).
        let native_member = self.native_member_def(call_span);
        // the callee and its argument expressions in call order: a plain
        // name call feeds the written arguments; a UFCS dot-call `x.f(a)`
        // resolves to the free function and stages the receiver as its
        // first argument — `f(x, a)`, zero runtime cost. A
        // trait-method site carries no def: the solved instance names
        // the impl body (the dispatch side channel below), and `None`
        // marks the trait path.
        let (def, callee_span, mut arg_exprs, trait_dispatch): (
            Option<DefId>,
            Span,
            Vec<&Expr>,
            Option<TraitDispatch>,
        ) = if let Expr::Field { recv, name, .. } = &**callee {
            // The field tier: the checker's record at the call span owns
            // the routing (the record, not the resolution tier) — the
            // call is the indirect call of the fn-typed field's word, the
            // written arguments alone. The receiver is no argument (a
            // field holds a plain callable, unlike a method member), and
            // the field read's word holds the heap closure's Ref, so
            // the computed-callee path binds it through the temporary
            // before the arguments stage.
            if self.analyzed.checked.field_calls.contains(&call_span)
                || self
                    .replay()
                    .is_some_and(|recs| recs.field_calls.contains(&call_span))
            {
                return self.computed_callee_call(callee, ty, args, trailing.as_deref(), tail);
            }
            // the selection clones out: the dispatch resolution below
            // needs &mut self, and the borrow of the resolution table
            // must end first
            match self.res().get(name.span).cloned() {
                Some(Res::Handler) => {
                    // the `.err`/`.ok` handlers: tag dispatch plus an
                    // inlined handler body
                    let [handler] = args.as_slice() else {
                        return Err(mismatch("a handler argument"));
                    };
                    match name.name.as_str() {
                        "err" => {
                            return self.err_value(recv, &handler.value, ty, call_span);
                        },
                        "ok" => {
                            return self.ok_value(recv, &handler.value, ty, call_span);
                        },
                        _ => {
                            return Err(LowerError::unsupported(
                                name.span,
                                "a handler",
                                "only `.err` and `.ok` are lowerable",
                            ))
                        },
                    }
                },
                Some(Res::Dot(DotRes::Free { func, fed_param })) => {
                    if fed_param != 0 {
                        return Err(LowerError::unsupported(
                            name.span,
                            "a dot-call past a capability parameter",
                            "only the first data parameter feeds the dot position",
                        ));
                    }
                    // The receiver fallback: a free fn
                    // that cannot take the receiver typed through the
                    // method tier, so the checker's dispatch record at
                    // the call span owns the lowering — the native
                    // member seam first, then the resolved method body.
                    let member_routed = native_member.is_some()
                        || self.has_inherent_record(call_span)
                        || self.has_trait_record(call_span);
                    if member_routed {
                        if let Some(member) = native_member {
                            (
                                Some(member.def),
                                name.span,
                                Self::member_native_args(recv, args, member),
                                None,
                            )
                        } else if self.sort_member_site(call_span) {
                            return self.sort_member_call(recv, ty, call_span, name.span);
                        } else {
                            let candidates: Vec<_> = self
                                .analyzed
                                .package
                                .method_candidates(&name.name)
                                .collect();
                            let dispatch = self.resolve_method_dispatch(
                                call_span,
                                name.span,
                                Some(recv),
                                &candidates,
                            )?;
                            (
                                None,
                                name.span,
                                std::iter::once(&**recv)
                                    .chain(args.iter().map(|arg| &arg.value))
                                    .collect(),
                                Some(dispatch),
                            )
                        }
                    } else {
                        (
                            Some(func),
                            name.span,
                            std::iter::once(&**recv)
                                .chain(args.iter().map(|arg| &arg.value))
                                .collect(),
                            None,
                        )
                    }
                },
                Some(Res::Dot(DotRes::Methods { candidates })) => {
                    if let Some(member) = native_member {
                        (
                            Some(member.def),
                            name.span,
                            Self::member_native_args(recv, args, member),
                            None,
                        )
                    } else if self.sort_member_site(call_span) {
                        return self.sort_member_call(recv, ty, call_span, name.span);
                    } else {
                        let dispatch = self.resolve_method_dispatch(
                            call_span,
                            name.span,
                            Some(recv),
                            &candidates,
                        )?;
                        (
                            None,
                            name.span,
                            std::iter::once(&**recv)
                                .chain(args.iter().map(|arg| &arg.value))
                                .collect(),
                            Some(dispatch),
                        )
                    }
                },
                // The type-keyed member call: no receiver word stages, so
                // the written arguments alone feed the body; the dispatch
                // resolves through the checker's inherent record like any
                // solved inherent site (a plain local callee — no instance
                // word, no evidence words, no dispatch uop).
                Some(Res::Dot(DotRes::Static { candidates })) => {
                    let dispatch =
                        self.resolve_method_dispatch(call_span, name.span, None, &candidates)?;
                    (
                        None,
                        name.span,
                        args.iter().map(|arg| &arg.value).collect(),
                        Some(dispatch),
                    )
                },
                // A module alias's qualified call: the receiver is
                // the alias itself — no word stages — and the dot's
                // recorded def is the linked package's function, a plain
                // def call through the import's link facts.
                Some(Res::Dot(DotRes::Module { func })) => (
                    Some(func),
                    name.span,
                    args.iter().map(|arg| &arg.value).collect(),
                    None,
                ),
                // An implicit dispatch site (an interpolation hole's
                // `show`): no surface name sits behind the dot, so
                // the resolutions carry nothing here — the checker's
                // span-keyed dispatch records ARE the site's resolution
                // (an assumption-answered hole records only the hole
                // table, its dispatch resolving through the frame's
                // runtime evidence below), and the method-name
                // candidates come from the registry by the synthetic
                // name.
                _ if self.has_trait_record(call_span)
                    || self.has_inherent_record(call_span)
                    || self.hole_show_method(call_span).is_some() =>
                {
                    let candidates: Vec<_> = self
                        .analyzed
                        .package
                        .method_candidates(&name.name)
                        .collect();
                    let dispatch = self.resolve_method_dispatch(
                        call_span,
                        name.span,
                        Some(recv),
                        &candidates,
                    )?;
                    (
                        None,
                        name.span,
                        std::iter::once(&**recv)
                            .chain(args.iter().map(|arg| &arg.value))
                            .collect(),
                        Some(dispatch),
                    )
                },
                _ => {
                    return Err(LowerError::unsupported(
                        name.span,
                        "a method call",
                        "the dot name resolves to neither a free function nor a handler",
                    ))
                },
            }
        } else {
            let Expr::Path { path, span, .. } = &**callee else {
                // A computed callee (`fs[0](x)`, a call result, the
                // field tier): the callee word binds through a temporary
                // before the arguments stage.
                return self.computed_callee_call(callee, ty, args, trailing.as_deref(), tail);
            };
            // `Trait::f(x)` qualification: the checker records the
            // solved instance at the call's own span like the dot form,
            // and the receiver is the first written argument
            let qualified = match path.segments.as_slice() {
                [.., last] if matches!(self.res().get(last.span), Some(Res::TraitMethod(_))) => {
                    Some(last.span)
                },
                _ => None,
            };
            if let Some(what) = qualified {
                let recv = args.first().map(|arg| &arg.value);
                let dispatch = self.resolve_method_dispatch(call_span, what, recv, &[])?;
                (
                    None,
                    what,
                    args.iter().map(|arg| &arg.value).collect(),
                    Some(dispatch),
                )
            } else if path.segments.len() == 2
                && let [.., last] = path.segments.as_slice()
                && let Some(Res::Def(def)) = self.res().get(last.span)
                && matches!(
                    self.analyzed.package.def(*def).kind,
                    ds_check::DefKind::Tag | ds_check::DefKind::Case
                )
            {
                // The qualified `type::label` call form: a payloaded
                // label constructs through the same case-value door as
                // the bare spelling, over the call's own checked type
                // (a unit label's call never leaves the checker).
                return self.case_value_for(args, ty, *def, call_span);
            } else if let Some(Res::Def(def)) = self.res().get(*span) {
                (
                    Some(*def),
                    *span,
                    args.iter().map(|arg| &arg.value).collect(),
                    None,
                )
            } else if let Some(Res::Local { bind }) = self.res().get(*span) {
                // a clean check makes this a fn-typed binding: the
                // call dispatches through its Fn word
                let mut arg_exprs: Vec<&Expr> = args.iter().map(|arg| &arg.value).collect();
                if let Some(block) = trailing {
                    arg_exprs.push(&**block);
                }
                return self.calls_value(ty, *bind, *span, &arg_exprs, tail);
            } else {
                return Err(LowerError::unsupported(
                    *span,
                    "a callee name",
                    "it does not resolve to a package function",
                ));
            }
        };
        // The block-argument sugar: the checker fed the parser's
        // zero-parameter trailing block at the next open positional slot,
        // and with named arguments refused above that slot is exactly the
        // written arguments' end, so the block stages below like a
        // written trailing lambda argument — pure sugar, no calling-
        // convention surface of its own.
        if let Some(block) = trailing {
            arg_exprs.push(&**block);
        }
        if case_ctor.is_some()
            && case_ctor == def
            && let Some(def) = def
        {
            return self.case_value_for(args, ty, def, call_span);
        }
        // A comptime call's answer embeds at the call site: the
        // evaluator ran the callee on the fenced VM and recorded the
        // result on this call's span, so lowering emits it exactly like
        // a written literal and the call never reaches the runtime
        // module. A comptime callee with no recorded answer is the
        // evaluator's contract broken, not a shape the round owes a
        // lowering for — the site refuses naming the seam.
        if let ComptimeRun::Runtime(values) = &self.comptime {
            if let Some(constant) = values.get(call_span) {
                return self.embedded_value(constant, ty, call_span);
            }
            let is_comptime = def.is_some_and(|def| self.comptime_def(def));
            if is_comptime {
                return Err(LowerError::unsupported(
                    call_span,
                    "a comptime call",
                    "the evaluator recorded no answer for this site; run the comptime evaluator \
                     before lowering",
                ));
            }
        }
        // The extraction family inlines at the call site over the
        // checked receiver's own union shape — no callee, no control
        // transfer, word kinds from the call site like every covered
        // generic-safe native.
        if let Some(def) = def {
            if let Some(kind) = self.extraction_def(def) {
                return self.extraction_value(kind, &arg_exprs, ty, callee_span, call_span);
            }
            if let Some(place) = self.ambient_str_place(def, &arg_exprs, call_span)? {
                return Ok(place);
            }
            if self.ambient_extern(def, AmbientExtern::Cancel) {
                return self.cancel_call(&arg_exprs, callee_span);
            }
            if self.ambient_extern(def, AmbientExtern::Die)
                || self.ambient_extern(def, AmbientExtern::Panic)
            {
                return self.trap_call(&arg_exprs, ty, callee_span);
            }
            if self.ambient_extern(def, AmbientExtern::Exit) {
                return self.exit_call(&arg_exprs, ty, callee_span);
            }
            if self.ambient_extern(def, AmbientExtern::Sort) {
                return self.sort_call(&arg_exprs, ty, call_span, callee_span);
            }
            if self.ambient_extern(def, AmbientExtern::Max) {
                return self.ord_pick_call(
                    OrdPick::Max,
                    &arg_exprs,
                    ty,
                    call_span,
                    callee_span,
                    matches!(callee.as_ref(), Expr::Field { .. }),
                );
            }
            if self.ambient_extern(def, AmbientExtern::Min) {
                return self.ord_pick_call(
                    OrdPick::Min,
                    &arg_exprs,
                    ty,
                    call_span,
                    callee_span,
                    matches!(callee.as_ref(), Expr::Field { .. }),
                );
            }
        }
        // a trait-method dispatch names its impl body directly: the call
        // stages and transfers like a local callee, with the solved
        // instance riding as the evidence word after the arguments. An
        // inherent dispatch is a plain local callee — the receiver's own
        // type picked the body, so no instance word exists; a generic
        // body's evidence words stage below like ordinary parameters
        let target = match &trait_dispatch {
            Some(TraitDispatch::Static { index, .. } | TraitDispatch::Inherent { index, .. }) => {
                Callee::Local(*index)
            },
            Some(
                TraitDispatch::Foreign { position, func, .. }
                | TraitDispatch::InherentForeign { position, func, .. },
            ) => Callee::Foreign {
                def: None,
                position: *position,
                func: *func,
            },
            Some(TraitDispatch::Runtime { slot, .. }) => Callee::Evidence(*slot),
            Some(TraitDispatch::Covered { call }) => {
                self.covered_dispatch_target(call, callee_span)?
            },
            None => self.resolve_callee(
                def.expect("a named callee resolves to a def"),
                callee_span,
                call_span,
            )?,
        };
        // a member call stages its omitted literal defaults at the call
        // site like the free-fn spelling: a trait dispatch stages
        // the trait's declared defaults (the declaration is the single
        // authority — call sites check those literals), while an
        // inherent dispatch stages the impl body's own
        let member_defaults: Vec<Expr>;
        let arg_exprs = match (def, &trait_dispatch) {
            (Some(def), _) => self.defaulted_args(def, target, arg_exprs),
            (
                _,
                Some(
                    TraitDispatch::Static { call, .. }
                    | TraitDispatch::Foreign { call, .. }
                    | TraitDispatch::Covered { call },
                ),
            ) => {
                member_defaults = self.trait_default_exprs(call.method, arg_exprs.len());
                let mut staged = arg_exprs;
                staged.extend(member_defaults.iter());
                staged
            },
            (_, Some(TraitDispatch::Runtime { method, .. })) => {
                member_defaults = self.trait_default_exprs(*method, arg_exprs.len());
                let mut staged = arg_exprs;
                staged.extend(member_defaults.iter());
                staged
            },
            (None, Some(TraitDispatch::Inherent { index, .. })) => {
                member_defaults =
                    self.member_default_exprs(*index, arg_exprs.len(), callee_span)?;
                let mut staged = arg_exprs;
                staged.extend(member_defaults.iter());
                staged
            },
            _ => arg_exprs,
        };
        // A direct `list_push` stages its (list, value) pair with the
        // value's whole word span — the same element guard the literal
        // path applies (a struct element stages its flattened words at
        // the stride the first push fixes). `cons` mirrors it with the
        // element's whole span in the receiver position (the stride-aware
        // prepend's head). `map_set` stages its value the same way (the
        // map value channel's whole span at the value stride the first
        // store fixes) while its key stays one word — the probe
        // vocabulary hashes whole words. `chan_send` stages its payload
        // the same way (the channel's element stride at the hand-off:
        // the receiver's `chan[t]` names `t`, the payload's whole span
        // crossing at the stride the first deposit fixes, the recv's
        // answer the tag-less total of the same words). `reduce`'s init
        // needs no element
        // guard: the checker proves it the fold's own type, so any
        // element that could inhabit the list already passed this guard,
        // and the fold's interior span carries the init's whole width.
        let element_slot = match target {
            Callee::Builtin(native) if native.name == "list_push" => {
                Some((1usize, "a list_push element"))
            },
            Callee::Builtin(native) if native.name == "list_contains" => {
                Some((1usize, "a list_contains element"))
            },
            Callee::Builtin(native) if native.name == "list_set" => {
                Some((2usize, "a list_set element"))
            },
            Callee::Builtin(native) if native.name == "list_insert" => {
                Some((2usize, "a list_insert element"))
            },
            Callee::Builtin(native) if native.name == "map_set" => {
                Some((2usize, "a map_set value"))
            },
            Callee::Builtin(native) if native.name == "chan_send" => {
                Some((1usize, "a chan_send payload"))
            },
            Callee::Builtin(native) if native.name == "chan_send_deadline" => {
                Some((2usize, "a chan_send_deadline payload"))
            },
            Callee::Builtin(native) if native.name == "arena_insert" => {
                Some((1usize, "an arena_insert element"))
            },
            Callee::Builtin(native) if native.name == "box_set" => {
                Some((1usize, "a box_set value"))
            },
            Callee::Generic(generic) if generic.name == "list_cons" => {
                Some((0usize, "a cons element"))
            },
            _ => None,
        };
        // whether the call is a `map_set` whose key argument (position 1)
        // must stage exactly one word
        let map_set_key = matches!(target, Callee::Builtin(native) if native.name == "map_set");
        // a map's key argument at a probe is a pure borrow: the removal
        // and the two reads look the row up and never store the word, so a
        // probe whose claim a store already spent stages as a plain word (a
        // live claim on the probe word has no drop position at the call)
        let map_probe_key = match target {
            Callee::Builtin(native) => matches!(native.name, "map_remove" | "map_contains"),
            Callee::Generic(generic) => generic.name == "map_get",
            _ => false,
        };
        // stage: evaluate every argument to a place, then move its words
        // into the overlay area (argument evaluation may itself call)
        let mut staged: Vec<SlotType> = Vec::new();
        // which staged words carry a count at runtime: Ref words, plus
        // the one Raw word of a type-variable value (the VM's RC ops
        // check the kind, so a scalar instantiation is a no-op)
        let mut counted: Vec<bool> = Vec::new();
        let mut moves: Vec<(usize, u8)> = Vec::new();
        // the written argument each staged word belongs to: a consuming
        // (`move`) parameter's words stage as a hand-off
        let mut word_arg: Vec<usize> = Vec::new();
        // staged indices whose Ref word lands in a callable-defaulted `Fn`
        // parameter (the closure-capable callable surface): the callee
        // reads the word and never owns its count, so the staging is a
        // borrow window, never a dup or a forward
        let mut defaulted: Vec<usize> = Vec::new();
        let default_dispatch = matches!(
            &trait_dispatch,
            Some(TraitDispatch::Foreign {
                default_body: true,
                ..
            })
        );
        let expected_words = self.expected_param_words(target, default_dispatch);
        // an interior-span generic stages one dynamic span between its
        // leading and trailing named words, so a staged closure word's
        // position is dynamic and the callable-defaulted slot is the
        // trailing named word alone
        let interior_span = matches!(target, Callee::Generic(g) if g.staging == Staging::Interior);
        // a linked member dispatch's solved parameter types, from the
        // checker's per-site record: the registered member signature
        // rides the decls table keyed by its method id, never a def
        // whose fn type the free-fn seam reads, so the staging below
        // reads the call's own solved record instead
        let member_params: Option<Vec<Ty>> = match target {
            Callee::Foreign { def: None, .. } => self.member_call_params(call_span)?,
            _ => None,
        };
        let member_params = member_params.as_deref();
        // a local callee's per-parameter checked types, when its
        // signature is static: a union-typed parameter re-spans a bare
        // member or a strict sub-union argument into its whole region
        // here (the widening family)
        let param_types = match target {
            Callee::Local(index) => self.callee_param_types(index)?,
            Callee::Foreign { def: Some(def), .. } => self
                .def_type(def)?
                .and_then(|fn_ty| fn_sig_of(self.universe(), fn_ty))
                .map(|(params, _)| params.to_vec()),
            Callee::Foreign { def: None, .. } => member_params.map(<[Ty]>::to_vec),
            // a member-keyed cover stages one argument set for whichever
            // row serves the value at runtime: the representative row's
            // types drive the site's re-span with the receiver riding the
            // covered union's whole span, and a row that stages a
            // parameter into different words refuses here
            Callee::Evidence(_)
                if let Some(TraitDispatch::Covered { ref call }) = trait_dispatch =>
            {
                self.covered_member_params(call_span, call.recv)?
            },
            // a builtin call reads the checker's per-site solved
            // parameter types: a union parameter (the string-separator
            // pair) re-spans every argument into its whole region, so
            // the staged words match the native's positional span
            // whatever member the caller wrote
            // a native-routed member's site carries no free call's own
            // record: the member's solved parameter types stage the same
            // union re-span (the separator pair's dispatch constant
            // reads them)
            Callee::Builtin(_) => self
                .analyzed
                .checked
                .call_params
                .get(&call_span)
                .cloned()
                .or(self.member_call_params(call_span)?),
            _ => None,
        };
        // whether each written argument position feeds a consuming
        // (`move`) parameter: the staging then forwards the source's
        // count and any deinit claim — the checker's forced move makes
        // the death test true at exactly this use
        let consuming = self.consuming_args(target, trait_dispatch.as_ref(), arg_exprs.len());
        // the receiver's checked type mints a generic call's evidence
        // words (the builtin instance it addresses)
        let mut receiver_ty: Option<Ty> = None;
        // the receiver's written type — the runtime-evidence slot path's
        // key, which peels the entering frame's own variable however the
        // lens substituted the value's type
        let mut written_receiver_ty: Option<Ty> = None;
        // a `push`/`set` member call's receiver place: the native window
        // mutates it in place, and the member re-answers a duplicate of
        // its word after the call
        let window_answer = native_member.is_some_and(|member| member.window);
        let mut window_receiver: Option<TypedPlace> = None;
        // A checked-reference mint's answer aliases the arena object its
        // receiver names: the placement keeps that word live for the frame,
        // or a later deref reads an arena the last source use already freed.
        let alias_result = match self.members(ty) {
            [only] => self.shapes.atom_is_ref(*only),
            _ => false,
        };
        let mut alias_receiver: Option<u8> = None;
        // the call's borrow window opens before operand evaluation: a
        // later operand's own use can fire an earlier word's last-use
        // dec there, and the window pins every word this CALL reads
        // (native borrows never dup), deferring the dec to the flush
        // after the CALL
        self.rc.native_open();
        let mut consts: Vec<(usize, ScalarConst)> = Vec::new();
        // The element slot's deinit claim when the call is a channel
        // send, an owning container's store, or a collection store: the
        // claim spends at the call, its hook fact riding the minted stamp
        // (the element slot is unique per send or store). The claim's
        // anchor word offset inside the payload span rides beside the
        // hook: the stamp staging reads the guard's word and the hook's
        // argument window from it, the moves loop the anchor's staged
        // position.
        let mut hook_claim: Option<(Hook, u8)> = None;
        // whether the payload's claim is still this frame's: a claim
        // spends at its first staging, so a second store of one binding
        // finds none — its span stages as plain words and no fact arms a
        // second row (the first store's door already fires the hook)
        let mut hook_live = false;
        // the claim's whole span width (the flat stamp's window
        // predicate reads it beside the claim's own anchor)
        let mut hook_whole = 0u8;
        // the element-slot claim's anchor word's staged position: set
        // inside the staging loop, read by the moves loop (the map key's
        // claim rides the key side's own spend position, key_claim_at)
        let mut claim_base_at: Option<usize> = None;
        // the map store's key side stages its own fact: the claim, the
        // key's whole span (one machine word), and the key word's staged
        // position the moves loop spends the claim at
        let mut key_claim: Option<(Hook, u8)> = None;
        let mut key_claim_at: Option<usize> = None;
        // a borrowed deinit-carrying argument at a local- or
        // dispatch-callee tail: the call lowers in place (CALL or CALLG
        // plus post-call flush plus return), the frame-exit claim firing
        // after the callee has finished reading the borrow, so the flag
        // set here turns the transfer off below
        let mut borrowed_tail_arg = false;
        for (index, arg) in arg_exprs.iter().enumerate() {
            let param_ty = param_types
                .as_ref()
                .and_then(|types| types.get(index).copied());
            // an element-slot argument stages its channel's whole
            // element span, so the direct staging paths read the
            // channel's element type as the position's parameter type:
            // a union element suppresses them exactly a union
            // parameter's own staging does (a bare literal would
            // otherwise stage one word where the element stride needs
            // the member's whole region)
            let element_ty = match element_slot {
                Some((slot, _)) if slot == index => self.element_slot_ty(&target, receiver_ty),
                _ => None,
            };
            // A literal scalar argument stages its constant directly on
            // its overlay word. A tail transfer defers the staging past
            // the exit claims, so it keeps the evaluated temp. A word
            // whose callee-side formal declares Raw (a default body's
            // `Self` receiver) records the wildcard kind, mirroring the
            // moved-word path below — the ABI slide admits the pairing
            // whatever the literal's own static kind.
            if !tail
                && let Some((slot, constant)) = self.direct_literal(arg, element_ty.or(param_ty))?
            {
                if index == 0 {
                    receiver_ty = Some(self.val(arg.span())?.ty);
                    written_receiver_ty = Some(self.written_val(arg.span())?.ty);
                }
                let expected_raw = expected_words
                    .as_deref()
                    .is_some_and(|words| words.get(staged.len()) == Some(&SlotType::Raw));
                let at = staged.len();
                staged.push(if expected_raw { SlotType::Raw } else { slot });
                counted.push(false);
                word_arg.push(index);
                consts.push((at, constant));
                continue;
            }
            // A single-use computed scalar argument writes its overlay
            // word directly: the offer goes to the argument's outermost
            // data op, taken only when every later argument evaluates
            // without touching the overlay.
            let offered = if !tail
                && let Some(slot) =
                    self.direct_compute(arg, element_ty.or(param_ty), &arg_exprs[index + 1..])?
            {
                self.scalar_dst = Some(ScalarDst::Arg {
                    index: u8::try_from(staged.len()).expect("overlay word fits u8"),
                    slot,
                });
                true
            } else {
                false
            };
            let arg_val = self.value(arg)?;
            let direct = offered && self.scalar_dst.take().is_none();
            if index == 0 {
                receiver_ty = Some(arg_val.ty);
                written_receiver_ty = Some(self.written_val(arg.span())?.ty);
                if window_answer {
                    window_receiver = Some(arg_val.clone());
                }
                if alias_result {
                    alias_receiver = Some(arg_val.place.base);
                }
            }
            let deinit = self.deinit_claims(arg_val.ty, arg.span())?;
            // A deinit-carrying element payload stages with its hook
            // fact: the claim spends AT the call (the band clears, the
            // hook fact riding the minted stamp into the channel or the
            // container) — a channel send's doors fire the fact at
            // whichever wait-ending edge ends the element's wait
            // (delivery hands the claim to the receiver as today, a
            // loss door firing the kept fact as the buffer's own)
            // while an owning container's cascade, store, and take
            // doors own it. The channel buffer and the box object
            // still own edge counts, never claims: the fact is code
            // identity beside the counts, no ledger row. A guarded
            // payload — a union, or a value whose base word is a
            // deinit-carrying union field's tag — rides the guarded
            // stamp: every level's tag word names the member at the
            // fire doors, so either error arm fires nothing.
            let hook_payload = !deinit.is_empty()
                && (matches!(element_slot, Some((slot, _)) if slot == index)
                    || (map_set_key && index == 1))
                && matches!(
                    &target,
                    Callee::Builtin(native)
                        if native.name == "chan_send"
                            || native.name == "chan_send_deadline"
                            || native.name == "box_set"
                            || native.name == "list_push"
                            || native.name == "list_set"
                            || native.name == "list_insert"
                            || native.name == "map_set"
                            || native.name == "arena_insert"
                );
            // a tuple's per-element claims anchor inside the span, so
            // every element slot refuses it; every other payload rides
            // the stamp beside it
            let channel_payload = matches!(
                &target,
                Callee::Builtin(native)
                    if native.name == "chan_send" || native.name == "chan_send_deadline"
            );
            let list_payload = matches!(
                &target,
                Callee::Builtin(native)
                    if native.name == "list_push"
                        || native.name == "list_set"
                        || native.name == "list_insert"
            );
            // the map's value store and the arena's insert stage their
            // span through the same side-row seam the list's stores mint
            let map_payload =
                matches!(&target, Callee::Builtin(native) if native.name == "map_set");
            let arena_payload =
                matches!(&target, Callee::Builtin(native) if native.name == "arena_insert");
            let side_row_payload = list_payload || map_payload || arena_payload;
            let tuple_payload = matches!(&*self.shapes.shape(arg_val.ty)?, Shape::Tuple(_));
            if hook_payload && tuple_payload {
                return Err(LowerError::unsupported(
                    arg.span(),
                    "a deinit-carrying tuple payload",
                    "the hook fact names one payload span: a tuple's per-element claims anchor \
                     inside the span; per-span deinit claims own the seam",
                ));
            }
            let (claim, live) = if hook_payload {
                self.refuse_unowned_claim(
                    arg_val.place.base,
                    arg_val.ty,
                    arg.span(),
                    "a deinit-carrying payload sent out of a borrow",
                )?;
                match deinit.as_slice() {
                    [claim] => {
                        // the flat stamp names the payload's whole span as
                        // its argument window: a claim anchored inside the
                        // span (a sibling field beside it) has no door at
                        // the fire, and the guarded stamp's window
                        // encoding owns that shape — the list's and the
                        // map's side rows answer the window, so the
                        // whole-span rule binds the channel's and the
                        // box's payloads alone
                        let payload_width = self.shapes.words(arg_val.ty)?.len();
                        hook_whole = u8::try_from(payload_width).expect("the staged span fits u8");
                        // a guarded claim anchors wherever its band names
                        // its tag words, so the whole-span rule binds the
                        // flat stamp alone
                        if claim.hook.guards.is_empty()
                            && !side_row_payload
                            && (claim.offset != 0 || usize::from(claim.hook.width) != payload_width)
                        {
                            return Err(LowerError::unsupported(
                                arg.span(),
                                "a deinit-carrying payload's nested claim",
                                "the hook fact's flat stamp names the payload's whole span as its \
                                 argument window; a claim anchored inside the span needs the \
                                 guarded stamp's window encoding",
                            ));
                        }
                        (
                            Some((claim.hook.clone(), claim.offset)),
                            self.claim_armed(arg_val.place.base, claim.offset),
                        )
                    },
                    // the multi-claim enumeration reaches a struct
                    // payload whose tuple field carries several
                    // deinit elements: the hook fact names one flat
                    // span and one claim, so the send and the store
                    // refuse the same way the tuple payloads do
                    _ => {
                        return Err(LowerError::unsupported(
                            arg.span(),
                            "a multi-claim payload",
                            "the hook fact names one claim; a payload whose claims span several \
                             words keeps the element-slot refusal; per-span deinit claims own the \
                             seam",
                        ));
                    },
                }
            } else {
                (None, false)
            };
            hook_claim = claim;
            hook_live = live;
            // the fact's index word carries the hook's declaring module
            // beside the table index (a local hook's bare index), so a
            // linked producer's payload stages the same stamp a local
            // one does — every fire door resolves the hook through the
            // declaring module's own table, the scope-death claim's
            // foreign FuncRef transfer
            if !deinit.is_empty() {
                // the key side stages one machine word, so its fact is the
                // whole-span pair the store decodes behind the key-side
                // marker: no band fits a one-word span
                if map_set_key
                    && index == 1
                    && let Some((hook, _)) = hook_claim.as_ref()
                    && !hook.guards.is_empty()
                {
                    return Err(LowerError::unsupported(
                        arg.span(),
                        "a banded deinit-carrying map_set key",
                        "the key is one machine word: its fact stages the whole-span pair behind \
                         the key-side marker, and no band fits a one-word span",
                    ));
                }
                if hook_claim.is_none()
                    && !matches!(element_slot, Some((slot, _)) if slot == index)
                    && !(map_set_key && index == 1)
                    && !(map_probe_key && index == 1 && !self.rc.has_claim(arg_val.place.base))
                    && matches!(target, Callee::Builtin(_) | Callee::Generic(_))
                {
                    return Err(LowerError::unsupported(
                        arg.span(),
                        "a deinit-carrying argument",
                        "a native call borrows staged words with no drop position of their own; \
                         the value's deinit runs only at its binding's death",
                    ));
                }
                // a borrowed deinit-carrying argument stages for the in-place
                // tail below: the frame-exit claim fires at the return's exit
                // drops, after the callee has read the borrow, so the borrow
                // never outlives the frame that owns the value's deinit. The
                // dispatch tail (the runtime-evidence seat) rides the same
                // route: its transfer stages the borrowed word with no
                // post-call position, so the claim would fire before the
                // CALLG runs, and the in-place CALLG keeps the honest order
                if tail
                    && matches!(
                        target,
                        Callee::Local(_)
                            | Callee::Evidence(_)
                            | Callee::Foreign { .. }
                            | Callee::Bound { .. }
                    )
                    && !consuming[index]
                {
                    borrowed_tail_arg = true;
                }
                // a consuming parameter's bind-time claim assumes the
                // staging spent the source's own: handing a
                // claim-carrying value to a consuming parameter from a
                // word that anchors none of this frame's claims mints
                // the callee a phantom claim that fires beside the
                // owner's. The source-ownership tier's lowering twin at
                // the staging seam — a variable-typed body's own site
                // stays claim-blind and lowers, the per-shape instance
                // gates
                if consuming[index]
                    && matches!(
                        target,
                        Callee::Local(_) | Callee::Evidence(_) | Callee::Foreign { .. }
                    )
                {
                    self.refuse_unowned_claim(
                        arg_val.place.base,
                        arg_val.ty,
                        arg.span(),
                        "a consuming parameter staged from a borrowed claim-carrying value",
                    )?;
                }
            }
            let mut arg_val = arg_val;
            if let Some((slot, what)) = element_slot
                && slot == index
            {
                // A bare member value (a case construction, a
                // narrowed binding) re-spans into the receiver's
                // element or value span first — the generic callee
                // has no static parameter type to drive the widening
                // family, and the staged words must be the whole
                // span the channel carries
                let channel_ty = self.element_slot_ty(&target, receiver_ty);
                // a claim payload never widens into the box's payload
                // span: the claim anchors the source's own words, and a
                // re-span into an anonymous temp would strand it behind a
                // clean check. The channel's and the side rows' widen rides
                // the union re-span's own spend-and-rearm discipline (the
                // destination registration arms the layout's anchors, the
                // source's claims spend inside the re-span), so a member
                // construction stages through the temp whole
                if hook_claim.is_some()
                    && !side_row_payload
                    && !channel_payload
                    && channel_ty
                        .is_some_and(|ty| ty != arg_val.ty && !self.diverges_at(arg.span()))
                {
                    return Err(LowerError::unsupported(
                        arg.span(),
                        "a deinit-carrying element payload",
                        "the payload's element span re-spans into a staging temp no claim \
                         contract covers",
                    ));
                }
                if let Some(channel_ty) =
                    channel_ty.filter(|ty| *ty != arg_val.ty && !self.diverges_at(arg.span()))
                {
                    let temp = self.temp_span(channel_ty)?;
                    self.widen_into(&temp, channel_ty, &arg_val, arg.span())?;
                    arg_val = TypedPlace {
                        place: temp,
                        ty: channel_ty,
                    };
                }
                // the membership read is the same pure probe the map's key
                // positions take: it walks the staged element span and
                // stores nothing, so a probe whose claim a store already
                // spent stages as a plain word
                let probe_element = matches!(
                    target,
                    Callee::Builtin(native) if native.name == "list_contains"
                ) && !self.rc.has_claim(arg_val.place.base);
                arg_val = self.stage_heap_element(
                    arg_val,
                    arg.span(),
                    what,
                    hook_claim.is_some() || probe_element,
                )?;
                // a re-spanned payload's claim re-extracts from the widened
                // span: the construction's own claim spent inside the union
                // re-span (the spend-and-rearm discipline — the destination
                // registration armed the layout's anchors), so the minted
                // stamp carries the member band the fire doors test, never
                // the source's flat hook
                if (side_row_payload || channel_payload) && hook_claim.is_some() {
                    let widened = self.deinit_claims(arg_val.ty, arg.span())?;
                    match widened.as_slice() {
                        [claim] => {
                            hook_whole = u8::try_from(self.shapes.words(arg_val.ty)?.len())
                                .expect("the staged span fits u8");
                            hook_claim = Some((claim.hook.clone(), claim.offset));
                        },
                        // the send's element is the payload itself, so its
                        // fact must name one claim: a widened union carrying
                        // several deinit members leaves no member's hook to
                        // stage
                        _ if channel_payload => {
                            return Err(LowerError::unsupported(
                                arg.span(),
                                "a multi-claim payload",
                                "the hook fact names one claim; the payload's union widen reports \
                                 several deinit members, and the send names no member's hook",
                            ));
                        },
                        _ => {},
                    }
                }
            }
            // a map's key argument stages exactly one word: the probe
            // resolution and the row index hash whole words, so a wider
            // key type has no channel yet (the store's key position and
            // the probes' alike)
            if (map_set_key || map_probe_key) && index == 1 {
                let addrs = self.word_addrs(&arg_val.place, arg_val.ty)?;
                if addrs.len() != 1 {
                    return Err(LowerError::unsupported(
                        arg.span(),
                        "a map key",
                        "map keys lower as one machine word (the probe vocabulary hashes whole \
                         words); wider keys arrive when the native channel carries key spans",
                    ));
                }
            }
            // a closure argument lands only in a callable-defaulted `Fn`
            // parameter; its one Ref word marks the borrow-window index.
            // An interior-span generic's callable word rides at the end
            // of the staged span, so the static expected list cannot
            // name its position there. An element channel's position
            // keeps its own discipline: the staged closure word is the
            // payload the collection's count traffic covers
            let element_position = matches!(element_slot, Some((slot, _)) if slot == index);
            // A hosted combinator's callable answer crosses the hosted
            // call per element with no frame word to anchor its claim:
            // the answer's words land in the result collection's edge
            // retention, which owns counts, never claims (the element
            // refusals' own rule). The site refuses both spellings —
            // the written lambda and the named fn value alike — so the
            // deinit never loses its exactly-once fire.
            if matches!(target, Callee::Generic(_))
                && let Some((_, answer)) = fn_sig_of(self.universe(), arg_val.ty)
                && !self.is_var_ty(answer)
                && !self.deinit_claims(answer, arg.span())?.is_empty()
            {
                return Err(LowerError::unsupported(
                    arg.span(),
                    "a deinit-carrying combinator answer",
                    "the hosted call crosses each answer with no claim contract over the result \
                     collection's edge retention; per-span deinit claims own the seam",
                ));
            }
            if self.is_closure_word(&arg_val.place, arg_val.ty)? && !element_position {
                if interior_span {
                    Self::guard_interior_closure_slot(
                        expected_words.as_deref(),
                        index + 1 == arg_exprs.len(),
                        arg.span(),
                    )?;
                } else {
                    Self::guard_callable_staged(
                        expected_words.as_deref(),
                        staged.len(),
                        arg.span(),
                    )?;
                }
                defaulted.push(staged.len());
            }
            // a union-typed parameter takes its member's whole region: a
            // bare member (a literal or an un-annotated binding), a
            // strict sub-union argument, or an equal-typed argument
            // whose place keeps a wider union's physical layout (an
            // is-narrowed binder over the answer union) re-spans into a
            // staging temp of the parameter's own region here, mirroring
            // the annotated binding's widening write, so the staged
            // words match the callee's parameter span
            let arg_val = match param_types.as_ref().and_then(|types| types.get(index)) {
                // a variable parameter never re-spans — the ONE Raw-word
                // body takes the argument's single word — and the union
                // probe must not consult the shape layer on a written
                // variable under the caller's lens (its belt would fire)
                Some(&param_ty)
                    if !self.is_var_ty(param_ty)
                        && self.is_union_ty(param_ty)?
                        && (param_ty != arg_val.ty
                            || !self.place_layout_matches(&arg_val.place, param_ty)?) =>
                {
                    // A borrow parameter leaves the value with its own
                    // owner, so a claim re-spanned through the anonymous
                    // staging temp would strand beside it; only the
                    // consuming hand-off moves the claim onto the temp.
                    if !deinit.is_empty() && !consuming[index] {
                        return Err(LowerError::unsupported(
                            arg.span(),
                            "a deinit-carrying argument into a borrowed union parameter",
                            "the re-span's staging temp is anonymous, and a borrowed parameter \
                             never carries the claim: the value's hook stays its own binding's",
                        ));
                    }
                    // a diverging argument never hands its answer to
                    // the staging temp: the call's own exit ends the path
                    if self.diverges_at(arg.span()) {
                        arg_val
                    } else {
                        let temp = self.temp_span(param_ty)?;
                        // the source's claims spend inside the re-span
                        // (a union destination's own registration arms
                        // its layout's anchors), and the callee's bind
                        // arms the parameter's claims at its own words
                        self.widen_into(&temp, param_ty, &arg_val, arg.span())?;
                        TypedPlace {
                            place: temp,
                            ty: param_ty,
                        }
                    }
                },
                _ => arg_val,
            };
            let var_word = self.is_var_ty(arg_val.ty);
            // a free generic fn's parameter over its own type variable
            // claims the argument as the variable's single Raw word, so
            // an argument spanning more than one word refuses here —
            // the one-word instantiation boundary, at the site where
            // the type is concrete
            let var_param = param_ty.is_some_and(|param| self.is_var_ty(param));
            if var_param {
                self.guard_one_word_instantiation(
                    self.members(arg_val.ty),
                    "a generic call's argument",
                    arg.span(),
                )?;
            }
            if direct {
                // the argument's outermost data op wrote its overlay
                // word: the staging records the word's kind and the
                // argument's ownership; no Mov and no window read ride
                // it (a scalar word carries no count). A Raw-declaring
                // callee formal takes the wildcard kind, exactly like
                // the literal path above and the moved-word path below
                let PlaceShape::Word(slot) = arg_val.place.shape else {
                    return Err(mismatch("a directly staged scalar argument"));
                };
                let expected_raw = expected_words
                    .as_deref()
                    .is_some_and(|words| words.get(staged.len()) == Some(&SlotType::Raw));
                staged.push(if expected_raw { SlotType::Raw } else { slot });
                counted.push(false);
                word_arg.push(index);
            } else {
                // the claim payload's anchor word: the moves loop spends
                // the claim at its own offset inside the staged span. The
                // map key's claim spends at the key word itself
                // (key_claim_at), so it never touches the element slot's
                // base: no staging order between the two sides binds it
                if let Some((_, offset)) = hook_claim.as_ref()
                    && !(map_set_key && index == 1)
                {
                    claim_base_at = Some(staged.len() + usize::from(*offset));
                }
                let addrs = self
                    .word_addrs(&arg_val.place, arg_val.ty)
                    .map_err(|err| err.respanned(arg.span()))?;
                for addr in addrs {
                    self.rc.native_reads([addr.slot]);
                    moves.push((staged.len(), addr.slot));
                    // the variable's single word stages as the wildcard, and
                    // so does any word whose callee-side formal declares Raw
                    // (a multi-word parameter over type variables, the
                    // argument's own words carrying their concrete kinds):
                    // the overlay word records Raw (the runtime kind is the
                    // callee's fact), so the ABI slide admits the pairing
                    // whatever the source's static kind — a scalar staged at
                    // an overlay index no other type visits would otherwise
                    // fail the slide's static check against the Raw parameter.
                    // A Raw-classified staged word always records the count
                    // hand-off: the RC ops check the runtime kind, so a
                    // scalar instantiation is a no-op (a variable-keyed union
                    // member's region claim holds a counted reference under a
                    // reference substitution)
                    let expected_raw = expected_words
                        .as_deref()
                        .is_some_and(|words| words.get(staged.len()) == Some(&SlotType::Raw));
                    staged.push(if var_param || expected_raw {
                        SlotType::Raw
                    } else {
                        addr.slot_ty
                    });
                    counted.push(matches!(addr.slot_ty, SlotType::Ref | SlotType::Raw) || var_word);
                    word_arg.push(index);
                }
            }
            // The map store's key side stages its own fact right after the
            // key word, ahead of the value span: the key-side marker then
            // the whole-span pair the flat stamp writes. The key is one
            // machine word, so its claim anchors at the key's own word and
            // its fact carries no band; the value's own fact still trails
            // the staged span, so the last staged word decides that side's
            // shape alone.
            if map_set_key
                && index == 1
                && let Some((hook, offset)) = hook_claim.take()
            {
                // the key's own staged position: the moves loop spends
                // the claim there (a spent claim's spend is a no-op)
                key_claim_at = Some(staged.len() - 1);
                // a spent key stages as a plain word: its fact already
                // armed the first store's row
                if hook_live {
                    let stamp = Self::hook_stamp_words(&hook, offset, hook_whole);
                    self.guard_staged_count(staged.len() + 1 + stamp)?;
                    let at = staged.len();
                    self.emit(Op::TagNew {
                        dst: Slot::overlay(u8::try_from(at).expect("overlay word fits u8")),
                        tag: ds_abi::native::MAP_KEY_STAMP,
                    });
                    staged.push(SlotType::Tag);
                    counted.push(false);
                    word_arg.push(usize::MAX);
                    for _ in 0..stamp - 1 {
                        staged.push(SlotType::I64);
                        counted.push(false);
                        word_arg.push(usize::MAX);
                    }
                    staged.push(SlotType::Tag);
                    counted.push(false);
                    word_arg.push(usize::MAX);
                    self.stage_hook_stamp(at + 1, offset, &hook, hook_whole)?;
                }
                key_claim = Some((hook, offset));
            }
        }
        // the receiver a reference mint read outlives its own last source
        // use: every later deref names that arena object
        if let Some(word) = alias_receiver {
            self.rc.pin_alias(word);
        }
        // a closure word in a callable-defaulted parameter has no CALLT
        // path: the transfer leaves no post-call position for the borrow
        // flush, and the pre-transfer exit drops would free the object
        // under the callee's read. Its tail lowers in place instead (CALL
        // plus flush plus return, the native-tail shape) —
        // stack-identical and count-exact; the frame-reuse guarantee
        // keeps every scalar-staging tail site, a linked callee's
        // included
        let closure_tail = !defaulted.is_empty()
            && tail
            && matches!(target, Callee::Local(_) | Callee::Foreign { .. });
        // a trait-method tail transfers through CALLTG now (the dispatch
        // tail form, the guarantee admits no callee-class exception): a
        // Static site's evidence and
        // instance words and a Runtime site's sentinel FuncRef ride the
        // same frame-reuse slide a local tail's arguments take, staged
        // after the exit claims. The exception is the borrowed
        // deinit-carrying argument, whose in-place route
        // (borrowed_tail_arg) the dispatch tail keeps too — the claim
        // needs the post-call position the transfer has none of. An
        // inherent dispatch stays excluded — it
        // is a plain local callee taking the CALLT transfer below
        let native_tail_return = tail
            && !self.root
            && matches!(
                target,
                Callee::Builtin(_) | Callee::Generic(_) | Callee::Bound { .. }
            );
        // a closure-staging local tail lowers in place for the root frame
        // too: the callee reads the word during the call, so the count
        // cannot ride the transfer nor die at the pre-transfer exit drops
        // a linked package's tail call takes the same CALLT frame-reuse
        // transfer a local's does: the pool FuncRef carries the
        // module boundary, the slide a pure fact of the two layouts, so
        // the transfer crosses the dsmod seam with the stack flat
        // a collection-mutating member (`push`/`set`) answers the receiver
        // after the native's unit word, so it always lowers in place: the
        // transfer would hand the caller the unit word where the member's
        // answer is the collection
        let in_place_tail =
            native_tail_return || closure_tail || (tail && window_answer) || borrowed_tail_arg;
        // the frame-ending transfer: the exit drops and every claim hook
        // stage through the overlay as their own argument windows, so the
        // call's argument span stages after them, ahead of the CALLT
        let tail_transfer = tail && !in_place_tail;
        // the separator natives' dispatch constant: the char member's own
        // tag id rides beside the union span, so the body reads the
        // staged region through it — tag ids are per-compile facts no
        // static row can name, and the region's dead words hold their
        // kind zeros (the empty-string Ref beside the zero code), which
        // no word-kind test can see through
        if let Callee::Builtin(native) = target
            && matches!(native.name, "list_join" | "str_split")
        {
            let char_tag = self.separator_char_tag(param_types.as_deref(), callee_span)?;
            let dst = self.temp_word(SlotType::I64)?;
            let kidx = self.pool(Constant::I64(i64::from(char_tag)));
            self.emit(Op::Kimm {
                dst: Slot::body(dst),
                kidx,
            });
            moves.push((staged.len(), dst));
            staged.push(SlotType::I64);
            counted.push(false);
            word_arg.push(usize::MAX);
        }
        // the hook fact's stamp: a deinit-carrying payload stages its
        // claim's identity beside the span — the flat function-table
        // index and stamp tag, or a guarded claim's band, window word,
        // index and guarded tag — so the call's last staged word decides
        // the staging's shape (nothing else writes the stamp tags, and a
        // payload without a claim stages no stamp at all; a claim this
        // frame already spent stages no fact either)
        if hook_live && let Some((hook, offset)) = hook_claim.as_ref() {
            let whole = hook_whole;
            let words = Self::hook_stamp_words(hook, *offset, whole);
            self.guard_staged_count(staged.len() + words)?;
            let at = staged.len();
            for _ in 0..words - 1 {
                staged.push(SlotType::I64);
                counted.push(false);
                word_arg.push(usize::MAX);
            }
            staged.push(SlotType::Tag);
            counted.push(false);
            word_arg.push(usize::MAX);
            self.stage_hook_stamp(at, *offset, hook, whole)?;
        }
        self.guard_staged_count(staged.len())?;
        // the literal arguments' constant loads land on their overlay
        // words at the staging position, in staged order
        for &(at, constant) in &consts {
            self.scalar_const_into(
                constant,
                Slot::overlay(u8::try_from(at).expect("overlay word fits u8")),
            );
        }
        // the held value of the call's box receiver carries a deinit
        // claim (the box's hook fact names it): the take's move-out is
        // the claim's only carrier, and the member read must borrow
        // instead of copying out
        let claimed_box = matches!(
            target,
            Callee::Builtin(native) if native.name == "box_take" || native.name == "box_get"
        ) && match receiver_ty.and_then(|ty| self.shapes.box_element(ty)) {
            Some(elem) => !self.deinit_claims(elem, callee_span)?.is_empty(),
            None => false,
        };
        // The claimed held value's borrowed read answers under the
        // receiver's own words, so a bound receiver stages as a borrow: no
        // dup and no death at the call, its count and claim dying at the
        // receiver's scope end beside the container's hook fact.
        let borrowed_receiver =
            claimed_box && matches!(target, Callee::Builtin(native) if native.name == "box_get");
        for &(index, slot) in &moves {
            if !tail_transfer {
                self.emit(Op::Mov {
                    dst: Slot::overlay(u8::try_from(index).expect("overlay word fits u8")),
                    src: Slot::body(slot),
                });
            }
            // a staged word of a consuming (`move`) parameter: the callee
            // owns the value's death, so the count and any deinit claim
            // ride the staging as a hand-off — the checker's forced move
            // spent the source's death at exactly this use. A plain
            // count keeps the dup-or-forward death test outside the tail
            // transfer (a live copyable source dups), while a word a
            // claim covers always rides (a borrowed inc would leave the
            // caller's hook armed beside the callee's own)
            let consumes = word_arg
                .get(index)
                .is_some_and(|&arg| consuming.get(arg).copied().unwrap_or(false));
            // the channel payload's claim spends at the send whatever the
            // base word's kind: a scalar-word deinit struct anchors its
            // hook on an I64 base word, no Ref count of its own — the
            // band clears here and the span's decs defer bare to the
            // flush (the hook fact rides the minted stamp, never this
            // frame)
            // the map key's own claim spends at the store the same way,
            // its hook fact riding the key-side stamp beside the key word
            if key_claim_at == Some(index) {
                let (hook, _) = key_claim.as_ref().expect("the key's claim stages");
                self.rc.staged_claim_spend(&mut self.code, slot, hook);
            } else if claim_base_at == Some(index) {
                let (hook, _) = hook_claim.as_ref().expect("the claim base stages");
                self.rc.staged_claim_spend(&mut self.code, slot, hook);
            } else if counted[index] {
                // a staged Ref: a local callee's borrow parameter owns the
                // handed word (forward on the source's death, dup
                // otherwise); a native is a transient borrow window that
                // never dups. A tail-position staging abandons only when
                // the frame's tail transfer really ends the program (the
                // root frame's named corner); a non-root frame lowers its
                // native tail call in place below, so its staged borrows
                // stay pending for the post-call flush. A
                // callable-defaulted closure word is a borrow window
                // against every callee kind: the callee reads it (CALLS
                // never consumes) and never owns its count, and a
                // closure-staging tail lowers in place below, so its
                // flush always has a post-call position
                if borrowed_receiver && word_arg.get(index) == Some(&0) && self.rc.bound_word(slot)
                {
                    self.rc.staged_native_keep(slot);
                } else if defaulted.contains(&index) {
                    self.rc.staged_native(slot, false);
                } else if window_answer && word_arg.get(index) == Some(&0) {
                    // a collection-mutating member's receiver: the native
                    // answers the receiver's post-mutation word, which the
                    // re-store below adopts as the receiver's own claim,
                    // so the window's flush never decs a dying receiver —
                    // the replaced word's count dies at that re-store
                    self.rc.staged_native_keep(slot);
                } else {
                    match target {
                        Callee::Builtin(_) | Callee::Generic(_) | Callee::Bound { .. } => {
                            self.rc.staged_native(slot, tail && self.root);
                        },
                        Callee::Local(_) | Callee::Evidence(_) | Callee::Foreign { .. }
                            if tail_transfer && consumes =>
                        {
                            self.rc.staged_move(&mut self.code, slot);
                        },
                        Callee::Local(_) | Callee::Evidence(_) | Callee::Foreign { .. }
                            if tail_transfer =>
                        {
                            self.rc.staged_tail_local(&mut self.code, slot);
                        },
                        Callee::Local(_) | Callee::Evidence(_) | Callee::Foreign { .. }
                            if consumes && self.rc.claim_base_of(slot).is_some() =>
                        {
                            self.rc.staged_move(&mut self.code, slot);
                        },
                        Callee::Local(_) | Callee::Evidence(_) | Callee::Foreign { .. } => {
                            self.rc.staged_local(&mut self.code, slot);
                        },
                    }
                }
            } else if consumes && self.rc.claim_base_of(slot).is_some() {
                // a consuming scalar claim anchor (no Ref count of its
                // own): the hook rides the staging silently, or this
                // frame's scope end would fire it beside the callee's
                self.rc.staged_move(&mut self.code, slot);
            }
        }
        // The unbox's take is the move-out only at the receiver's own
        // death: a word that survives this call keeps its holder, so the
        // site specializes to the plain read and every holder keeps the
        // container whole (the value door). A claimed held value keeps
        // the take instead: the read the surviving receiver would take
        // hands out a copy no claim rides. The receiver is the call's
        // one staged argument.
        let target = if matches!(target, Callee::Builtin(native) if native.name == "box_take") {
            if claimed_box {
                if let Some(&(_, slot)) = moves.first()
                    && !self.rc.dies_at(slot)
                {
                    return Err(LowerError::unsupported(
                        callee_span,
                        "an unbox of a claimed held value",
                        "the take's move-out is the claim's only carrier; a surviving receiver \
                         reads a copy the claim cannot ride; unbox at the receiver's last use",
                    ));
                }
                target
            } else {
                match moves.first() {
                    Some(&(_, slot)) if !self.rc.dies_at(slot) => {
                        // the ambient's own member mapping names the read
                        // native; a missing row is a corrupt ambient, never
                        // a panic (DS2005 already guards the name against a
                        // user declaration)
                        let Some(def) = self.analyzed.package.lookup_value("box_get") else {
                            return Err(LowerError::unsupported(
                                callee_span,
                                "the box read specialization",
                                "the ambient declares no `box_get` for the surviving receiver's \
                                 plain read",
                            ));
                        };
                        self.resolve_callee(def, callee_span, *span)?
                    },
                    _ => target,
                }
            }
        } else if matches!(target, Callee::Builtin(native) if native.name == "box_get")
            && claimed_box
        {
            // the claimed held value's member read borrows: the answer
            // registers no claim and moves no count, the container's
            // hook fact owning the value's death, while the copy-out
            // would hand the reading frame a value whose death it never
            // owns
            let Some(def) = self.analyzed.package.lookup_value("box_read") else {
                return Err(LowerError::unsupported(
                    callee_span,
                    "the claimed box read routing",
                    "the ambient declares no `box_read` for the claimed held value's borrowed read",
                ));
            };
            self.resolve_callee(def, callee_span, *span)?
        } else {
            target
        };
        self.guard_staged_width(target, &staged, callee_span, member_params)?;
        if let Callee::Builtin(native) = target
            && matches!(
                native.shape,
                NativeShape::Fallible { .. }
                    | NativeShape::FallibleByResultType { .. }
                    | NativeShape::Checked
                    | NativeShape::Borrowed
            )
        {
            return self.native_span_result(native, ty, tail, callee_span, &staged);
        }
        // a generic call site: stage the instantiated types as
        // evidence words after the real arguments and dispatch the
        // callee's ONE body through CALLG — or, from the root frame's
        // tail position, through the CALLTG transfer (a non-root frame
        // lowers the native tail in place below, the shape, because
        // the body runs inside the instruction and no frame is pushed)
        let generic_target = match target {
            Callee::Generic(generic) => Some(generic),
            _ => None,
        };
        let mut generic_instance: Option<BuiltinInstance> = None;
        let generic_tail_at = staged.len();
        if let Some(generic) = generic_target {
            if tail && matches!(generic.shape, NativeShape::Checked) {
                return Err(LowerError::unsupported(
                    callee_span,
                    "a tail call to a checked-read generic",
                    "the ok/none span re-spans into the call's union at the call site, and the \
                     tail transfer leaves no position for it; keep the call out of tail position",
                ));
            }
            generic_instance = Some(self.stage_generic_evidence(
                generic,
                def.expect("a generic callee resolved to a def"),
                callee_span,
                *span,
                &mut staged,
                receiver_ty,
                tail_transfer,
                native_member.is_some(),
            )?);
        }
        // a trait-method dispatch site: a call into a generic impl
        // body stages the runtime-evidence words its substitution
        // resolves (one evidence-chain object index per demand, in body
        // order) and then the solved declared-instance word; a call into
        // a monomorphic body stages the instance word alone. A nested
        // bound-variable site stages none of these — its slot word rides
        // below — and a nested site whose serving body is itself generic
        // stages the callee's words from this frame's own evidence area.
        // The staged types register here (the overlay span sizes from
        // them); on the tail path the stores defer past the exit claims,
        // staged after them like every tail-staged word (a claim's
        // overlay window would clobber words staged before it)
        let mut trait_evidence: Vec<EvidenceSrc> = Vec::new();
        let trait_evidence_at = staged.len();
        if let Some(TraitDispatch::Foreign { call, .. }) = &trait_dispatch {
            // a linked body rides no evidence pairs (the walk refuses
            // the generic and conditional impls that demand them, and a
            // trait's default body crosses only when it stages none),
            // so the solved instance word rides alone — the same
            // trailing word a local monomorphic body's site stages.
            // A default body is the exception on the receiver: its
            // `Self` variable claims the receiver as its single Raw
            // word, so a receiver spanning more than one word keeps
            // the local one-word instantiation boundary's own refusal,
            // mirrored at the linked site
            if default_dispatch {
                self.guard_one_word_instantiation(
                    self.members(call.recv),
                    "a linked default body's receiver",
                    callee_span,
                )?;
            }
            self.guard_staged_count(staged.len() + 1)?;
            self.plan.mark_exercised(call.instance.index());
            trait_evidence.push(EvidenceSrc::Const(call.instance.index()));
            staged.push(SlotType::I64);
            if !tail_transfer {
                self.stage_member_evidence(&trait_evidence, trait_evidence_at);
            }
        }
        if let Some(TraitDispatch::Static { index, call }) = &trait_dispatch {
            let pairs = self.plan.functions()[*index as usize].evidence.clone();
            self.guard_staged_count(staged.len() + pairs.len() + 1)?;
            // an instance target re-seats every bound seat over its
            // variables statically (the lens answers each written
            // receiver), so its pair words stage the dead sentinel — no
            // dispatch reads them, and the pair count keeps the ONE
            // body's widest-pair reservation
            let instance_dead = self.plan.functions()[*index as usize].instance.is_some();
            for pair in pairs.iter() {
                let words = if instance_dead {
                    vec![EvidenceSrc::Dead]
                } else if self.plan.is_default_body(*index) || self.plan.is_default_instance(*index)
                {
                    // the entered body is the trait's declared default:
                    // every demand keys by the trait's own variables —
                    // `Self` names the receiver (the chain starts at its
                    // member set under the site's own solved instance),
                    // every other names a trait generic the impl behind
                    // that instance substitutes through its trait
                    // reference — the declared bounds record answers
                    // neither shape
                    vec![EvidenceSrc::Const(self.default_pair_chain(
                        call.method,
                        call.instance,
                        Some(self.members(call.recv)),
                        pair,
                        "a trait-method call into a declared default body",
                        callee_span,
                    )?)]
                } else {
                    self.member_evidence_words(
                        pair,
                        &call.bounds,
                        EvidenceSite {
                            entered: Some(call.instance),
                            inherent_site: None,
                            recv: Some(call.recv),
                            // a re-seated dispatch records no checker
                            // row, so the staged receiver's own (lensed,
                            // concrete) type answers — the same concrete
                            // form a recorded site's row carries
                            written_recv: self
                                .written_trait_call(call_span)
                                .map(|tc| tc.recv)
                                .or(receiver_ty),
                        },
                        call_span,
                        "a trait-method call into a generic impl body",
                        callee_span,
                    )?
                };
                trait_evidence.extend(words);
            }
            // The instance word is a per-branch id: a union-receiver
            // dispatch stages the representative branch of the covering
            // group, whose written head names the one impl item the word
            // stands for (the inline-cache story keys on the written
            // head, never on this branch id).
            self.plan.mark_exercised(call.instance.index());
            trait_evidence.push(EvidenceSrc::Const(call.instance.index()));
            for _ in 0..=pairs.len() {
                staged.push(SlotType::I64);
            }
            if !tail_transfer {
                self.stage_member_evidence(&trait_evidence, trait_evidence_at);
            }
        }
        // a generic inherent member call stages the same per-pair
        // runtime-evidence words the trait path stages, minus the
        // instance word an inherent impl never has: the words trail the
        // staged arguments in the overlay, and the body claims them as
        // its trailing evidence parameters, so the ordinary CALL below —
        // and a tail site's CALLT — names the whole staged count; no
        // dispatch uop exists. The staged types register here (the
        // overlay span sizes from them), while the stores defer past the
        // exit claims on the tail path (a claim's overlay window would
        // clobber words staged before it)
        let mut member_evidence: Vec<EvidenceSrc> = Vec::new();
        let member_evidence_at = staged.len();
        if let Some(TraitDispatch::Inherent {
            index,
            bounds,
            method,
        }) = &trait_dispatch
        {
            let pairs = self.plan.functions()[*index as usize].evidence.clone();
            if !pairs.is_empty() {
                self.guard_staged_count(staged.len() + pairs.len())?;
                let inherent_site = self.analyzed.decls.inherent_impls.get(method).copied();
                // the instance target's dead pair words, the trait arm's
                // own: the per-shape body re-seats its bound seats
                let instance_dead = self.plan.functions()[*index as usize].instance.is_some();
                for pair in pairs.iter() {
                    let words = if instance_dead {
                        vec![EvidenceSrc::Dead]
                    } else {
                        self.member_evidence_words(
                            pair,
                            bounds,
                            EvidenceSite {
                                entered: None,
                                inherent_site,
                                recv: receiver_ty,
                                written_recv: written_receiver_ty,
                            },
                            call_span,
                            "an inherent method call into a generic impl body",
                            callee_span,
                        )?
                    };
                    member_evidence.extend(words);
                }
                for _ in 0..pairs.len() {
                    staged.push(SlotType::I64);
                }
                if !tail_transfer {
                    self.stage_member_evidence(&member_evidence, member_evidence_at);
                }
            }
        }
        // a free generic fn's call site: the callee's ONE body
        // claims its runtime-evidence demands as trailing parameters,
        // so the entering site stages them after the true arguments in
        // this outgoing-argument area — one evidence-chain object index
        // per demand, the checker's per-call record answering each bound
        // under this site's own substitution. The ordinary CALL below (a
        // tail site's CALLT) names the whole staged count, like the
        // inherent generic body's entering site. The staged types
        // register here (the overlay span sizes from them), while the
        // stores defer past the exit claims on the tail path (a claim's
        // overlay window would clobber words staged before it)
        let mut free_evidence: Vec<EvidenceSrc> = Vec::new();
        let free_evidence_at = staged.len();
        if let Callee::Local(index) = target {
            let pairs = self.plan.functions()[index as usize].evidence.clone();
            // a dispatch target (a trait's declared default body) stages
            // its evidence words through the dispatch branch above; a
            // generic body — the ONE Raw-word body or an instance alike
            // — serves the free-fn staging here, its entering site the
            // one that carries the checker's bound answers
            if trait_dispatch.is_none()
                && self.plan.functions()[index as usize].is_generic_body()
                && !pairs.is_empty()
            {
                let Some(record) = self.written_generic_call_bounds(call_span) else {
                    return Err(LowerError::unsupported(
                        callee_span,
                        "a call into a free generic fn's body",
                        "the checker recorded no bound answer at this site; report the construct",
                    ));
                };
                self.guard_staged_count(staged.len() + pairs.len())?;
                // an instance target re-seats every bound seat over its
                // variables statically (the lens answers each written
                // receiver), so the slot word no dispatch reads stages
                // the dead sentinel — the pair count, and with it the
                // widest-pair reservation, stays the ONE body's own
                let dead = self.plan.functions()[index as usize].instance.is_some();
                for pair in pairs.iter() {
                    let words = if dead {
                        vec![EvidenceSrc::Dead]
                    } else {
                        self.free_evidence_words(
                            pair,
                            &record,
                            "a call into a free generic fn's body",
                            callee_span,
                        )?
                    };
                    free_evidence.extend(words);
                }
                for _ in 0..pairs.len() {
                    staged.push(SlotType::I64);
                }
                if !tail_transfer {
                    self.stage_member_evidence(&free_evidence, free_evidence_at);
                }
            }
        }
        // a nested runtime-resolved site: the target rides the frame's
        // evidence slot, whose word names an evidence-chain object. The
        // DISPATCH stages the chain's tail objects' indices as the
        // serving body's trailing evidence parameters (a static table
        // read per hop), so this site stages no words itself — it only
        // reserves the overlay: the runtime-resolved target's demand
        // count is bounded by the widest planned body's, and the
        // dispatch writes exactly what its chain object carries
        let mut runtime_riders = 0usize;
        if let Some(TraitDispatch::Runtime { .. } | TraitDispatch::Covered { .. }) = &trait_dispatch
        {
            runtime_riders = self.plan.max_evidence_pairs();
            self.guard_staged_count(staged.len() + runtime_riders)?;
            for _ in 0..runtime_riders {
                staged.push(SlotType::I64);
            }
        }
        // a checked generic read (`list_get`, `map_get`): the staged span
        // ends in its evidence words and the ok/none span re-spans
        // through the checked path, which emits the CALLG with the
        // real-argument count
        if let Callee::Generic(generic) = target
            && matches!(generic.shape, NativeShape::Checked)
        {
            let real_args = staged.len() - usize::from(generic.evidence);
            let element_ty = self.element_read_ty(&target, receiver_ty);
            return self.checked_native_result(target, ty, element_ty, &staged, real_args);
        }
        let result_words = self
            .callee_result_words(target, generic_instance, ty)
            .map_err(|err| err.respanned(callee_span))?;
        self.overlay_site(&staged, &result_words);
        let kidx = self.pool(self.call_const(target, &result_words));
        // A native tail call transfers control only from the root frame:
        // CALLT-to-native (and CALLTG-to-generic) pops the frame inside
        // the instruction, so the staged borrows' decs have no code
        // position there — sound solely because the root frame's transfer
        // ends the program (the heap dies whole). From any other frame the
        // same tail position lowers in place: CALL + RET is
        // stack-identical (the native runs inside the CALL instruction,
        // no frame is pushed), and the post-call flush plus the return's
        // exit drops balance every count.
        // a dispatch tail (a trait site, or the root frame's generic
        // call) transfers through CALLTG: the dispatch resolution is the
        // CALLG emission's own and the transfer is the CALLT slide's, so
        // the guarantee admits no callee-class exception
        let dispatch_tail = generic_target.is_some()
            || matches!(
                trait_dispatch,
                Some(
                    TraitDispatch::Static { .. }
                        | TraitDispatch::Runtime { .. }
                        | TraitDispatch::Covered { .. }
                        | TraitDispatch::Foreign { .. }
                )
            );
        if tail_transfer {
            // control transfers to the callee; the stack never grows.
            // A local or linked callee owns its handed words (their counts
            // ride the transfer, its own exit drops them); every other
            // owned reference drops before the transfer, and a root-frame
            // native's staged borrow stays unflushed (the handed word's count
            // dies with the program). The exit drops and every claim hook are
            // staged through the overlay as their own argument windows, so the
            // call's argument span and the dispatch tail's evidence words stage
            // after them — the transfer hands the callee its words intact.
            self.rc.native_tail_transfer();
            self.rc.exit(&mut self.code, &[]);
            self.stage_member_evidence(&member_evidence, member_evidence_at);
            self.stage_member_evidence(&free_evidence, free_evidence_at);
            if let (Some(generic), Some(instance)) = (generic_target, generic_instance) {
                // the deferred evidence stores: one instance word per
                // constraint-list entry, staged after the exit claims
                let word = u32::try_from(instance as i64).expect("instance ids fit u32");
                let words = vec![EvidenceSrc::Const(word); usize::from(generic.evidence)];
                self.stage_member_evidence(&words, generic_tail_at);
            }
            self.stage_member_evidence(&trait_evidence, trait_evidence_at);
            self.stage_moves(&moves);
            if dispatch_tail {
                // the dispatch tail's uop names the real arguments; the
                // evidence/instance words trailing them ride the transfer
                let real_args = if let Some(generic) = generic_target {
                    staged.len() - usize::from(generic.evidence)
                } else if let Some(TraitDispatch::Static { index, .. }) = &trait_dispatch {
                    staged.len() - 1 - self.plan.functions()[*index as usize].evidence.len()
                } else if matches!(trait_dispatch, Some(TraitDispatch::Foreign { .. })) {
                    staged.len() - 1
                } else {
                    staged.len() - runtime_riders
                };
                self.emit(Op::Calltg {
                    callee: kidx,
                    nargs: u8::try_from(real_args).expect("argument count fits u8"),
                });
            } else {
                self.emit(Op::Callt {
                    callee: kidx,
                    nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
                });
            }
            // an unreachable marker place; no code follows a tail call
            return Ok(Place {
                base: 0,
                shape: PlaceShape::Word(SlotType::Raw),
            });
        }
        // the staged span of a generic call ends in its evidence words;
        // nargs names the real arguments, and the callee's own constraint
        // list carries the count the dispatch reads. A trait-method call
        // stages the same shape: one instance evidence word trails the
        // arguments, and the impl body the FuncRef names runs to
        // completion inside the instruction
        if generic_target.is_some() {
            let real_args = staged.len() - usize::from(generic_target.map_or(0, |g| g.evidence));
            self.emit(Op::Callg {
                callee: kidx,
                nargs: u8::try_from(real_args).expect("argument count fits u8"),
            });
        } else if let Some(TraitDispatch::Static { index, .. }) = &trait_dispatch {
            // the evidence words trail the real arguments (one per the
            // body's runtime demands, then the solved instance), so the
            // uop names the real-argument count and the callee claims
            // the rest as its trailing evidence parameters
            let real_args =
                staged.len() - 1 - self.plan.functions()[*index as usize].evidence.len();
            self.emit(Op::Callg {
                callee: kidx,
                nargs: u8::try_from(real_args).expect("argument count fits u8"),
            });
        } else if matches!(trait_dispatch, Some(TraitDispatch::Foreign { .. })) {
            // the linked body claims no evidence pairs, so
            // only the solved instance word trails the real arguments
            let real_args = staged.len() - 1;
            self.emit(Op::Callg {
                callee: kidx,
                nargs: u8::try_from(real_args).expect("argument count fits u8"),
            });
        } else if matches!(
            trait_dispatch,
            Some(TraitDispatch::Runtime { .. } | TraitDispatch::Covered { .. })
        ) {
            // a runtime-resolved site: the sentinel FuncRef names the
            // frame's evidence slot and dispatches from it; the chain's
            // tail words trail the real arguments for the serving body
            // the slot may name, staged by the dispatch itself from the
            // chain object. The member-keyed covered site reads the same
            // shape from a caller word it stored its chain index in
            let real_args = staged.len() - runtime_riders;
            self.emit(Op::Callg {
                callee: kidx,
                nargs: u8::try_from(real_args).expect("argument count fits u8"),
            });
        } else {
            self.emit(Op::Call {
                callee: kidx,
                nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
            });
        }
        self.rc.native_done(&mut self.code);
        let place = if let Some(recv) = window_receiver {
            // a collection-mutating member (`xs.push(x)`, `m.set(k, v)`,
            // `b.set(x)`) answers the receiver's post-mutation word under
            // one count — the receiver's own object at a unique count, a
            // fresh copy at a shared one. The word re-stores through the
            // receiver's window — the replaced word's count dies, the
            // slot adopting the answer's own claim — and the member's
            // result dups the post-mutation word
            let word = single(
                &self
                    .word_addrs(&recv.place, recv.ty)
                    .map_err(|err| err.respanned(callee_span))?,
                callee_span,
            )?;
            self.rc.store_over(&mut self.code, &[word.slot]);
            self.emit(Op::Mov {
                dst: Slot::body(word.slot),
                src: Slot::overlay(0),
            });
            self.rc.produced(word.slot);
            let base = self.alloc(&[SlotType::Ref])?;
            self.emit(Op::Mov {
                dst: Slot::body(base),
                src: Slot::body(word.slot),
            });
            self.rc.duped(&mut self.code, base, word.slot);
            Place {
                base,
                shape: PlaceShape::Word(SlotType::Ref),
            }
        } else {
            let place = self.result_place(ty, &result_words, callee_span)?;
            // a known-function callee's fn-typed result is the scalar its own
            // provenance proved (a factory's result classifies Ref instead),
            // so the result word joins the provenance oracle and widens into
            // a re-storable slot like a named fn value
            if *result_words == [SlotType::Fn] && matches!(target, Callee::Local(_)) {
                self.scalar_fn_words.insert(place.base);
            }
            place
        };
        if in_place_tail {
            // the in-place tail call (a non-root native or generic tail,
            // a local tail staging a closure into a callable-defaulted
            // parameter, or a tail staging a borrowed deinit-carrying
            // argument): the tail position returns the call's result,
            // the post-call flush settles the borrow windows, and the
            // return's exit drops flush every other count the frame owes —
            // the borrowed value's claim firing there, after the callee's
            // read, is the shape's whole point
            self.emit_return(&place, ty, e.span())?;
            // an unreachable marker place; no code follows the return
            return Ok(Place {
                base: 0,
                shape: PlaceShape::Word(SlotType::Raw),
            });
        }
        Ok(place)
    }

    /// The callable-value stub's whole body: the one bound CALL over the
    /// stubbed extern, the frame's parameters staging verbatim and the
    /// answer returning. The validation runs the direct call's own seam
    /// (the callee resolution), so an out-of-slice signature refuses
    /// naming the minting site before any run starts. A call THROUGH
    /// the value inside a pooled child judges by this body's CALL —
    /// the plain fork pool's snapshot strips the bound tier, so it
    /// refuses like a world op; the multithread executor's host-shadow
    /// bounce re-enters it host-side, per item.
    pub(in crate::func) fn emit_bound_stub_body(
        &mut self,
        stub: &BoundStub,
    ) -> Result<(), LowerError> {
        let sig = self
            .analyzed
            .decls
            .fns
            .get(&stub.def)
            .expect("the stub names its own extern");
        let bind = sig
            .bind
            .clone()
            .expect("the stub mints only over a bound declaration");
        let Callee::Bound { def, index } = self.bound_callee(stub.def, &bind, stub.site)? else {
            unreachable!("the bound callee resolution answers bound");
        };
        let param_tys: &[Ty] = &stub.params;
        let ret = stub.ret;
        // stage: every parameter's own words move into the overlay in
        // order — the exact span a direct call stages for the same
        // argument shapes, the extern's declared modes owning the spends
        let mut staged: Vec<SlotType> = Vec::new();
        let mut counted: Vec<bool> = Vec::new();
        let mut consuming_word: Vec<bool> = Vec::new();
        let mut moves: Vec<(usize, u8)> = Vec::new();
        self.rc.native_open();
        for (at, ty) in param_tys.iter().enumerate() {
            let param = &sig.params[at];
            let place = self
                .binders
                .get(&param.span)
                .cloned()
                .expect("the stub bound its parameters");
            let consuming = matches!(param.mode, ds_parse::ParamMode::Consume(_));
            for addr in self
                .word_addrs(&place, *ty)
                .map_err(|err| err.respanned(stub.site))?
            {
                moves.push((staged.len(), addr.slot));
                staged.push(addr.slot_ty);
                // only a Ref word carries a count to the hand-off: a Raw
                // scalar (the opaque handle's key word) has none, and
                // counting it would eat the consuming claim anchor's
                // spend below behind a no-op window read
                counted.push(addr.slot_ty == SlotType::Ref);
                consuming_word.push(consuming);
            }
        }
        self.guard_staged_count(staged.len())?;
        let result_words = self
            .callee_result_words(Callee::Bound { def, index }, None, ret)
            .map_err(|err| err.respanned(stub.site))?;
        self.overlay_site(&staged, &result_words);
        for (at, (index, slot)) in moves.iter().enumerate() {
            self.emit(Op::Mov {
                dst: Slot::overlay(u8::try_from(*index).expect("overlay word fits u8")),
                src: Slot::body(*slot),
            });
            if counted[at] {
                // a staged Ref: the bound call is a transient borrow
                // window that never dups, the flush decs after the CALL
                self.rc.staged_native(*slot, false);
            } else if consuming_word[at] && self.rc.claim_base_of(*slot).is_some() {
                // a consuming scalar claim anchor (a moved opaque
                // handle): the spend rides the staging, the foreign
                // side owning the one close
                self.rc.staged_move(&mut self.code, *slot);
            }
        }
        let kidx = self.pool(self.funcref_const(Callee::Bound { def, index }));
        self.emit(Op::Call {
            callee: kidx,
            nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
        });
        self.rc.native_done(&mut self.code);
        let place = self.result_place(ret, &result_words, stub.site)?;
        self.emit_return(&place, ret, stub.site)
    }

    /// Stages one call's argument span: the recorded body words move into
    /// the overlay in argument order.
    pub(super) fn stage_moves(&mut self, moves: &[(usize, u8)]) {
        for &(index, slot) in moves {
            self.emit(Op::Mov {
                dst: Slot::overlay(u8::try_from(index).expect("overlay word fits u8")),
                src: Slot::body(slot),
            });
        }
    }
}
