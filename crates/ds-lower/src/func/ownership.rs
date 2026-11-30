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

    /// Registers a borrowing binder (a parameter, a handler's member
    /// alias, a pattern field): its Ref words only. A borrow never owns
    /// the value's deinit — the owning frame's drop site fires the
    /// hook — so the base word joins the borrowed set and a later
    /// binder aliasing it (a const alias, a match binder) never
    /// re-establishes one.
    pub(super) fn rc_bind_borrowed(
        &mut self,
        binder: Span,
        base: u8,
        ty: Ty,
    ) -> Result<(), LowerError> {
        let words = self.count_words(base, ty)?;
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
    /// A union whose member set holds one deinit-carrying atom claims at
    /// the union's base: the hook stages that member's payload span and
    /// the guard test names its tag, so a value carrying another member
    /// fires nothing. Every `Ref` word of the value's span decs with the
    /// claim (the dead members' words hold the interned empty string).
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
            // a union claims at its base through its member walk
            _ => Ok(self.deinit_own_claim(ty, span)?.into_iter().collect()),
        }
    }

    /// [`deinit_claims`](Self::deinit_claims) over one atom's value: a
    /// tuple atom's claims distribute over its elements at their
    /// positional word offsets, a struct's over its tuple-typed fields'
    /// elements; any other atom claims through the same site walk the
    /// whole value uses. A two-slot scalar (the checked reference) lays
    /// out as a tuple shape without a tuple atom behind it, so it
    /// carries none.
    fn element_claims(&mut self, atom: TypeId, span: Span) -> Result<Vec<DeinitClaim>, LowerError> {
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
            // tuple-typed field's element claims anchor at their own
            // words inside the field's span, the field walk one level
            // deeper than the bare tuple's. A union-typed field (or a
            // tuple field a union element distributes over) rides the
            // value's own site walk above; the other field types carry
            // no claim of their own inside the inline span.
            Shape::Struct(s) => {
                let mut claims = Vec::new();
                for (index, field) in s.fields.iter().enumerate() {
                    let Some(members) = self.field_members_of(atom, index)? else {
                        continue;
                    };
                    let [only] = members.as_slice() else {
                        continue;
                    };
                    if self.shapes.tuple_atom_elements(*only).is_none() {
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
                        "a deinit-carrying tuple element",
                        "the value declares its own deinit, whose drop destroys every field's                          value; an element's own hook would free twice at the same death",
                    ));
                }
                if let Some(claim) = self.atom_own_claim(atom, span)? {
                    // the value's own hook reads the whole span, so it
                    // fires before any element's
                    claims.insert(0, claim);
                }
                Ok(claims)
            },
            _ => Ok(self.atom_own_claim(atom, span)?.into_iter().collect()),
        }
    }

    /// The claim one atom's value carries as its own shape (the tuple
    /// element path of [`deinit_claims`](Self::deinit_claims)): the same
    /// site resolution and layout as
    /// [`deinit_own_claim`](Self::deinit_own_claim), over the atom's own
    /// member set and shape.
    fn atom_own_claim(
        &mut self,
        atom: TypeId,
        span: Span,
    ) -> Result<Option<DeinitClaim>, LowerError> {
        let Some(site) = self.atom_claim_site(atom, span)? else {
            return Ok(None);
        };
        let shape = self.shapes.atom_shape(atom)?;
        self.claim_from_site(site, std::slice::from_ref(&atom), shape, span)
    }

    /// The claim a value of `ty` carries as its own shape: a deinit member
    /// of its member set, or a deinit-carrying union field at its base
    /// word.
    fn deinit_own_claim(&mut self, ty: Ty, span: Span) -> Result<Option<DeinitClaim>, LowerError> {
        let Some(site) = self.deinit_member(ty, span)? else {
            return Ok(None);
        };
        let shape = self.shapes.shape(ty)?;
        self.claim_from_site(site, self.members(ty), shape, span)
    }

    /// One claim site's hook and staged span, laid out against the claiming
    /// value's own shape: the union a base-word field lays out when the
    /// claim anchors a field (the member's payload span and its guard
    /// tag), the value's whole span otherwise.
    fn claim_from_site(
        &mut self,
        site: ClaimSite,
        members: &[TypeId],
        shape: Rc<Shape>,
        span: Span,
    ) -> Result<Option<DeinitClaim>, LowerError> {
        let Some(index) = self.plan.deinit_index(site.def) else {
            return Err(LowerError::unsupported(
                span,
                "a deinit-carrying value",
                "the struct's deinit is generic; monomorphic instantiation is the CALL_GENERIC \
                 seam",
            ));
        };
        let pool = self.pool(Constant::FuncRef {
            key: FuncRefKey::Dep(0), // the enclosing module
            func: index,
        });
        // the channel hook fact stamps this index: the send's staging
        // hands it to the channel native beside the payload span
        let func = index;
        // a union-typed value's claim anchors its base word
        let value_union = matches!(&*shape, Shape::Union(_));
        // The claim's own layout: the value's shape, or the union the
        // claim's own field lays out when the claim anchors a field.
        let layout = match &*shape {
            Shape::Union(_) => shape.clone(),
            _ if site.nested => {
                let [only] = members else {
                    return Err(LowerError::unsupported(
                        span,
                        "a deinit-carrying union field",
                        "its claim anchors a value's base word, so the value spans one member",
                    ));
                };
                let members = self.field_members_of(*only, site.field)?.ok_or_else(|| {
                    LowerError::unsupported(
                        span,
                        "a deinit-carrying union field",
                        "the field's union sides carry no solved member set",
                    )
                })?;
                Rc::new(self.shapes.members_shape(&members, 0)?)
            },
            _ => shape,
        };
        let refs = ref_offsets(&shape_words(&layout));
        let (staged, span_offset, guard): (Rc<[SlotType]>, u8, Option<u8>) =
            if let Shape::Union(u) = &*layout {
                let member = u.member(site.member).ok_or_else(|| {
                    LowerError::unsupported(span, "a union member", "its shape carries no row")
                })?;
                let base_word = member.fields.first().map_or(0, |field| field.word);
                (
                    site.staged.1.into(),
                    span_offset(base_word, site.staged.0)?,
                    Some(member.tag),
                )
            } else {
                (shape_words(&layout).into(), 0, None)
            };
        let width = u8::try_from(staged.len()).expect("span width fits u8");
        // a union-typed value claims at its base word (the tag the
        // guard reads); every other claim anchors its own field's word
        let offset = if value_union { 0 } else { site.field_word };
        Ok(Some(DeinitClaim {
            offset,
            hook: Hook {
                pool,
                func,
                width,
                span: span_offset,
                refs,
                guard,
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

    /// The deinit claim site one value of `ty` anchors — its struct
    /// definition, the union member whose payload stages the hook, that
    /// staged span's offset inside the payload, and whether the claim
    /// anchors a union field at the value's base word rather than the
    /// value's own member set. A single claim word and its tag guard name
    /// one hook, so a second deinit-carrying member refuses; a field past
    /// the base word would need the value's drop to emit a second claim.
    fn deinit_member(&mut self, ty: Ty, span: Span) -> Result<Option<ClaimSite>, LowerError> {
        let own = self.claim_member_in(self.members(ty), span)?;
        let nested = self.nested_claim_fields(ty, span)?;
        Self::resolve_claim_site(own, &nested, span)
    }

    /// The same site resolution over one atom's value (the tuple element
    /// path): its own declared deinit plus its shape's nested union
    /// fields. The field walks of the element's own claim budget stay
    /// out — a struct element's tuple-field claims enumerate in
    /// [`element_claims`](Self::element_claims), whose per-span anchors
    /// no single site names.
    fn atom_claim_site(
        &mut self,
        atom: TypeId,
        span: Span,
    ) -> Result<Option<ClaimSite>, LowerError> {
        let own = if self.shapes.atom_declares_deinit(atom) {
            self.claim_member_in(std::slice::from_ref(&atom), span)?
        } else {
            None
        };
        let mut nested = Vec::new();
        let shape = self.shapes.atom_shape(atom)?;
        if let Shape::Struct(s) | Shape::Tuple(s) = &*shape {
            self.nested_fields_of(atom, &s.fields, span, &mut nested)?;
        }
        Self::resolve_claim_site(own, &nested, span)
    }

    /// The one claim site a value anchors given its own deinit member and
    /// its nested union fields: a single claim word and one tag guard
    /// name one hook, so a second deinit-carrying member or field
    /// refuses. A nested site carries its field's own word and index —
    /// the claim anchors the field's word inside the value's span.
    fn resolve_claim_site(
        own: Option<ClaimSite>,
        nested: &[ClaimSite],
        span: Span,
    ) -> Result<Option<ClaimSite>, LowerError> {
        match (own, nested) {
            (None, []) => Ok(None),
            (Some(site), []) => Ok(Some(site)),
            (None, [site]) => Ok(Some(site.clone())),
            (None, [_, _, ..]) => Err(LowerError::unsupported(
                span,
                "a second deinit-carrying union field",
                "one claim word and one tag guard name one hook; per-span deinit claims own the \
                 seam",
            )),
            (Some(_), _) => Err(LowerError::unsupported(
                span,
                "a deinit-carrying union field",
                "the value already declares its own deinit, so its single claim word names one \
                 hook; per-span deinit claims own the seam",
            )),
        }
    }

    /// The one member in `members` that carries a deinit claim: a second
    /// one refuses at the same span.
    fn claim_member_in(
        &mut self,
        members: &[TypeId],
        span: Span,
    ) -> Result<Option<ClaimSite>, LowerError> {
        let mut found: Option<ClaimSite> = None;
        for atom in members {
            let Some((def, offset, slots)) = self.atom_claim(*atom, span)? else {
                continue;
            };
            if found.is_some() {
                return Err(LowerError::unsupported(
                    span,
                    "a second deinit-carrying union member",
                    "the union carries one claim word and one tag guard, so they name one hook; \
                     per-member claim rows own the seam",
                ));
            }
            found = Some(ClaimSite {
                def,
                member: *atom,
                staged: (offset, slots),
                nested: false,
                field_word: 0,
                field: 0,
            });
        }
        Ok(found)
    }

    /// The claim one atom carries: its deinit declaration and the staged
    /// span's offset and word types inside the atom's value. A tuple atom
    /// carries the claim of its one deinit-carrying element; a struct
    /// member (a nominal struct, a case payload, or an application) the
    /// claim of a tuple-typed field's element, at the element's word
    /// inside the member's own span.
    fn atom_claim(
        &mut self,
        atom: TypeId,
        span: Span,
    ) -> Result<Option<(DefId, u8, Vec<SlotType>)>, LowerError> {
        if self.shapes.atom_declares_deinit(atom) {
            let Some(def) = self.member_def(atom) else {
                return Ok(None);
            };
            let slots = shape_words(&*self.shapes.atom_shape(atom)?);
            return Ok(Some((def, 0, slots)));
        }
        let shape = self.shapes.atom_shape(atom)?;
        match &*shape {
            Shape::Tuple(s) => {
                let Some(elements) = self.shapes.tuple_atom_elements(atom) else {
                    return Ok(None);
                };
                if elements.len() != s.fields.len() {
                    return Err(mismatch("a tuple's element spans"));
                }
                let mut found: Option<(DefId, u8, Vec<SlotType>)> = None;
                for (field, element) in s.fields.iter().zip(elements) {
                    let Some((def, offset, slots)) = self.atom_claim(element, span)? else {
                        continue;
                    };
                    if found.is_some() {
                        return Err(LowerError::unsupported(
                            span,
                            "a second deinit-carrying tuple element",
                            "a union member carries one guarded claim; a wider tuple's elements \
                             each own a claim the union region cannot guard",
                        ));
                    }
                    found = Some((def, span_offset(field.word, offset)?, slots));
                }
                Ok(found)
            },
            Shape::Struct(s) => {
                let mut found: Option<(DefId, u8, Vec<SlotType>)> = None;
                for (index, field) in s.fields.iter().enumerate() {
                    let Some(members) = self.field_members_of(atom, index)? else {
                        continue;
                    };
                    let [only] = members.as_slice() else {
                        continue;
                    };
                    if self.shapes.tuple_atom_elements(*only).is_none() {
                        continue;
                    }
                    let Some((def, offset, slots)) = self.atom_claim(*only, span)? else {
                        continue;
                    };
                    if found.is_some() {
                        return Err(LowerError::unsupported(
                            span,
                            "a second deinit-carrying tuple element",
                            "a union member carries one guarded claim; a wider tuple's elements \
                             each own a claim the union region cannot guard",
                        ));
                    }
                    found = Some((def, span_offset(field.word, offset)?, slots));
                }
                Ok(found)
            },
            _ => Ok(None),
        }
    }

    /// Every deinit-carrying union a value of `ty` stores as a field, with
    /// the field's word offset from the value's base. A value lays its own
    /// fields at consecutive words; a union lays every member's payload
    /// past the tag word, so a union member's field is never at the base.
    fn nested_claim_fields(&mut self, ty: Ty, span: Span) -> Result<Vec<ClaimSite>, LowerError> {
        let shape = self.shapes.shape(ty)?;
        let mut found = Vec::new();
        match &*shape {
            Shape::Struct(s) | Shape::Tuple(s) => {
                let [only] = self.members(ty) else {
                    return Ok(Vec::new());
                };
                self.nested_fields_of(*only, &s.fields, span, &mut found)?;
            },
            Shape::Union(u) => {
                for member in &u.members {
                    self.nested_fields_of(member.atom, &member.fields, span, &mut found)?;
                }
            },
            Shape::Word(_) => {},
        }
        Ok(found)
    }

    /// [`nested_claim_fields`](Self::nested_claim_fields) over one atom's
    /// payload fields, paired by position with the declaration's.
    fn nested_fields_of(
        &mut self,
        atom: TypeId,
        fields: &[MemberField],
        span: Span,
        found: &mut Vec<ClaimSite>,
    ) -> Result<(), LowerError> {
        for (index, field) in fields.iter().enumerate() {
            let Some(members) = self.field_members_of(atom, index)? else {
                continue;
            };
            // a union field's sides; a nominal atom's single side is the
            // field's own type, whose claim the value's shape walk owns
            if members.len() < 2 {
                continue;
            }
            if let Some(site) = self.claim_member_in(&members, span)? {
                found.push(ClaimSite {
                    field_word: field.word,
                    field: index,
                    nested: true,
                    ..site
                });
            }
        }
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

    /// Moves every claim a source value carries to a destination word:
    /// `same_layout` names the destination's own anchor per offset (a
    /// tuple-shaped destination) instead of one guarded anchor (a union
    /// destination). Each moved entry spends its band silently; the
    /// destination re-registers the claim under its own band.
    pub(super) fn transfer_claims(
        &mut self,
        dst_base: u8,
        src_base: u8,
        src_ty: Ty,
        same_layout: bool,
    ) -> Result<(), LowerError> {
        for claim in self.deinit_claims(src_ty, no_span())? {
            let from = src_base + claim.offset;
            let to = if same_layout { dst_base + claim.offset } else { dst_base };
            if from != to && self.rc.has_claim(from) {
                self.rc.copied(&mut self.code, to, from);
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

/// One member set's deinit claim site: the deinit definition, the union
/// member whose payload stages the hook, the staged span's offset and
/// word types inside that payload, and whether the claim anchors a union
/// field inside the value's span — at that field's own word and index —
/// rather than the value's own member set.
#[derive(Clone)]
struct ClaimSite {
    def: DefId,
    member: TypeId,
    staged: (u8, Vec<SlotType>),
    nested: bool,
    field_word: u8,
    field: usize,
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
