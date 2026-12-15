//! The owning container's store methods: `box[t]`'s object kind over the
//! shared block layout.

use super::*;

impl Objects {
    /// Allocates a fresh owning container over `words`, the counts
    /// adopted as-is — the caller acquired one count per `Ref` word
    /// (a moved-in word keeps its count, the object owns it now).
    pub(super) fn alloc_cell(&mut self, words: Vec<Value>, hook: Option<ChanHook>) -> u32 {
        self.alloc(Object::Cell(CellData {
            words,
            hook,
            shared: false,
        }))
    }

    /// Allocates a fresh shared cell (`cell[t]`) over `words`, the
    /// counts adopted as-is — the caller acquired one count per `Ref`
    /// word. The shared flavor stages no hook fact: its payload copies
    /// (the checker admits `Copyable` elements alone), and its store
    /// writes in place at every alias count.
    pub(super) fn alloc_shared_cell(&mut self, words: Vec<Value>) -> u32 {
        self.alloc(Object::Cell(CellData {
            words,
            hook: None,
            shared: true,
        }))
    }

    /// Whether `obj` names a live shared cell: the flavor the store
    /// seams read to write in place instead of copying before the write.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live owning
    /// container.
    pub fn cell_shared(&mut self, obj: u32) -> Result<bool, Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload::<Object>(header) {
            Object::Cell(data) => Ok(data.shared),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// The held word span of owning container `obj`, as a borrowed
    /// answer — the routed read acquires its own counts.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live owning
    /// container.
    pub fn cell_words(&mut self, obj: u32) -> Result<ElementSpan, Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload::<Object>(header) {
            Object::Cell(data) => Ok(ElementSpan::copied(&data.words)),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// The held value's hook fact, as a borrowed copy — the mutation
    /// seams read it to fire or refuse before anything moves.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live owning
    /// container.
    pub(crate) fn cell_hook(&mut self, obj: u32) -> Result<Option<ChanHook>, Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload::<Object>(header) {
            Object::Cell(data) => Ok(data.hook.clone()),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Moves owning container `obj`'s whole held span out, leaving it
    /// empty: the counts ride with the words (the caller adopts them as
    /// its answer's), so the emptied container's death cascade releases
    /// nothing twice. The hook fact leaves with the span — the emptied
    /// container's death fires nothing, the answer's own claim
    /// registration owning the hook from there.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live owning
    /// container.
    pub(crate) fn cell_take_words(
        &mut self,
        obj: u32,
    ) -> Result<(Vec<Value>, Option<ChanHook>), Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload_mut::<Object>(header) {
            Object::Cell(data) => Ok((
                std::mem::take(&mut data.words),
                std::mem::take(&mut data.hook),
            )),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Replaces owning container `obj`'s whole held span, in place: the
    /// incoming span stores under acquired counts (one per `Ref` word)
    /// and the held span's counts release after the swap — a bogus
    /// incoming reference leaves the container untouched.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live owning
    /// container.
    pub(crate) fn set_cell(
        &mut self,
        obj: u32,
        words: &[Value],
        hook: Option<ChanHook>,
    ) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::Cell(_)) {
            return Err(Trap::UnknownObject { obj });
        }
        // the acquire happens before the swap: a bogus incoming reference
        // leaves the container untouched, releasing the counts the span's
        // earlier words took
        self.acquire_span(words)?;
        let (old, old_hook) = match self.heap.payload_mut::<Object>(header) {
            Object::Cell(data) => (
                std::mem::replace(&mut data.words, words.to_vec()),
                std::mem::replace(&mut data.hook, hook),
            ),
            _ => return Err(Trap::UnknownObject { obj }),
        };
        self.charge_span(words.len().saturating_sub(old.len()));
        match old_hook {
            // the replaced value's hook fires before its counts release:
            // the fire holds the span's `Ref` words back from the plain
            // dec, the drain door releasing them after the hook returns
            Some(fired) => {
                let held: Vec<Value> = old
                    .iter()
                    .filter(|word| matches!(word, Value::Ref(_)))
                    .copied()
                    .collect();
                self.note_fire();
                self.fires.push(ChanFire {
                    hook: fired,
                    words: old,
                    held,
                    collected: false,
                });
            },
            None => {
                for value in old {
                    if let Value::Ref(word) = value {
                        self.release_stored(word);
                    }
                }
            },
        }
        Ok(())
    }
}

/// The owning container's payload: the held value's whole word span,
/// replaced whole by the store. A deinit-carrying held value's hook fact
/// rides beside the span (code identity, no count and no ledger row):
/// the container's death cascade fires it, the store fires the replaced
/// value's, and the take's move-out drops it with the emptied container.
/// `shared` names the fiber-confined shared flavor (`cell[t]`): its store
/// writes in place at every alias count — the flag, never the count,
/// decides — while the plain flavor stays `box[t]`'s copy-before-write
/// value. A shared cell never carries a hook fact (its payload copies).
#[derive(Debug)]
pub(crate) struct CellData {
    pub(crate) words: Vec<Value>,
    pub(crate) hook: Option<ChanHook>,
    pub(crate) shared: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        claims::ClaimTable,
        fiber::{FIBER_ROOT, Fiber},
    };

    /// One deinit hook fact over a one-word scalar span.
    fn hook(func: u32) -> ChanHook {
        ChanHook {
            version: VersionIdx(0),
            module: 0,
            func,
            width: 1,
            guard: None,
        }
    }

    /// The claimed container's death cascade: a fact-free container decs
    /// its held edges exactly as before, while a fact-carrying one holds
    /// its words back and queues exactly one fire for the drain door.
    #[test]
    fn the_claimed_cascade_queues_exactly_one_fire() {
        let other = FiberId(1);
        let mut current = Objects::new(FIBER_ROOT);
        let held = current.alloc_str("held".to_owned());
        let plain = current.alloc_cell(vec![Value::Ref(RefId::new(FIBER_ROOT, held))], None);
        let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
        let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
        {
            let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
            heaps
                .dec(RefId::new(FIBER_ROOT, plain))
                .expect("the fact-free container's owner drops");
        }
        assert!(
            current.take_fires().is_empty(),
            "the fact-free cascade queues no fire"
        );
        assert!(
            current.is_empty(),
            "the held edge released with the container"
        );
        let claimed = current.alloc_cell(vec![Value::I64(9)], Some(hook(7)));
        {
            let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
            heaps
                .dec(RefId::new(FIBER_ROOT, claimed))
                .expect("the claimed container's owner drops");
        }
        let fires = current.take_fires();
        assert_eq!(
            fires.len(),
            1,
            "the claimed cascade queues exactly one fire"
        );
        assert_eq!(fires[0].hook.func, 7);
        assert_eq!(fires[0].words, vec![Value::I64(9)]);
        assert!(
            fires[0].held.is_empty(),
            "the scalar span holds no edge back"
        );
        assert!(current.take_fires().is_empty(), "the queue drains whole");
        assert!(current.is_empty(), "the emptied block freed with its words");
    }

    /// The take's move-out discards the fact with the emptied container:
    /// the answer's own claim registration owns the hook from there, and
    /// the emptied container's death fires nothing.
    #[test]
    fn the_take_discards_the_fact_with_the_emptied_container() {
        let other = FiberId(1);
        let mut current = Objects::new(FIBER_ROOT);
        let cell = current.alloc_cell(vec![Value::I64(9)], Some(hook(7)));
        let (words, fact) = current
            .cell_take_words(cell)
            .expect("the take moves the span out");
        assert_eq!(words, vec![Value::I64(9)]);
        assert_eq!(fact.as_ref().map(|hook| hook.func), Some(7));
        let (again, gone) = current
            .cell_take_words(cell)
            .expect("the emptied container serves");
        assert!(
            again.is_empty() && gone.is_none(),
            "the take drained both halves"
        );
        let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
        let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        heaps
            .dec(RefId::new(FIBER_ROOT, cell))
            .expect("the emptied container's owner drops");
        assert!(
            current.take_fires().is_empty(),
            "the emptied container's death fires nothing"
        );
        assert!(current.is_empty());
    }

    /// The store's replaced value: a fact-carrying span queues exactly one
    /// fire through the store's own queue (its edge words held back), the
    /// incoming fact arming in its place — and a fact-free incoming span
    /// replaces a fact-carrying one with the same fire, leaving no fact
    /// behind.
    #[test]
    fn the_store_fires_the_replaced_values_fact_and_arms_the_incoming_one() {
        let other = FiberId(1);
        let mut current = Objects::new(FIBER_ROOT);
        let cell = current.alloc_cell(vec![Value::I64(2)], Some(hook(7)));
        current
            .set_cell(cell, &[Value::I64(3)], Some(hook(8)))
            .expect("the store replaces the span");
        let fires = current.take_fires();
        assert_eq!(
            fires.len(),
            1,
            "the replaced value's fact queues exactly one fire"
        );
        assert_eq!(fires[0].hook.func, 7);
        assert_eq!(fires[0].words, vec![Value::I64(2)]);
        assert_eq!(
            current
                .cell_hook(cell)
                .expect("the container serves")
                .map(|hook| hook.func),
            Some(8),
            "the incoming fact armed in the container"
        );
        current
            .set_cell(cell, &[Value::I64(4)], None)
            .expect("the store replaces again");
        let fires = current.take_fires();
        assert_eq!(
            fires.len(),
            1,
            "the replaced fact fires before the fact-free span lands"
        );
        assert_eq!(fires[0].hook.func, 8);
        assert_eq!(fires[0].words, vec![Value::I64(3)]);
        let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
        let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        heaps
            .dec(RefId::new(FIBER_ROOT, cell))
            .expect("the container's owner drops");
        assert!(current.take_fires().is_empty());
        assert!(current.is_empty());
    }

    /// The shared cell's store: at two aliases the in-place door answers
    /// the receiver's own word, both aliases read the new span, and the
    /// copies a plain box's shared-count store would mint never appear —
    /// the flag, never the count, decides.
    #[test]
    fn the_shared_cell_stores_in_place_at_every_alias_count() {
        let other = FiberId(1);
        let mut current = Objects::new(FIBER_ROOT);
        let cell = current.alloc_shared_cell(vec![Value::I64(1)]);
        let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
        let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
        assert!(
            current.cell_shared(cell).expect("the shared cell serves"),
            "the shared flavor carries the flag"
        );
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        let word = RefId::new(FIBER_ROOT, cell);
        heaps.inc(word).expect("the second alias shares");
        let answer = heaps
            .cell_shared_set(word, &[Value::I64(7)])
            .expect("the in-place store serves at the shared count");
        assert!(
            matches!(answer, Value::Ref(id) if id == word),
            "the answer is the receiver's own word"
        );
        assert_eq!(
            heaps.cell_read(word).expect("the alias reads"),
            ElementSpan::One(Value::I64(7)),
            "the store landed in place"
        );
        // three counts walked: the birth claim, the alias's share, and
        // the answer's own (the staged receiver's count dying at the
        // call's window flush is the birth's door)
        heaps.dec(word).expect("the answer drops");
        heaps.dec(word).expect("the alias drops");
        heaps.dec(word).expect("the receiver drops");
        assert!(current.is_empty(), "the shared store left no edge behind");
    }

    /// The copy doors over a claimed held value: the copy-out and the
    /// shared-count mutation door refuse (a copy would carry no claim,
    /// firing nothing or twice), while the borrowed read serves with no
    /// count moved and the unique-count mutation answers the receiver's
    /// own word.
    #[test]
    fn the_claimed_held_value_refuses_the_copy_doors_and_borrows_instead() {
        let other = FiberId(1);
        let mut current = Objects::new(FIBER_ROOT);
        let cell = current.alloc_cell(vec![Value::I64(5)], Some(hook(7)));
        let mut pool = vec![Fiber::empty(FIBER_ROOT), Fiber::empty(other)];
        let mut claims = vec![ClaimTable::new(FIBER_ROOT), ClaimTable::new(other)];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut current, &mut pool, &mut claims, true);
        let word = RefId::new(FIBER_ROOT, cell);
        assert!(
            matches!(heaps.cell_get(word), Err(Trap::ClaimCopy { .. })),
            "the copy-out refuses the claimed held value"
        );
        assert_eq!(
            heaps.cell_read(word).expect("the borrowed read serves"),
            ElementSpan::One(Value::I64(5))
        );
        heaps.inc(word).expect("the share counts");
        assert!(
            matches!(heaps.cell_mutation_word(word), Err(Trap::ClaimCopy { .. })),
            "the shared-count mutation door refuses before anything moves"
        );
        heaps.dec(word).expect("the share drops");
        let (target, answer) = heaps
            .cell_mutation_word(word)
            .expect("the unique-count door answers");
        assert!(matches!(answer, Value::Ref(id) if id == target));
        heaps.dec(target).expect("the answered word drops");
        heaps.dec(word).expect("the container's owner drops");
        assert!(current.is_empty(), "the copy doors left no edge behind");
    }
}
