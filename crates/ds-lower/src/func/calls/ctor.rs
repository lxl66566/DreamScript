//! Call construction: the argument-staging guards, the direct literal and
//! computed answers, list and map construction, `ctor_call` and
//! `map_ctor_call`, the embedded comptime answers, the case construction,
//! and the written defaults a call materializes.

use super::*;

impl<'a> FnLower<'a, '_, '_> {
    /// The element guard both list construction paths share: a pushed
    /// element stages its whole inline word span — one scalar word (int,
    /// float, bool, tag, a heap Ref, a callable's scalar FuncRef) or a
    /// struct's flattened field words at the per-list element stride the
    /// first push fixes (the native channel's staged-count and read-out
    /// span seam). Tuple elements ride the same flat span, one word per
    /// element, gathered positionally. A union element stages its whole
    /// tag-plus-region span: the checked read hands the span back
    /// verbatim when the call's own result union carries the element's
    /// members (the enum-in-optional shape), so the element's own tag
    /// already names a result member. A deinit-carrying element refuses
    /// unless its staging mints the hook fact (the list's stores, the
    /// map's value store, the arena's insert, the channel's send), a
    /// union element carrying one included.
    /// A callable element must prove scalar provenance: a closure word (or
    /// a callable-defaulted parameter that may hold one at runtime) would
    /// leave its count invisible to the element staging and read back as a
    /// Ref word behind a Fn-classified payload slot.
    /// The channel-carried element type an element-slot argument stages
    /// into (a list's element, a map's value, an arena's element, a
    /// channel's payload): read off the receiver's own type, since the
    /// native callee carries no static parameter type. `None` for any
    /// other callee or receiver — a union of collections, a
    /// non-application.
    pub(in crate::func) fn element_slot_ty(
        &self,
        target: &Callee,
        receiver: Option<Ty>,
    ) -> Option<Ty> {
        let ty = receiver?;
        match target {
            Callee::Builtin(native) if native.name == "list_push" => self.shapes.list_element(ty),
            Callee::Builtin(native) if native.name == "list_contains" => {
                self.shapes.list_element(ty)
            },
            Callee::Builtin(native) if native.name == "list_set" => self.shapes.list_element(ty),
            Callee::Builtin(native) if native.name == "list_insert" => self.shapes.list_element(ty),
            Callee::Builtin(native) if native.name == "map_set" => self.shapes.map_value(ty),
            Callee::Builtin(native) if native.name == "chan_send" => self.shapes.chan_payload(ty),
            Callee::Builtin(native) if native.name == "chan_send_deadline" => {
                self.shapes.chan_payload(ty)
            },
            Callee::Builtin(native) if native.name == "arena_insert" => {
                self.shapes.arena_element(ty)
            },
            Callee::Builtin(native) if native.name == "box_set" => self
                .shapes
                .box_element(ty)
                .or_else(|| self.shapes.cell_element(ty)),
            _ => None,
        }
    }

    /// The read-side twin of [`Self::element_slot_ty`]: the element type
    /// a checked read (`list_get`, `map_get`, `list_first`) hands back,
    /// read off the receiver's own type, since the generic callee
    /// carries no static parameter type. The read door plans the
    /// answer's payload span from it — a union element rides behind the
    /// ok discriminant whole, its own tag word first, the container's
    /// stride the runtime span's owner. `None` for any other callee or
    /// receiver — a union of collections, a non-application.
    pub(in crate::func) fn element_read_ty(
        &self,
        target: &Callee,
        receiver: Option<Ty>,
    ) -> Option<Ty> {
        let ty = receiver?;
        match target {
            Callee::Generic(generic) if matches!(generic.name, "list_get" | "list_first") => {
                self.shapes.list_element(ty)
            },
            Callee::Generic(generic) if generic.name == "map_get" => self.shapes.map_value(ty),
            _ => None,
        }
    }

    /// `allow_claim` admits a deinit-carrying element through the
    /// collection's slot: the staging mints the hook fact (the claim
    /// spends at the store, the container's doors fire it).
    pub(in crate::func) fn stage_heap_element(
        &mut self,
        val: TypedPlace,
        span: Span,
        what: &'static str,
        allow_claim: bool,
    ) -> Result<TypedPlace, LowerError> {
        if !allow_claim && self.carries_claim(val.ty, span)? {
            return Err(LowerError::unsupported(
                span,
                what,
                "a deinit-carrying element's hook has no claim inside the collection's edge \
                 retention; per-span deinit claims own the seam",
            ));
        }
        match &*self.shapes.shape(val.ty)? {
            // a fn-typed element stages through the heap classification:
            // the word is the closure Ref the channel's count traffic
            // covers, a proven scalar fn wrapping into its static closure
            // object and an unproven word staging as itself
            Shape::Word(SlotType::Fn) => {
                let addr = self.stage_heap_fn(&val, span)?;
                Ok(TypedPlace {
                    place: Place {
                        base: addr.slot,
                        shape: PlaceShape::Word(addr.slot_ty),
                    },
                    ty: val.ty,
                })
            },
            _ => Ok(val),
        }
    }

    /// The staged-span shape guards a call refuses before dispatch.
    /// `map_set` stages the map's `Ref`, the key's one word (the probe
    /// vocabulary hashes whole words), then the value's whole inline span
    /// — one word per map value word, the `list_push` staging shape — so
    /// a site with fewer than three staged words mis-stages the native's
    /// positional contract. A local callee's slide contract is
    /// its parameter span: the widening family re-spans a member or
    /// sub-union argument into the parameter's whole region before the
    /// staging moves, so a remaining width disagreement is a lowerer
    /// seam the VM's slide validation would trap on. A linked member
    /// dispatch carries the same contract over the checker's per-site
    /// solved record (the receiver word of a default-body dispatch
    /// included, since its one-word receiver guard ran ahead of here).
    pub(in crate::func) fn guard_staged_width(
        &mut self,
        target: Callee,
        staged: &[SlotType],
        span: Span,
        member_params: Option<&[Ty]>,
    ) -> Result<(), LowerError> {
        if let Callee::Builtin(native) = target
            && native.name == "map_set"
            && staged.len() < 3
        {
            return Err(LowerError::unsupported(
                span,
                "a map_set argument",
                "map_set stages the map, one key word, then the value's whole word span; a \
                 narrower staging mis-names the value channel",
            ));
        }
        if let Callee::Builtin(native) = target
            && (native.name == "list_set" || native.name == "list_insert")
            && staged.len() < 3
        {
            return Err(LowerError::unsupported(
                span,
                "a list element store argument",
                "the store stages the list, one index word, then the element's whole word span; a \
                 narrower staging mis-names the element channel",
            ));
        }
        if let Callee::Local(index) = target
            && let Some(expected) = self.callee_param_words(index)?
            && staged.len() != expected
        {
            return Err(LowerError::unsupported(
                span,
                "a call argument",
                "the staged words disagree with the callee's parameter span; a union-typed \
                 parameter re-spans its member argument into the whole region at the call, so a \
                 disagreement here is a lowerer seam",
            ));
        }
        if let Callee::Foreign { def: None, .. } = target
            && let Some(params) = member_params
        {
            let mut expected = 0;
            for ty in params {
                let Some(words) = self.shapes.words(*ty).ok() else {
                    return Ok(());
                };
                expected += words.len();
            }
            if staged.len() != expected {
                return Err(LowerError::unsupported(
                    span,
                    "a call argument",
                    "the staged words disagree with the linked member's parameter span; a \
                     union-typed parameter re-spans its member argument into the whole region at \
                     the call, so a disagreement here is a lowerer seam",
                ));
            }
        }
        Ok(())
    }

