//! Address computation: the body words one place spans, the field store,
//! the tag word of a union place, and the single-word read every scalar
//! site shares.

use super::*;

impl FnLower<'_, '_, '_> {
    /// The runtime words of `ty`'s value inside `place`. A refined
    /// single-atom use of a union span addresses only that member's
    /// payload words.
    pub(super) fn word_addrs(
        &mut self,
        place: &Place,
        ty: Ty,
    ) -> Result<Vec<WordAddr>, LowerError> {
        let use_shape = self.shapes.shape(ty)?;
        match (&*use_shape, &place.shape) {
            (Shape::Word(slot), PlaceShape::Word(classified)) => Ok(vec![WordAddr {
                name: None,
                slot: place.base,
                // the place's own classification leads when the two
                // disagree: a closure word is Ref-classified behind a
                // fn-typed use, and the staged word's kind must tell
                // the truth for the call slide and the borrow placement
                slot_ty: if *slot == SlotType::Fn && *classified == SlotType::Ref {
                    SlotType::Ref
                } else {
                    *slot
                },
            }]),
            (Shape::Word(slot), PlaceShape::Span(underlying)) => {
                let atom = self.only_atom(ty, no_span())?;
                // a single-member span holds the member's own words, so
                // a word-shaped member sits at the span base itself
                if self.members(*underlying) == [atom] {
                    return Ok(vec![WordAddr {
                        name: None,
                        slot: place.base,
                        slot_ty: *slot,
                    }]);
                }
                let layout = self.shapes.shape(*underlying)?;
                let fields = layout
                    .member_fields(atom)
                    .ok_or_else(|| mismatch("a union member read"))?;
                match fields {
                    [] => Ok(vec![WordAddr {
                        name: None,
                        slot: place.base,
                        slot_ty: *slot,
                    }]),
                    [only] => Ok(vec![WordAddr {
                        name: None,
                        slot: place.base + only.word,
                        slot_ty: *slot,
                    }]),
                    _ => Err(mismatch("a multi-word member payload")),
                }
            },
            (Shape::Struct(s), PlaceShape::Span(underlying)) => {
                let place_shape = self.shapes.shape(*underlying)?;
                if matches!(&*place_shape, Shape::Struct(_)) {
                    // the same bare struct: words in declaration order,
                    // one address per word of each field's span
                    return Ok(s
                        .fields
                        .iter()
                        .flat_map(|f| field_addrs(place.base, f))
                        .collect());
                }
                let atom = self.only_atom(ty, no_span())?;
                let fields = place_shape
                    .member_fields(atom)
                    .ok_or_else(|| mismatch("a union member field"))?;
                let mut out = Vec::new();
                for (index, field) in s.fields.iter().enumerate() {
                    // a positional field (a tuple-payload case's) matches
                    // by position — the None names all compare equal, so
                    // the name-find would return the first field for
                    // every element
                    let member = if field.name.is_some() {
                        fields
                            .iter()
                            .find(|f| f.name == field.name)
                            .ok_or_else(|| mismatch("a union member field"))?
                    } else {
                        fields
                            .get(index)
                            .ok_or_else(|| mismatch("a union member field"))?
                    };
                    out.extend(field_addrs(place.base, member));
                }
                Ok(out)
            },
            (Shape::Tuple(s), PlaceShape::Span(underlying)) => {
                let place_shape = self.shapes.shape(*underlying)?;
                if matches!(&*place_shape, Shape::Tuple(_)) {
                    return Ok(s
                        .fields
                        .iter()
                        .flat_map(|f| field_addrs(place.base, f))
                        .collect());
                }
                // a tuple member inside a union region: the elements
                // gather from the member's claimed, possibly scattered
                // offsets — positionally, the tuple's own field map has
                // no names to match by
                let atom = self.only_atom(ty, no_span())?;
                let fields = place_shape
                    .member_fields(atom)
                    .ok_or_else(|| mismatch("a tuple member read"))?;
                if fields.len() != s.fields.len() {
                    return Err(mismatch("a tuple member's arity"));
                }
                Ok(s.fields
                    .iter()
                    .zip(fields.iter())
                    .flat_map(|(_, member)| field_addrs(place.base, member))
                    .collect())
            },
            (Shape::Union(u), PlaceShape::Span(underlying)) if *underlying == ty => Ok(u
                .words
                .iter()
                .enumerate()
                .map(|(index, slot)| WordAddr {
                    name: None,
                    slot: place.base + u8::try_from(index).expect("span width fits u8"),
                    slot_ty: *slot,
                })
                .collect()),
            (Shape::Union(_), PlaceShape::Span(underlying)) => {
                // a subset union: the value keeps the span's full layout
                let words = self.shapes.words(*underlying)?;
                Ok(words
                    .iter()
                    .enumerate()
                    .map(|(index, slot)| WordAddr {
                        name: None,
                        slot: place.base + u8::try_from(index).expect("span width fits u8"),
                        slot_ty: *slot,
                    })
                    .collect())
            },
            // a one-tag-word union (every member payload-free) over a
            // tag-classified word place: the word is the union's whole
            // span, the tag carrying the live member — the container
            // element tier's binder and a member body's own receiver
            // both read this shape
            (Shape::Union(u), PlaceShape::Word(classified))
                if u.words.as_slice() == [SlotType::Tag] =>
            {
                Ok(vec![WordAddr {
                    name: None,
                    slot: place.base,
                    slot_ty: *classified,
                }])
            },
            // a one-word struct over a word-classified place: the
            // binder's single word carries the whole struct span once
            // the copy's lens concretizes it — the re-seated bound
            // dispatch's receiver — the struct's own word kind telling
            // the call slide the truth; a wider struct keeps the
            // representation refusal
            (Shape::Struct(_), PlaceShape::Word(_)) => {
                let words = self.shapes.words(ty)?;
                let [slot_ty] = words.as_ref() else {
                    return Err(mismatch("this value's representation"));
                };
                Ok(vec![WordAddr {
                    name: None,
                    slot: place.base,
                    slot_ty: *slot_ty,
                }])
            },
            _ => Err(mismatch("this value's representation")),
        }
    }

    /// One union span's member read: the member's tag tests in span
    /// order and where its payload fields sit. A direct member answers
    /// its own tag alone; an applied enum head's case atom resolves
    /// through the application member that derives it (the checker's
    /// directed-tag record names the case's per-application atom), so
    /// the application's own tag is tested first and the case's at the
    /// application's region word, whose own span offsets the case's
    /// payload fields. An application laid out as its single case's
    /// shape carries no tag of its own, so the case's tag is the
    /// application member's alone.
    pub(super) fn union_member_read(
        &mut self,
        span: Ty,
        atom: TypeId,
    ) -> Result<MemberRead, LowerError> {
        let shape = self.shapes.shape(span)?;
        let Shape::Union(union) = &*shape else {
            return Err(mismatch("a union member read"));
        };
        if let Some(member) = union.member(atom) {
            return Ok(MemberRead {
                tags: vec![(0, atom)],
                fields_at: 0,
                fields: member.fields.clone(),
            });
        }
        for member in &union.members {
            if !self.shapes.is_enum_application(member.atom) {
                continue;
            }
            let [field] = member.fields.as_slice() else {
                return Err(mismatch("a union member read"));
            };
            let app = self.shapes.atom_shape(member.atom)?;
            match &*app {
                Shape::Union(app) => {
                    let Some(case) = app.member(atom) else {
                        continue;
                    };
                    return Ok(MemberRead {
                        tags: vec![(0, member.atom), (field.word, atom)],
                        fields_at: field.word,
                        fields: case.fields.clone(),
                    });
                },
                // the application lays out as its sole case's shape: no
                // tag word of its own, the fields at the member's region
                Shape::Struct(s) | Shape::Tuple(s) => {
                    if !self.case_atoms_hold(member.atom, atom) {
                        continue;
                    }
                    return Ok(MemberRead {
                        tags: vec![(0, member.atom)],
                        fields_at: field.word,
                        fields: s.fields.clone(),
                    });
                },
                Shape::Word(_) => {
                    if !self.case_atoms_hold(member.atom, atom) {
                        continue;
                    }
                    return Ok(MemberRead {
                        tags: vec![(0, member.atom)],
                        fields_at: field.word,
                        fields: Vec::new(),
                    });
                },
            }
        }
        Err(mismatch("a union member read"))
    }

    /// Whether one of an enum application's derived case atoms is this
    /// atom: the case sets the checker minted per application.
    fn case_atoms_hold(&self, app: TypeId, atom: TypeId) -> bool {
        self.shapes
            .apply_cases_of(app)
            .is_some_and(|cases| cases.iter().any(|case| case.atom == atom))
    }

    /// Moves one field's whole word span from `srcs` (the source value's
    /// word addresses, in span order) into the words at `base +
    /// field.word`: a Mov per word, an RC copy per counted word (Ref, or
    /// Raw — a variable-keyed member's claim, whose runtime kind the RC
    /// ops check).
    pub(super) fn store_field_span(&mut self, base: u8, field: &MemberField, srcs: &[WordAddr]) {
        for (offset, addr) in srcs.iter().enumerate() {
            let word = base + field.word + u8::try_from(offset).expect("field span offset fits u8");
            self.emit(Op::Mov {
                dst: Slot::body(word),
                src: Slot::body(addr.slot),
            });
            if matches!(addr.slot_ty, SlotType::Ref | SlotType::Raw) {
                self.rc.copied(&mut self.code, word, addr.slot);
            }
        }
    }

    /// The tag word of a union place.
    pub(super) fn tag_addr(&self, place: &Place) -> Result<u8, LowerError> {
        match &place.shape {
            PlaceShape::Span(ty) if self.is_span_ty(*ty) => Ok(place.base),
            PlaceShape::Word(SlotType::Tag) => Ok(place.base),
            _ => Err(mismatch("a tag word read")),
        }
    }

    /// One narrowed binder use re-based onto the span its checked type
    /// names: a binder declared over a wider union keeps that union's
    /// base word, while a multi-case application member's own tag word
    /// starts at the member's region word, so every reader of the use
    /// (`tag_addr`, the dispatch chain, the binder offsets) addresses
    /// the span's own base. A sub-union of the wider span shares its
    /// tag word, and every other member shape reads through the wider
    /// span's field offsets, so both keep the declared place.
    pub(super) fn narrowed_use_place(&mut self, place: Place, ty: Ty) -> Result<Place, LowerError> {
        let PlaceShape::Span(underlying) = place.shape else {
            return Ok(place);
        };
        if underlying == ty || !self.is_span_ty(ty) {
            return Ok(place);
        }
        let [app] = self.members(ty) else {
            return Ok(place);
        };
        if !self.shapes.is_enum_application(*app) {
            return Ok(place);
        }
        let Ok(shape) = self.shapes.shape(underlying) else {
            return Ok(place);
        };
        let Shape::Union(union) = &*shape else {
            return Ok(place);
        };
        let Some(member) = union.member(*app) else {
            return Ok(place);
        };
        let [field] = member.fields.as_slice() else {
            return Err(mismatch("an application member read"));
        };
        Ok(Place {
            base: place.base + field.word,
            shape: PlaceShape::Span(ty),
        })
    }

    /// Whether one type's values carry the tag-plus-region span: a
    /// multi-member union, or a user-declared generic enum's application
    /// whose own shape is the union over its case atoms, so its values
    /// test and dispatch like any union's. A single-case application
    /// lays out as its sole case's shape and carries no tag of its own.
    pub(super) fn is_span_ty(&self, ty: Ty) -> bool {
        match self.members(ty) {
            [only] => {
                self.shapes.is_enum_application(*only)
                    && self.shapes.sole_case_atom(*only).is_none()
            },
            members => !members.is_empty(),
        }
    }

    /// Whether a checked binder's type carries a whole span — a bare
    /// struct or tuple's fields, a union's tag-plus-region words, a
    /// generic enum's application — so a field the binder claims binds
    /// every word of the field's span, never its one leading word.
    pub(super) fn span_typed(&mut self, ty: Ty) -> bool {
        match self.shapes.shape(ty) {
            Ok(shape) => !matches!(&*shape, Shape::Word(_)),
            Err(_) => false,
        }
    }

    // ---- statements ------------------------------------------------------------
}

