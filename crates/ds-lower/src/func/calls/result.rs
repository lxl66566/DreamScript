//! Call results: the native-result shapers that build a callee's answer
//! span (fallible overlays, classed unions, keyed answers, the `ok`/`err`
//! arms) and the callee plan queries they read.

use super::*;
use crate::place::Fork;

impl FnLower<'_, '_, '_> {
    /// One member payload's gather from the flat overlay span into the
    /// member's claimed words (fields may claim scattered region
    /// offsets; the flat index walks the declaration order), the
    /// delivered `Ref` words' claims registering as the frame's own.
    /// `overlay_base` is the first payload word's overlay index: the
    /// tag word sits ahead of it in every staging shape.
    pub(in crate::func) fn gather_member_payload(
        &mut self,
        base: u8,
        fields: &[MemberField],
        overlay_base: usize,
    ) {
        let mut flat = 0usize;
        for field in fields {
            for (offset, slot) in field.slots.iter().enumerate() {
                let word = base + field.word + u8::try_from(offset).expect("offset fits u8");
                self.emit(Op::Mov {
                    dst: Slot::body(word),
                    src: Slot::overlay(
                        u8::try_from(overlay_base + flat + offset).expect("overlay word fits u8"),
                    ),
                });
                if *slot == SlotType::Ref {
                    self.rc.produced(word);
                }
            }
            flat += field.slots.len();
        }
    }

    /// A fallible or checked native's result span: neither platform span
    /// carries a source-level return type, so a tail call rejects, and a
    /// value-position call re-spans through its shape's dedicated path.
    pub(in crate::func) fn native_span_result(
        &mut self,
        native: &'static Native,
        ty: Ty,
        tail: bool,
        callee_span: Span,
        staged: &[SlotType],
    ) -> Result<Place, LowerError> {
        // the borrowed answer class: the element's words stand under the
        // arena's own edge, so the answer's reach is the enclosing
        // statement and it can never leave the frame
        if matches!(native.shape, NativeShape::Borrowed) {
            if tail {
                return Err(LowerError::unsupported(
                    callee_span,
                    "a tail call to a borrowed native",
                    "the answer borrows the owner's words for the enclosing statement, so it \
                     cannot ride a return; bind it and read it here instead",
                ));
            }
            return self.borrowed_native_result(native, ty, staged);
        }
        if tail {
            let (what, reason) = if matches!(
                native.shape,
                NativeShape::Fallible { .. } | NativeShape::FallibleByResultType { .. }
            ) {
                (
                    "a tail call to a fallible native",
                    "CALLT-to-fallible stays unsupported: the two-word platform span re-spans \
                     into the call's union at the call site, and the tail transfer leaves no \
                     position for it; keep the call out of tail position",
                )
            } else {
                (
                    "a tail call to a checked-read native",
                    "the ok/none span has no source-level return type; keep the call out of tail \
                     position",
                )
            };
            return Err(LowerError::unsupported(callee_span, what, reason));
        }
        if let NativeShape::Fallible {
            payload,
            fail_payload,
            family,
        } = native.shape
        {
            let spelling = crate::native::failure_spelling(family);
            return self.fallible_native_result(
                native,
                ty,
                payload,
                fail_payload,
                spelling.err_prefix,
                spelling.classes,
                staged,
            );
        }
        if let NativeShape::FallibleByResultType {
            fail_payload,
            family,
        } = native.shape
        {
            let spelling = crate::native::failure_spelling(family);
            return self.keyed_native_result(native, ty, fail_payload, spelling.classes, staged);
        }
        // a builtin checked read (`read_line`, `env`, the str probes)
        // names no container receiver: the element derives from the
        // result union's members minus the miss side
        self.checked_native_result(Callee::Builtin(native), ty, None, staged, staged.len())
    }

    /// One borrowed native call: the answer's words are the call's own result
    /// type's span, staged with no count moved. The words stand under the
    /// owner that read them (the arena's own edge on the element), so the
    /// placement classifies every word borrowed — no acquire, no death — and
    /// the answer's reach is the enclosing statement, which ends at the first
    /// `mut` window over that owner.
    pub(in crate::func) fn borrowed_native_result(
        &mut self,
        native: &'static Native,
        ty: Ty,
        staged: &[SlotType],
    ) -> Result<Place, LowerError> {
        // a deinit-carrying answer has no death position inside the borrow's
        // reach (the words carry no claim of their own), so it keeps its own
        // refusal rather than dropping its hook silently. The claimed held
        // value's read seam is the exception: `box_read`'s answer is the
        // claimed span by design — no claim registers, and the container's
        // hook fact fires at the container's own death, so the answer's
        // limited reach is the claim's carrier
        let claims = self.deinit_claims(ty, no_span())?;
        if native.name != "box_read" && !claims.is_empty() {
            return Err(LowerError::unsupported(
                no_span(),
                "a deinit-carrying borrowed answer",
                "a borrowed word carries no claim of its own, so the value's hook has no death \
                 position inside the statement the borrow's reach ends at; keep the element out \
                 of the reference's answer",
            ));
        }
        let result_words = self.shapes.words(ty)?.to_vec();
        self.guard_staged_count(staged.len().max(result_words.len()))?;
        self.overlay_site(staged, &result_words);
        let kidx = self.pool(self.call_const(Callee::Builtin(native), &result_words));
        self.emit(Op::Call {
            callee: kidx,
            nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
        });
        self.rc.native_done(&mut self.code);
        let base = self.alloc(&result_words)?;
        for (index, _) in result_words.iter().enumerate() {
            self.emit(Op::Mov {
                dst: Slot::body(base + u8::try_from(index).expect("result width fits u8")),
                src: Slot::overlay(u8::try_from(index).expect("result word fits u8")),
            });
        }
        // A claim-carrying answer stays borrowed beside the Ref/Raw word spellings: the
        // answer's words hold no claim of their own (the container's hook fact owns the
        // value's death), so letting a binder register over an unmarked answer would arm a
        // second claim beside the container's and fire the hook twice. The word scan alone
        // misses a claimed span over plain scalar words; the shared window mark carries
        // every claim anchor — a guarded union claims at its member's payload word, not
        // the base.
        if !claims.is_empty()
            || result_words
                .iter()
                .any(|slot| matches!(slot, SlotType::Ref | SlotType::Raw))
        {
            self.rc_mark_borrowed(base, ty, no_span())?;
        }
        self.place_of_ty(base, ty)
    }

    /// The one-word instantiation boundary of the runtime-evidence seam:
    /// the one generic body lowers a type variable's value to a single
    /// Raw word — the stride-1 element iteration, the binder, and every
    /// nested dispatch's staging carry that one word — while a serving
    /// body claims the substituted type's whole span as its receiver,
    /// so a multi-word substitution must refuse at the entering site
    /// (where the type is concrete), never slide at runtime. The
    /// whole-span vocabulary carries width-static spans alone (concrete
    /// call sites, signature-governed answers); the variable's width
    /// never reaches the frame, so no rider shape can carry it. Reboxing
    /// stays rejected, and per-instantiation frames are the JIT
    /// specialization tier's, never the interpreter's. A shape with no
    /// lowering answer refuses at its own staging, so an error here
    /// stays an error there.
    pub(in crate::func) fn guard_one_word_instantiation(
        &mut self,
        members: &[TypeId],
        what: &'static str,
        span: Span,
    ) -> Result<(), LowerError> {
        let wide = matches!(self.shapes.member_words(members), Ok(ref words) if words.len() > 1);
        if wide {
            return Err(LowerError::unsupported(
                span,
                what,
                "the substituted type spans more than one word, while the one generic body lowers \
                 the variable's value to a single Raw word (the stride-1 element read, the \
                 binder, the nested dispatch's staging each carry that one word); reboxing stays \
                 rejected, and per-instantiation frames are the JIT specialization tier's, never \
                 the interpreter's",
            ));
        }
        Ok(())
    }

    /// A local callee's parameter word count, as its own frame layout
    /// records it (params first, one region per parameter). `None` when
    /// a parameter type has no shape; those callees keep the runtime
    /// arity check.
    /// A declared impl-member body's parameter words, from the checked
    /// binder facts keyed by each parameter's name span — the same table
    /// the body's own binding reads, so call sites and body agree.
    pub(in crate::func) fn decl_param_words(&mut self, index: u32) -> Option<Vec<SlotType>> {
        let planned = self.plan.functions().get(index as usize)?;
        // An instance's parameter words are its solved types' spans —
        // the shapes the entering site stages against, never the body's
        // variable-keyed binder facts.
        if let Some(instance) = &planned.instance {
            let mut words = Vec::with_capacity(instance.params.len());
            for ty in instance.params.iter() {
                words.extend_from_slice(&self.shapes.words(*ty).ok()?);
            }
            return Some(words);
        }
        let decl = planned.decl.clone()?;
        let mut words = Vec::with_capacity(decl.params.len());
        if planned.free_generic {
            // a ONE Raw-word body's parameters keep the caller's runtime
            // fact: a parameter over the body's own variable is the
            // wildcard word, and the kinds read from the written facts —
            // never the caller's lens, which would substitute the
            // variables away and leave the site staging its concrete
            // words against the Raw formals the slide refuses
            for param in decl.params.iter() {
                let fact = self
                    .analyzed
                    .checked
                    .binders
                    .get(&param.name.span)
                    .copied()?;
                let [only] = self.universe().members(fact.ty) else {
                    words.extend_from_slice(&self.shapes.words(fact.ty).ok()?);
                    continue;
                };
                if self.shapes.is_var_atom(*only) {
                    words.push(SlotType::Raw);
                } else {
                    words.extend_from_slice(&self.shapes.words(fact.ty).ok()?);
                }
            }
            return Some(words);
        }
        for param in decl.params.iter() {
            // the belt cannot fire on this path — a declared body other
            // than an instance lowers over no substitution — so the
            // lens failure folds into the `None` this reader's callers
            // already treat as "no static words"
            let fact = self.binder_fact(param.name.span).ok()??;
            words.extend_from_slice(&self.shapes.words(fact.ty).ok()?);
        }
        Some(words)
    }

    /// A local callee's per-parameter checked types, when its signature
    /// is static: a declared body's parameters come from the checked
    /// binder facts keyed by each parameter's name span, a def's from
    /// its recorded signature. `None` keeps the runtime arity check;
    /// the lens belt's refusal names a construct and stays loud, never
    /// folding into the `None`.
    pub(in crate::func) fn callee_param_types(
        &mut self,
        index: u32,
    ) -> Result<Option<Vec<Ty>>, LowerError> {
        let Some(planned) = self.plan.functions().get(index as usize) else {
            return Ok(None);
        };
        // An instance's parameter types are its solved ones — concrete
        // handles the call site re-spans its arguments against.
        if let Some(instance) = &planned.instance {
            return Ok(Some(instance.params.to_vec()));
        }
        // A ONE Raw-word body's parameter types read as written, never
        // through the caller's lens: the body lowers over the written
        // variables' Raw words, so a variable parameter keeps its
        // variable type (the site's one-word boundary and Raw staging
        // own it) while a wider written parameter — a union head —
        // re-spans the member argument into its whole region
        if planned.free_generic {
            let Some(decl) = &planned.decl else {
                return Ok(None);
            };
            return Ok(decl
                .params
                .iter()
                .map(|param| {
                    self.analyzed
                        .checked
                        .binders
                        .get(&param.name.span)
                        .copied()
                        .map(|fact| fact.ty)
                })
                .collect());
        }
        if let Some(decl) = &planned.decl {
            return Ok(decl
                .params
                .iter()
                .map(|param| {
                    self.binder_fact(param.name.span)
                        .ok()
                        .flatten()
                        .map(|fact| fact.ty)
                })
                .collect());
        }
        let Some(def) = planned.def else {
            return Ok(None);
        };
        // the belt stays loud on this def read: a monomorphic callee's
        // signature names no variable of the body being lowered, so an
        // Err names a construct to report, not a static-read miss
        let Some(fn_ty) = self.def_type(def)? else {
            return Ok(None);
        };
        let Some((params, _)) = fn_sig_of(self.universe(), fn_ty) else {
            return Ok(None);
        };
        Ok(Some(params.to_vec()))
    }

    /// The declared parameter modes of one planned function (a declared
    /// body's or a lambda's own parameters, a def's recorded signature, a
    /// bound stub's extern declaration):
    /// a consuming (`move`) parameter's staging forwards its argument's
    /// count and any deinit claim — the checker's forced move makes
    /// the death test true at exactly that use. `None` when the body's
    /// parameters are not statically readable here.
    pub(in crate::func) fn planned_param_modes(
        &self,
        index: u32,
    ) -> Option<Vec<ds_parse::ParamMode>> {
        let planned = self.plan.functions().get(index as usize)?;
        if let Some(decl) = &planned.decl {
            return Some(decl.params.iter().map(|param| param.mode).collect());
        }
        if let Some(def) = planned.def {
            let sig = self.analyzed.decls.fns.get(&def)?;
            return Some(sig.params.iter().map(|param| param.mode).collect());
        }
        if let Some(stub) = &planned.bound_stub {
            // a bound stub's skeleton lambda names no parameters: the
            // stubbed extern's declared signature owns the modes, the
            // callee exactly known at compile time
            if let Some(sig) = self.analyzed.decls.fns.get(&stub.def) {
                return Some(sig.params.iter().map(|param| param.mode).collect());
            }
        }
        if let Expr::Lambda { params, .. } = &*planned.lambda {
            return Some(params.iter().map(|param| param.mode).collect());
        }
        None
    }

    /// Whether the parameter at one written-argument position consumes
    /// its argument (`move` mode): the callee is a planned body (a
    /// local callee or a trait dispatch's impl body), a runtime
    /// dispatch through the trait member's declared signature (impl
    /// bodies agree with the declaration), or a bound extern reading
    /// its own declared signature — the consuming hand-off spends the
    /// staged claim at the call. Natives carry no modes, and a position
    /// with no readable mode borrows.
    pub(in crate::func) fn consuming_args(
        &self,
        target: Callee,
        dispatch: Option<&TraitDispatch>,
        args: usize,
    ) -> Vec<bool> {
        let modes: Option<Vec<ds_parse::ParamMode>> = match target {
            Callee::Local(index) => self.planned_param_modes(index),
            Callee::Foreign { def: Some(def), .. } | Callee::Bound { def, .. } => self
                .analyzed
                .decls
                .fns
                .get(&def)
                .map(|sig| sig.params.iter().map(|param| param.mode).collect()),
            Callee::Foreign { def: None, .. } | Callee::Evidence(_) => match dispatch {
                Some(TraitDispatch::Runtime { method, .. }) => self
                    .analyzed
                    .decls
                    .members
                    .get(method)
                    .map(|sig| sig.params.iter().map(|param| param.mode).collect()),
                Some(TraitDispatch::Covered { call }) => self
                    .analyzed
                    .decls
                    .members
                    .get(&call.method)
                    .map(|sig| sig.params.iter().map(|param| param.mode).collect()),
                Some(TraitDispatch::Foreign {
                    call: TraitCall { method, .. },
                    ..
                }) => self
                    .analyzed
                    .decls
                    .members
                    .get(method)
                    .map(|sig| sig.params.iter().map(|param| param.mode).collect()),
                Some(TraitDispatch::InherentForeign { method, .. }) => self
                    .analyzed
                    .decls
                    .inherent
                    .get(method)
                    .map(|sig| sig.params.iter().map(|param| param.mode).collect()),
                _ => None,
            },
            Callee::Builtin(_) | Callee::Generic(_) => None,
        };
        match modes {
            Some(modes) => (0..args)
                .map(|index| matches!(modes.get(index), Some(ds_parse::ParamMode::Consume(_))))
                .collect(),
            None => vec![false; args],
        }
    }

    pub(in crate::func) fn callee_param_words(
        &mut self,
        index: u32,
    ) -> Result<Option<usize>, LowerError> {
        let Some(planned) = self.plan.functions().get(index as usize) else {
            return Ok(None);
        };
        if planned.decl.is_some() {
            return Ok(self.decl_param_words(index).map(|words| words.len()));
        }
        let Some(def) = planned.def else {
            return Ok(None);
        };
        // the belt stays loud on this def read, exactly as on the types
        // probe: an Err names a construct to report, not a static-read
        // miss
        let Some(fn_ty) = self.def_type(def)? else {
            return Ok(None);
        };
        let Some((params, _)) = fn_sig_of(self.universe(), fn_ty) else {
            return Ok(None);
        };
        let mut total = 0;
        for ty in params {
            let Some(words) = self.shapes.words(*ty).ok() else {
                return Ok(None);
            };
            total += words.len();
        }
        Ok(Some(total))
    }

    /// Whether one planned function's tail expression is a capturing
    /// lambda — a factory: its fn-typed result is the closure word the
    /// tail constructs, so a caller of it classifies the result slot Ref.
    pub(in crate::func) fn tail_builds_a_closure(&self, index: u32) -> bool {
        let Expr::Lambda { body, .. } = &*self.plan.functions()[index as usize].lambda else {
            return false;
        };
        let mut tail = &**body;
        loop {
            match tail {
                Expr::Paren { inner, .. } => tail = inner,
                // a declared fn's body is a block; only the lone
                // expression tail keeps the provenance pure
                Expr::Block(block) => match block.stmts.split_last() {
                    Some((
                        Stmt {
                            kind: StmtKind::Expr(e),
                            ..
                        },
                        [],
                    )) => tail = e,
                    _ => return false,
                },
                _ => break,
            }
        }
        let Expr::Lambda { .. } = tail else {
            return false;
        };
        let res = &self.analyzed.resolutions[tail.span().file.as_u32() as usize];
        let binder_ty = |span: Span| self.capture_binder_ty(span);
        !collect_captures(tail, res, &binder_ty).is_empty()
    }

    /// The result word types a callee's return lands on the overlay as.
    /// A generic's instance-keyed result reads its word kind from the
    /// minted receiver instance (the gate already proved it is one the
    /// body implements), and a result-type-keyed one reads it from the
    /// call's own checked result type (`ty` — the folded element type
    /// `reduce` answers).
    pub(in crate::func) fn callee_result_words(
        &mut self,
        target: Callee,
        instance: Option<BuiltinInstance>,
        ty: Ty,
    ) -> Result<SpanWords, LowerError> {
        match target {
            Callee::Builtin(native) => match native.shape {
                NativeShape::Total(slot) => Ok(Rc::from([slot])),
                // call_impl routes fallible and checked natives through
                // their own tag-test paths; this generic copy never sees
                // them
                NativeShape::Fallible { .. } => Err(mismatch("a fallible native result")),
                NativeShape::Checked => Err(mismatch("a checked-read native result")),
                NativeShape::TotalByInstance => Err(mismatch("an instance-keyed native result")),
                // the call's own checked result type's words (`chan_recv`
                // answering the payload type's one word), and the tag-less
                // total's (`arena_ref`'s two-slot mint, no discriminant)
                NativeShape::TotalByResultType | NativeShape::TaglessTotal => self.shapes.words(ty),
                // call_impl routes the keyed fallible span through its
                // own re-span path; this generic copy never sees it
                NativeShape::FallibleByResultType { .. } => {
                    Err(mismatch("a fallible native result"))
                },
                // a borrowed answer stages its words without a discriminant
                // too, but its classification rides `native_span_result`
                NativeShape::Borrowed => Err(mismatch("a borrowed native result")),
            },
            Callee::Generic(generic) => match generic.shape {
                NativeShape::Total(slot) => Ok(Rc::from([slot])),
                NativeShape::TotalByInstance => match instance {
                    Some(BuiltinInstance::Int) => Ok(Rc::from([SlotType::I64])),
                    Some(BuiltinInstance::Float) => Ok(Rc::from([SlotType::F64])),
                    _ => Err(mismatch("an instance-keyed generic result")),
                },
                // the tag-less total answers the call's own result
                // type's words with no discriminant (partition's
                // two-list tuple: two Ref words the destructuring binds)
                NativeShape::TotalByResultType | NativeShape::TaglessTotal => self.shapes.words(ty),
                NativeShape::Fallible { .. }
                | NativeShape::Checked
                | NativeShape::Borrowed
                | NativeShape::FallibleByResultType { .. } => {
                    Err(mismatch("a generic builtin result"))
                },
            },
            Callee::Evidence(_) | Callee::Foreign { .. } | Callee::Bound { .. } => {
                self.shapes.words(ty)
            },
            Callee::Local(index) => {
                let planned = &self.plan.functions()[index as usize];
                if planned.free_generic {
                    // the ONE body returns the type variable's single
                    // Raw word, so the site's solved answer must span
                    // one word too when the declared return is the
                    // variable — the same boundary the arguments guard
                    // (a trait's declared default body carries its solved
                    // return on the plan entry; no def signature names it)
                    let words = self.shapes.words(ty)?;
                    let declared = match planned.def {
                        Some(def) => self
                            .def_type(def)?
                            .and_then(|fn_ty| fn_sig_of(self.universe(), fn_ty))
                            .map(|(_, ret)| ret),
                        None => None,
                    }
                    .or(planned.ret);
                    if declared.is_some_and(|ret| self.is_var_ty(ret)) {
                        self.guard_one_word_instantiation(
                            self.members(ty),
                            "a generic call's result",
                            no_span(), // re-pointed at the call site
                        )?;
                    }
                    return Ok(words);
                }
                if let Some(ret) = planned.ret {
                    let words = self.shapes.words(ret)?;
                    if *words == [SlotType::Fn] && self.tail_builds_a_closure(index) {
                        return Ok(Rc::from([SlotType::Ref]));
                    }
                    return Ok(words);
                }
                let fn_ty = match planned.def {
                    Some(def) => self.def_type(def)?,
                    None => self.val(planned.lambda.span()).ok().map(|val| val.ty),
                }
                .ok_or_else(|| mismatch("a callee signature"))?;
                let Some((_, ret)) = fn_sig_of(self.universe(), fn_ty) else {
                    return Err(mismatch("a callee signature"));
                };
                let words = self.shapes.words(ret)?;
                // A factory's fn-typed result is the closure its tail
                // lambda constructs — the one provenance this frame can
                // prove from the callee alone. Every other fn-typed
                // result keeps the scalar classification (a closure
                // returned through such a callee traps at the call — the
                // recorded return-flow seam).
                if *words == [SlotType::Fn] && self.tail_builds_a_closure(index) {
                    return Ok(Rc::from([SlotType::Ref]));
                }
                Ok(words)
            },
        }
    }

    /// One fallible native call: the two-word platform span (discriminant
    /// at overlay word 0, payload at word 1) lands like any call result.
    /// The success-typed union spelling types the call site as the
    /// failure union itself (`string | io_err`, `int | parse_err`, or a
    /// deinit-carrying handle member beside its class set), so the span
    /// re-spans into it per member over the error-class mapping
    /// ([`fn classed_native_union`](Self::classed_native_union)); a total
    /// spelling (a row such as `http_get`, or a file-owned extern
    /// declaring the success type alone) extracts the
    /// payload into the call's result temp, and failure prints
    /// `<prefix><detail>` through println and halts on the discriminant
    /// — the stand-in for the unhandled-failure handler the `error`
    /// row has no source syntax for.
    pub(in crate::func) fn fallible_native_result(
        &mut self,
        native: &'static Native,
        ty: Ty,
        payload: SlotType,
        fail_payload: SlotType,
        err_prefix: &'static str,
        classes: &'static [(u8, &'static str)],
        staged: &[SlotType],
    ) -> Result<Place, LowerError> {
        if matches!(&*self.shapes.shape(ty)?, Shape::Union(_)) {
            let shape = self.shapes.shape(ty)?;
            let Shape::Union(u) = &*shape else {
                unreachable!("the union shape matched above")
            };
            let class_members = self.class_members_of(u, fail_payload, classes)?;
            let success = self.static_success_plan(u, &class_members, payload)?;
            return self.classed_native_union(
                native,
                ty,
                &[payload],
                success,
                fail_payload,
                classes,
                staged,
            );
        }
        self.fallible_total_result(native, ty, payload, fail_payload, err_prefix, staged)
    }

    /// A statically-payloaded fallible native's success plan: exactly
    /// one member outside the class set carrying the native's one
    /// payload word, or the unit value over the native's inert unit
    /// word (`net_send`'s `()`).
    pub(in crate::func) fn static_success_plan(
        &self,
        u: &UnionShape,
        class_members: &[(u8, MemberShape)],
        payload: SlotType,
    ) -> Result<SuccessShape, LowerError> {
        let is_class = |atom: TypeId| {
            class_members
                .iter()
                .any(|(_, member): &(u8, MemberShape)| member.atom == atom)
        };
        let mut success: Vec<&MemberShape> = u
            .members
            .iter()
            .filter(|member| !is_class(member.atom))
            .filter(|member| member.fields.len() == 1 && member.fields[0].slot() == payload)
            .collect();
        if success.is_empty() && payload == SlotType::I64 {
            success = u
                .members
                .iter()
                .filter(|member| !is_class(member.atom))
                .filter(|member| self.is_unit_member(member.atom))
                .collect();
        }
        let [ok] = success.as_slice() else {
            return Err(LowerError::unsupported(
                no_span(),
                "a fallible native call",
                "the union's success member must be exactly the native's one payload word, or the \
                 unit value over the native's inert unit word",
            ));
        };
        Ok(match ok.fields.as_slice() {
            [field] => SuccessShape::Payload {
                atom: ok.atom,
                fields: vec![field.clone()],
            },
            _ => SuccessShape::Bare { atom: ok.atom },
        })
    }

    /// The total spelling of a fallible native's span: extracts the
    /// payload into the call's result temp, and failure prints
    /// `<prefix><detail>` through println and halts on the discriminant.
    /// The failure detail is the span's word 1: the message `Ref` of an
    /// io/net class, or the parse reader's position `I64`, rendered
    /// through the `str_int` native before the concatenation.
    pub(in crate::func) fn fallible_total_result(
        &mut self,
        native: &'static Native,
        ty: Ty,
        payload: SlotType,
        fail_payload: SlotType,
        err_prefix: &'static str,
        staged: &[SlotType],
    ) -> Result<Place, LowerError> {
        if *self.shapes.words(ty)? != [payload] {
            return Err(LowerError::unsupported(
                no_span(),
                "a fallible native call",
                "the checked result type's words and the native's payload disagree; list values \
                 have no runtime shape",
            ));
        }
        self.overlay_fallible(staged, payload, fail_payload);
        let kidx = self.pool(self.funcref_const(Callee::Builtin(native)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
        });
        self.rc.native_done(&mut self.code);
        let ok_lbl = self.label();
        let fail_lbl = self.label();
        let cond = self.temp_word(SlotType::Bool)?;
        self.emit(Op::TagTest {
            dst: Slot::body(cond),
            src: Slot::overlay(0),
            tag: PLATFORM_IO_OK,
        });
        self.emit(Op::Jmpif {
            cond: Slot::body(cond),
            target: ok_lbl,
        });
        self.bind_label(fail_lbl);
        let discriminant = self.temp_word(SlotType::Tag)?;
        self.emit(Op::Mov {
            dst: Slot::body(discriminant),
            src: Slot::overlay(0),
        });
        let prefix = self.temp_word(SlotType::Ref)?;
        let kidx = self.pool_str(err_prefix);
        self.kstr(prefix, kidx);
        let message = self.temp_word(SlotType::Ref)?;
        if fail_payload == SlotType::Ref {
            self.emit(Op::Mov {
                dst: Slot::body(message),
                src: Slot::overlay(1),
            });
            self.rc.produced(message);
        } else {
            // the parse reader's failure word is the position `I64`:
            // render it through the str_int native before concatenating
            self.emit(Op::Mov {
                dst: Slot::overlay(0),
                src: Slot::overlay(1),
            });
            let render = crate::native::lookup("str_int").expect("the int renderer is covered");
            let kidx = self.pool(self.funcref_const(Callee::Builtin(render)));
            self.rc.native_open();
            self.emit(Op::Call {
                callee: kidx,
                nargs: 1,
            });
            self.rc.native_done(&mut self.code);
            self.emit(Op::Mov {
                dst: Slot::body(message),
                src: Slot::overlay(0),
            });
            self.rc.produced(message);
        }
        let text = self.temp_word(SlotType::Ref)?;
        self.emit(Op::Data {
            op: DataOp::StrCat,
            dst: Slot::body(text),
            lhs: Slot::body(prefix),
            rhs: Slot::body(message),
        });
        self.rc.read(&mut self.code, &[prefix, message]);
        self.rc.produced_strcat(text);
        self.emit(Op::Mov {
            dst: Slot::overlay(0),
            src: Slot::body(text),
        });
        self.rc.native_open();
        self.rc.staged_native(text, false);
        let println = crate::native::lookup("println").expect("the console native is covered");
        let kidx = self.pool(self.funcref_const(Callee::Builtin(println)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: 1,
        });
        self.rc.native_done(&mut self.code);
        // program end: HALT keeps its references — the heap dies whole
        self.emit(Op::Halt {
            slot: Slot::body(discriminant),
        });
        self.bind_label(ok_lbl);
        let base = self.alloc(&[payload])?;
        self.emit(Op::Mov {
            dst: Slot::body(base),
            src: Slot::overlay(1),
        });
        if payload == SlotType::Ref {
            self.rc.produced(base);
        }
        let shape = match &*self.shapes.shape(ty)? {
            Shape::Word(slot) => PlaceShape::Word(*slot),
            _ => PlaceShape::Span(ty),
        };
        Ok(Place { base, shape })
    }

    /// The unit-value member: the arity-0 tuple atom — the `()` of
    /// a classed fallible native's unit-word success member, distinct
    /// from the payload-less class members (the unit tags).
    pub(in crate::func) fn is_unit_member(&self, atom: TypeId) -> bool {
        matches!(
            self.universe().atom_decl(atom),
            Ok(decl) if matches!(&decl.kind, AtomKind::Tuple(elements) if elements.is_empty())
        )
    }

    /// One fallible native call over the success-typed union spelling:
    /// the checked call type is the failure union itself (`string |
    /// io_err`, `int | parse_err`), so the two-word platform span
    /// re-spans into it — success constructs the union's success value
    /// per [`SuccessShape`] (a deinit-carrying success member anchors its
    /// one claim at the join, its tag guard spending the band on every
    /// class arm), failure the class member the discriminant's
    /// error-class mapping names (each discriminant paired with the
    /// ambient failure-taxonomy member it lands on; a bare member adopts
    /// no word, a one-field member adopts word 1 as its payload — the
    /// `io_other`/`net_other` message `Ref`, the `parse_err` position
    /// `I64` — and a member whose payload word carries string fields
    /// after it adopts word 1 and defaults the strings empty: the parse
    /// position beside the member path). The union must carry every
    /// class member plus exactly one
    /// success member holding the native's one payload word (the unit
    /// value over the native's inert unit word, `net_send`'s `()`) —
    /// except a result-type-keyed native, whose success members are the
    /// union's own non-class members (the timer race answering a
    /// tag-only union over its deadline member). The payload rides the
    /// span channel's shape: one word per success word after the
    /// discriminant (`slots 1 ..= n`), a statically-payloaded native's
    /// single word or a wider answer's whole word span. The same
    /// span-to-union discipline the checked reads use
    /// ([`fn checked_native_result`](Self::checked_native_result)). A
    /// bare class member's native-born message count dies inside its
    /// failure arm; a scalar failure word is inert.
    pub(in crate::func) fn classed_native_union(
        &mut self,
        native: &'static Native,
        ty: Ty,
        payload_words: &[SlotType],
        success: SuccessShape,
        fail_payload: SlotType,
        classes: &'static [(u8, &'static str)],
        staged: &[SlotType],
    ) -> Result<Place, LowerError> {
        let shape = self.shapes.shape(ty)?;
        let Shape::Union(u) = &*shape else {
            return Err(mismatch("a fallible native's union result"));
        };
        // the class members the mapping names, each bare or carrying
        // the failure payload's word (string fields after it — the
        // parse member path — defaulting empty)
        let class_members = self.class_members_of(u, fail_payload, classes)?;
        let success_len = match success {
            SuccessShape::Payload { .. } | SuccessShape::Bare { .. } => 1,
            SuccessShape::Adopt => {
                // a tag-only union answer: every non-class member is a
                // success member by construction
                u.members.len() - class_members.len()
            },
        };
        if success_len + class_members.len() != u.members.len() {
            return Err(LowerError::unsupported(
                no_span(),
                "a fallible native call",
                "the union must be exactly the success member plus the failure taxonomy's class \
                 members; a wider union has no member mapping for the native's failure classes",
            ));
        }
        let mut result_words = Vec::with_capacity(1 + payload_words.len());
        result_words.push(SlotType::Tag);
        result_words.extend_from_slice(payload_words);
        self.guard_staged_count(staged.len().max(result_words.len()))?;
        self.overlay_site(staged, &result_words);
        // the failure path lands its class payload in word 1 — a Ref
        // message for the io/net classes, a position I64 for the parse
        // reader — so the word's classification mixes
        self.overlay_len = self.overlay_len.max(2);
        if self.overlay.len() < self.overlay_len {
            self.overlay.resize(self.overlay_len, HashSet::new());
        }
        self.overlay[1].insert(fail_payload);
        let kidx = self.pool(self.call_const(Callee::Builtin(native), &result_words));
        self.emit(Op::Call {
            callee: kidx,
            nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
        });
        self.rc.native_done(&mut self.code);
        let result = self.temp_span(ty)?;
        let ok_lbl = self.label();
        let join = self.label();
        let cond = self.temp_word(SlotType::Bool)?;
        self.emit(Op::TagTest {
            dst: Slot::body(cond),
            src: Slot::overlay(0),
            tag: PLATFORM_IO_OK,
        });
        self.emit(Op::Jmpif {
            cond: Slot::body(cond),
            target: ok_lbl,
        });
        // path-fork dispatch: every class but the last jumps to its own
        // arm, the last class is the fall-through failure
        let total = class_members.len();
        let mut class_lbls = Vec::with_capacity(total.saturating_sub(1));
        for (tag, _) in &class_members[..total.saturating_sub(1)] {
            let cond = self.temp_word(SlotType::Bool)?;
            self.emit(Op::TagTest {
                dst: Slot::body(cond),
                src: Slot::overlay(0),
                tag: *tag,
            });
            let lbl = self.label();
            class_lbls.push(lbl);
            self.emit(Op::Jmpif {
                cond: Slot::body(cond),
                target: lbl,
            });
        }
        // the failure arms in code order: the fall-through last class
        // first, then every earlier class at its dispatch label
        let base = self.rc.save();
        let mut arm_jmps: Vec<usize> = Vec::with_capacity(total);
        let mut arm_states: Vec<Fork> = Vec::with_capacity(total);
        for (index, (_, member)) in class_members.iter().enumerate().rev() {
            if index != total - 1 {
                self.bind_label(class_lbls[index]);
            }
            let tag = self.shapes.tag_id(member.atom)?;
            self.emit(Op::TagNew {
                dst: Slot::body(result.base),
                tag,
            });
            self.zero_init_member(result.base, &u.words, &member.fields)?;
            match member.fields.as_slice() {
                // the class's own payload word: the message Ref or the
                // position I64, adopted off the overlay into the field
                [field] => {
                    self.emit(Op::Mov {
                        dst: Slot::body(result.base + field.word),
                        src: Slot::overlay(1),
                    });
                    if field.slot() == SlotType::Ref {
                        self.rc.produced(result.base + field.word);
                    }
                },
                // the class's payload word with string members after
                // it: the parse position adopted off the overlay, the
                // trailing strings — the member path — defaulting empty
                // where the platform span carries none
                [field, rest @ ..] if rest.iter().all(|f| f.slot() == SlotType::Ref) => {
                    self.emit(Op::Mov {
                        dst: Slot::body(result.base + field.word),
                        src: Slot::overlay(1),
                    });
                    if field.slot() == SlotType::Ref {
                        self.rc.produced(result.base + field.word);
                    }
                    for extra in rest {
                        let kidx = self.pool_str("");
                        self.kstr(result.base + extra.word, kidx);
                    }
                },
                // a bare member: the native-born message count has no
                // member field to live in, so it dies inside the arm
                _ => {
                    if fail_payload == SlotType::Ref {
                        let message = self.temp_word(SlotType::Ref)?;
                        self.emit(Op::Mov {
                            dst: Slot::body(message),
                            src: Slot::overlay(1),
                        });
                        self.rc.produced(message);
                        self.rc.discard(&mut self.code, &[message]);
                    }
                },
            }
            arm_jmps.push(self.code.len());
            arm_states.push(self.rc.take());
            self.emit(Op::Jmp { target: join });
            self.rc.restore(base.clone());
        }
        self.bind_label(ok_lbl);
        match success {
            SuccessShape::Payload { atom, fields } => {
                let tag = self.shapes.tag_id(atom)?;
                self.emit(Op::TagNew {
                    dst: Slot::body(result.base),
                    tag,
                });
                self.zero_init_member(result.base, &u.words, &fields)?;
                self.gather_member_payload(result.base, &fields, 1);
            },
            SuccessShape::Bare { atom } => {
                // a bare member (a unit value over the native's inert
                // unit word, or a bare tag): the span's payload word
                // stays unread
                let tag = self.shapes.tag_id(atom)?;
                self.emit(Op::TagNew {
                    dst: Slot::body(result.base),
                    tag,
                });
                self.zero_init_member(result.base, &u.words, &[])?;
            },
            SuccessShape::Adopt => {
                // a multi-atom answer: the racer's answer span is
                // already the union's own value — its tag names the
                // member, its region the member's words — so every word
                // copies verbatim with no re-span
                for (index, slot) in u.words.iter().enumerate() {
                    let word = result.base + u8::try_from(index).expect("span width fits u8");
                    self.emit(Op::Mov {
                        dst: Slot::body(word),
                        src: Slot::overlay(u8::try_from(1 + index).expect("overlay word fits u8")),
                    });
                    if *slot == SlotType::Ref {
                        self.rc.produced(word);
                    }
                }
            },
        }
        let arm_ok = self.rc.take();
        let mut arms: Vec<(Fork, bool)> =
            arm_states.into_iter().map(|fork| (fork, false)).collect();
        arms.push((arm_ok, false));
        let dying = self.rc.reconcile(&arms);
        // splice each failure arm's dying drops before its jump to the
        // join, compensating the shifts the earlier splices introduced
        let mut shift = 0;
        for (jmp, drops) in arm_jmps.iter().zip(&dying) {
            let mut epilogue = Vec::new();
            Placement::emit_drops(&mut epilogue, drops);
            let len = epilogue.len();
            self.splice(epilogue, jmp + shift);
            shift += len;
        }
        self.arm_epilogue(dying.last().expect("the ok arm's dying set"));
        self.bind_label(join);
        // the answer span re-spans into the result union here, so a
        // deinit-carrying success member anchors its one claim at the
        // join: the registration's tag guard spends the band on every
        // failure arm, whose class member made no handle, so no hook ever
        // names a value the construction failed to make
        if !self.deinit_claims(ty, no_span())?.is_empty() {
            let band = self.claim_site_band(result.base)?;
            self.register_claim_at(result.base, ty, band)?;
        }
        Ok(result)
    }

    /// The class members the error-class mapping names over the call's
    /// own union: each class member present by its ambient name, bare or
    /// carrying exactly the failure payload's one word.
    pub(in crate::func) fn class_members_of(
        &self,
        u: &UnionShape,
        fail_payload: SlotType,
        classes: &'static [(u8, &'static str)],
    ) -> Result<Vec<(u8, MemberShape)>, LowerError> {
        let mut class_members: Vec<(u8, MemberShape)> = Vec::new();
        for (tag, name) in classes {
            let Some(atom) = self.analyzed.decls.universe.atom_by_name(name) else {
                let _ = name;
                return Err(LowerError::unsupported(
                    no_span(),
                    "a fallible native call",
                    "the union must carry the failure taxonomy's members by their ambient names; \
                     a differently named error set has no class mapping",
                ));
            };
            let Some(member) = u.member(atom) else {
                return Err(LowerError::unsupported(
                    no_span(),
                    "a fallible native call",
                    "the union must carry the failure taxonomy's whole member set; every class \
                     member the native answers must be a member",
                ));
            };
            match member.fields.as_slice() {
                [] => {},
                [field] if field.slot() == fail_payload => {},
                // the class's failure payload word first with string
                // members after it: the parse position beside the
                // member path, the trailing strings defaulting empty
                // where the reader names none
                [field, rest @ ..]
                    if field.slot() == fail_payload
                        && rest.iter().all(|f| f.slot() == SlotType::Ref) => {},
                _ => {
                    return Err(LowerError::unsupported(
                        no_span(),
                        "a fallible native call",
                        "every class member is a bare tag, or carries the class's failure payload \
                         word first with string members after it (the *_other message, the parse \
                         position beside the member path)",
                    ));
                },
            }
            class_members.push((*tag, member.clone()));
        }
        Ok(class_members)
    }

    /// A checked-read native's result union carrying a deinit element
    /// refuses here: the ok/none span re-spans a plain deinit value with
    /// no boundary hand-off, so the element's own frame would fire the
    /// hook before the caller reads the word. The keyed answer seam
    /// (the timer race, the channel deadline twins) stays clear of this
    /// refusal: its answer crosses a fiber or channel boundary
    /// whose hand-off carries the claim, and the join's registration
    /// arms the receiver's own.
    /// The result-type-keyed answer seam keeps its DS4009 bare-tail
    /// refusal beside this one.
    pub(in crate::func) fn guard_deinit_union_answer(&mut self, ty: Ty) -> Result<(), LowerError> {
        if !self.deinit_claims(ty, no_span())?.is_empty() {
            return Err(LowerError::unsupported(
                no_span(), // re-pointed at the call site
                "a deinit-carrying union member",
                "the checked-read answer re-spans a plain deinit element with no boundary \
                 hand-off, so the element's own frame fires the hook before the caller reads the \
                 word",
            ));
        }
        Ok(())
    }

    /// A result-type-keyed fallible native's union path (the timer race,
    /// the channel deadline twins): the success members are the union's
    /// own non-class members, the payload's word span resolving from
    /// them — exactly the `reduce` keying's derivation over the call's
    /// result type, over a span instead of a bare word. A deinit-carrying
    /// member crosses like any other: the boundary hand-off carries its
    /// claim (the racer's own exit spends it, the channel's delivery
    /// adopts the receiver's registration), so one member's fields stage
    /// the flat payload words, a multi-atom answer the winner's own union
    /// span crossing verbatim behind the layout-equality check, and the
    /// join's registration arms the receiver's own hook. The shared
    /// classed machinery
    /// re-spans the winner span into the union: `?`, `.err`, and match
    /// handle the deadline through the ordinary error machinery, the
    /// `timed_out` class landing on the io taxonomy's own member so
    /// io-handling callers absorb it by set containment.
    pub(in crate::func) fn keyed_native_result(
        &mut self,
        native: &'static Native,
        ty: Ty,
        fail_payload: SlotType,
        classes: &'static [(u8, &'static str)],
        staged: &[SlotType],
    ) -> Result<Place, LowerError> {
        let shape = self.shapes.shape(ty)?;
        let Shape::Union(u) = &*shape else {
            return Err(LowerError::unsupported(
                no_span(), // re-pointed at the call site
                "a deadline call's result",
                "the call answers its success type unioned with `timed_out` and the deadline's \
                 member must be handled or propagate; a total spelling has no member for the \
                 deadline",
            ));
        };
        let class_members = self.class_members_of(u, fail_payload, classes)?;
        let is_class = |atom: TypeId| {
            class_members
                .iter()
                .any(|(_, member): &(u8, MemberShape)| member.atom == atom)
        };
        let success_members: Vec<MemberShape> = u
            .members
            .iter()
            .filter(|member| !is_class(member.atom))
            .cloned()
            .collect();
        if success_members.is_empty() {
            return Err(LowerError::unsupported(
                no_span(),
                "a fallible native call",
                "the union must be exactly the success member plus the failure taxonomy's class \
                 members; a wider union has no member mapping for the native's failure classes",
            ));
        }
        let answer: Vec<TypeId> = success_members.iter().map(|member| member.atom).collect();
        let (success, payload_words): (SuccessShape, Vec<SlotType>) =
            if let [only] = success_members.as_slice() {
                match only.fields.as_slice() {
                    // a bare member: the unit value or a bare tag over the
                    // span's inert payload word
                    [] => (SuccessShape::Bare { atom: only.atom }, vec![SlotType::I64]),
                    fields => (
                        SuccessShape::Payload {
                            atom: only.atom,
                            fields: fields.to_vec(),
                        },
                        fields
                            .iter()
                            .flat_map(|field| field.slots.iter().copied())
                            .collect(),
                    ),
                }
            } else {
                // a multi-atom answer: the winner's own tagged span crosses
                // verbatim, admitted when its tag-and-region layout equals
                // the result union's (the same atoms claiming the same
                // region words in the same order)
                let element = self.shapes.members_shape(&answer, 0)?;
                if shape_words(&element) != u.words {
                    return Err(LowerError::unsupported(
                        no_span(), // re-pointed at the call site
                        "a deadline answer's span",
                        "the answer union's own span disagrees with the call's result union; the \
                         verbatim hand-back needs the winner's tag-and-region layout to equal the \
                         result's, and a member the winner does not carry widened it",
                    ));
                }
                (SuccessShape::Adopt, u.words.clone())
            };
        // a single-atom answer hands its claim off like the multi-atom
        // adoption: the boundary crossing carries it (the racer's own exit
        // spends the claim with the words), and the shared classed seam's
        // join registration arms the receiver's own hook
        self.classed_native_union(
            native,
            ty,
            &payload_words,
            success,
            fail_payload,
            classes,
            staged,
        )
    }

    /// Records the words a fallible native's result span lands on: word 0
    /// the discriminant plus the failure handler's println argument, word
    /// 1 the success payload plus the failure class's payload (the
    /// message `Ref`, or the parse reader's position `I64` — the render
    /// staging it back through word 0 when it is the position).
    pub(in crate::func) fn overlay_fallible(
        &mut self,
        staged: &[SlotType],
        payload: SlotType,
        fail_payload: SlotType,
    ) {
        self.overlay_site(staged, &[SlotType::Tag, payload]);
        self.overlay_len = self.overlay_len.max(2);
        if self.overlay.len() < self.overlay_len {
            self.overlay.resize(self.overlay_len, HashSet::new());
        }
        self.overlay[0].insert(SlotType::Ref);
        self.overlay[0].insert(fail_payload);
        self.overlay[1].insert(fail_payload);
    }

    /// One checked-read native call (`list_get`, `map_get`, `list_first`):
    /// the ok/none span lands like a fallible native's, but neither side
    /// is a failure — it re-spans into the call's own `t | none` union:
    /// ok writes the element member with the payload's whole word span
    /// (the native channel: one overlay word per element word, a count
    /// per `Ref` word produced), none the miss member, so `?`, `.ok`,
    /// and match see an ordinary optional value. The miss member is the
    /// predeclared `none` whenever the union carries it (a bare enum
    /// case beside it belongs to the hit side), else the union's unique
    /// fieldless member — a source sentinel renamed off `none` (a user
    /// tag at the declared return) answers the same miss, the arm
    /// re-tagging with that member's own id over the platform's none tag
    /// the native wrote.
    /// The element side reads off the receiver's own element type when
    /// the call site names one (`element_ty`): the container's stride
    /// owns the runtime span, so a union element — an optional the
    /// result union flattened (`int? | none` interning as
    /// `int | none`) — rides behind the ok discriminant whole, its own
    /// tag word first, exactly the span for-iteration gathers; a checked
    /// read with no static container receiver derives the element from
    /// the result union's members minus the miss side. A one-atom
    /// element constructs its member (a tag write plus the payload
    /// words); a multi-atom element — an enum inside the optional, every
    /// case atom a member of the call's result union — hands its whole
    /// span back verbatim, the element's own tag word already naming a
    /// result member, admitted when every element member is one the
    /// result union mints and the element's own union layout equals the
    /// result union's (the same atoms claiming the same region words in
    /// the same order). The rejected index the none side carries has no
    /// member field to surface in, so it drops. The generic spelling
    /// routes the same span through CALLG, the evidence words staged
    /// behind the real arguments.
    pub(in crate::func) fn checked_native_result(
        &mut self,
        target: Callee,
        ty: Ty,
        element_ty: Option<Ty>,
        staged: &[SlotType],
        real_args: usize,
    ) -> Result<Place, LowerError> {
        let shape = self.shapes.shape(ty)?;
        let Shape::Union(u) = &*shape else {
            return Err(LowerError::unsupported(
                no_span(),
                "a checked-read native call",
                "the call's result type must be the `t | none` union",
            ));
        };
        self.guard_deinit_union_answer(ty)?;
        // the miss side: the predeclared `none` whenever the union
        // carries it — the native answers the platform's none tag, and a
        // second fieldless member beside it (a bare case of the element
        // enum) belongs to the hit side. A union with no `none` member
        // reads a renamed miss sentinel: its unique fieldless member,
        // whose own id the miss arm re-tags with over the platform tag
        // the native wrote; zero or two fieldless members leave the miss
        // side unreadable and refuse.
        let miss_atom = if u.member(TypeId::NONE).is_some() {
            TypeId::NONE
        } else {
            let fieldless: Vec<TypeId> = u
                .members
                .iter()
                .filter(|member| member.fields.is_empty())
                .map(|member| member.atom)
                .collect();
            match fieldless.as_slice() {
                [only] => *only,
                _ => return Err(mismatch("a checked read's none member")),
            }
        };
        let none_member = u.member(miss_atom).expect("the miss member's own entry");
        // the hit side's members: the receiver's own element type when
        // the read names one, else the result union's members minus the
        // miss side (the same list whenever the result union is the
        // element's, and the only readable one at a widened return)
        let element: Vec<TypeId> = match element_ty {
            Some(elem_ty) => self.members(elem_ty).to_vec(),
            None => set_diff(self.members(ty), &[miss_atom]),
        };
        // the ok side's construction: a one-atom element's member entry,
        // or the multi-atom element's verbatim span copy
        let elem_member = match element.as_slice() {
            [] => {
                return Err(LowerError::unsupported(
                    no_span(),
                    "a checked-read native call",
                    "the element type must be one atom; narrow list elements before the read",
                ));
            },
            [elem] => Some(
                u.member(*elem)
                    .ok_or_else(|| mismatch("a checked read's element member"))?,
            ),
            many => {
                // the verbatim hand-back copies the element's own tag
                // word through, so every element member must be one the
                // result union mints — a tag it does not carry would
                // read as no member at the narrow
                if many.iter().any(|atom| u.member(*atom).is_none()) {
                    return Err(mismatch("a checked read's element member"));
                }
                let words = shape_words(&self.shapes.members_shape(many, 0)?);
                if words != u.words {
                    return Err(LowerError::unsupported(
                        no_span(),
                        "a checked-read native call",
                        "the element union's own span disagrees with the call's result union; the \
                         verbatim hand-back needs the element's tag-and-region layout to equal \
                         the result's, and a member the element does not carry widened it",
                    ));
                }
                None
            },
        };
        // the ok payload's flat word span — the member's fields flattened
        // in declaration order, or the multi-atom element's whole span
        // (its own tag word first): the native answers the element's
        // whole span, one overlay word per element word
        let elem_words: Vec<SlotType> = match elem_member {
            Some(member) => member
                .fields
                .iter()
                .flat_map(|field| field.slots.iter().copied())
                .collect(),
            None => u.words.clone(),
        };
        let mut result_words = vec![SlotType::Tag];
        result_words.extend_from_slice(&elem_words);
        self.guard_staged_count(staged.len().max(result_words.len()))?;
        self.overlay_site(staged, &result_words);
        // the pool record carries the solved span: the checked width is a
        // site fact (the element's own span), and a record spelling none
        // refuses the tier-2 lowering instead of guessing
        let kidx = self.pool(self.call_const(target, &result_words));
        match target {
            // the staged span of a generic call ends in its evidence
            // words; nargs names the real arguments, the constraint list
            // carries the evidence count
            Callee::Generic(_) => {
                self.emit(Op::Callg {
                    callee: kidx,
                    nargs: u8::try_from(real_args).expect("argument count fits u8"),
                });
            },
            Callee::Builtin(_) => {
                self.emit(Op::Call {
                    callee: kidx,
                    nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
                });
            },
            Callee::Local(_)
            | Callee::Evidence(_)
            | Callee::Foreign { .. }
            | Callee::Bound { .. } => {
                return Err(mismatch("a checked-read callee"));
            },
        }
        self.rc.native_done(&mut self.code);
        let result = self.temp_span(ty)?;
        let ok_lbl = self.label();
        let join = self.label();
        let cond = self.temp_word(SlotType::Bool)?;
        self.emit(Op::TagTest {
            dst: Slot::body(cond),
            src: Slot::overlay(0),
            tag: PLATFORM_IO_OK,
        });
        self.emit(Op::Jmpif {
            cond: Slot::body(cond),
            target: ok_lbl,
        });
        // path-fork: none and ok each write the span with their own value
        let base = self.rc.save();
        let tag = self.shapes.tag_id(miss_atom)?;
        self.emit(Op::TagNew {
            dst: Slot::body(result.base),
            tag,
        });
        self.zero_init_member(result.base, &u.words, &none_member.fields)?;
        let arm_none = self.rc.take();
        let none_jmp = self.code.len();
        self.emit(Op::Jmp { target: join });
        self.rc.restore(base);
        self.bind_label(ok_lbl);
        match elem_member {
            Some(member) => {
                let tag = self.shapes.tag_id(member.atom)?;
                self.emit(Op::TagNew {
                    dst: Slot::body(result.base),
                    tag,
                });
                self.zero_init_member(result.base, &u.words, &member.fields)?;
                self.gather_member_payload(result.base, &member.fields, 1);
            },
            // the multi-atom element: the native's payload IS the
            // element's whole span, its tag word first, and every word
            // copies verbatim into the result's own span — the same
            // atoms claimed the same region, so word `i` of the payload
            // is word `i` of the result
            None => {
                for (index, slot) in u.words.iter().enumerate() {
                    let word = result.base + u8::try_from(index).expect("span width fits u8");
                    self.emit(Op::Mov {
                        dst: Slot::body(word),
                        src: Slot::overlay(u8::try_from(1 + index).expect("overlay word fits u8")),
                    });
                    if *slot == SlotType::Ref {
                        self.rc.produced(word);
                    }
                }
            },
        }
        let arm_ok = self.rc.take();
        let dying = self.rc.reconcile(&[(arm_none, false), (arm_ok, false)]);
        if let [none, ok] = &dying[..] {
            // a dead Ref payload word keeps its zero-init claim: the miss
            // path decs its interned empty-string reference here (the
            // word is dead by construction — the live member's words are
            // the only ones ever read)
            let mut epilogue = Vec::new();
            Placement::emit_drops(&mut epilogue, none);
            self.splice(epilogue, none_jmp);
            self.arm_epilogue(ok);
        }
        self.bind_label(join);
        Ok(result)
    }

    /// Re-anchors one extraction answer's claim at the answer span under
    /// the call site's own band word: the arms land the claim from
    /// different source bands, and the join's intersection compares the
    /// owned entries whole, so one shared band keeps the single claim
    /// across every arm.
    fn reanchor_answer(
        &mut self,
        place: &Place,
        ty: Ty,
        band: Option<u8>,
    ) -> Result<(), LowerError> {
        match band {
            Some(band) => self.register_claim_at(place.base, ty, band),
            None => Ok(()),
        }
    }

    /// The `.err` handler: tag tests for the handled members jump to an
    /// inlined handler body; the success value widens into the result.
    pub(in crate::func) fn err_value(
        &mut self,
        recv: &Expr,
        lambda: &Expr,
        ty: Ty,
        site: Span,
    ) -> Result<Place, LowerError> {
        let src = self.value(recv)?;
        let src_ty = self.val(recv.span())?.ty;
        let Expr::Lambda { params, body, .. } = lambda else {
            return Err(LowerError::unsupported(
                lambda.span(),
                "a non-lambda handler",
                "`.err` takes a lambda that inlines at the call site",
            ));
        };
        let src_members = self.members(src_ty);
        let handled = match self.handler_handled(site)? {
            // the checker's handled-set record, filtered to the members
            // the operand carries: a foreign annotated member never tests
            // at runtime, and the site's result type cannot re-derive the
            // set once the handler's answer re-adds a handled member
            Some(set) => self
                .members(set)
                .iter()
                .copied()
                .filter(|m| src_members.contains(m))
                .collect(),
            None => set_diff(self.members(src_ty), self.members(ty)),
        };
        let result = self.temp_span(ty)?;
        // the answer's claims re-anchor under this site's own bands: every
        // arm lands them from different source bands, and the join's
        // intersection compares the owned entries whole. One claim shares
        // the site band; a wider answer's per-element claims each take
        // their own site band at the anchor (`register_claim_at`). A
        // claim-less answer allocates no band word.
        let answer_claims = self.deinit_claims(ty, site)?;
        let answer_band =
            if answer_claims.is_empty() { None } else { Some(self.claim_site_band(result.base)?) };
        let handler_lbl = self.label();
        let join = self.label();
        for member in &handled {
            let cond = self.temp_word(SlotType::Bool)?;
            let src_word = self.tag_addr(&src.place)?;
            let tag = self.shapes.tag_id(*member)?;
            self.emit(Op::TagTest {
                dst: Slot::body(cond),
                src: Slot::body(src_word),
                tag,
            });
            self.emit(Op::Jmpif {
                cond: Slot::body(cond),
                target: handler_lbl,
            });
        }
        // success: the kept members re-span into the result over the
        // operand's real layout — an operand's raw span never lands
        // directly (union regions are per-union-type), and the kept
        // set's region can be narrower than the operand's when a
        // handled member contributed a word shape the kept set does
        // not need
        let base = self.rc.save();
        let kept = set_diff(self.members(src_ty), &handled);
        // every member handled: the fall-through is dead code, so its
        // arm never reaches the join — the handler's answer is the
        // result's only writer and must survive the reconcile instead
        // of dying at the join as one arm's divergent count
        let flow_dead = kept.is_empty();
        // the handled members' claims stay armed for the handler arm's
        // own drop; the kept members' claims spend here — the re-span's
        // copies see unmapped sources and the result's own registration
        // arms its layout's anchors, so the operand's death fires
        // nothing for a value that left
        if !flow_dead {
            let handled_tags = self.handled_tags(&handled)?;
            self.spend_unhandled_claims(src.place.base, src_ty, &handled_tags)?;
        }
        let mut kept_jmps: Vec<usize> = Vec::new();
        if kept.len() == 1 && !self.is_span_ty(ty) {
            // the result is the one kept atom itself: claiming that
            // atom is honest — the word-address path extracts the
            // member's payload words out of the operand's layout
            self.widen_into(
                &result,
                ty,
                &TypedPlace {
                    place: src.place.clone(),
                    ty,
                },
                recv.span(),
            )?;
            // the result registers its own claim over its layout: the
            // moved entry carries the operand's hook, whose guarded span
            // resolves the destination's words — a collapsed struct
            // result re-anchors the plain hook instead
            if !flow_dead {
                self.reanchor_answer(&result, ty, answer_band)?;
                kept_jmps.push(self.code.len());
                self.emit(Op::Jmp { target: join });
            }
        } else {
            let labels: Vec<usize> = kept.iter().map(|_| self.label()).collect();
            for (member, label) in kept.iter().zip(&labels) {
                let cond = self.temp_word(SlotType::Bool)?;
                let src_word = self.tag_addr(&src.place)?;
                let tag = self.shapes.tag_id(*member)?;
                self.emit(Op::TagTest {
                    dst: Slot::body(cond),
                    src: Slot::body(src_word),
                    tag,
                });
                self.emit(Op::Jmpif {
                    cond: Slot::body(cond),
                    target: *label,
                });
            }
            // dead fallthrough: the handled tests above cover every
            // other member of the operand's type
            self.emit(Op::Jmp { target: join });
            for (member, label) in kept.iter().zip(labels) {
                self.bind_label(label);
                self.respan_into(&result, ty, &src.place, *member)?;
                // the arm's own claim re-anchor and its exit: an arm
                // jumps to the join and never falls into the sibling
                // arm's re-span, which would overwrite the result
                // behind the tag the dispatch matched
                self.reanchor_answer(&result, ty, answer_band)?;
                kept_jmps.push(self.code.len());
                self.emit(Op::Jmp { target: join });
            }
        }
        let arm_ok = self.rc.take();
        let ok_div = self.rc.diverged();
        self.rc.restore(base);
        self.bind_label(handler_lbl);
        {
            self.scope_push();
            let [param] = params.as_slice() else {
                return Err(mismatch("a handler parameter"));
            };
            if !matches!(param.mode, ds_parse::ParamMode::Borrow) {
                return Err(LowerError::unsupported(
                    param.span,
                    "a mode on a handler parameter",
                    "the inlined handler binds its parameter as an alias of the payload word; the \
                     extraction seam owns no claim hand-off",
                ));
            }
            self.binders.insert(param.name.span, Place {
                base: src.place.base,
                shape: src.place.shape.clone(),
            });
            let param_ty = match self.binder_fact(param.name.span)? {
                Some(fact) => fact.ty,
                None => src_ty,
            };
            self.rc_bind_borrowed(param.name.span, src.place.base, param_ty)?;
            self.scope_insert(&param.name.name, param.name.span);
            let body_tp = self.value(body)?;
            // a diverging handler (`panic` in the body) never hands its
            // answer to the join: the firing arm's own exit stands in
            if !self.diverges_at(body.span()) {
                self.refuse_fn_word_answer(
                    ty,
                    &body_tp,
                    body.span(),
                    "a capturing closure in a handler's answer",
                    "an unproven callable in a handler's answer",
                )?;
                self.widen_into(&result, ty, &body_tp, body.span())?;
            }
            self.fire_handled_claims(src.place.base, src_ty, &handled)?;
            self.reanchor_answer(&result, ty, answer_band)?;
            self.scope_pop();
        }
        let arm_err = self.rc.take();
        let err_div = self.rc.diverged();
        let dying = self
            .rc
            .reconcile(&[(arm_ok, ok_div || flow_dead), (arm_err, err_div)]);
        if let [ok, err] = &dying[..] {
            let mut shift = 0;
            for at in &kept_jmps {
                let mut epilogue = Vec::new();
                Placement::emit_drops(&mut epilogue, ok);
                let len = epilogue.len();
                self.splice(epilogue, at + shift);
                shift += len;
            }
            self.arm_epilogue(err);
        }
        self.bind_label(join);
        Ok(result)
    }

    /// The `.ok` handler: the mirror of `.err` — the ok-side members
    /// jump to an inlined handler body, and each remainder member
    /// re-spans into the result, which carries the difference side
    /// composed with the handler's own result.
    pub(in crate::func) fn ok_value(
        &mut self,
        recv: &Expr,
        lambda: &Expr,
        ty: Ty,
        site: Span,
    ) -> Result<Place, LowerError> {
        let src = self.value(recv)?;
        let src_ty = self.val(recv.span())?.ty;
        let Expr::Lambda { params, body, .. } = lambda else {
            return Err(LowerError::unsupported(
                lambda.span(),
                "a non-lambda handler",
                "`.ok` takes a lambda that inlines at the call site",
            ));
        };
        let [param] = params.as_slice() else {
            return Err(mismatch("a handler parameter"));
        };
        if !matches!(param.mode, ds_parse::ParamMode::Borrow) {
            return Err(LowerError::unsupported(
                param.span,
                "a mode on a handler parameter",
                "the inlined handler binds its parameter as an alias of the payload word; the \
                 extraction seam owns no claim hand-off",
            ));
        }
        let src_members = self.members(src_ty);
        let handled = match self.handler_handled(site)? {
            // the checker's handled-set record (the `.ok` present-value
            // default included), filtered to the members the operand
            // carries; the site-local derivation stands only for a site
            // the checker refused before recording
            Some(set) => self
                .members(set)
                .iter()
                .copied()
                .filter(|m| src_members.contains(m))
                .collect(),
            None => self.ok_side(param, body, src_ty)?,
        };
        let result = self.temp_span(ty)?;
        // err_value's site bands: every arm lands the answer's claims
        // under the site's own bands, so the join's intersection keeps
        // them; a wider answer's per-element claims each take their own
        // band at the anchor. A claim-less answer allocates no band word.
        let answer_claims = self.deinit_claims(ty, site)?;
        let answer_band =
            if answer_claims.is_empty() { None } else { Some(self.claim_site_band(result.base)?) };
        let handler_lbl = self.label();
        let join = self.label();
        for member in &handled {
            let cond = self.temp_word(SlotType::Bool)?;
            let src_word = self.tag_addr(&src.place)?;
            let tag = self.shapes.tag_id(*member)?;
            self.emit(Op::TagTest {
                dst: Slot::body(cond),
                src: Slot::body(src_word),
                tag,
            });
            self.emit(Op::Jmpif {
                cond: Slot::body(cond),
                target: handler_lbl,
            });
        }
        // the difference side flows into the result; the fall-through and
        // the handler arm fork the ownership map
        let base = self.rc.save();
        let remainder = set_diff(self.members(src_ty), &handled);
        let mut flow_jmps = Vec::new();
        // the dead fallthrough arm never reaches the join (the mirror of
        // err_value's kept-empty arm): the handler's answer is the
        // result's only writer and must survive the reconcile
        let flow_dead = remainder.is_empty();
        // the flowing value's kept claims spend here, exactly
        // err_value's kept side: the re-span's copies see unmapped
        // sources, and the handled members' claims stay armed for the
        // handler arm's own drop
        if !flow_dead {
            let handled_tags = self.handled_tags(&handled)?;
            self.spend_unhandled_claims(src.place.base, src_ty, &handled_tags)?;
        }
        if remainder.is_empty() {
            // every member jumps to the handler; the fallthrough is dead
            self.emit(Op::Jmp { target: join });
        } else if remainder.len() == 1 && !self.is_span_ty(ty) {
            // the handled tests already proved the fall-through value is
            // the one remainder member, and the checked difference
            // collapses the result to that atom itself: the word-address
            // path extracts the member's payload words out of the
            // operand's layout, the mirror of err_value's kept-side arm
            self.widen_into(
                &result,
                ty,
                &TypedPlace {
                    place: src.place.clone(),
                    ty,
                },
                recv.span(),
            )?;
            self.reanchor_answer(&result, ty, answer_band)?;
            flow_jmps.push(self.code.len());
            self.emit(Op::Jmp { target: join });
        } else if self.members(src_ty).len() == 1 {
            // a single-member operand: the value itself flows, no tags
            self.widen_into(
                &result,
                ty,
                &TypedPlace {
                    place: src.place.clone(),
                    ty: src_ty,
                },
                recv.span(),
            )?;
            self.reanchor_answer(&result, ty, answer_band)?;
            flow_jmps.push(self.code.len());
            self.emit(Op::Jmp { target: join });
        } else {
            let labels: Vec<usize> = remainder.iter().map(|_| self.label()).collect();
            for (member, label) in remainder.iter().zip(&labels) {
                let cond = self.temp_word(SlotType::Bool)?;
                let src_word = self.tag_addr(&src.place)?;
                let tag = self.shapes.tag_id(*member)?;
                self.emit(Op::TagTest {
                    dst: Slot::body(cond),
                    src: Slot::body(src_word),
                    tag,
                });
                self.emit(Op::Jmpif {
                    cond: Slot::body(cond),
                    target: *label,
                });
            }
            // dead: the tests cover every member of the operand's type
            self.emit(Op::Jmp { target: join });
            for (member, label) in remainder.iter().zip(labels) {
                self.bind_label(label);
                self.respan_into(&result, ty, &src.place, *member)?;
                self.reanchor_answer(&result, ty, answer_band)?;
                flow_jmps.push(self.code.len());
                self.emit(Op::Jmp { target: join });
            }
        }
        self.bind_label(handler_lbl);
        let arm_flow = self.rc.take();
        let flow_div = self.rc.diverged();
        self.rc.restore(base);
        {
            self.scope_push();
            self.binders.insert(param.name.span, Place {
                base: src.place.base,
                shape: src.place.shape.clone(),
            });
            let param_ty = match self.binder_fact(param.name.span)? {
                Some(fact) => fact.ty,
                None => src_ty,
            };
            self.rc_bind_borrowed(param.name.span, src.place.base, param_ty)?;
            self.scope_insert(&param.name.name, param.name.span);
            let body_tp = self.value(body)?;
            // a diverging handler (`panic` in the body) never hands its
            // answer to the join: the firing arm's own exit stands in
            if !self.diverges_at(body.span()) {
                self.refuse_fn_word_answer(
                    ty,
                    &body_tp,
                    body.span(),
                    "a capturing closure in a handler's answer",
                    "an unproven callable in a handler's answer",
                )?;
                self.widen_into(&result, ty, &body_tp, body.span())?;
            }
            // the operand dies here (err_value's handler arm): the
            // narrowed alias ended with the body, and an answer that is
            // not the value itself leaves nothing else holding it
            self.fire_handled_claims(src.place.base, src_ty, &handled)?;
            self.reanchor_answer(&result, ty, answer_band)?;
            self.scope_pop();
        }
        let arm_ok = self.rc.take();
        let ok_div = self.rc.diverged();
        let dying = self
            .rc
            .reconcile(&[(arm_flow, flow_div || flow_dead), (arm_ok, ok_div)]);
        if let [flow, ok] = &dying[..] {
            let mut shift = 0;
            for at in &flow_jmps {
                let mut epilogue = Vec::new();
                Placement::emit_drops(&mut epilogue, flow);
                let len = epilogue.len();
                self.splice(epilogue, at + shift);
                shift += len;
            }
            self.arm_epilogue(ok);
        }
        self.bind_label(join);
        Ok(result)
    }

    /// The `.ok` handler's ok side, the checker's handled-set rule: the
    /// annotated parameter's members, or — unannotated — everything the
    /// handler's own result does not keep of the operand. Foreign
    /// annotated members never test at runtime, so they drop here.
    pub(in crate::func) fn ok_side(
        &mut self,
        param: &Param,
        body: &Expr,
        src_ty: Ty,
    ) -> Result<Vec<TypeId>, LowerError> {
        let src_members = self.members(src_ty);
        if param.ty.is_some() {
            let fact = self
                .binder_fact(param.name.span)?
                .ok_or_else(|| mismatch("a handler parameter"))?;
            let annotated = self.members(fact.ty);
            return Ok(src_members
                .iter()
                .copied()
                .filter(|m| annotated.contains(m))
                .collect());
        }
        let body_members = self.members(self.val(body.span())?.ty);
        Ok(src_members
            .iter()
            .copied()
            .filter(|m| !body_members.contains(m))
            .collect())
    }
}