    /// Guards a staged word count against the one-byte staging width:
    /// the overlay area and every call's nargs (a closure's capture
    /// count) address words by u8, so a staged span wider than 255
    /// words is a typed refusal at the point the span is built — the
    /// finalize-time frame check would come only after the staging
    /// moves lowered, and their conversions panic first.
    pub(in crate::func) fn guard_staged_count(&self, count: usize) -> Result<(), LowerError> {
        if count > usize::from(u8::MAX) {
            return Err(LowerError::FrameTooWide {
                name: self.name.clone(),
                need: self.slots.len() + count,
            });
        }
        Ok(())
    }

    /// The staged word count one claim's hook-fact stamp occupies: the
    /// flat fact's function-table index and tag, a guarded claim's
    /// member band, window word, index and guarded tag, or a claim
    /// anchored inside a wider span's window word, index and guarded
    /// tag under the empty band.
    pub(in crate::func) fn hook_stamp_words(hook: &Hook, offset: u8, whole: u8) -> usize {
        if !hook.guards.is_empty() {
            hook.guards.len() + 3
        } else if offset == 0 && hook.width == whole {
            2
        } else {
            3
        }
    }

    /// Emits one claim's hook-fact stamp onto the overlay at `at` (its
    /// slots already reserved): the flat fact's function-table index
    /// and stamp tag, or the guarded fact's band — one packed member
    /// word per union nesting level (the member tag beside the payload
    /// word holding it, outermost first), then the window word (the
    /// hook's argument window plus the band's member count in its spare
    /// byte) — beside the index and the guarded stamp tag. `offset` is
    /// the claim's anchor word inside the payload span; the shared
    /// `take_hook_stamp` decode reads the same shape at every fire door.
    pub(in crate::func) fn stage_hook_stamp(
        &mut self,
        at: usize,
        offset: u8,
        hook: &Hook,
        whole: u8,
    ) -> Result<(), LowerError> {
        let at_word = u8::try_from(at).expect("overlay word fits u8");
        let func = self.pool(Constant::I64(i64::from(hook.func)));
        let band = hook.guards.len();
        if band == 0 {
            if offset != 0 || hook.width != whole {
                // the claim's window sits inside a wider span: the fact
                // stages the window word (offset and width, the spare
                // byte's top value naming the empty band) under the
                // guarded tag — the shared decode answers the window
                let args_at = offset
                    .checked_add(hook.span)
                    .ok_or_else(|| mismatch("a claim's argument window"))?;
                let window =
                    i64::from(args_at) | (i64::from(hook.width) << 8) | (i64::from(u8::MAX) << 16);
                let kidx = self.pool(Constant::I64(window));
                self.emit(Op::Kimm {
                    dst: Slot::overlay(at_word),
                    kidx,
                });
                let kidx = self.pool(Constant::I64(i64::from(hook.func)));
                self.emit(Op::Kimm {
                    dst: Slot::overlay(at_word + 1),
                    kidx,
                });
                self.emit(Op::TagNew {
                    dst: Slot::overlay(at_word + 2),
                    tag: ds_abi::native::HOOK_STAMP_GUARDED,
                });
                return Ok(());
            }
            self.emit(Op::Kimm {
                dst: Slot::overlay(at_word),
                kidx: func,
            });
            self.emit(Op::TagNew {
                dst: Slot::overlay(at_word + 1),
                tag: ds_abi::native::HOOK_STAMP,
            });
            return Ok(());
        }
        // every tag word sits before the claim's anchor: the union's
        // own tag word, a member element's read backward from its
        // payload word
        for (level, (tag, guard_back)) in hook.guards.iter().enumerate() {
            let guard_word = offset
                .checked_sub(*guard_back)
                .ok_or_else(|| mismatch("a guarded payload's tag word"))?;
            let kidx = self.pool(Constant::I64(
                i64::from(*tag) | (i64::from(guard_word) << 8),
            ));
            let level_word = u8::try_from(at + level).expect("overlay word fits u8");
            self.emit(Op::Kimm {
                dst: Slot::overlay(level_word),
                kidx,
            });
        }
        let args_at = offset
            .checked_add(hook.span)
            .ok_or_else(|| mismatch("a guarded payload's argument window"))?;
        let extra = u8::try_from(band - 1).expect("the guard band fits the window byte");
        let kidx = self.pool(Constant::I64(
            i64::from(args_at) | (i64::from(hook.width) << 8) | (i64::from(extra) << 16),
        ));
        let window_word = u8::try_from(at + band).expect("overlay word fits u8");
        self.emit(Op::Kimm {
            dst: Slot::overlay(window_word),
            kidx,
        });
        let func_word = u8::try_from(at + band + 1).expect("overlay word fits u8");
        self.emit(Op::Kimm {
            dst: Slot::overlay(func_word),
            kidx: func,
        });
        self.emit(Op::TagNew {
            dst: Slot::overlay(func_word + 1),
            tag: ds_abi::native::HOOK_STAMP_GUARDED,
        });
        Ok(())
    }

    /// One call argument's single scalar word kind, when its checked
    /// type is one I64/F64 word and its parameter neither re-spans the
    /// value (a union parameter takes the member's whole region) nor
    /// erases the staging kind (a type variable stages Raw).
    pub(in crate::func) fn scalar_arg_slot(
        &mut self,
        arg: &Expr,
        param_ty: Option<Ty>,
    ) -> Result<Option<SlotType>, LowerError> {
        let ty = self.val(arg.span())?.ty;
        if let Some(param) = param_ty
            && (param != ty && self.is_union_ty(param)? || self.is_var_ty(param))
        {
            return Ok(None);
        }
        Ok(match &*self.shapes.shape(ty)? {
            Shape::Word(slot @ (SlotType::I64 | SlotType::F64)) => Some(*slot),
            _ => None,
        })
    }

    /// A literal scalar argument's word kind and constant, when it may
    /// stage directly: the load emits at the staging position with
    /// every argument already evaluated, so a later argument's nested
    /// call cannot clobber the word, and the temp the ordinary
    /// spelling allocates is single-use by construction.
    pub(in crate::func) fn direct_literal(
        &mut self,
        arg: &Expr,
        param_ty: Option<Ty>,
    ) -> Result<Option<(SlotType, ScalarConst)>, LowerError> {
        let Expr::Literal { lit, .. } = peel_parens(arg) else {
            return Ok(None);
        };
        let Some(slot) = self.scalar_arg_slot(arg, param_ty)? else {
            return Ok(None);
        };
        Ok(scalar_const(lit, slot).map(|constant| (slot, constant)))
    }

