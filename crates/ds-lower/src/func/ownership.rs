//! Ownership words: which body words carry heap references or tracked
//! counts, the RC binds, and the deinit claim and hook one value's type
//! answers.

use super::*;

impl FnLower<'_, '_, '_> {
    /// The Ref words the placement tracks for one value: the place's own
    /// word classification leads, so a closure word (a fn-typed value in
    /// a Ref-classified word) is tracked where the type-derived list
    /// would miss it.
    pub(super) fn tracked_words(&mut self, place: &Place, ty: Ty) -> Result<Vec<u8>, LowerError> {
        Ok(match place.shape {
            PlaceShape::Word(SlotType::Ref) => vec![place.base],
            _ if self.is_var_ty(ty) => vec![place.base],
            _ => self.count_words(place.base, ty)?,
        })
    }

    /// Whether a type is exactly one of the checker's minted type
    /// variables: its single value word is Raw and its runtime kind is
    /// the caller's fact.
    pub(super) fn is_var_ty(&self, ty: Ty) -> bool {
        match self.members(ty) {
            [only] => self.shapes.is_var_atom(*only),
            _ => false,
        }
    }

    /// The words the RC pass tracks for one value at `base`: its Ref
    /// words plus every Raw word — a type variable's own single word or
    /// a variable-keyed union member's region claim, whose runtime kind
    /// is the caller's fact. The VM's RC ops check the runtime kind, so
    /// a scalar instantiation decs nothing and a reference
    /// instantiation stays balanced.
    pub(super) fn count_words(&mut self, base: u8, ty: Ty) -> Result<Vec<u8>, LowerError> {
        let words = self.shapes.words(ty)?;
        Ok(words
            .iter()
            .enumerate()
            .filter(|(_, word)| **word == SlotType::Ref || **word == SlotType::Raw)
            .map(|(index, _)| base + u8::try_from(index).expect("span width fits u8"))
            .collect())
    }

    /// The words one store's incoming value still occupies in place: a
    /// self-store (`x = x`, `p.field = p.field`) reads the very words
    /// the store's replacement release would dec, so the release must
    /// skip them — the slot's content is the value being stored, and
    /// neither its count nor its deinit claim may move. Fresh answers
    /// stage at their own temps, so only a read naming the stored place
    /// itself lands here.
    pub(super) fn self_kept_words(&mut self, assigned: &TypedPlace) -> Result<Vec<u8>, LowerError> {
        Ok(self
            .word_addrs(&assigned.place, assigned.ty)?
            .iter()
            .map(|addr| addr.slot)
            .collect())
    }

    /// The establishment band word of one claim site: a fresh Tag body
    /// word at the first registration, the site's own at a
    /// re-registration (a literal's temp re-bound at its binder writes
    /// the same band once).
    pub(super) fn claim_band_word(&mut self, base: u8) -> Result<u8, LowerError> {
        match self.rc.claim_band(base) {
            Some(band) => Ok(band),
            None => self.temp_word(SlotType::Tag),
        }
    }

    /// The words a discarded value must account for: its tracked Ref
    /// words plus every claim anchor — a deinit value dying unnamed at a
    /// statement still runs its hooks.
    pub(super) fn discard_words(
        &mut self,
        place: &Place,
        ty: Ty,
        span: Span,
    ) -> Result<Vec<u8>, LowerError> {
        let mut words = self.tracked_words(place, ty)?;
        words.extend(self.register_claims(place.base, ty, span)?);
        words.sort_unstable();
        words.dedup();
        Ok(words)
    }

    /// Registers an owning binder with the RC pass: its tracked words
    /// (the place's own classification leads, so a closure word behind a
    /// fn-typed binding is owned by its binder — its dec fires at the
    /// checker-recorded last use, and a never-consumed word drops at its
    /// scope's end) plus every claim anchor its concrete type carries,
    /// so the binder's death runs each hook once.
    pub(super) fn rc_bind(
        &mut self,
        binder: Span,
        place: &Place,
        ty: Ty,
    ) -> Result<(), LowerError> {
        let mut words = self.tracked_words(place, ty)?;
        words.extend(self.register_claims(place.base, ty, binder)?);
        words.sort_unstable();
        words.dedup();
        // a binder aliasing a borrowed word (a parameter, a member
        // alias) keeps no claim here: the word never anchors one, the
        // owner's own drop site firing the hook once
        self.rc.bound(binder, &words);
        Ok(())
    }

    /// Marks a borrowed value's whole anchor window: the base word and
    /// every claim anchor `ty` carries join the borrowed set, each
    /// subject to the owned-interior guard on the placement's
    /// window-word mark. Every borrowed front door — a borrowing
    /// binder, the capture block's copy, a native's borrowed answer —
    /// marks through here, so the next claim-bearing type's door is
    /// correct by construction: a guarded union's claim anchors at its
    /// member's payload word, and a base-only mark leaves that anchor
    /// anchorable for a later const alias or discard to arm a second
    /// claim beside the owner's and fire the hook twice.
    pub(super) fn rc_mark_borrowed(
        &mut self,
        base: u8,
        ty: Ty,
        span: Span,
    ) -> Result<(), LowerError> {
        self.rc.borrowed_window_word(base);
        for claim in self.deinit_claims(ty, span)? {
            self.rc.borrowed_window_word(base + claim.offset);
        }
        Ok(())
    }

    /// Registers a borrowing binder (a parameter, a handler's member
    /// alias, a pattern field): its Ref words only. A borrow never owns
    /// the value's deinit — the owning frame's drop site fires the
    /// hook — so the value's base word and every claim anchor its span
    /// carries join the borrowed set, or a later binder aliasing one of
    /// them (a const alias, a discard) re-establishes a claim beside
    /// the owner's and fires the hook twice.
    pub(super) fn rc_bind_borrowed(
        &mut self,
        binder: Span,
        base: u8,
        ty: Ty,
    ) -> Result<(), LowerError> {
        let words = self.count_words(base, ty)?;
        self.rc_mark_borrowed(base, ty, no_span())?;
        self.rc.bound_borrowed(binder, base, &words);
        Ok(())
    }

    /// Every deinit claim a value of `ty` carries, each anchored at a word
    /// offset from the value's base: the value's own hook, or a bare
    /// tuple's per-element claims at their positional offsets — each
    /// element walks the same path a whole value does (its own hook, a
    /// nested tuple's element hooks, a base-word union field's guarded
    /// claim), so an element carrying a claim at its word never
    /// transfers unregistered.
    ///
    /// A union whose member set holds deinit-carrying atoms claims one
    /// claim per such member at the member's own reserved payload word:
    /// the hook stages that member's payload span, the guard test names
    /// its tag reading the union's tag word backward from the anchor,
    /// and the decs fold the member's own `Ref` words — the shape walk
    /// reserves each deinit member's payload exclusively, so the claims
    /// compose disjointly and a value carrying one member fires its one
    /// hook (the dead members' words hold the interned empty string).
    ///
    /// A value whose base word is a deinit-carrying union field's tag word
    /// claims the same way: the field's claim is the value's own, so the
    /// value's drop emits it and no second claim row exists.
    pub(super) fn deinit_claims(
        &mut self,
        ty: Ty,
        span: Span,
    ) -> Result<Vec<DeinitClaim>, LowerError> {
        match self.members(ty) {
            // a singleton value distributes its claims per word when it
            // lays out as a bare tuple
            [only] => self.element_claims(*only, span),
            // a union claims through its member walk
            _ => self.deinit_own_claims(ty, span),
        }
    }

    /// [`deinit_claims`](Self::deinit_claims) over one atom's value: a
    /// tuple atom's claims distribute over its elements at their
    /// positional word offsets, a struct's over its tuple-typed fields'
    /// elements; any other atom claims through the same site walk the
    /// whole value uses. A generic enum application walks its case atoms
    /// (or a single-case application's sole case shape) the same way, so
    /// a payloaded case's claim anchors where the application's span
    /// lays the case out. A two-slot scalar (the checked reference) lays
    /// out as a tuple shape without a tuple atom behind it, so it
    /// carries none.
    fn element_claims(&mut self, atom: TypeId, span: Span) -> Result<Vec<DeinitClaim>, LowerError> {
        // a generic enum application's value is its case union (or the
        // sole case's own shape): a payloaded case's claim anchors at
        // the case's payload word the application's span lays out, so
        // the walk follows the cases exactly as it follows a union's
        // members.
        if let Some(sole) = self.shapes.sole_case_atom(atom) {
            return self.element_claims(sole, span);
        }
        if self.shapes.is_enum_application(atom) {
            let cases = self.shapes.enum_case_atoms(atom)?;
            return self.union_claims(&cases, 0, span);
        }
        let shape = self.shapes.atom_shape(atom)?;
        match &*shape {
            Shape::Tuple(s) => {
                let Some(elements) = self.shapes.tuple_atom_elements(atom) else {
                    return Ok(Vec::new());
                };
                if elements.len() != s.fields.len() {
                    return Err(mismatch("a tuple's element spans"));
                }
                let mut claims = Vec::new();
                for (field, element) in s.fields.iter().zip(elements) {
                    for claim in self.element_claims(element, span)? {
                        claims.push(DeinitClaim {
                            offset: span_offset(field.word, claim.offset)?,
                            ..claim
                        });
                    }
                }
                Ok(claims)
            },
            // a struct's fields enumerate like a tuple's elements: a
            // claim-carrying field type (a tuple, a nominal struct with
            // its own nested claims, a union field) anchors its claims at
            // their own words inside the field's span, the field walk one
            // level deeper than the bare tuple's.
            Shape::Struct(s) => {
                let mut claims = Vec::new();
                for (index, field) in s.fields.iter().enumerate() {
                    let Some(members) = self.field_members_of(atom, index)? else {
                        continue;
                    };
                    let [only] = members.as_slice() else {
                        continue;
                    };
                    if !self.shapes.atom_carries_claim(*only, 0)? {
                        continue;
                    }
                    for claim in self.element_claims(*only, span)? {
                        claims.push(DeinitClaim {
                            offset: span_offset(field.word, claim.offset)?,
                            ..claim
                        });
                    }
                }
                if !claims.is_empty() && self.shapes.atom_declares_deinit(atom) {
                    return Err(LowerError::unsupported(
                        span,
                        "a deinit-carrying nested value",
                        "the value declares its own deinit, whose drop destroys every field's \
                         value; a nested value's own hook would free twice at the same death",
                    ));
                }
                // the value's own hooks read the whole span, so they
                // fire before any element's
                let own = self.atom_own_claims(atom, span)?;
                claims.splice(..0, own);
                Ok(claims)
            },
            _ => Ok(self.atom_own_claims(atom, span)?),
        }
    }

    /// [`deinit_claims`](Self::deinit_claims) over one atom's own shape:
    /// its declared deinit at the atom's base word plus every union-typed
    /// field's member claims anchored inside the field's span. A value
    /// declaring its own deinit beside a claim-carrying union field
    /// refuses — the own hook stages the whole value's span, whose death
    /// is the field's claim's to name alone.
    fn atom_own_claims(
        &mut self,
        atom: TypeId,
        span: Span,
    ) -> Result<Vec<DeinitClaim>, LowerError> {
        let own = self.own_claim(atom, span)?;
        let shape = self.shapes.atom_shape(atom)?;
        let mut fields = Vec::new();
        if let Shape::Struct(s) | Shape::Tuple(s) = &*shape {
            for (index, field) in s.fields.iter().enumerate() {
                let Some(members) = self.field_members_of(atom, index)? else {
                    continue;
                };
                if members.len() < 2 {
                    continue;
                }
                fields.extend(self.union_claims(&members, field.word, span)?);
            }
        }
        if own.is_some() && !fields.is_empty() {
            return Err(LowerError::unsupported(
                span,
                "a deinit-carrying union field",
                "the value already declares its own deinit, whose hook stages the whole value's \
                 span; the field's claim would dec beside it at the same death",
            ));
        }
        Ok(own.map_or(fields, |claim| vec![claim]))
    }

    /// The claims a value carrying several members holds: each member's
    /// value claims inside its own payload words exactly as a value of the
    /// member atom does, guarded by the member's tag at the union's tag
    /// word.
    fn deinit_own_claims(&mut self, ty: Ty, span: Span) -> Result<Vec<DeinitClaim>, LowerError> {
        let members = self.members(ty).to_vec();
        self.union_claims(&members, 0, span)
    }

    /// The claims one union's member set carries inside its region at
    /// `base`: every member's value claims as a value of its own atom does
    /// (`element_claims`), lifted to the member's payload words, and each
    /// claim gains the member's tag guard at the union's tag word.
    ///
    /// The shape layer reserves a claim-carrying member's whole payload
    /// exclusively, so members' claims anchor disjoint words and every
    /// member's hooks fire on its own arm.
    fn union_claims(
        &mut self,
        members: &[TypeId],
        base: u8,
        span: Span,
    ) -> Result<Vec<DeinitClaim>, LowerError> {
        let shape = self.shapes.members_shape(members, 0)?;
        let Shape::Union(u) = &shape else {
            // the empty member set (the unit type) carries no claim
            debug_assert!(members.is_empty(), "a union's member layout");
            return Ok(Vec::new());
        };
        let mut claims = Vec::new();
        for member in &u.members {
            let word = member.fields.first().map_or(0, |field| field.word);
            let member_claims = self.element_claims(member.atom, span)?;
            // this walk's member enumeration and the shape layer's
            // reservation predicate read two separate walks over the same
            // atoms: a member minting a claim without the reservation
            // would share its anchor word with another member's payload
            // and silently lift overlapping claims
            assert!(
                match self.shapes.atom_carries_claim(member.atom, 0) {
                    Ok(carries) => member_claims.is_empty() || carries,
                    // the depth-budget refusal is the walk's own typed
                    // error path; the assertion only pins the reservation
                    // predicate's agreement
                    Err(_) => true,
                },
                "a claim-carrying member the shape layer did not reserve"
            );
            for claim in member_claims {
                let offset = span_offset(word, claim.offset)?;
                let anchor = span_offset(base, offset)?;
                let mut guards = vec![(member.tag, offset)];
                guards.extend_from_slice(&claim.hook.guards);
                claims.push(DeinitClaim {
                    offset: anchor,
                    hook: Hook {
                        guards: Rc::from(guards),
                        ..claim.hook
                    },
                    staged: claim.staged,
                });
            }
        }
        Ok(claims)
    }

    /// One atom's declared deinit, anchored at its base word: the hook
    /// stages the atom's whole span and its `Ref` words dec with the
    /// claim. A linked producer's own synthesized body takes the foreign
    /// FuncRef; a local one addresses the enclosing module; a generic
    /// carrier refuses.
    fn own_claim(&mut self, atom: TypeId, span: Span) -> Result<Option<DeinitClaim>, LowerError> {
        if !self.shapes.atom_declares_deinit(atom) {
            return Ok(None);
        }
        let Some(def) = self.member_def(atom) else {
            return Ok(None);
        };
        let (pool, func, module) = if let Some(link) = self.plan.foreign_deinit(def) {
            (
                self.pool(Constant::FuncRef {
                    // position 0 is the enclosing module, so the dep
                    // entry's list position shifts by one
                    key: FuncRefKey::Dep(link.position + 1),
                    func: link.func,
                }),
                link.func,
                link.position + 1,
            )
        } else {
            let Some(index) = self.plan.deinit_index(def) else {
                return Err(LowerError::unsupported(
                    span,
                    "a deinit-carrying value",
                    "the struct's deinit is generic; monomorphic instantiation is the \
                     CALL_GENERIC seam",
                ));
            };
            (
                self.pool(Constant::FuncRef {
                    key: FuncRefKey::Dep(0), // the enclosing module
                    func: index,
                }),
                index,
                0,
            )
        };
        let staged: SpanWords = shape_words(&*self.shapes.atom_shape(atom)?).into();
        let refs = ref_offsets(&staged);
        let width = u8::try_from(staged.len()).expect("span width fits u8");
        Ok(Some(DeinitClaim {
            offset: 0,
            hook: Hook {
                pool,
                module,
                func,
                width,
                span: 0,
                refs,
                guards: Rc::from([]),
            },
            staged,
        }))
    }

    /// Wires one claim's hook, establishment band and `Ref` decs at its
    /// anchor word.
    pub(super) fn register_claim(
        &mut self,
        anchor: u8,
        claim: DeinitClaim,
    ) -> Result<(), LowerError> {
        self.overlay_site(&claim.staged, &[SlotType::I64]);
        let band = self.claim_band_word(anchor)?;
        let decs = Self::claim_dec_words(anchor, &claim);
        self.rc
            .claimed(&mut self.code, anchor, claim.hook, band, &decs);
        Ok(())
    }

    /// The struct definition one member atom resolves to: the atom's own
    /// row, or an application's constructor.
    fn member_def(&self, atom: TypeId) -> Option<DefId> {
        match self.analyzed.decls.defs_of_atoms.get(&atom).copied() {
            Some(def) => Some(def),
            None => match self
                .universe()
                .atom_decl(atom)
                .ok()
                .map(|decl| decl.kind.clone())
            {
                Some(AtomKind::Apply(ctor, _)) => {
                    self.analyzed.decls.defs_of_atoms.get(&ctor).copied()
                },
                _ => None,
            },
        }
    }

    /// Whether a value of `ty` carries any deinit claim (see
    /// [`deinit_claims`](Self::deinit_claims) for the claims themselves):
    /// the element and answer gates read it, positions that can never
    /// honor a hook.
    pub(super) fn carries_claim(&mut self, ty: Ty, span: Span) -> Result<bool, LowerError> {
        Ok(!self.deinit_claims(ty, span)?.is_empty())
    }

    /// Validates a value's claim position without building the claim: the
    /// literal runs it before any field store, so a refused position names
    /// the value rather than the field's span. The claim enumeration is
    /// the walk whose reach the position must honor.
    pub(super) fn validate_claim_position(&mut self, ty: Ty, span: Span) -> Result<(), LowerError> {
        self.deinit_claims(ty, span).map(|_| ())
    }

    /// Whether the claim anchored at one value's word is still this
    /// frame's: a claim spends at its first staging (a store, a capture,
    /// a construction), so a later store of the same binding finds none —
    /// its span stages as plain words, and no fact arms a second row
    /// beside the one the first store minted.
    pub(super) fn claim_armed(&self, base: u8, offset: u8) -> bool {
        self.rc.has_claim(base + offset)
    }

    /// Refuses to copy or hand out a claim-carrying value whose source
    /// word anchors no claim of this frame: a borrow parameter, or a
    /// pattern or const alias over one, carries the owning frame's claim,
    /// so a fresh span or a return would arm a second claim and fire the
    /// deinit twice. An owned word stays admissible even when its live
    /// union member carries no claim (the copied guarded claim reads the
    /// runtime tag), so the borrowed set is the provenance test.
    pub(super) fn refuse_unowned_claim(
        &mut self,
        base: u8,
        ty: Ty,
        span: Span,
        what: &'static str,
    ) -> Result<(), LowerError> {
        if self.rc.has_claim(base) || self.rc.anchors_claim(base) {
            return Ok(());
        }
        if self.deinit_claims(ty, span)?.is_empty() {
            return Ok(());
        }
        Err(LowerError::unsupported(
            span,
            what,
            "a `~Copyable` value cannot be copied out of a borrow: its deinit claim belongs to \
             the owner — the enclosing binding, or the closure object's hook fact for a captured \
             value — so a second claim here would fire the hook twice",
        ))
    }

    /// The words one claim's `Ref` decs name, in the claim's base frame:
    /// a fold over them never touches a word outside the claim, so a value
    /// whose base word anchors a field's claim keeps its other fields'
    /// counts (their binder decs them).
    pub(super) fn claim_dec_words(base: u8, claim: &DeinitClaim) -> Vec<u8> {
        claim
            .hook
            .refs
            .iter()
            .map(|offset| base + *offset)
            .collect()
    }

    /// Registers every claim a value of `ty` carries at `base`, returning
    /// the anchors a binder or a death must name.
    pub(super) fn register_claims(
        &mut self,
        base: u8,
        ty: Ty,
        span: Span,
    ) -> Result<Vec<u8>, LowerError> {
        let mut anchors = Vec::new();
        for claim in self.deinit_claims(ty, span)? {
            let anchor = base + claim.offset;
            if !self.rc.anchors_claim(anchor) {
                continue;
            }
            self.register_claim(anchor, claim)?;
            anchors.push(anchor);
        }
        Ok(anchors)
    }

    /// Moves every claim a source value carries to a destination of the
    /// same word layout: the destination's own anchor per offset. Each
    /// moved entry spends its band silently; the destination
    /// re-registers the claim under its own band.
    pub(super) fn transfer_claims(
        &mut self,
        dst_base: u8,
        src_base: u8,
        src_ty: Ty,
    ) -> Result<(), LowerError> {
        for claim in self.deinit_claims(src_ty, no_span())? {
            let from = src_base + claim.offset;
            let to = dst_base + claim.offset;
            if from != to && self.rc.has_claim(from) {
                self.rc.copied(&mut self.code, to, from);
            }
        }
        Ok(())
    }

    /// Spends every claim a source value carries: the value moved whole
    /// into a destination whose own registration re-arms the layout's
    /// anchors, so the source's establishment clears and the entry
    /// leaves without firing — no hook, no decs.
    pub(super) fn spend_claims(&mut self, src_base: u8, src_ty: Ty) -> Result<(), LowerError> {
        for claim in self.deinit_claims(src_ty, no_span())? {
            let from = src_base + claim.offset;
            self.rc.spend_claim(&mut self.code, from);
        }
        Ok(())
    }

    /// The tag ids one handled member set carries: the partition key a
    /// handler's claim walk reads off each claim's guard.
    pub(super) fn handled_tags(&mut self, handled: &[TypeId]) -> Result<Vec<u8>, LowerError> {
        handled
            .iter()
            .map(|member| self.shapes.tag_id(*member))
            .collect()
    }

    /// Spends every claim of the operand whose guard names no handled
    /// member: the kept value's claims leave with the re-span (the
    /// result's own registration arms its layout's anchors), the
    /// handled members' claims stay armed for the handler arm's drop.
    pub(super) fn spend_unhandled_claims(
        &mut self,
        src_base: u8,
        src_ty: Ty,
        handled_tags: &[u8],
    ) -> Result<(), LowerError> {
        for claim in self.deinit_claims(src_ty, no_span())? {
            let handled_member = claim
                .hook
                .guards
                .first()
                .is_some_and(|(tag, _)| handled_tags.contains(tag));
            if handled_member {
                continue;
            }
            self.rc.spend_claim(&mut self.code, src_base + claim.offset);
        }
        Ok(())
    }

    /// Fires every claim of the operand whose guard names a handled
    /// member: the handler arm consumed the receiver, so the handled
    /// member's value dies here with its own hook.
    pub(super) fn fire_handled_claims(
        &mut self,
        src_base: u8,
        src_ty: Ty,
        handled: &[TypeId],
    ) -> Result<(), LowerError> {
        let tags = self.handled_tags(handled)?;
        for claim in self.deinit_claims(src_ty, no_span())? {
            let handled_member = claim
                .hook
                .guards
                .first()
                .is_some_and(|(tag, _)| tags.contains(tag));
            if !handled_member {
                continue;
            }
            let anchor = src_base + claim.offset;
            if self.rc.has_claim(anchor) {
                self.rc.drop_word(&mut self.code, anchor);
            }
        }
        Ok(())
    }

    /// Registers the destination type's deinit claim at a written span:
    /// a re-span or a branch join writes the value's words at
    /// `base`, so a union destination anchors its one claim there — the
    /// drop shape the claim stages (the member's payload offset and the
    /// union's `Ref` offsets) is the destination's own, and the arm that
    /// wrote another member arms nothing (its band clears on the tag).
    /// Every join arm registers under the site's own band, so the
    /// reconciliation keeps the claim instead of dropping it on the arm
    /// that claimed it from another source's band.
    pub(super) fn register_claim_at(
        &mut self,
        base: u8,
        dst_ty: Ty,
        band: u8,
    ) -> Result<(), LowerError> {
        let claims = self.deinit_claims(dst_ty, no_span())?;
        let single = claims.len() == 1;
        for claim in claims {
            let anchor = base + claim.offset;
            // a tuple's per-element claims each need their own site band;
            // the one guarded claim shares the caller's
            let band = if single { band } else { self.claim_site_band(anchor)? };
            self.overlay_site(&claim.staged, &[SlotType::I64]);
            let decs = Self::claim_dec_words(anchor, &claim);
            self.rc
                .claimed(&mut self.code, anchor, claim.hook, band, &decs);
        }
        Ok(())
    }

    /// The establishment band of one claim site that several branch arms
    /// land: allocated once per destination word, so the arms' owned
    /// entries compare equal and the join's intersection keeps the claim.
    pub(super) fn claim_site_band(&mut self, base: u8) -> Result<u8, LowerError> {
        if let Some(band) = self.rc.site_band(base) {
            return Ok(band);
        }
        let band = self.temp_word(SlotType::Tag)?;
        self.rc.record_site_band(base, band);
        Ok(band)
    }

    // ---- params and scopes ---------------------------------------------------
}

/// The `Ref` word offsets of one claim's staged span.
fn ref_offsets(words: &[SlotType]) -> Rc<[u8]> {
    words
        .iter()
        .enumerate()
        .filter(|(_, slot)| matches!(slot, SlotType::Ref | SlotType::Raw))
        .map(|(offset, _)| u8::try_from(offset).expect("span offset fits u8"))
        .collect()
}

/// One nested claim's anchor offset below its enclosing value.
fn span_offset(base: u8, offset: u8) -> Result<u8, LowerError> {
    usize::from(base)
        .checked_add(usize::from(offset))
        .and_then(|at| u8::try_from(at).ok())
        .ok_or_else(|| mismatch("a value's claim span"))
}
