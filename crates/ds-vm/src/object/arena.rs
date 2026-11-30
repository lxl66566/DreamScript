//! Arena payloads: generation-tagged slots and their handle words.

use super::*;

impl Objects {
    /// Allocates a fresh empty arena, owned by the caller: the birth
    /// count is the creating frame's, exactly a fresh list's, and the
    /// store's mint counter hands the object its identity.
    pub fn alloc_arena(&mut self) -> u32 {
        let mint = self.arena_mint;
        self.arena_mint = self.arena_mint.wrapping_add(1);
        self.alloc(Object::Arena(ArenaData {
            mint,
            ..ArenaData::default()
        }))
    }

    /// The live slot a handle names: the arena payload's header with the
    /// handle's halves. The element read and a reference mint share the
    /// check, so a minted reference always names a slot the read serves.
    fn arena_live_slot(
        &mut self,
        obj: u32,
        handle: i64,
    ) -> Result<(NonNull<RcHeader>, u32, u32), Trap> {
        let header = self.header_of(obj)?;
        let (index, generation) = Self::arena_unpack(handle);
        let live = match self.heap.payload::<Object>(header) {
            Object::Arena(data) => matches!(
                data.slots.get(index as usize),
                Some(ArenaSlot {
                    generation: live,
                    words: Some(_),
                }) if *live == generation
            ),
            _ => return Err(Trap::UnknownObject { obj }),
        };
        if !live {
            return Err(Trap::DanglingArenaHandle { index, generation });
        }
        Ok((header, index, generation))
    }

    /// Unpacks one handle word: the low half the slot index, the high
    /// half the generation the insert answered.
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub(super) fn arena_unpack(handle: i64) -> (u32, u32) {
        ((handle & 0xffff_ffff) as u32, (handle >> 32) as u32)
    }

    /// The slot an insert takes: the free list's head (the removal
    /// already bumped its generation, so the next handle under it
    /// disagrees with every stale copy) or a fresh slot past the array's
    /// end (the backing buffer's amortized doubling).
    pub(super) fn arena_take_slot(&mut self, header: NonNull<RcHeader>) -> (u32, u32) {
        match self.heap.payload_mut::<Object>(header) {
            Object::Arena(data) => {
                if let Some(index) = data.free.pop() {
                    (index, data.slots[index as usize].generation)
                } else {
                    let index =
                        u32::try_from(data.slots.len()).expect("the slot index stays below 2^32");
                    data.slots.push(ArenaSlot {
                        generation: 0,
                        words: None,
                    });
                    (index, 0)
                }
            },
            _ => unreachable!("the kind check precedes the slot take"),
        }
    }