    /// A computed scalar argument's word kind, when its outermost data
    /// op may write its overlay word directly: the argument itself must
    /// be the arithmetic binary that takes the offer, and every later
    /// argument must evaluate without touching the overlay — a later
    /// argument's nested call would stage over the word first. The call
    /// site additionally keeps tail calls on the evaluated temp (a tail
    /// transfer stages its arguments past the exit claims, which stage
    /// through the overlay over them).
    pub(in crate::func) fn direct_compute(
        &mut self,
        arg: &Expr,
        param_ty: Option<Ty>,
        later: &[&Expr],
    ) -> Result<Option<SlotType>, LowerError> {
        if !arith_shape(arg) || !later.iter().all(|expr| trivially_staged(expr)) {
            return Ok(None);
        }
        self.scalar_arg_slot(arg, param_ty)
    }

    /// One list literal `[a, b, c]`: the empty `list_new` call, then one
    /// `list_push_unique` per element — the list word staged first, the
    /// element's words after it (an element expression may itself
    /// call). The list is a freshly created Ref its frame uniquely
    /// owns, so the in-place appends carry no window discipline and no
    /// count read.
    /// The staged element borrows or transfers by its own death: the push
    /// acquires its own count when storing, so a dying element's post-call
    /// drop hands the count to the list (the push window's flush); a live
    /// element
    /// keeps its frame count and the list holds the acquired one.
    pub(in crate::func) fn list_literal(
        &mut self,
        e: &Expr,
        list_ty: Ty,
    ) -> Result<Place, LowerError> {
        let Expr::List { items, .. } = e else {
            return Err(mismatch("a list literal"));
        };
        // A union element stages its whole tag-plus-region span (the
        // element-slot argument's own rule): the literal's bare member
        // items re-span into the channel's element type first, or the
        // first push fixes the stride at one word and every later read
        // mis-stages the member's payload as the tag.
        let element = self.shapes.list_element(list_ty);
        let list = self.list_new_word()?;
        self.list_push_each(list, items.iter(), |this, item| {
            let mut arg = this.value(item)?;
            if let Some(element) = element
                && element != arg.ty
                && !this.diverges_at(item.span())
                && this.is_union_ty(element)?
            {
                let temp = this.temp_span(element)?;
                this.widen_into(&temp, element, &arg, item.span())?;
                arg = TypedPlace {
                    place: temp,
                    ty: element,
                };
            }
            Ok((arg, item.span()))
        })?;
        Ok(Place {
            base: list,
            shape: PlaceShape::Word(SlotType::Ref),
        })
    }

    /// Every element staged and pushed onto a list under construction:
    /// the shared per-element discipline — the push's borrow window
    /// opened ahead of the element's own staging, the list word
    /// read-pinned per push — the staging closure naming the staged
    /// element and its own diagnostic span.
    pub(in crate::func) fn list_push_each<E>(
        &mut self,
        list: u8,
        items: impl IntoIterator<Item = E>,
        mut stage: impl FnMut(&mut Self, E) -> Result<(TypedPlace, Span), LowerError>,
    ) -> Result<(), LowerError> {
        for item in items {
            // the push's borrow window opens before the element
            // staging (an element expression may itself call) and pins
            // the list word plus every word the push stages
            self.rc.native_open();
            self.rc.native_reads([list]);
            let (item_val, span) = stage(self, item)?;
            self.list_push_word(list, &item_val, span)?;
        }
        Ok(())
    }

    /// One element's push onto a list under construction: the guarded
    /// element staged through the `list_push_unique` native's overlay —
    /// the construction's static door, the receiver the frame's newborn
    /// list word whose count is one by proof. The literal construction
    /// and the embedded comptime answer share the spelling; the caller
    /// owns the borrow window and the element's own lowering.
    pub(in crate::func) fn list_push_word(
        &mut self,
        list: u8,
        item_val: &TypedPlace,
        span: Span,
    ) -> Result<(), LowerError> {
        // a deinit-carrying element stages with its hook fact: the claim
        // spends at the push (the band clears, the fact riding the minted
        // stamp into the list's side row), the removal doors, the replaced
        // store, and the list's own death cascade firing it
        let claims = self.deinit_claims(item_val.ty, span)?;
        let staged_val = self.stage_heap_element(
            item_val.clone(),
            span,
            "a list literal element",
            !claims.is_empty(),
        )?;
        let hook_claim = if claims.is_empty() {
            None
        } else {
            self.refuse_unowned_claim(
                item_val.place.base,
                item_val.ty,
                span,
                "a deinit-carrying list element stored out of a borrow",
            )?;
            match claims.as_slice() {
                [claim] => Some((claim.hook.clone(), claim.offset)),
                // the hook fact names one claim; the multi-claim
                // enumeration keeps the element-slot refusal
                _ => {
                    return Err(LowerError::unsupported(
                        span,
                        "a multi-claim list element",
                        "the hook fact names one claim; an element whose claims span several \
                         words keeps the element-slot refusal; per-span deinit claims own the seam",
                    ));
                },
            }
        };
        // the mint stamps the minting module's own function-table row: a
        // linked producer's hook index names a body the minting module
        // cannot resolve
        if let Some((hook, _)) = hook_claim.as_ref()
            && hook.module != 0
        {
            return Err(LowerError::unsupported(
                span,
                "a linked deinit-carrying list element",
                "the hook fact stamps the storing module's own function-table row, so a linked \
                 producer's hook index cannot ride it; per-span deinit claims own the seam",
            ));
        }
        let push = crate::native::unique_push_row()
            .expect("the construction push's unique door is covered by the native table");
        let mut staged = vec![SlotType::Ref];
        let mut moves = vec![(0usize, list)];
        for addr in self.word_addrs(&staged_val.place, staged_val.ty)? {
            moves.push((staged.len(), addr.slot));
            staged.push(addr.slot_ty);
        }
        // the hook fact's stamp words trail the element span — the flat
        // index-and-tag pair, or a guarded claim's band, window word, index
        // and guarded tag — so the call's last staged word decides the
        // staging's shape and the dispatch seam mints the fact. A claim
        // this frame already spent stages no fact: the element's words
        // push as plain words, the first store's row already owning the
        // hook.
        let hook_live = hook_claim
            .as_ref()
            .is_some_and(|(_, offset)| self.claim_armed(item_val.place.base, *offset));
        let stamp_at = match hook_claim.as_ref().filter(|_| hook_live) {
            Some((hook, offset)) => {
                let words = Self::hook_stamp_words(
                    hook,
                    *offset,
                    u8::try_from(self.shapes.words(item_val.ty)?.len())
                        .expect("the element span fits u8"),
                );
                self.guard_staged_count(staged.len() + words)?;
                let at = staged.len();
                for _ in 0..words - 1 {
                    staged.push(SlotType::I64);
                }
                staged.push(SlotType::Tag);
                Some(at)
            },
            None => None,
        };
        self.guard_staged_count(staged.len())?;
        for (index, slot) in moves {
            self.emit(Op::Mov {
                dst: Slot::overlay(u8::try_from(index).expect("overlay word fits u8")),
                src: Slot::body(slot),
            });
            // index 0 is the construction target itself: the list is
            // the frame's own unique word, so its staging is a borrow
            // that never drops mid-construction — the value's real
            // death (a binder's scope end or the frame exit) owns the
            // count. The claim spends at its anchor word's staging
            if let Some((hook, offset)) = hook_claim.as_ref()
                && index == usize::from(*offset) + 1
            {
                self.rc.staged_claim_spend(&mut self.code, slot, hook);
            } else if index > 0 && staged[index] == SlotType::Ref {
                self.rc.staged_native(slot, false);
            }
        }
        if let (Some((hook, offset)), Some(at)) = (hook_claim.as_ref(), stamp_at) {
            let whole = u8::try_from(self.shapes.words(item_val.ty)?.len())
                .expect("the element span fits u8");
            self.stage_hook_stamp(at, *offset, hook, whole)?;
        }
        self.overlay_site(&staged, &[SlotType::Ref]);
        let kidx = self.pool(self.funcref_const(Callee::Builtin(push)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: u8::try_from(staged.len()).expect("argument count fits u8"),
        });
        self.rc.native_done(&mut self.code);
        // the unique door's answer is the receiver's own word: the
        // native mutated the object in place and moved no count, so the
        // slot's own claim persists with no re-store — the re-production
        // keeps the entry's placement facts current
        self.rc.produced(list);
        Ok(())
    }

