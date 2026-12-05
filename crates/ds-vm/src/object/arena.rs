//! Arena payloads: generation-tagged slots and their handle words.

use super::*;

impl Objects {
    /// Allocates a fresh empty arena, owned by the caller: the birth
    /// count is the creating frame's, exactly a fresh list's, and the
    /// store's mint counter hands the object its identity — monotone and
    /// saturating, so a minted identity is never minted again.
    ///
    /// # Errors
    ///
    /// [`Trap::ArenaMintExhausted`] once every identity is minted: a
    /// further allocation refuses instead of wrapping into a live
    /// arena's identity.
    pub fn alloc_arena(&mut self) -> Result<u32, Trap> {
        // saturate, never wrap: a wrapped mint would hand a fresh arena
        // an identity a live arena already carries, and a reference
        // minted against the dead one would pass the deref's mint check
        if self.arena_mint == u32::MAX {
            return Err(Trap::ArenaMintExhausted);
        }
        let mint = self.arena_mint;
        self.arena_mint += 1;
        Ok(self.alloc(Object::Arena(ArenaData {
            mint,
            ..ArenaData::default()
        })))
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
                    ..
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
                    // the slot's fact fired at its loss door, so
                    // the reuse clears the row beside the tombstoned span
                    let slot = &mut data.slots[index as usize];
                    slot.hook = None;
                    (index, slot.generation)
                } else {
                    let index =
                        u32::try_from(data.slots.len()).expect("the slot index stays below 2^32");
                    data.slots.push(ArenaSlot {
                        generation: 0,
                        words: None,
                        hook: None,
                    });
                    (index, 0)
                }
            },
            _ => unreachable!("the kind check precedes the slot take"),
        }
    }

    /// Stores one element's whole word span into arena object `obj`, the
    /// element carrying no hook fact (`arena_insert_hooked`'s plain door).
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no arena.
    pub fn arena_insert(&mut self, obj: u32, words: &[Value]) -> Result<i64, Trap> {
        self.arena_insert_hooked(obj, words, None)
    }

    /// Stores one element's whole word span into arena object `obj`
    /// beside the element's optional hook fact, answering the packed
    /// `(index, generation)` handle: the store acquires one edge count
    /// per `Ref` element word exactly like a list element (a local word
    /// through the store's own inc, a foreign word by posting the inc to
    /// the pending queue), the fact arms the slot beside the span (the
    /// claim having spent at the staging), and the slot array's growth is
    /// the backing buffer's amortized doubling.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no arena.
    pub(crate) fn arena_insert_hooked(
        &mut self,
        obj: u32,
        words: &[Value],
        hook: Option<ChanHook>,
    ) -> Result<i64, Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::Arena(_)) {
            return Err(Trap::UnknownObject { obj });
        }
        // the acquire happens before the store: a bogus element
        // reference leaves the arena untouched, releasing the counts the
        // span's earlier words took
        self.acquire_span(words)?;
        let (index, generation) = self.arena_take_slot(header);
        match self.heap.payload_mut::<Object>(header) {
            Object::Arena(data) => {
                let slot = &mut data.slots[index as usize];
                debug_assert!(slot.words.is_none(), "a taken slot sits retired");
                slot.words = Some(words.to_vec());
                slot.hook = hook;
                data.live += 1;
            },
            _ => unreachable!("the kind check precedes the store"),
        }
        self.charge_span(words.len());
        Ok((i64::from(generation) << 32) | i64::from(index))
    }

    /// Whether one arena slot carries the stored element's hook fact: the
    /// copy-out doors' refusal predicate. A claim cannot move onto a
    /// borrow, and the element's one fact owns its one fire, so a copy
    /// would hand out words the slot's fire still owns.
    fn slot_claimed(slot: &ArenaSlot) -> bool {
        slot.hook.is_some()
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
        let slot = match self.heap.payload::<Object>(header) {
            Object::Arena(data) => &data.slots[index as usize],
            _ => unreachable!("the slot check proves the arena"),
        };
        // a claimed element's copy-out refuses: the fact owns the element's
        // one fire, so the copy would hand out words it still owns
        if Self::slot_claimed(slot) {
            return Err(Trap::ClaimCopy { obj });
        }
        Ok(ElementSpan::copied(
            slot.words
                .as_deref()
                .expect("the slot check proves the span stands"),
        ))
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
                    Some(slot) if slot.generation == generation && slot.words.is_some() => {
                        // a claimed element's copy-out refuses (the fact
                        // owns the element's one fire)
                        if Self::slot_claimed(slot) {
                            return Err(Trap::ClaimCopy { obj: arena });
                        }
                        ElementSpan::copied(
                            slot.words
                                .as_deref()
                                .expect("the live check proves the span stands"),
                        )
                    },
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
    /// once, and the next reuse answers handles under the bumped one. A
    /// deinit-carrying element's hook fact fires here once and its span's
    /// `Ref` counts stay live for the fire (the fire-before-release door
    /// order), the drain releasing them after the hook returns.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no arena;
    /// [`Trap::DanglingArenaHandle`] when the handle names no live
    /// element.
    pub fn arena_remove(&mut self, obj: u32, handle: i64) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        let (index, generation) = Self::arena_unpack(handle);
        let (words, hook) = match self.heap.payload_mut::<Object>(header) {
            Object::Arena(data) => {
                let Some(ArenaSlot {
                    generation: live,
                    words,
                    hook,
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
                (words.take(), hook.take())
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        let words = words.into_iter().flatten().collect::<Vec<_>>();
        if let Some(hook) = hook {
            self.queue_element_fire(hook, &words);
            return Ok(());
        }
        for word in words {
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

/// The arena's slot payload (the read-side aliasing container): one
/// element's whole word span per live slot, a per-slot generation counter that
/// retires the handles of removed elements, and the retired slots'
/// free list. The slot array grows by amortized doubling; a removed
/// slot tombstones (its word leaves first) and its generation bumps at
/// reuse, so a stale handle — a copy taken before the removal — names
/// the slot's old generation and never the reused element.
#[derive(Debug, Default)]
pub(crate) struct ArenaData {
    /// The identity mint this arena object was allocated under: the store's
    /// counter hands out a fresh one per allocation, so a reference minted
    /// against a freed arena keeps naming that object even after a later
    /// arena takes its id.
    pub(crate) mint: u32,
    /// One slot per allocated index: the generation plus the element's
    /// word span (`None` on a retired slot awaiting reuse).
    pub(crate) slots: Vec<ArenaSlot>,
    /// The retired slots' free list, last-retired-first-reused.
    pub(crate) free: Vec<u32>,
    /// The live element count.
    pub(crate) live: usize,
}

/// One arena slot: the generation counter plus the stored element's
/// whole word span.
#[derive(Debug)]
pub(crate) struct ArenaSlot {
    /// The generation this slot's current occupant inserted under; the
    /// removal bumps it ahead of the tombstone, so every stale copy
    /// fails the check at once and the next reuse answers handles
    /// under the bumped one.
    pub(crate) generation: u32,
    /// The stored element's word span; `None` while the slot sits
    /// retired.
    pub(crate) words: Option<Vec<Value>>,
    /// The deinit-carrying element's hook fact (`None` where no fact
    /// rides, so the scalar hot path pays nothing): code identity beside
    /// the edge counts, no count, no ledger row, no stride word. It
    /// fires at whichever door ends the element's life in a loss — the
    /// removal, the arena's own death cascade — and a claimed slot
    /// refuses the copy-out doors (one fact, one fire, one owner).
    pub(crate) hook: Option<ChanHook>,
}
