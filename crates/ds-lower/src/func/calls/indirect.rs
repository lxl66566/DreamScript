//! The indirect call family: a computed callee word bound through the
//! temporary, a fn-typed binding's `CALLS`, and the call's result span
//! copied out of the overlay.

use super::*;

impl FnLower<'_, '_, '_> {
    /// Copies one call's result span out of the overlay into a fresh temp:
    /// the callee transferred its result references out with the return.
    pub(in crate::func) fn result_place(
        &mut self,
        ty: Ty,
        result_words: &[SlotType],
        span: Span,
    ) -> Result<Place, LowerError> {
        let base = self.alloc(result_words)?;
        for (index, slot) in result_words.iter().enumerate() {
            let word = base + u8::try_from(index).expect("result width fits u8");
            self.emit(Op::Mov {
                dst: Slot::body(word),
                src: Slot::overlay(u8::try_from(index).expect("result word fits u8")),
            });
            // a Raw result word is a type variable's runtime word: the
            // callee transferred its count, and the kind-checked drop
            // balances it when the value is a reference
            if *slot == SlotType::Ref || *slot == SlotType::Raw {
                self.rc.produced(word);
            }
        }
        // a deinit-carrying result owns its hook wherever it lands:
        // the temp holds the value until a binder aliases or discards it
        self.register_claims(base, ty, span)?;
        let shape = match &*self.shapes.shape(ty)? {
            // the copy-out word's own kind leads: a factory's fn-typed
            // result classifies Ref (the closure its tail constructs),
            // so the place names the physical word the call slide
            // validated — a Fn classification would hide the count from
            // every use and the binder
            Shape::Word(slot) => PlaceShape::Word(result_words.first().copied().unwrap_or(*slot)),
            _ => PlaceShape::Span(ty),
        };
        Ok(Place { base, shape })
    }

    /// The computed callee: the callee expression evaluates first and
    /// its word binds through the temporary, the arguments staging after
    /// it (argument evaluation may itself call), the indirect call
    /// reading the word like any binding's. The heap-closure vocabulary
    /// rides along: a fn-typed field read, a subscript read,
    /// or a call result hands the callee word over — a scalar Fn word or
    /// the closure Ref word CALLS reads through.
    pub(super) fn computed_callee_call(
        &mut self,
        callee: &Expr,
        ty: Ty,
        args: &[CallArg],
        trailing: Option<&Expr>,
        tail: bool,
    ) -> Result<Place, LowerError> {
        let callee_val = self.value(callee)?;
        let callee_ty = self.val(callee.span())?.ty;
        let Some((params, ret)) = fn_sig_of(self.universe(), callee_ty) else {
            return Err(LowerError::unsupported(
                callee.span(),
                "a computed callee",
                "its checked type is not a function",
            ));
        };
        let params = params.to_vec();
        let word = single(
            &self
                .word_addrs(&callee_val.place, callee_val.ty)
                .map_err(|err| err.respanned(callee.span()))?,
            callee.span(),
        )?;
        let mut arg_exprs: Vec<&Expr> = args.iter().map(|arg| &arg.value).collect();
        if let Some(block) = trailing {
            arg_exprs.push(block);
        }
        self.calls_word(
            ty,
            &params,
            ret,
            &word,
            None,
            callee.span(),
            &arg_exprs,
            tail,
        )
    }

    /// CALLS (the callable-word call form): the callee is a local
    /// binding whose single word names the function.
    pub(super) fn calls_value(
        &mut self,
        ty: Ty,
        bind: Span,
        callee_span: Span,
        arg_exprs: &[&Expr],
        tail: bool,
    ) -> Result<Place, LowerError> {
        let callee_ty = self.val(callee_span)?.ty;
        let Some((params, ret)) = fn_sig_of(self.universe(), callee_ty) else {
            return Err(LowerError::unsupported(
                callee_span,
                "a callable callee",
                "its checked type is not a function",
            ));
        };
        let params = params.to_vec();
        // the callee use is a read of the binder: a closure word's death
        // test compares against this span
        self.rc.use_of(bind, callee_span);
        let place = match self.binders.get(&bind).cloned() {
            Some(place) => place,
            // a block-local `fn`'s own name calling itself: no slot binds
            // it, the call stages the fn's own word
            None if self.self_fn_name(&bind) => self.self_fn_word()?,
            None => return Err(self.missing_binder(callee_span)),
        };
        // the callee word: a Fn-classified slot directly (a scalar word or
        // a callable-defaulted parameter), a Ref-classified value-site
        // word (CALLS reads the FuncRef behind the closure object's
        // header), or the payload word of a union span an extraction
        // handler's parameter aliases
        let word = single(&self.word_addrs(&place, callee_ty)?, callee_span)?;
        self.calls_word(
            ty,
            &params,
            ret,
            &word,
            Some(bind),
            callee_span,
            arg_exprs,
            tail,
        )
    }

    /// The indirect call through one callee word — a scalar Fn word, or a
    /// Ref word naming a closure object (the read dispatches on the
    /// word's runtime kind; the emitted op is the same). Arguments stage
    /// on the overlay exactly like a pool call, the callee frame overlays
    /// it, and the result copies out of the overlay. A tail position runs
    /// the maybe-Ref callee tracking: the callee word is maybe-Ref by
    /// classification, and the provenance tables (`scalar_fn_words`
    /// naming the function through `fn_words`) prove some words
    /// count-free scalars naming exactly one planned function — those
    /// tails transfer through CALLT with that function's own pool
    /// FuncRef, and every unprovable word (a closure's Ref, a
    /// callable-defaulted parameter, an unproven alias) keeps the
    /// in-place CALLS plus return.
    #[allow(clippy::too_many_arguments)]
    fn calls_word(
        &mut self,
        ty: Ty,
        params: &[Ty],
        ret: Ty,
        word: &WordAddr,
        bind: Option<Span>,
        callee_span: Span,
        arg_exprs: &[&Expr],
        tail: bool,
    ) -> Result<Place, LowerError> {
        if let Some(bind) = bind {
            // the callee use is a read of the binder: a closure word's
            // death test compares against this span
            self.rc.use_of(bind, callee_span);
        }
        let closure = word.slot_ty == SlotType::Ref;
        // the maybe-Ref callee tracking: a proven scalar word is
        // count-free by construction and names exactly one planned
        // function, so a tail call through it can take the CALLT
        // transfer; every other word stays behind the runtime CALLS read
        let proven_fn = self
            .scalar_fn_words
            .contains(&word.slot)
            .then(|| self.fn_words.get(&word.slot).copied())
            .flatten();
        let mut expected_words: Vec<SlotType> = Vec::with_capacity(params.len());
        for ty in params {
            expected_words.extend_from_slice(&self.shapes.words(*ty)?);
        }
        let expected = expected_words.len();
        // the planned body the callee word names, when this frame
        // constructed it (a scalar Fn word or a closure object): its own
        // parameter modes stay readable, so a deinit-carrying argument
        // can be checked against its contract. A word this frame did not
        // construct (a fn-typed parameter's) erases them.
        let callee_index = self.fn_words.get(&word.slot).copied();
        let param_modes = callee_index.and_then(|index| self.planned_param_modes(index));
        // stage: evaluate every argument to a place, then move its words
        // into the overlay area (argument evaluation may itself call).
        // The borrow window opens before that evaluation and pins the
        // callee word (CALLS reads it during the call) plus every word
        // the staged arguments resolve to
        let mut staged: Vec<SlotType> = Vec::new();
        let mut moves: Vec<(usize, u8)> = Vec::new();
        // per staged word, whether it carries a count to the hand-off: a
        // Ref word always, and the frame's own type-variable word — its
        // single Raw word may hold a counted reference at runtime (the
        // evidence-carrying closure's variable parameter dispatches into
        // Ref-claiming bodies), and the kind-checked inc/dec pair makes
        // the runtime fact safe to stage blind
        let mut counted: Vec<bool> = Vec::new();
        // per staged word, whether its written argument feeds a consuming
        // parameter: the claim's spend rides the staging
        let mut consuming_words: Vec<bool> = Vec::new();
        // staged indices whose Ref word lands in a callable-defaulted `Fn`
        // parameter: the callee reads the word and never owns its count
        let mut defaulted: Vec<usize> = Vec::new();
        // a deinit-carrying argument pins its hook to this frame's death
        // sites, so a tail through the callable word lowers in place
        // (the callee's borrow would outlive a transferred frame)
        let mut deinit_arg = false;
        self.rc.native_open();
        self.rc.native_reads([word.slot]);
        let mut consts: Vec<(usize, ScalarConst)> = Vec::new();
        for (index, &arg) in arg_exprs.iter().enumerate() {
            let param_ty = params.get(index).copied();
            // the callee's mode at this position, when readable: a bound
            // stub's extern declaration or a lambda's own parameters name
            // it at compile time, a fn-typed parameter's word erases it
            let consumes = matches!(
                param_modes.as_ref().and_then(|modes| modes.get(index)),
                Some(ds_parse::ParamMode::Consume(_))
            );
            // A literal scalar argument stages its constant directly on
            // its overlay word. A tail transfer defers the staging past
            // the exit claims, so it keeps the evaluated temp.
            if !tail && let Some((slot, constant)) = self.direct_literal(arg, param_ty)? {
                let at = staged.len();
                staged.push(slot);
                counted.push(false);
                consuming_words.push(consumes);
                consts.push((at, constant));
                continue;
            }
            // A single-use computed scalar argument writes its overlay
            // word directly: the offer goes to the argument's outermost
            // data op, taken only when every later argument evaluates
            // without touching the overlay.
            let offered = if !tail
                && let Some(slot) = self.direct_compute(arg, param_ty, &arg_exprs[index + 1..])?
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
            if consumes {
                // the spend rides the staging below: the callee's frame
                // owns the value's death from the hand-off on. The fn
                // type erases the mode from the affine pass — it forces
                // no move and keeps a later use legal — so the spend is
                // honest for a binding whose last use this call is; the
                // checker-level closure of the leftover edge is the fn
                // type's own arc, not a staging fact this walk mints
            } else if !self.deinit_claims(arg_val.ty, arg.span())?.is_empty() {
                // a borrowing parameter keeps this frame's claim (its hook
                // pins to the death sites), so a deinit-carrying argument
                // is honest only when the mode is readable — a fn type
                // erases it, and an untraceable word cannot promise borrow
                // mode either
                match param_modes.as_ref().and_then(|modes| modes.get(index)) {
                    Some(ds_parse::ParamMode::Borrow | ds_parse::ParamMode::Mut(_)) => {
                        if tail {
                            deinit_arg = true;
                        }
                    },
                    _ => {
                        return Err(LowerError::unsupported(
                            arg.span(),
                            "a deinit-carrying argument at a callable value",
                            "the callable's fn type erases the parameter mode, so the claim \
                             contract cannot be established; pass the value to a named function",
                        ));
                    },
                }
            }
            // a closure argument lands only in a callable-defaulted `Fn`
            // parameter, staged as a borrow window
            if self.is_closure_word(&arg_val.place, arg_val.ty)? {
                Self::guard_callable_staged(Some(&expected_words), staged.len(), arg.span())?;
                defaulted.push(staged.len());
            }
            // a union-typed parameter takes its member's whole region: a
            // bare member, a strict sub-union argument, or an equal-typed
            // argument whose place keeps a wider union's physical layout
            // re-spans into a staging temp of the parameter's region,
            // the named-callee widening family's value-site spelling
            let arg_val = match params.get(index) {
                Some(&param_ty)
                    if self.is_union_ty(param_ty)?
                        && (param_ty != arg_val.ty
                            || !self.place_layout_matches(&arg_val.place, param_ty)?) =>
                {
                    // the same staging-temp backstop as the named
                    // callee path
                    if !self.deinit_claims(arg_val.ty, arg.span())?.is_empty() {
                        return Err(LowerError::unsupported(
                            arg.span(),
                            "a deinit-carrying argument into a union parameter",
                            "the re-span's staging temp is anonymous, so it carries no claim \
                             contract of its own; the deinit arc owns the seam",
                        ));
                    }
                    if self.diverges_at(arg.span()) {
                        arg_val
                    } else {
                        let temp = self.temp_span(param_ty)?;
                        self.widen_into(&temp, param_ty, &arg_val, arg.span())?;
                        TypedPlace {
                            place: temp,
                            ty: param_ty,
                        }
                    }
                },
                _ => arg_val,
            };
            // the argument's own variable word stages as the wildcard: a
            // Raw word whose runtime kind the callee claims, so its
            // count rides the hand-off below like a Ref word's
            let var_word = self.is_var_ty(arg_val.ty);
            if direct {
                // the argument's outermost data op wrote its overlay
                // word: the staging records the word's kind; no Mov
                // and no window read ride it (a scalar word carries
                // no count)
                let PlaceShape::Word(slot) = arg_val.place.shape else {
                    return Err(mismatch("a directly staged scalar argument"));
                };
                staged.push(slot);
                counted.push(false);
                consuming_words.push(consumes);
            } else {
                for addr in self
                    .word_addrs(&arg_val.place, arg_val.ty)
                    .map_err(|err| err.respanned(arg.span()))?
                {
                    self.rc.native_reads([addr.slot]);
                    moves.push((staged.len(), addr.slot));
                    staged.push(addr.slot_ty);
                    counted.push(addr.slot_ty == SlotType::Ref || var_word);
                    consuming_words.push(consumes);
                }
            }
        }
        self.guard_staged_count(staged.len())?;
        if staged.len() != expected {
            let reason = if staged.len() < expected {
                "a defaulted parameter on a callable value has no staging path; pass every \
                 argument explicitly"
            } else {
                "the staged words disagree with the callee's parameter span; a union-typed \
                 parameter takes its member's whole region"
            };
            return Err(LowerError::unsupported(
                callee_span,
                "a call argument",
                reason,
            ));
        }
        // the tail transfer: only a proven count-free scalar callee word
        // with no closure-defaulted argument and no deinit-carrying
        // argument takes it — the count-free word needs no settling and
        // the named function's own pool FuncRef drives the CALLT
        let tail_transfer = tail && proven_fn.is_some() && defaulted.is_empty() && !deinit_arg;
        // the literal arguments' constant loads land on their overlay
        // words at the staging position, in staged order
        for &(at, constant) in &consts {
            self.scalar_const_into(
                constant,
                Slot::overlay(u8::try_from(at).expect("overlay word fits u8")),
            );
        }
        for &(index, slot) in &moves {
            if !tail_transfer {
                self.emit(Op::Mov {
                    dst: Slot::overlay(u8::try_from(index).expect("overlay word fits u8")),
                    src: Slot::body(slot),
                });
            }
            // a borrow parameter owns the handed word: forward on the
            // source's death, dup otherwise; a callable-defaulted
            // closure word is a plain borrow — the callee reads it (CALLS
            // never consumes) and never owns its count. A transferring
            // tail's count rides the callee like every staged local word
            // (its own exit drops the handed parameter). The variable
            // word's Raw spelling counts too: the kind-checked pair makes
            // the runtime fact safe to stage blind
            if counted[index] {
                if defaulted.contains(&index) {
                    self.rc.staged_native(slot, false);
                } else if tail_transfer {
                    self.rc.staged_tail_local(&mut self.code, slot);
                } else {
                    self.rc.staged_local(&mut self.code, slot);
                }
            } else if consuming_words[index] && self.rc.claim_base_of(slot).is_some() {
                // a consuming scalar claim anchor (no Ref count of its
                // own): the hook rides the staging to the callee's frame,
                // or this frame's scope end would fire it beside the
                // callee's own spend
                self.rc.staged_move(&mut self.code, slot);
            }
        }
        let mut result_words = self.shapes.words(ret)?;
        // a lambda-value callee is a known function: a factory's fn-typed
        // result is the closure its body constructs, so the result word
        // classifies Ref (a binding carrying an unknown fn value keeps
        // the scalar classification — a closure returned through it traps
        // at the call, the recorded return-flow seam)
        if *result_words == [SlotType::Fn]
            && let Some(&index) = self.fn_words.get(&word.slot)
            && self.tail_builds_a_closure(index)
        {
            result_words = Rc::from([SlotType::Ref]);
        }
        self.overlay_site(&staged, &result_words);
        if tail_transfer {
            // the tracking proved the callee word a count-free scalar
            // naming one planned function: the tail transfers through
            // CALLT with that function's own pool FuncRef, the exit
            // claims staging first and the argument moves after them
            let index = proven_fn.expect("the transfer requires a proven function");
            let kidx = self.pool(Constant::FuncRef {
                key: FuncRefKey::Dep(0), // the enclosing module
                func: index,
            });
            self.rc.native_tail_transfer();
            self.rc.exit(&mut self.code, &[]);
            self.stage_moves(&moves);
            self.emit(Op::Callt {
                callee: kidx,
                nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
            });
            // an unreachable marker place; no code follows a tail call
            return Ok(Place {
                base: 0,
                shape: PlaceShape::Word(SlotType::Raw),
            });
        }
        // the site's own shape entry: the staged argument count and the
        // answer words the callee's fn type solved here, the span a
        // static reader needs over a runtime callee — the plain op keeps
        // no such carrier
        let nargs = u8::try_from(staged.len()).expect("argument count fits u8");
        let span = self.pool(Constant::CallsSpan {
            nargs,
            answer: result_words.to_vec(),
        });
        self.emit(Op::CallsSpan {
            callee_slot: word.slot,
            span,
        });
        self.rc.native_done(&mut self.code);
        if closure {
            // the call read the closure word: at its death use the count
            // drops here, the object's death releasing the captures
            self.rc.read(&mut self.code, &[word.slot]);
        }
        let place = self.result_place(ty, &result_words, callee_span)?;
        // the same trust as the named-callee path: the factory check ran
        // over this word and left the scalar classification, so the
        // result word is a proven scalar; an unproven callee word keeps
        // no trust (its result may hold a closure's Ref at runtime)
        if *result_words == [SlotType::Fn] && self.fn_words.contains_key(&word.slot) {
            self.scalar_fn_words.insert(place.base);
        }
        if tail {
            // the in-place tail (the unproven maybe-Ref word): the CALLS
            // runs inside this frame, the post-call flush settles the
            // borrow windows, and the return's exit drops flush every
            // other count the frame owes
            self.emit_return(&place, ty, callee_span)?;
            // an unreachable marker place; no code follows the return
            return Ok(Place {
                base: 0,
                shape: PlaceShape::Word(SlotType::Raw),
            });
        }
        Ok(place)
    }
}