    /// The empty-list word: the zero-argument `list_new` call whose one
    /// Ref result lands on the overlay (the empty `list_new` call still
    /// needs its one-word overlay area — the result must land
    /// somewhere), copied into a fresh body word the frame owns.
    pub(in crate::func) fn list_new_word(&mut self) -> Result<u8, LowerError> {
        let native = crate::native::lookup("list_new")
            .expect("the list surface is covered by the native table");
        self.overlay_site(&[], &[SlotType::Ref]);
        self.rc.native_open();
        let kidx = self.pool(self.funcref_const(Callee::Builtin(native)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: 0,
        });
        self.rc.native_done(&mut self.code);
        let list = self.temp_word(SlotType::Ref)?;
        self.emit(Op::Mov {
            dst: Slot::body(list),
            src: Slot::overlay(0),
        });
        self.rc.produced(list);
        Ok(list)
    }

    /// One generic-application constructor call `list[t]()`:
    /// the head resolved in the type namespace and the checker typed
    /// the result `list<arg>`; the runtime half is `list_new` — the
    /// element type argument never reaches the code, every list being
    /// the one Ref word. The one-parameter collection heads with a value
    /// argument dispatch to their own seam.
    pub(in crate::func) fn ctor_call(
        &mut self,
        recv: &Expr,
        args: &[CallArg],
        span: Span,
    ) -> Result<Place, LowerError> {
        let Some(head) = single_path_ident(recv) else {
            return Err(mismatch("a type application"));
        };
        let Some(def) = self.analyzed.package.lookup_type(&head.name) else {
            return Err(LowerError::unsupported(
                span,
                "an indexed callee",
                "the head names no type; indexing is outside the lowered surface",
            ));
        };
        let one_param_fieldless = self
            .analyzed
            .decls
            .structs
            .get(&def)
            .is_some_and(|shape| shape.params.len() == 1 && shape.fields.is_empty());
        if one_param_fieldless && head.name.as_str() == "chan" {
            return self.chan_ctor(args);
        }
        if one_param_fieldless && head.name.as_str() == "arena" {
            return self.arena_ctor(args);
        }
        if one_param_fieldless && head.name.as_str() == "box" {
            return self.box_ctor(args, span);
        }
        if one_param_fieldless && head.name.as_str() == "cell" {
            return self.cell_ctor(args, span);
        }
        if !one_param_fieldless {
            return Err(LowerError::unsupported(
                span,
                "a type-application constructor",
                "only the collection types construct by type application",
            ));
        }
        if !args.is_empty() {
            return Err(mismatch("the empty-list constructor's arguments"));
        }
        let list = self.list_new_word()?;
        Ok(Place {
            base: list,
            shape: PlaceShape::Word(SlotType::Ref),
        })
    }

    /// The channel's construction: the one type application carrying a
    /// value argument — the bound staged to `chan_new`, whose Ref answer
    /// the frame owns
    fn chan_ctor(&mut self, args: &[CallArg]) -> Result<Place, LowerError> {
        let [cap] = args else {
            return Err(mismatch("the channel constructor's bound"));
        };
        // the checker contained the bound to int, so the value is
        // the one i64 word its place names
        let bound = self.value(&cap.value)?.place.base;
        let native = crate::native::lookup("chan_new")
            .expect("the channel surface is covered by the native table");
        self.overlay_site(&[SlotType::I64], &[SlotType::Ref]);
        self.rc.native_open();
        self.emit(Op::Mov {
            dst: Slot::overlay(0),
            src: Slot::body(bound),
        });
        self.rc.staged_native(bound, false);
        let kidx = self.pool(self.funcref_const(Callee::Builtin(native)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: 1,
        });
        self.rc.native_done(&mut self.code);
        let chan = self.temp_word(SlotType::Ref)?;
        self.emit(Op::Mov {
            dst: Slot::body(chan),
            src: Slot::overlay(0),
        });
        self.rc.produced(chan);
        Ok(Place {
            base: chan,
            shape: PlaceShape::Word(SlotType::Ref),
        })
    }

    /// The arena's construction (the read-side aliasing container):
    /// the empty-arena spelling `arena[t]()`, the element type never
    /// reaching the code (every arena one Ref word) — the runtime
    /// half is `arena_new`, whose Ref answer the frame owns
    fn arena_ctor(&mut self, args: &[CallArg]) -> Result<Place, LowerError> {
        if !args.is_empty() {
            return Err(mismatch("the empty-arena constructor's arguments"));
        }
        let native = crate::native::lookup("arena_new")
            .expect("the arena surface is covered by the native table");
        self.overlay_site(&[], &[SlotType::Ref]);
        self.rc.native_open();
        let kidx = self.pool(self.funcref_const(Callee::Builtin(native)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: 0,
        });
        self.rc.native_done(&mut self.code);
        let arena = self.temp_word(SlotType::Ref)?;
        self.emit(Op::Mov {
            dst: Slot::body(arena),
            src: Slot::overlay(0),
        });
        self.rc.produced(arena);
        Ok(Place {
            base: arena,
            shape: PlaceShape::Word(SlotType::Ref),
        })
    }

