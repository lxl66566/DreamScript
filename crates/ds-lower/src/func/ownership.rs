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
                        "the value declares its own deinit, whose drop destroys every field's \
                         value; an element's own hook would free twice at the same death",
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

    /// [`deinit_claims`](Self::deinit_claims) over one atom's own
    /// resolution: the direct-deinit row and its nested union fields'
    /// claims, never the element rows the atom's own shape walk owns.
    fn atom_own_claims(
        &mut self,
        atom: TypeId,
        span: Span,
    ) -> Result<Vec<DeinitClaim>, LowerError> {
        let sites = self.atom_claim_site(atom, span)?;
        let shape = self.shapes.atom_shape(atom)?;
        let mut claims = Vec::new();
        for site in sites {
            claims.extend(self.claim_from_site(
                site,
                std::slice::from_ref(&atom),
                shape.clone(),
                span,
            )?);
        }
        Ok(claims)
    }

    /// The claims a value of `ty` carries as its own shape: a deinit
    /// member of its member set, its nested union fields' claims, and
    /// its members' deinit elements at their own payload words.
    fn deinit_own_claims(&mut self, ty: Ty, span: Span) -> Result<Vec<DeinitClaim>, LowerError> {
        let sites = self.deinit_member(ty, span)?;
        let shape = self.shapes.shape(ty)?;
        let members = self.members(ty).to_vec();
        let mut claims = Vec::new();
        for site in sites {
            claims.extend(self.claim_from_site(site, &members, shape.clone(), span)?);
        }
        Ok(claims)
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
        // The hook's address: a linked producer's own synthesized body
        // takes the foreign FuncRef (the dep position and the linked
        // module's own table, the same transfer a linked free fn's call
        // takes); a local one addresses the enclosing module; a generic
        // carrier keeps the CALL_GENERIC seam refusal.
        let (pool, func, module) = if let Some(link) = self.plan.foreign_deinit(site.def) {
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
            let Some(index) = self.plan.deinit_index(site.def) else {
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
        // the channel hook fact stamps this index: the send's staging
        // hands it to the channel native beside the payload span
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
            _ => shape.clone(),
        };
        let (offset, hook, staged): (u8, Hook, Rc<[SlotType]>) = if site.element {
            // The claim anchors the claimed value's own word inside the
            // member's payload: the guard reads the member's tag word
            // backward from the anchor, the staged span the element's
            // own words, the decs its own `Ref` words.
            let Shape::Union(u) = &*layout else {
                return Err(mismatch("a member claim's union layout"));
            };
            let member = u.member(site.member).ok_or_else(|| {
                LowerError::unsupported(span, "a union member", "its shape carries no row")
            })?;
            let base_word = member.fields.first().map_or(0, |field| field.word);
            let staged: Rc<[SlotType]> = site.staged.1.clone().into();
            let width = u8::try_from(staged.len()).expect("span width fits u8");
            let refs = ref_offsets(&staged);
            let in_member = span_offset(base_word, site.staged.0)?;
            let anchor = span_offset(site.field_word, in_member)?;
            (
                anchor,
                Hook {
                    pool,
                    module,
                    func,
                    width,
                    span: 0,
                    refs,
                    guard: Some(member.tag),
                    guard_back: in_member,
                },
                staged,
            )
        } else if let Shape::Union(u) = &*layout {
            // a declared deinit inside a union anchors its member's own
            // reserved payload word, exactly the element sites' shape:
            // the guard reads the member's tag word backward from the
            // anchor, the staged span the member's whole payload (the
            // hook's own parameter span), the decs its own `Ref` words —
            // the shape walk reserves each deinit member's span
            // exclusively, so a second deinit member's claim anchors its
            // own words and the claims compose disjointly.
            let member = u.member(site.member).ok_or_else(|| {
                LowerError::unsupported(span, "a union member", "its shape carries no row")
            })?;
            let base_word = member.fields.first().map_or(0, |field| field.word);
            let staged: Rc<[SlotType]> = site.staged.1.clone().into();
            let width = u8::try_from(staged.len()).expect("span width fits u8");
            let refs = ref_offsets(&staged);
            let in_member = span_offset(base_word, site.staged.0)?;
            let anchor = span_offset(site.field_word, in_member)?;
            (
                anchor,
                Hook {
                    pool,
                    module,
                    func,
                    width,
                    span: 0,
                    refs,
                    guard: Some(member.tag),
                    guard_back: in_member,
                },
                staged,
            )
        } else {
            // a base-anchored claim outside a union: the value's base
            // word (or the field's own tag word) carries the hook, the
            // guard reads the anchor itself, and the staged span sits
            // past it.
            let refs = ref_offsets(&shape_words(&layout));
            let staged: Rc<[SlotType]> = shape_words(&layout).into();
            let width = u8::try_from(staged.len()).expect("span width fits u8");
            (
                site.field_word,
                Hook {
                    pool,
                    module,
                    func,
                    width,
                    span: 0,
                    refs,
                    guard: None,
                    guard_back: 0,
                },
                staged,
            )
        };
        Ok(Some(DeinitClaim {
            offset,
            hook,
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

    /// Every claim site the value of `ty` anchors: its own member set's
    /// rows plus its nested union fields'. Every union-member site — a
    /// declared deinit or an element — anchors its own member payload
    /// word, so the rows compose; a value declaring its own deinit still
    /// refuses a nested union field beside its whole-span hook.
    fn deinit_member(&mut self, ty: Ty, span: Span) -> Result<Vec<ClaimSite>, LowerError> {
        let own = self.claim_member_in(self.members(ty), span)?;
        let nested = self.nested_claim_fields(ty, span)?;
        Self::resolve_claim_sites(own, nested, span)
    }

    /// The same site resolution over one atom's value (the tuple element
    /// path): its own declared deinit plus its shape's nested union
    /// fields. The element walks of the atom's own claim budget stay
    /// out — a struct element's tuple-field claims enumerate in
    /// [`element_claims`](Self::element_claims), whose per-span anchors
    /// the own row must not double.
    fn atom_claim_site(&mut self, atom: TypeId, span: Span) -> Result<Vec<ClaimSite>, LowerError> {
        let own = if self.shapes.atom_declares_deinit(atom) {
            match self.member_def(atom) {
                Some(def) => {
                    let slots = shape_words(&*self.shapes.atom_shape(atom)?);
                    vec![ClaimSite {
                        def,
                        member: atom,
                        staged: (0, slots),
                        nested: false,
                        field_word: 0,
                        field: 0,
                        element: false,
                    }]
                },
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let mut nested = Vec::new();
        let shape = self.shapes.atom_shape(atom)?;
        if let Shape::Struct(s) | Shape::Tuple(s) = &*shape {
            self.nested_fields_of(atom, &s.fields, span, &mut nested)?;
        }
        Self::resolve_claim_sites(own, nested, span)
    }

    /// The claim sites a value anchors given its own member set's rows
    /// and its nested union fields': every union-member site anchors its
    /// own member payload word (a declared deinit's whole reserved span,
    /// an element's own words), so the sites compose disjointly; a value
    /// declaring its own deinit beside a nested union field still
    /// refuses — the own hook stages the whole value's span, whose
    /// death is the field's claim's to name alone.
    fn resolve_claim_sites(
        own: Vec<ClaimSite>,
        nested: Vec<ClaimSite>,
        span: Span,
    ) -> Result<Vec<ClaimSite>, LowerError> {
        if own.iter().any(|site| !site.element) && !nested.is_empty() {
            return Err(LowerError::unsupported(
                span,
                "a deinit-carrying union field",
                "the value already declares its own deinit, whose hook stages the whole value's \
                 span; the field's claim would dec beside it at the same death",
            ));
        }
        Ok(if own.is_empty() { nested } else { own })
    }

    /// Every claim the member set carries: a member declaring its own
    /// deinit anchors its own reserved payload word (the shape walk
    /// reserves each deinit member's span exclusively, so two such
    /// members anchor disjoint words), and every other member's deinit
    /// elements anchor their own payload words beside it.
    fn claim_member_in(
        &mut self,
        members: &[TypeId],
        span: Span,
    ) -> Result<Vec<ClaimSite>, LowerError> {
        let mut found = Vec::new();
        for atom in members {
            let before = found.len();
            if self.shapes.atom_declares_deinit(*atom) {
                let Some(def) = self.member_def(*atom) else {
                    continue;
                };
                let slots = shape_words(&*self.shapes.atom_shape(*atom)?);
                found.push(ClaimSite {
                    def,
                    member: *atom,
                    staged: (0, slots),
                    nested: false,
                    field_word: 0,
                    field: 0,
                    element: false,
                });
                continue;
            }
            for (def, offset, slots) in self.atom_claim_multi(*atom, span)? {
                found.push(ClaimSite {
                    def,
                    member: *atom,
                    staged: (offset, slots),
                    nested: false,
                    field_word: 0,
                    field: 0,
                    element: true,
                });
            }
            // this walk's member enumeration and the shape layer's
            // reservation predicate read two separate walks over the
            // same atoms: a member minting a claim without the
            // reservation would share its anchor word with another
            // member's payload — impossible by construction today
            debug_assert!(
                match self.shapes.atom_carries_claim(*atom, 0) {
                    Ok(carries) => before == found.len() || carries,
                    // the depth-budget refusal is the walk's own typed
                    // error path; the assertion here only pins the
                    // reservation predicate's agreement, so a refusal the
                    // walk already reports cannot also violate it
                    Err(_) => true,
                },
                "a claim-carrying member the shape layer did not reserve"
            );
        }
        Ok(found)
    }

    /// Every claim the atom's value carries, as (deinit definition,
    /// offset inside the atom's own shape, claimed shape words): a tuple
    /// atom one row per deinit-carrying element at its positional
    /// offset, a struct member one row per tuple-typed field's element,
    /// a direct deinit its own row. The union member walk lays each row
    /// at its own payload word, so a member carrying several elements
    /// anchors several claims.
    fn atom_claim_multi(
        &mut self,
        atom: TypeId,
        span: Span,
    ) -> Result<Vec<(DefId, u8, Vec<SlotType>)>, LowerError> {
        if self.shapes.atom_declares_deinit(atom) {
            let Some(def) = self.member_def(atom) else {
                return Ok(Vec::new());
            };
            let slots = shape_words(&*self.shapes.atom_shape(atom)?);
            return Ok(vec![(def, 0, slots)]);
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
                let mut found = Vec::new();
                for (field, element) in s.fields.iter().zip(elements) {
                    for (def, offset, slots) in self.atom_claim_multi(element, span)? {
                        found.push((def, span_offset(field.word, offset)?, slots));
                    }
                }
                Ok(found)
            },
            Shape::Struct(s) => {
                let mut found = Vec::new();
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
                    for (def, offset, slots) in self.atom_claim_multi(*only, span)? {
                        found.push((def, span_offset(field.word, offset)?, slots));
                    }
                }
                Ok(found)
            },
            _ => Ok(Vec::new()),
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
            for site in self.claim_member_in(&members, span)? {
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
                .guard
                .is_some_and(|tag| handled_tags.contains(&tag));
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
            let handled_member = claim.hook.guard.is_some_and(|tag| tags.contains(&tag));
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

/// One member set's deinit claim site: the deinit definition, the
/// governing member atom whose payload holds the claim (the guard tag's
/// row), the claimed value's own shape words with their offset inside
/// that member's shape, and where the claim anchors — the value's base
/// word for a member declaring its own deinit (`element` false), or a
/// position inside the value's span (`element` for a member element's
/// own payload word, `nested` for a union field by its word and index).
#[derive(Clone)]
struct ClaimSite {
    def: DefId,
    member: TypeId,
    staged: (u8, Vec<SlotType>),
    nested: bool,
    field_word: u8,
    field: usize,
    element: bool,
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