    /// Stores one element's whole word span into arena object `obj`,
    /// answering the packed `(index, generation)` handle: the store
    /// acquires one edge count per `Ref` element word exactly like a
    /// list element (a local word through the store's own inc, a foreign
    /// word by posting the inc to the pending queue), and the slot
    /// array's growth is the backing buffer's amortized doubling.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no arena.
    pub fn arena_insert(&mut self, obj: u32, words: &[Value]) -> Result<i64, Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::Arena(_)) {
            return Err(Trap::UnknownObject { obj });
        }
        // the acquire happens before the store: a bogus element
        // reference leaves the arena untouched
        for word in words {
            if let Value::Ref(word) = *word {
                if word.fiber() == self.owner {
                    self.inc(word.id())?;
                } else {
                    self.pending.push_back(ForeignOp::Inc(word));
                }
            }
        }
        let (index, generation) = self.arena_take_slot(header);
        match self.heap.payload_mut::<Object>(header) {
            Object::Arena(data) => {
                let slot = &mut data.slots[index as usize];
                debug_assert!(slot.words.is_none(), "a taken slot sits retired");
                slot.words = Some(words.to_vec());
                data.live += 1;
            },
            _ => unreachable!("the kind check precedes the store"),
        }
        Ok((i64::from(generation) << 32) | i64::from(index))
    }

    /// The element span behind a live handle, shared: the slot's stored
    /// words without any count move — the caller (the routed read) owns
    /// the retain each `Ref` word's answer needs, exactly a list's
    /// checked read-out.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no arena;
    /// [`Trap::DanglingArenaHandle`] when the handle names a dead
    /// slot, a slot the arena never held, or an old generation of a
    /// reused one.
    pub fn arena_words(&mut self, obj: u32, handle: i64) -> Result<ElementSpan, Trap> {
        let (header, index, _) = self.arena_live_slot(obj, handle)?;
        let words = match self.heap.payload::<Object>(header) {
            Object::Arena(data) => &data.slots[index as usize]
                .words
                .as_deref()
                .expect("the slot check proves the span stands"),
            _ => unreachable!("the slot check proves the arena"),
        };
        Ok(ElementSpan::copied(words))
    }

    /// The reference a live handle stands for: the element's slot path
    /// remembered rather than copied - [`Objects::arena_words`]'s own check,
    /// the arena object's identity mint riding beside it.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no arena;
    /// [`Trap::DanglingArenaHandle`] when the handle names a retired
    /// slot, a slot the arena never held, or an old generation of a
    /// reused one.
    pub fn arena_ref(&mut self, obj: u32, handle: i64) -> Result<Reference, Trap> {
        let (header, index, generation) = self.arena_live_slot(obj, handle)?;
        let mint = match self.heap.payload::<Object>(header) {
            Object::Arena(data) => data.mint,
            _ => unreachable!("the slot check proves the arena"),
        };
        Ok(Reference::pack(obj, index, mint, generation))
    }

    /// The element a reference names, read through the O(1) check: resolve
    /// the arena id, test the object's kind and its identity mint, then the
    /// slot's generation. The answer is the stored span with no count moved;
    /// the borrowed staging owns the words' reach.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the arena id names no live object (the
    /// arena died); [`Trap::StaleReference`] when the id names another arena
    /// object (the id space reuses ids) and when the slot moved past the
    /// remembered generation; [`Trap::DanglingArenaHandle`] when the
    /// remembered slot index sits past the arena's slot array (hand-built
    /// words alone, a minted reference names a live slot).
    pub fn arena_deref(&mut self, reference: Reference) -> Result<ElementSpan, Trap> {
        let (arena, slot, generation) =
            (reference.arena(), reference.slot(), reference.generation());
        let stale = |cause: StaleReferenceCause| Trap::StaleReference {
            arena,
            slot,
            mint: reference.mint(),
            generation,
            cause,
        };
        let header = self.header_of(arena)?;
        let words = match self.heap.payload::<Object>(header) {
            Object::Arena(data) if data.mint == reference.mint() => {
                match data.slots.get(slot as usize) {
                    Some(ArenaSlot {
                        generation: live,
                        words: Some(words),
                    }) if *live == generation => ElementSpan::copied(words),
                    Some(ArenaSlot {
                        generation: live, ..
                    }) => {
                        return Err(stale(StaleReferenceCause::Retired { current: *live }));
                    },
                    None => {
                        return Err(Trap::DanglingArenaHandle {
                            index: slot,
                            generation,
                        });
                    },
                }
            },
            _ => return Err(stale(StaleReferenceCause::Reused)),
        };
        Ok(words)
    }

    /// Removes the element behind a live handle: the stored word leaves
    /// the slot first, its edge count releasing at the store's own dec
    /// (a foreign word's count posting to the pending queue), the slot
    /// tombstones onto the free list with the generation bumping at the
    /// removal — so every handle copy taken before it goes stale at
    /// once, and the next reuse answers handles under the bumped one.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no arena;
    /// [`Trap::DanglingArenaHandle`] when the handle names no live
    /// element.
    pub fn arena_remove(&mut self, obj: u32, handle: i64) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        let (index, generation) = Self::arena_unpack(handle);
        let words = match self.heap.payload_mut::<Object>(header) {
            Object::Arena(data) => {
                let Some(ArenaSlot {
                    generation: live,
                    words,
                }) = data.slots.get_mut(index as usize)
                else {
                    return Err(Trap::DanglingArenaHandle { index, generation });
                };
                if *live != generation {
                    return Err(Trap::DanglingArenaHandle { index, generation });
                }
                *live = live.wrapping_add(1);
                data.live -= 1;
                data.free.push(index);
                words.take()
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        for word in words.into_iter().flatten() {
            if let Value::Ref(word) = word {
                if word.fiber() == self.owner {
                    self.dec(word.id())?;
                } else {
                    self.pending.push_back(ForeignOp::Dec(word));
                }
            }
        }
        Ok(())
    }

    /// The arena's live element count.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no arena.
    pub fn arena_len(&self, obj: u32) -> Result<usize, Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload::<Object>(header) {
            Object::Arena(data) => Ok(data.live),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }
}