    /// The owning container's construction `box[t](v)`: the held
    /// value's whole word span stages to `box_new`, whose Ref answer
    /// the frame owns — the element type never reaching the code,
    /// every box one Ref word. A deinit-carrying held value spends
    /// its claim at the staging and rides the construction as a
    /// hook fact: the claim's stamp beside the span, fired at
    /// whichever door ends the held value's life
    fn box_ctor(&mut self, args: &[CallArg], span: Span) -> Result<Place, LowerError> {
        let [value] = args else {
            return Err(mismatch("the box constructor's value"));
        };
        let elem = self.val(span)?.ty;
        let elem = self
            .shapes
            .box_element(elem)
            .ok_or_else(|| mismatch("the box constructor's element type"))?;
        let incoming = self.value(&value.value)?;
        let deinit = self.deinit_claims(incoming.ty, value.value.span())?;
        // a tuple's per-element claims anchor inside the span, so one
        // fact cannot name them; every other claim rides the stamp, a
        // guarded claim's band carrying its member tag per nesting
        // level
        let tuple_payload = matches!(&*self.shapes.shape(incoming.ty)?, Shape::Tuple(_));
        let claim = match deinit.as_slice() {
            [] => None,
            _ if tuple_payload => {
                return Err(LowerError::unsupported(
                    value.value.span(),
                    "a deinit-carrying tuple payload",
                    "the hook fact names one payload span: a tuple's per-element claims anchor \
                     inside the span; per-span deinit claims own the seam",
                ));
            },
            [claim] => Some((claim.offset, claim.hook.clone())),
            _ => {
                return Err(LowerError::unsupported(
                    value.value.span(),
                    "a multi-claim box value",
                    "the box's hook fact names one claim; a value whose claims span several words \
                     keeps the refusal; per-span deinit claims own the seam",
                ));
            },
        };
        // the construction mints a hook fact, so its payload must be the
        // frame's own value: a borrowed one would arm a second claim
        if claim.is_some() {
            self.refuse_unowned_claim(
                incoming.place.base,
                incoming.ty,
                value.value.span(),
                "a deinit-carrying box payload from a borrow",
            )?;
        }
        // the flat stamp names the payload's whole span as its argument
        // window: a claim anchored inside the span has no door at the
        // fire, and the guarded stamp's window encoding owns that shape
        let payload_width = self.shapes.words(incoming.ty)?.len();
        if let Some((offset, hook)) = claim.as_ref()
            && hook.guards.is_empty()
            && (usize::from(*offset) != 0 || usize::from(hook.width) != payload_width)
        {
            return Err(LowerError::unsupported(
                value.value.span(),
                "a deinit-carrying box payload's nested claim",
                "the hook fact's flat stamp names the payload's whole span as its argument \
                 window; a claim anchored inside the span needs the guarded stamp's window \
                 encoding",
            ));
        }
        // the construction stamps the minting module's own
        // function-table row: a linked producer's hook index names
        // a body the minting module cannot resolve, so the mint
        // refuses the held value whole
        if let Some((_, hook)) = claim.as_ref()
            && hook.module != 0
        {
            return Err(LowerError::unsupported(
                value.value.span(),
                "a linked deinit-carrying box value",
                "the hook fact stamps the sending module's own function-table row, so a linked \
                 producer's hook index cannot ride it; per-span deinit claims own the seam",
            ));
        }
        let mut incoming = incoming;
        if incoming.ty != elem {
            // a claim payload never re-spans: the claim anchors the
            // source's own words, and a staging temp would strand
            // it behind a clean check
            if claim.is_some() && !self.diverges_at(value.value.span()) {
                return Err(LowerError::unsupported(
                    value.value.span(),
                    "a deinit-carrying box value",
                    "the value's span re-spans into a staging temp no claim contract covers",
                ));
            }
            let temp = self.temp_span(elem)?;
            self.widen_into(&temp, elem, &incoming, value.value.span())?;
            incoming = TypedPlace {
                place: temp,
                ty: elem,
            };
        }
        let mut elem_slots: Vec<SlotType> = self.shapes.words(elem)?.to_vec();
        let payload_width = u8::try_from(elem_slots.len()).expect("the payload span fits u8");
        // the hook fact's stamp words trail the held span — the flat
        // index-and-tag pair, or a guarded claim's member band, window
        // word, index and guarded tag — so the call's last staged word
        // decides the staging's shape and the dispatch seam mints the
        // fact from the calling frame's context. A claim this frame
        // already spent stages no fact: the span lands as plain words.
        let claim_live = claim
            .as_ref()
            .is_some_and(|(offset, _)| self.claim_armed(incoming.place.base, *offset));
        let stamp_at = match claim.as_ref().filter(|_| claim_live) {
            Some((offset, hook)) => {
                let words = Self::hook_stamp_words(hook, *offset, payload_width);
                self.guard_staged_count(elem_slots.len() + words)?;
                let at = elem_slots.len();
                for _ in 0..words - 1 {
                    elem_slots.push(SlotType::I64);
                }
                elem_slots.push(SlotType::Tag);
                Some(at)
            },
            None => None,
        };
        self.overlay_site(&elem_slots, &[SlotType::Ref]);
        let addrs = self.word_addrs(&incoming.place, incoming.ty)?;
        self.rc.native_open();
        for (index, word) in addrs.iter().enumerate() {
            let at = u8::try_from(index).expect("the element span fits the overlay");
            self.emit(Op::Mov {
                dst: Slot::overlay(at),
                src: Slot::body(word.slot),
            });
            // the claim spends at its anchor word's staging: the
            // band clears, the owned entry leaves (this frame's
            // doors never fire the hook — the fact rides the minted
            // stamp into the container), and the span's counts keep
            // the send's own flush discipline
            if let Some((offset, hook)) = claim.as_ref()
                && usize::from(*offset) == index
            {
                self.rc.staged_claim_spend(&mut self.code, word.slot, hook);
            } else {
                self.rc.staged_native(word.slot, false);
            }
        }
        if let (Some((offset, hook)), Some(at)) = (claim.as_ref(), stamp_at) {
            self.stage_hook_stamp(at, *offset, hook, payload_width)?;
        }
        let native = crate::native::lookup("box_new")
            .expect("the box surface is covered by the native table");
        let kidx = self.pool(self.funcref_const(Callee::Builtin(native)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: u8::try_from(elem_slots.len()).expect("the element span fits a call"),
        });
        self.rc.native_done(&mut self.code);
        let boxed = self.temp_word(SlotType::Ref)?;
        self.emit(Op::Mov {
            dst: Slot::body(boxed),
            src: Slot::overlay(0),
        });
        self.rc.produced(boxed);
        Ok(Place {
            base: boxed,
            shape: PlaceShape::Word(SlotType::Ref),
        })
    }

    /// The shared cell's construction `cell[t](v)`: the held value's
    /// whole word span stages to `box_new` behind a leading marker
    /// word, so the dispatch seam allocates the fiber-confined shared
    /// flavor, whose store writes in place at every alias count. The
    /// marker leads the span because a hook fact's stamp trails its
    /// payload (the last staged word decides the staging's shape), and
    /// no payload word opens with a reserved tag. The payload copies
    /// (the checker refuses `~Copyable` elements), so no hook fact ever
    /// stages; the belt at the type-application refusal keeps that
    /// contract at the lowering's own door.
    fn cell_ctor(&mut self, args: &[CallArg], span: Span) -> Result<Place, LowerError> {
        let [value] = args else {
            return Err(mismatch("the cell constructor's value"));
        };
        let elem = self.val(span)?.ty;
        let elem = self
            .shapes
            .cell_element(elem)
            .ok_or_else(|| mismatch("the cell constructor's element type"))?;
        let incoming = self.value(&value.value)?;
        if !self
            .deinit_claims(incoming.ty, value.value.span())?
            .is_empty()
        {
            return Err(
                LowerError::unsupported(
                    value.value.span(),
                    "a deinit-carrying cell value",
                    "the cell's store writes in place at every alias count; the payload \
                     copies,                      and a `~Copyable` value's claim has no cell \
                     story",
                ),
            );
        }
        let mut elem_slots: Vec<SlotType> = self.shapes.words(elem)?.to_vec();
        // the shared flavor's marker: one leading reserved-tag word
        self.guard_staged_count(elem_slots.len() + 1)?;
        elem_slots.insert(0, SlotType::Tag);
        self.overlay_site(&elem_slots, &[SlotType::Ref]);
        let addrs = self.word_addrs(&incoming.place, incoming.ty)?;
        self.rc.native_open();
        for (index, word) in addrs.iter().enumerate() {
            let at = u8::try_from(index + 1).expect("the element span fits the overlay");
            self.emit(Op::Mov {
                dst: Slot::overlay(at),
                src: Slot::body(word.slot),
            });
            self.rc.staged_native(word.slot, false);
        }
        self.emit(Op::TagNew {
            dst: Slot::overlay(0),
            tag: ds_abi::native::CELL_SHARED_STAMP,
        });
        let native = crate::native::lookup("box_new")
            .expect("the box surface is covered by the native table");
        let kidx = self.pool(self.funcref_const(Callee::Builtin(native)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: u8::try_from(elem_slots.len()).expect("the element span fits a call"),
        });
        self.rc.native_done(&mut self.code);
        let cell = self.temp_word(SlotType::Ref)?;
        self.emit(Op::Mov {
            dst: Slot::body(cell),
            src: Slot::overlay(0),
        });
        self.rc.produced(cell);
        Ok(Place {
            base: cell,
            shape: PlaceShape::Word(SlotType::Ref),
        })
    }

