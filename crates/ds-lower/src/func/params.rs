//! Parameter and capture binding: the declared parameters into frame
//! slots, the evidence pairs of a generic body, the deinit parameters, a
//! lambda frame's captures, and the name scopes the walk resolves
//! through.

use super::*;

impl FnLower<'_, '_, '_> {
    pub(super) fn bind_params(&mut self, params: &[Param]) -> Result<(), LowerError> {
        for param in params {
            use ds_parse::ParamMode;
            match param.mode {
                // a comptime parameter binds only inside the evaluator's
                // slice: the fenced run stages one reflection-index Tag
                // word per parameter and the body reads it like any
                // borrowed word. The runtime module never plans a comptime
                // function (its calls embed their answers), so this arm
                // refusing at the runtime seam means a comptime parameter
                // reached a surface the round does not lower — an impl or
                // trait member, the checker's refusal class.
                ParamMode::Comptime(_) if matches!(self.comptime, ComptimeRun::Slice) => {},
                ParamMode::Comptime(_) => {
                    return Err(LowerError::unsupported(
                        param.span,
                        "a comptime parameter",
                        "a comptime parameter is a free-fn surface; the evaluator compiles the \
                         free fn's body, so spell the member without one",
                    ));
                },
                _ => {},
            }
            let Some(fact) = self.binder_fact(param.name.span)? else {
                return Err(LowerError::unsupported(
                    param.name.span,
                    "a parameter",
                    "it has no checked type",
                ));
            };
            let words = self
                .shapes
                .words(fact.ty)
                .map_err(|err| err.respanned(param.name.span))?;
            let base = self.alloc(&words)?;
            let shape = match &*self.shapes.shape(fact.ty)? {
                Shape::Word(slot) => PlaceShape::Word(*slot),
                _ => PlaceShape::Span(fact.ty),
            };
            let place = Place { base, shape };
            self.binders.insert(param.name.span, place.clone());
            // every parameter owns its incoming reference: the caller
            // handed a count (dup or forward at its staging) and this
            // frame's drops balance it
            for word in self.count_words(base, fact.ty)? {
                self.rc.produced(word);
            }
            // the owning/borrowing registration defers until every
            // parameter's words are allocated: a consuming parameter's
            // deinit claim allocates its establishment band as a frame
            // word, and a band landing between two parameters' spans
            // would shift the later parameter past the slot the call
            // sites stage it in (the declared param span must stay the
            // parameters' own words)
            self.param_binds.push((
                param.name.span,
                place.clone(),
                fact.ty,
                matches!(param.mode, ParamMode::Consume(_)),
            ));
            self.scopes
                .last_mut()
                .expect("the root scope exists")
                .insert(param.name.name.clone(), param.name.span);
            self.params_len += words.len();
        }
        Ok(())
    }

    /// Applies the parameters' deferred owning/borrowing registrations:
    /// the driver calls this after the whole entry area binds (the
    /// captures and the runtime-evidence words included), so a claim's
    /// establishment band allocates past every staged word — a band
    /// landing inside the entry area would shift a staged word past the
    /// slot the call sites write it in.
    pub(super) fn apply_param_binds(&mut self) -> Result<(), LowerError> {
        for (binder, place, ty, consuming) in std::mem::take(&mut self.param_binds) {
            // a consuming parameter owns the value's death: the deinit
            // claim its type carries registers here, so the hook fires
            // at this frame's own death sites (the scope end, an
            // assignment's replaced content, a re-consuming move) — the
            // caller's staging spent its claim riding the call
            if consuming {
                self.rc_bind(binder, &place, ty)?;
            } else {
                self.rc_bind_borrowed(binder, place.base, ty)?;
            }
        }
        Ok(())
    }

    /// Binds one callable-value stub's frame: the stubbed extern's
    /// declared parameters, one place each keyed by the declaration's
    /// own name span (the frame's only reads are the emitter's
    /// positional staging; the checker records no binder facts for an
    /// extern's parameters, so the types come from the checked fn type
    /// the value site resolved). The extern's own passing mode owns
    /// each claim — a consuming parameter's spend rides the staging.
    pub(super) fn bind_stub_params(&mut self, stub: &BoundStub) -> Result<(), LowerError> {
        use ds_parse::ParamMode;
        let sig = self
            .analyzed
            .decls
            .fns
            .get(&stub.def)
            .expect("the stub names its own extern");
        for (param, ty) in sig.params.iter().zip(stub.params.iter()) {
            let words = self
                .shapes
                .words(*ty)
                .map_err(|err| err.respanned(param.span))?;
            let base = self.alloc(&words)?;
            let shape = match &*self.shapes.shape(*ty)? {
                Shape::Word(slot) => PlaceShape::Word(*slot),
                _ => PlaceShape::Span(*ty),
            };
            let place = Place { base, shape };
            self.binders.insert(param.span, place.clone());
            for word in self.count_words(base, *ty)? {
                self.rc.produced(word);
            }
            self.param_binds.push((
                param.span,
                place,
                *ty,
                matches!(param.mode, ParamMode::Consume(_)),
            ));
            self.params_len += words.len();
        }
        Ok(())
    }

    /// Binds one generic impl member body's runtime-evidence slots: one
    /// I64 parameter word per recorded pair, appended after the declared
    /// parameters. The call site entering this body stages the words —
    /// one evidence-chain object index per pair, under its own
    /// substitution; the nested sites dispatch through them.
    pub(super) fn bind_evidence(&mut self, pairs: &[RuntimePair]) -> Result<(), LowerError> {
        for pair in pairs {
            let slot = self.temp_word(SlotType::I64)?;
            self.params_len += 1;
            self.evidence.insert((pair.var.clone(), pair.method), slot);
        }
        Ok(())
    }

    /// Binds one lambda's runtime-evidence words as the trailing
    /// capture words: the construction site staged them from the
    /// enclosing frame's evidence slots, and the CALLS copy-in writes
    /// them right after the real captures — one word per pair, read back
    /// by the pair's dispatch. They are plain I64 words — never counted,
    /// never a binder.
    pub(super) fn bind_capture_evidence(
        &mut self,
        pairs: &[RuntimePair],
    ) -> Result<(), LowerError> {
        for pair in pairs {
            let slot = self.alloc(&[SlotType::I64; 1])?;
            self.evidence.insert((pair.var.clone(), pair.method), slot);
        }
        Ok(())
    }

    /// Binds a deinit function's `self` parameter: the dying instance,
    /// borrowed. The caller owns the count and the hook — the drop site
    /// stages the value and decs after the call — so this frame tracks
    /// no ownership on the parameter's words: borrows inside the body
    /// read them and nothing decs at this frame's exit.
    pub(super) fn bind_deinit_param(&mut self, params: &[Param]) -> Result<(), LowerError> {
        let [param] = params else {
            return Err(mismatch("a deinit's parameter"));
        };
        let Some(fact) = self.binder_fact(param.name.span)? else {
            return Err(LowerError::unsupported(
                param.name.span,
                "a deinit's `self`",
                "it has no checked type",
            ));
        };
        let words = self
            .shapes
            .words(fact.ty)
            .map_err(|err| err.respanned(param.name.span))?;
        let base = self.alloc(&words)?;
        let shape = match &*self.shapes.shape(fact.ty)? {
            Shape::Word(slot) => PlaceShape::Word(*slot),
            _ => PlaceShape::Span(fact.ty),
        };
        self.binders.insert(param.name.span, Place { base, shape });
        self.params_len = words.len();
        self.scopes
            .last_mut()
            .expect("the root scope exists")
            .insert(param.name.name.clone(), param.name.span);
        Ok(())
    }

    /// Binds one synthesized lambda's capture block right after the
    /// params — exactly where the VM's CALLS writes it — one binder per
    /// captured enclosing binding, in the construction's capture order.
    /// Each Ref word is a count the call acquired at its copy-in;
    /// the frame owns it for the call's duration and its exit drops
    /// balance the acquire. A `mutation` frame (a capturing lambda's own
    /// body) additionally records each captured binder's base offset:
    /// the assignment machinery addresses the closure object's capture
    /// slot through it. A spawned child's captures stay copies (the
    /// spawn seam acquires one count per Ref capture and the enclosing
    /// bindings keep their own), so its bindings register borrowed like
    /// a parameter's.
    pub(super) fn bind_captures(
        &mut self,
        captures: &[(Span, Ty)],
        mutation: bool,
    ) -> Result<(), LowerError> {
        let mut offset = 0;
        for &(bind, ty) in captures {
            // a fn-typed capture's slot is the one Ref word the capture
            // block carries: the copy-in acquires its count for the frame
            // and the frame's own exit releases it, the body reading the
            // closure word like any value-site word
            let callable = matches!(&*self.shapes.shape(ty)?, Shape::Word(SlotType::Fn));
            let words: Vec<SlotType> =
                if callable { vec![SlotType::Ref] } else { self.shapes.words(ty)?.to_vec() };
            let base = self.alloc(&words)?;
            let shape = if callable {
                PlaceShape::Word(SlotType::Ref)
            } else {
                match &*self.shapes.shape(ty)? {
                    Shape::Word(slot) => PlaceShape::Word(*slot),
                    _ => PlaceShape::Span(ty),
                }
            };
            self.binders.insert(bind, Place { base, shape });
            let counted: Vec<u8> = words
                .iter()
                .enumerate()
                .filter(|(_, word)| **word == SlotType::Ref || **word == SlotType::Raw)
                .map(|(index, _)| base + u8::try_from(index).expect("span width fits u8"))
                .collect();
            for word in &counted {
                self.rc.produced(*word);
            }
            // The capture block's words anchor no claim of this frame:
            // the hook fact staged at the construction owns the captured
            // death (the object's cascade fires it once), so the frame
            // copy carries the counts alone. Marking the base and every
            // claim anchor keeps every binder walking the copy on one
            // provenance — a catchall's owning registration skips, a
            // member payload binder borrows, and a consuming use of the
            // captured value refuses like a copy out of a borrow.
            self.rc.borrowed_answer(base);
            for claim in self.deinit_claims(ty, bind)? {
                self.rc.borrowed_answer(base + claim.offset);
            }
            for index in 0..words.len() {
                self.rc
                    .capture_slot(base + u8::try_from(index).expect("span width fits u8"));
            }
            if mutation {
                // the plain `bound` keeps the checker's last-use rows in
                // force for the frame copy: the mut window re-stores the
                // captured slot through its own seam, never through a
                // borrowed drop
                self.rc.bound(bind, &counted);
                self.capture_index.insert(bind, offset);
            } else {
                self.rc.bound_borrowed(bind, base, &counted);
            }
            offset += words.len();
        }
        Ok(())
    }

    pub(super) fn scope_push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    /// Pops one name scope: the leaving binders' still-owned references
    /// drop here, in source order (the checker's deinit discipline).
    pub(super) fn scope_pop(&mut self) {
        let Some(leaving) = self.scopes.pop() else {
            return;
        };
        let mut spans: Vec<Span> = leaving.into_values().collect();
        spans.sort_by(|a, b| {
            (a.file.as_u32(), a.start, a.end).cmp(&(b.file.as_u32(), b.start, b.end))
        });
        for span in spans {
            self.rc.scope_end(&mut self.code, span);
        }
    }

    pub(super) fn scope_insert(&mut self, name: &str, span: Span) {
        self.scopes
            .last_mut()
            .expect("the root scope exists")
            .insert(name.to_owned(), span);
    }

    pub(super) fn scope_lookup(&self, name: &str) -> Option<Span> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    // ---- word addressing ------------------------------------------------------

    /// The atom of a single-atom type.
    pub(super) fn only_atom(&self, ty: Ty, span: Span) -> Result<TypeId, LowerError> {
        match self.members(ty) {
            [only] => Ok(*only),
            _ => Err(LowerError::unsupported(
                span,
                "a value of a multi-atom type",
                "this lowering point needs one member; split the value with a match",
            )),
        }
    }
}