pub(super) fn single(addrs: &[WordAddr], span: Span) -> Result<WordAddr, LowerError> {
    let [only] = addrs else {
        return Err(LowerError::unsupported(
            span,
            "a value",
            "this lowering point needs a single word; the value spans several",
        ));
    };
    Ok(only.clone())
}

/// The per-field source slices of one member's ordered fields over a
/// value's whole word addresses: a named field name-matches anywhere in
/// the list (a bare struct's addresses carry their field names), a
/// positional field consumes the next words in order (a tuple's
/// addresses carry no names — the walk is positional exactly where the
/// fields are). The fields arrive in declaration order and the
/// addresses in span order, so both walks stay monotone.
pub(super) fn ordered_field_srcs<'a>(
    addrs: &'a [WordAddr],
    fields: &[MemberField],
) -> Result<Vec<&'a [WordAddr]>, LowerError> {
    let mut out = Vec::with_capacity(fields.len());
    let mut pos = 0usize;
    for field in fields {
        let width = field.width();
        if field.name.is_some() {
            let start = addrs
                .iter()
                .position(|a| a.name.as_deref() == field.name.as_deref())
                .ok_or_else(|| mismatch("a value field"))?;
            out.push(
                addrs
                    .get(start..start + width)
                    .ok_or_else(|| mismatch("a value field span"))?,
            );
        } else {
            out.push(
                addrs
                    .get(pos..pos + width)
                    .ok_or_else(|| mismatch("a value field span"))?,
            );
            pos += width;
        }
    }
    Ok(out)
}