    /// One map constructor call `map[k, v]()`: the checker typed
    /// the result `map<key, value>`; the runtime half is `map_new` — the
    /// type arguments never reach the code, every map being the one Ref
    /// word. The empty-map word's overlay discipline is `list_new`'s: the
    /// one-word overlay area exists because the result must land
    /// somewhere.
    pub(in crate::func) fn map_ctor_call(&mut self, args: &[CallArg]) -> Result<Place, LowerError> {
        if !args.is_empty() {
            return Err(mismatch("the empty-map constructor's arguments"));
        }
        let native = crate::native::lookup("map_new")
            .expect("the map surface is covered by the native table");
        self.overlay_site(&[], &[SlotType::Ref]);
        self.rc.native_open();
        let kidx = self.pool(self.funcref_const(Callee::Builtin(native)));
        self.emit(Op::Call {
            callee: kidx,
            nargs: 0,
        });
        self.rc.native_done(&mut self.code);
        let map = self.temp_word(SlotType::Ref)?;
        self.emit(Op::Mov {
            dst: Slot::body(map),
            src: Slot::overlay(0),
        });
        self.rc.produced(map);
        Ok(Place {
            base: map,
            shape: PlaceShape::Word(SlotType::Ref),
        })
    }

    /// One embedded comptime answer: the evaluator's recorded constant
    /// lowered exactly like the literal a user would have written at the
    /// call's own span (whose checked type is the call's result type, so
    /// the literal arm reads a sound fact).
    pub(in crate::func) fn embedded_value(
        &mut self,
        constant: &crate::ComptimeConst,
        ty: Ty,
        span: Span,
    ) -> Result<Place, LowerError> {
        if let crate::ComptimeConst::List(items) = constant {
            return self.embedded_list(items, span);
        }
        if let crate::ComptimeConst::Tuple(items) = constant {
            return self.embedded_tuple(items, ty, span);
        }
        let synth = embedded_const_expr(constant, span)?;
        let typed = self.value(&synth)?;
        Ok(typed.place)
    }

    /// A tuple answer: the tuple literal a user would have written at
    /// the call's span — one word per element staged into the tuple's
    /// own span from the call's checked tuple shape, each element's
    /// literal keyed by its position's field (the evaluator refused
    /// every answer whose element is not one embeddable scalar over its
    /// position's element type before recording it, so an element whose
    /// word disagrees with its field is the belt refusal).
    pub(in crate::func) fn embedded_tuple(
        &mut self,
        items: &[crate::ComptimeConst],
        ty: Ty,
        span: Span,
    ) -> Result<Place, LowerError> {
        let shape = self.shapes.shape(ty)?;
        let Shape::Tuple(s) = &*shape else {
            return Err(LowerError::unsupported(
                span,
                "an embedded tuple answer",
                "the call's checked type is not a tuple; the evaluator's gate disagrees with                  the recorded answer",
            ));
        };
        if s.fields.len() != items.len() {
            return Err(LowerError::unsupported(
                span,
                "an embedded tuple answer",
                "the answer's arity disagrees with the call's checked tuple; the evaluator's                  gate disagrees with the recorded answer",
            ));
        }
        let target = self.temp_span(ty)?;
        for (field, item) in s.fields.iter().zip(items) {
            let place = self.embedded_tuple_word(item, field.slot(), span)?;
            self.emit(Op::Mov {
                dst: Slot::body(target.base + field.word),
                src: Slot::body(place.base),
            });
            if field.slot() == SlotType::Ref {
                self.rc
                    .copied(&mut self.code, target.base + field.word, place.base);
            }
        }
        Ok(target)
    }

    /// One embedded tuple element's literal word: the scalar atoms stage
    /// their own literal and a string its interned word; the literal's
    /// intrinsic classification must agree with the tuple field's.
    pub(in crate::func) fn embedded_tuple_word(
        &mut self,
        item: &crate::ComptimeConst,
        field_slot: SlotType,
        span: Span,
    ) -> Result<Place, LowerError> {
        let disagrees = "the element's word disagrees with its tuple field; the evaluator's                          gate disagrees with the recorded answer";
        match item {
            crate::ComptimeConst::Str(text) => {
                if field_slot != SlotType::Ref {
                    return Err(LowerError::unsupported(
                        span,
                        "an embedded tuple element",
                        disagrees,
                    ));
                }
                self.string_expr(&[StrPart::Text {
                    span,
                    text: text.clone(),
                }])
            },
            crate::ComptimeConst::Int(value) => {
                if field_slot != SlotType::I64 {
                    return Err(LowerError::unsupported(
                        span,
                        "an embedded tuple element",
                        disagrees,
                    ));
                }
                self.literal(
                    &Literal::Int {
                        suffix: String::new(),
                        text: value.to_string(),
                    },
                    span,
                )
            },
            crate::ComptimeConst::Float(value) => {
                if field_slot != SlotType::F64 {
                    return Err(LowerError::unsupported(
                        span,
                        "an embedded tuple element",
                        disagrees,
                    ));
                }
                self.literal(
                    &Literal::Float {
                        suffix: String::new(),
                        text: value.to_string(),
                    },
                    span,
                )
            },
            crate::ComptimeConst::Bool(value) => {
                if field_slot != SlotType::Bool {
                    return Err(LowerError::unsupported(
                        span,
                        "an embedded tuple element",
                        disagrees,
                    ));
                }
                self.literal(&Literal::Bool(*value), span)
            },
            crate::ComptimeConst::List(_) | crate::ComptimeConst::Tuple(_) => {
                Err(LowerError::unsupported(
                    span,
                    "an embedded tuple element",
                    "a nested compound answer refuses at the evaluator",
                ))
            },
        }
    }

    /// A list answer: the list literal a user would have written at the
    /// call's span — one `list_push` per element, each element's literal
    /// staged from the element type the call's own checked fact names
    /// (the evaluator refused every answer whose call type is not the
    /// list application before recording it).
    pub(in crate::func) fn embedded_list(
        &mut self,
        items: &[crate::ComptimeConst],
        span: Span,
    ) -> Result<Place, LowerError> {
        let elem_ty = self.embedded_list_element_ty(span)?;
        let list = self.list_new_word()?;
        self.list_push_each(list, items, |this, item| {
            Ok((this.embedded_scalar(item, elem_ty, span)?, span))
        })?;
        Ok(Place {
            base: list,
            shape: PlaceShape::Word(SlotType::Ref),
        })
    }

    /// The element type of one embedded list answer's call site: the one
    /// application argument of the singleton apply the checker recorded
    /// at the span (the evaluator's embed gate and this read agree; a
    /// disagreement is the belt refusal, never a silent mis-lowering).
    pub(in crate::func) fn embedded_list_element_ty(&self, span: Span) -> Result<Ty, LowerError> {
        let ty = self.val(span)?.ty;
        let elem = self
            .analyzed
            .decls
            .universe
            .members(ty)
            .first()
            .and_then(|&atom| {
                let decl = self.universe().atom_decl(atom).ok()?;
                match &decl.kind {
                    AtomKind::Apply(_, args) => args.first().copied(),
                    _ => None,
                }
            });
        elem.ok_or_else(|| {
            LowerError::unsupported(
                span,
                "an embedded list answer",
                "the call's checked type is not a list application; the evaluator's gate \
                 disagrees with the recorded answer",
            )
        })
    }

    /// One embedded element's literal place: the element type comes from
    /// the list's own construction because the synthesized node carries
    /// no checked fact of its own.
    pub(in crate::func) fn embedded_scalar(
        &mut self,
        constant: &crate::ComptimeConst,
        ty: Ty,
        span: Span,
    ) -> Result<TypedPlace, LowerError> {
        let place = match constant {
            crate::ComptimeConst::Str(text) => self.string_expr(&[StrPart::Text {
                span,
                text: text.clone(),
            }])?,
            crate::ComptimeConst::Int(value) => self.literal(
                &Literal::Int {
                    suffix: String::new(),
                    text: value.to_string(),
                },
                span,
            )?,
            crate::ComptimeConst::Float(value) => self.literal(
                &Literal::Float {
                    suffix: String::new(),
                    text: value.to_string(),
                },
                span,
            )?,
            crate::ComptimeConst::Bool(value) => self.literal(&Literal::Bool(*value), span)?,
            crate::ComptimeConst::List(_) => {
                return Err(LowerError::unsupported(
                    span,
                    "an embedded list element",
                    "a nested list answer refuses at the evaluator",
                ));
            },
            crate::ComptimeConst::Tuple(_) => {
                return Err(LowerError::unsupported(
                    span,
                    "an embedded list element",
                    "a nested tuple answer refuses at the evaluator",
                ));
            },
        };
        Ok(TypedPlace { place, ty })
    }

    /// Constructs one minted enum case by call form: the case's own
    /// struct span, fields filled positionally or by name, exactly like a
    /// struct literal with positional slots admitted.
    pub(in crate::func) fn case_value(
        &mut self,
        args: &[CallArg],
        ty: Ty,
    ) -> Result<Place, LowerError> {
        let shape = self.shapes.shape(ty)?;
        let Shape::Struct(s) = &*shape else {
            return Err(mismatch("a case construction"));
        };
        let target = self.temp_span(ty)?;
        for (index, arg) in args.iter().enumerate() {
            let position = match &arg.name {
                Some(name) => s
                    .fields
                    .iter()
                    .position(|f| f.name.as_deref() == Some(name.name.as_str()))
                    .ok_or_else(|| mismatch("a case construction field"))?,
                None => index,
            };
            let Some(field) = s.fields.get(position) else {
                return Err(mismatch("a case construction slot"));
            };
            let v = self.value(&arg.value)?;
            let addrs = self
                .word_addrs(&v.place, v.ty)
                .map_err(|err| err.respanned(arg.value.span()))?;
            if addrs.len() != field.width() {
                // a member value into a union-typed payload field re-spans
                // through the field's own region, the literal store's rule
                let members = self.field_members(ty, position)?;
                self.store_union_member_field(
                    target.base + field.word,
                    members.as_deref(),
                    &v,
                    arg.span,
                )?;
                continue;
            }
            // a claim-carrying payload keeps every claim it carries: the
            // whole-span store moves them onto the slot's own words, the
            // struct literal's rule
            if !self.deinit_claims(v.ty, arg.value.span())?.is_empty() {
                self.transfer_claims(target.base + field.word, v.place.base, v.ty)?;
            }
            // a fn-typed payload field holds the closure Ref word: the
            // struct literal's own store rule (the proven scalar wrapping,
            // the unproven word refusing)
            let addrs = if field.slot() == SlotType::Ref && addrs[0].slot_ty == SlotType::Fn {
                vec![self.stage_heap_fn(&v, arg.span)?]
            } else {
                addrs
            };
            self.store_field_span(target.base, field, &addrs);
        }
        Ok(target)
    }

    /// The case-construction door both spellings share: a payloaded case
    /// of a user-declared generic enum constructs over the call's own
    /// checked application (the per-application case the checker's
    /// construction record names), every other case or tag over its own
    /// atom.
    pub(in crate::func) fn case_value_for(
        &mut self,
        args: &[CallArg],
        ty: Ty,
        case_def: DefId,
        span: Span,
    ) -> Result<Place, LowerError> {
        let generic_enum = self
            .analyzed
            .decls
            .cases
            .get(&case_def)
            .and_then(|case| self.analyzed.decls.enums.get(&case.enum_def))
            .is_some_and(|shape| !shape.params.is_empty());
        if generic_enum {
            return self.applied_case_value(args, ty, case_def, span);
        }
        self.case_value(args, ty)
    }

    /// Constructs one payloaded case of a user-declared generic enum's
    /// application: the call's checked type is the application itself,
    /// so the temp spans the application's whole union — the case's
    /// tag minted at the tag word, the dead region zeroed, and each
    /// payload slot stored at the case's claimed region offsets. A
    /// single-case application lays out as its sole case's shape, so the
    /// temp spans the case's own fields and no tag word exists.
    pub(in crate::func) fn applied_case_value(
        &mut self,
        args: &[CallArg],
        ty: Ty,
        case_def: DefId,
        span: Span,
    ) -> Result<Place, LowerError> {
        let app = self.only_atom(ty, span)?;
        let Some(cases) = self.shapes.apply_cases_of(app) else {
            return Err(LowerError::unsupported(
                span,
                "a case construction",
                "the application's case atoms never minted; a payload that never solved carries \
                 no value shape",
            ));
        };
        let Some(case) = cases.iter().find(|case| case.def == case_def) else {
            return Err(mismatch("a case construction"));
        };
        let Some(slots) = &case.slots else {
            return Err(mismatch("a case construction"));
        };
        let atom = case.atom;
        let shape = self.shapes.shape(ty)?;
        let (target, fields) = match &*shape {
            Shape::Union(union) => {
                let member = union
                    .member(atom)
                    .cloned()
                    .ok_or_else(|| mismatch("a case construction's member"))?;
                let target = self.temp_span(ty)?;
                let tag = self.shapes.tag_id(atom)?;
                self.emit(Op::TagNew {
                    dst: Slot::body(target.base),
                    tag,
                });
                self.zero_init_member(target.base, &union.words, &member.fields)?;
                (target, member.fields)
            },
            // a single-case application: the case's own shape, its
            // fields at consecutive words and every one written below
            Shape::Struct(s) | Shape::Tuple(s) => (self.temp_span(ty)?, s.fields.clone()),
            Shape::Word(_) => (self.temp_span(ty)?, Vec::new()),
        };
        let mut positional = 0usize;
        for arg in args {
            let position = if let Some(name) = &arg.name {
                fields
                    .iter()
                    .position(|field| field.name.as_deref() == Some(name.name.as_str()))
                    .ok_or_else(|| mismatch("a case construction field"))?
            } else {
                let index = positional;
                positional += 1;
                index
            };
            let Some(field) = fields.get(position) else {
                return Err(mismatch("a case construction slot"));
            };
            let Some(slot) = slots.get(position) else {
                return Err(mismatch("a case construction slot"));
            };
            let v = self.value(&arg.value)?;
            let addrs = self
                .word_addrs(&v.place, v.ty)
                .map_err(|err| err.respanned(arg.value.span()))?;
            if addrs.len() != field.width() {
                // a member value into a union-typed payload slot re-spans
                // through the slot's own region, the literal store's rule
                let members = self.universe().members(slot.ty).to_vec();
                self.store_union_member_field(
                    target.base + field.word,
                    Some(members.as_slice()),
                    &v,
                    arg.span,
                )?;
                continue;
            }
            // a claim-carrying payload keeps every claim it carries: the
            // whole-span store moves them onto the slot's own words,
            // exactly the non-generic case door's rule
            if !self.deinit_claims(v.ty, arg.value.span())?.is_empty() {
                self.transfer_claims(target.base + field.word, v.place.base, v.ty)?;
            }
            // a fn-typed payload slot holds the closure Ref word: the
            // struct literal's own store rule
            let addrs = if field.slot() == SlotType::Ref && addrs[0].slot_ty == SlotType::Fn {
                vec![self.stage_heap_fn(&v, arg.span)?]
            } else {
                addrs
            };
            self.store_field_span(target.base, field, &addrs);
        }
        Ok(target)
    }

    /// The literal-only parameter defaults a local call stages
    /// for its omitted trailing parameters: the checker proved each
    /// default's literal against its parameter type, so the call lowers
    /// them exactly like written arguments. A non-defaulted omission is
    /// the checker's to reject; the call-site span guard names anything
    /// that still slips through.
    pub(in crate::func) fn defaulted_args<'e>(
        &self,
        def: DefId,
        target: Callee,
        written: Vec<&'e Expr>,
    ) -> Vec<&'e Expr>
    where
        'a: 'e,
    {
        if !matches!(target, Callee::Local(_)) {
            return written;
        }
        let Some(sig) = self.analyzed.decls.fns.get(&def) else {
            return written;
        };
        let Some(missing) = sig.params.get(written.len()..) else {
            return written;
        };
        if !missing.iter().all(|param| param.default.is_some()) {
            return written;
        }
        let mut staged = written;
        staged.extend(
            missing
                .iter()
                .map(|param| param.default.as_ref().expect("checked directly above")),
        );
        staged
    }

    /// The literal-only parameter defaults a trait-method dispatch
    /// call stages at the call site for its omitted trailing parameters:
    /// the trait declaration is a defaulted member parameter's single
    /// authority, so the dot spelling and the qualified
    /// `Trait::method` spelling stage the trait member's registered
    /// defaults — the same literals the checker proved against the
    /// parameter types at this call site — exactly like written
    /// arguments. The staged exprs are span-preserving clones of the
    /// trait's declared literals, so the checker's span-keyed tables
    /// resolve them unchanged. A non-defaulted omission is the
    /// checker's to reject; the staged-width guard at the call names
    /// anything that slips through.
    pub(in crate::func) fn trait_default_exprs(
        &self,
        method: MethodId,
        written: usize,
    ) -> Vec<Expr> {
        let Some(sig) = self.analyzed.decls.members.get(&method) else {
            return Vec::new();
        };
        let Some(missing) = sig.params.get(written..) else {
            return Vec::new();
        };
        if !missing.iter().all(|param| param.default.is_some()) {
            return Vec::new();
        }
        missing
            .iter()
            .map(|param| param.default.clone().expect("checked directly above"))
            .collect()
    }

    /// The literal-only parameter defaults an inherent-member call
    /// stages at the call site for its omitted trailing parameters: the
    /// checker proves each default's literal against the parameter type
    /// at the call (inherent members own their body defaults — no trait
    /// declaration exists), so the call lowers them exactly like written
    /// arguments — the same staging the free-fn spelling applies, over
    /// the impl body's own declaration (the plan entry the dispatch
    /// resolved). The staged exprs are span-preserving clones, so the
    /// checker's span-keyed tables resolve them unchanged. A default the
    /// checker never typed refuses naming the seam; a non-defaulted
    /// omission is the checker's to reject, and the staged-width guard
    /// at the call names anything that slips through.
    pub(in crate::func) fn member_default_exprs(
        &self,
        index: u32,
        written: usize,
        span: Span,
    ) -> Result<Vec<Expr>, LowerError> {
        let Some(decl) = &self.plan.functions()[index as usize].decl else {
            return Ok(Vec::new());
        };
        let Some(missing) = decl.params.get(written..) else {
            return Ok(Vec::new());
        };
        if !missing.iter().all(|param| param.default.is_some()) {
            return Ok(Vec::new());
        }
        for param in missing {
            let default = param.default.as_ref().expect("checked directly above");
            if !self
                .analyzed
                .checked
                .expr_types
                .contains_key(&default.span())
            {
                return Err(LowerError::unsupported(
                    span,
                    "a defaulted trait-member parameter",
                    "the call site checks the trait's declared default while the staging lowers \
                     the impl body's own re-declared one; the two spellings disagree",
                ));
            }
        }
        Ok(missing
            .iter()
            .map(|param| {
                param
                    .default
                    .as_ref()
                    .expect("checked directly above")
                    .clone()
            })
            .collect())
    }
}

/// One embedded scalar answer's literal expression, the node a user
/// would have written at `span` (the compound answers lower through
/// their own paths in `embedded_value`, so a compound here is the belt
/// refusal).
pub(in crate::func) fn embedded_const_expr(
    constant: &crate::ComptimeConst,
    span: Span,
) -> Result<Expr, LowerError> {
    Ok(match constant {
        crate::ComptimeConst::Str(text) => Expr::Str {
            span,
            parts: vec![StrPart::Text {
                span,
                text: text.clone(),
            }],
        },
        crate::ComptimeConst::Int(value) => Expr::Literal {
            span,
            lit: Literal::Int {
                suffix: String::new(),
                text: value.to_string(),
            },
        },
        crate::ComptimeConst::Float(value) => Expr::Literal {
            span,
            lit: Literal::Float {
                suffix: String::new(),
                text: value.to_string(),
            },
        },
        crate::ComptimeConst::Bool(value) => Expr::Literal {
            span,
            lit: Literal::Bool(*value),
        },
        // the evaluator's gate refuses a compound inside a tuple, so this
        // is the belt refusal, never a silent mis-lowering
        crate::ComptimeConst::List(_) => {
            return Err(LowerError::unsupported(
                span,
                "an embedded tuple element",
                "a nested list answer refuses at the evaluator",
            ));
        },
        crate::ComptimeConst::Tuple(_) => {
            return Err(LowerError::unsupported(
                span,
                "an embedded tuple element",
                "a nested tuple answer refuses at the evaluator",
            ));
        },
    })
}
