//! List payloads: element spans at a per-list stride.

use super::*;

impl Objects {
    /// Allocates a fresh list object over `elems`, owned by the caller.
    /// The element words are adopted as-is: a caller handing `Ref`
    /// elements must have acquired their counts itself (the producer
    /// natives over fresh objects). The stride follows the payload: 0 for
    /// the empty list (stride-polymorphic until the first push), 1 for
    /// every non-empty one-word-element list; a stride-carrying copy
    /// names its stride through [`Objects::alloc_list_strided`].
    pub fn alloc_list(&mut self, elems: Vec<Value>) -> u32 {
        let stride = usize::from(!elems.is_empty());
        self.alloc_list_strided(elems, stride)
    }

    /// Allocates a fresh list over `elems` at an explicit element stride
    /// (the copy natives carrying a source list's stride; `elems` empty
    /// keeps stride 0 whatever the caller passes). The payload's
    /// holds-a-`Ref` fact is derived here, on the one walk the general
    /// door pays; a copy door that already knows it from its source names
    /// it through [`Objects::alloc_list_strided_holding`].
    pub fn alloc_list_strided(&mut self, elems: Vec<Value>, stride: usize) -> u32 {
        let holds_ref = span_holds_ref(&elems);
        self.alloc_list_strided_holding(elems, stride, holds_ref)
    }

    /// Allocates a fresh list over `elems` at an explicit element stride
    /// with the caller's holds-a-`Ref` fact: the copy doors inherit it
    /// from the span they copied, so a copy never scans for what its
    /// source already recorded. `holds_ref` must be `true` whenever
    /// `elems` holds a `Ref` word — a `false` there leaves the stored
    /// counts unreleased.
    pub fn alloc_list_strided_holding(
        &mut self,
        elems: Vec<Value>,
        stride: usize,
        holds_ref: bool,
    ) -> u32 {
        let stride = if elems.is_empty() { 0 } else { stride };
        self.alloc(Object::List(ListData {
            elems,
            stride,
            holds_ref,
            hooks: Vec::new(),
        }))
    }

    /// Whether list object `obj` carries any element hook fact: the
    /// deep-copy doors' refusal predicate (a claimed list cannot
    /// duplicate — a copy would carry the fact beside the source's own,
    /// one element's death firing twice).
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live list object.
    pub fn list_claimed(&self, obj: u32) -> Result<bool, Trap> {
        match self.payload_of(obj) {
            Some(Object::List(data)) => Ok(data.hooks.iter().any(Option::is_some)),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Whether list object `obj`'s element span holds at least one `Ref`
    /// word: the copy doors read it to inherit the fact instead of
    /// scanning the span they are about to copy.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live list object.
    pub fn list_holds_ref(&self, obj: u32) -> Result<bool, Trap> {
        match self.payload_of(obj) {
            Some(Object::List(data)) => Ok(data.holds_ref),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Appends one element — its whole inline word span — onto a list
    /// object in place: the construction append behind list literals and
    /// the combinators' accumulation, plus the mutating members' store
    /// behind the copy-before-write door, whose target is the receiver
    /// itself at a unique count or its fresh copy at a shared one. The
    /// first append onto an empty list fixes the list's element stride
    /// (`words.len()`); a later append must repeat it exactly, so a
    /// hand-assembled mismatch traps instead of misaligning the payload.
    /// Storing a `Ref` word acquires a count for the list, one per `Ref`
    /// word of the span — the staged words stay owned by their own frame
    /// too (the placement pass's native-borrow discipline).
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no list object;
    /// [`Trap::ElementStride`] when the staged span's width disagrees
    /// with the non-empty list's stride.
    pub fn push_list(&mut self, obj: u32, words: &[Value]) -> Result<(), Trap> {
        self.push_list_hooked(obj, words, None)
    }

    /// [`Objects::push_list`] with the staged element's optional hook
    /// fact: the minted stamp's fact arms the fresh element's row, the
    /// claim having spent at the staging (the dispatched store's mint).
    ///
    /// # Errors
    ///
    /// [`Objects::push_list`]'s.
    pub(crate) fn push_list_hooked(
        &mut self,
        obj: u32,
        words: &[Value],
        hook: Option<ChanHook>,
    ) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::List(_)) || words.is_empty() {
            return Err(Trap::UnknownObject { obj });
        }
        if let Object::List(data) = self.heap.payload::<Object>(header)
            && !data.elems.is_empty()
            && data.stride != words.len()
        {
            return Err(Trap::ElementStride {
                obj,
                stride: data.stride,
                given: words.len(),
            });
        }
        // the acquire happens before the store: a bogus element reference
        // leaves the list untouched (a foreign element word queues, so
        // the owning heap takes the list's count)
        let incoming = span_holds_ref(words);
        if incoming {
            for value in words {
                if let Value::Ref(word) = value {
                    if word.fiber() == self.owner {
                        self.inc(word.id())?;
                    } else {
                        self.pending.push_back(ForeignOp::Inc(*word));
                    }
                }
            }
        }
        match self.heap.payload_mut::<Object>(header) {
            Object::List(data) => {
                let at = data.elems.len() / data.stride.max(1);
                if data.elems.is_empty() {
                    data.stride = words.len();
                }
                data.holds_ref |= incoming;
                let count = at + 1;
                Self::arm_row(&mut data.hooks, count, at, hook);
                data.elems.extend_from_slice(words);
            },
            _ => return Err(Trap::UnknownObject { obj }),
        }
        Ok(())
    }

    /// Replaces the element span at `index` with `words`, in place: the
    /// store acquires one count per incoming `Ref` word before the write
    /// (a bogus element reference leaves the list untouched), then the
    /// replaced span releases one count per `Ref` word. An out-of-range
    /// index has no extractable miss channel (the checked read answers
    /// `t | none` because the caller can extract; a store must resolve
    /// its place or halt), so it traps.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no list or the
    /// staged span is empty; [`Trap::ElementStride`] when the staged
    /// width disagrees with the list's stride; [`Trap::ListIndex`] when
    /// `index` names no live element.
    pub fn set_list(&mut self, obj: u32, index: i64, words: &[Value]) -> Result<(), Trap> {
        self.set_list_hooked(obj, index, words, None)
    }

    /// [`Objects::set_list`] with the incoming element's optional hook
    /// fact: the replaced element's fact fires once (the capture-store
    /// contract's container twin — fire-before-release, the displaced
    /// words' counts held for the drain), the incoming fact arms the
    /// row.
    ///
    /// # Errors
    ///
    /// [`Objects::set_list`]'s.
    pub(crate) fn set_list_hooked(
        &mut self,
        obj: u32,
        index: i64,
        words: &[Value],
        hook: Option<ChanHook>,
    ) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::List(_)) || words.is_empty() {
            return Err(Trap::UnknownObject { obj });
        }
        let (stride, len, at) = match self.payload_of(obj) {
            Some(Object::List(data)) if !data.elems.is_empty() => {
                let len = data.elems.len() / data.stride;
                (
                    data.stride,
                    len,
                    usize::try_from(index).ok().filter(|&at| at < len),
                )
            },
            _ => return Err(Trap::ListIndex { obj, index, len: 0 }),
        };
        let Some(at) = at else {
            return Err(Trap::ListIndex { obj, index, len });
        };
        if stride != words.len() {
            return Err(Trap::ElementStride {
                obj,
                stride,
                given: words.len(),
            });
        }
        let incoming = span_holds_ref(words);
        if incoming {
            for value in words {
                if let Value::Ref(word) = value {
                    if word.fiber() == self.owner {
                        self.inc(word.id())?;
                    } else {
                        self.pending.push_back(ForeignOp::Inc(*word));
                    }
                }
            }
        }
        // only the replaced span's `Ref` words outlive the payload borrow:
        // the incoming span overwrites the rest in place. A displaced fact
        // takes the replaced span whole (its words stay live for the fire,
        // the held counts releasing after the hook returns), so the
        // replaced `Ref` words skip the plain release entirely; a
        // fact-free slot releases as before. The incoming fact arms the
        // row in both shapes
        let (fire, replaced) = match self.heap.payload_mut::<Object>(header) {
            Object::List(data) => {
                let start = at * stride;
                data.holds_ref |= incoming;
                let fact = data.hooks.get_mut(at).and_then(std::mem::take);
                let mut replaced = Vec::new();
                for value in &data.elems[start..start + stride] {
                    if let Value::Ref(word) = *value {
                        replaced.push(word);
                    }
                }
                let fire =
                    fact.map(|displaced| (displaced, data.elems[start..start + stride].to_vec()));
                data.elems[start..start + stride].copy_from_slice(words);
                Self::arm_row(
                    &mut data.hooks,
                    data.elems.len() / data.stride.max(1),
                    at,
                    hook,
                );
                (fire, replaced)
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        if let Some((displaced, span)) = fire {
            self.queue_element_fire(displaced, &span);
            return Ok(());
        }
        for word in replaced {
            self.release_stored(word);
        }
        Ok(())
    }

    /// Removes the element span at `index`, in place: the removed span
    /// releases one count per `Ref` word, and a list emptied by removals
    /// returns to the stride-0 polymorphism an empty list carries (the
    /// stride 0 iff empty invariant). An out-of-range index traps like
    /// [`Objects::set_list`]'s — the removal's miss has no extractable
    /// answer either.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no list;
    /// [`Trap::ListIndex`] when `index` names no live element.
    pub fn remove_list(&mut self, obj: u32, index: i64) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::List(_)) {
            return Err(Trap::UnknownObject { obj });
        }
        let (stride, len, at) = match self.payload_of(obj) {
            Some(Object::List(data)) if !data.elems.is_empty() => {
                let len = data.elems.len() / data.stride;
                (
                    data.stride,
                    len,
                    usize::try_from(index).ok().filter(|&at| at < len),
                )
            },
            _ => return Err(Trap::ListIndex { obj, index, len: 0 }),
        };
        let Some(at) = at else {
            return Err(Trap::ListIndex { obj, index, len });
        };
        // the span leaves the payload; only its `Ref` words need to
        // escape the borrow. A fact-carrying slot's fire takes the span
        // whole — its words stay live for the hook, the held counts
        // releasing after the fire returns
        let (removed, fire) = match self.heap.payload_mut::<Object>(header) {
            Object::List(data) => {
                let start = at * stride;
                let fact = data.hooks.get_mut(at).and_then(std::mem::take);
                let removed: Vec<Value> = data.elems.drain(start..start + stride).collect();
                if data.elems.is_empty() {
                    data.stride = 0;
                    data.hooks.clear();
                } else if !data.hooks.is_empty() {
                    data.hooks.remove(at);
                }
                let fire = fact.map(|hook| (hook, removed.clone()));
                (removed, fire)
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        match fire {
            Some((hook, span)) => self.queue_element_fire(hook, &span),
            None => {
                for value in removed {
                    if let Value::Ref(word) = value {
                        self.release_stored(word);
                    }
                }
            },
        }
        Ok(())
    }

    /// Inserts `words` as one fresh element span before `index`, in
    /// place: `index == len` appends (the `push` shape), an empty list
    /// adopts the staged width as its stride, and any other index in
    /// `0..=len` splices. The acquire happens before the store, exactly
    /// like [`Objects::push_list`]. An out-of-range index traps like
    /// [`Objects::set_list`]'s.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no list or the
    /// staged span is empty; [`Trap::ElementStride`] when the staged
    /// width disagrees with a non-empty list's stride;
    /// [`Trap::ListIndex`] when `index` sits outside `0..=len`.
    pub fn insert_list(&mut self, obj: u32, index: i64, words: &[Value]) -> Result<(), Trap> {
        self.insert_list_hooked(obj, index, words, None)
    }

    /// [`Objects::insert_list`] with the staged element's optional hook
    /// fact: the fact arms the fresh element's row at its index.
    ///
    /// # Errors
    ///
    /// [`Objects::insert_list`]'s.
    pub(crate) fn insert_list_hooked(
        &mut self,
        obj: u32,
        index: i64,
        words: &[Value],
        hook: Option<ChanHook>,
    ) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::List(_)) || words.is_empty() {
            return Err(Trap::UnknownObject { obj });
        }
        let (stride, len, at) = match self.payload_of(obj) {
            Some(Object::List(data)) if data.elems.is_empty() => (0usize, 0usize, Some(0)),
            Some(Object::List(data)) => {
                let len = data.elems.len() / data.stride;
                (
                    data.stride,
                    len,
                    usize::try_from(index).ok().filter(|&at| at <= len),
                )
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        let Some(at) = at else {
            return Err(Trap::ListIndex { obj, index, len });
        };
        if stride != 0 && stride != words.len() {
            return Err(Trap::ElementStride {
                obj,
                stride,
                given: words.len(),
            });
        }
        let incoming = span_holds_ref(words);
        if incoming {
            for value in words {
                if let Value::Ref(word) = value {
                    if word.fiber() == self.owner {
                        self.inc(word.id())?;
                    } else {
                        self.pending.push_back(ForeignOp::Inc(*word));
                    }
                }
            }
        }
        match self.heap.payload_mut::<Object>(header) {
            Object::List(data) => {
                if data.elems.is_empty() {
                    data.stride = words.len();
                }
                data.holds_ref |= incoming;
                let start = at * data.stride;
                data.elems.splice(start..start, words.iter().copied());
                Self::arm_row(
                    &mut data.hooks,
                    data.elems.len() / data.stride.max(1),
                    at,
                    hook,
                );
            },
            _ => return Err(Trap::UnknownObject { obj }),
        }
        Ok(())
    }

    /// Empties the list, in place: every element word releases one
    /// count per `Ref` word and the list returns to the stride-0
    /// polymorphism an empty list carries.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no list.
    pub fn clear_list(&mut self, obj: u32) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        let (removed, facts) = match self.heap.payload_mut::<Object>(header) {
            Object::List(data) => {
                let elems = std::mem::take(&mut data.elems);
                let stride = data.stride.max(1);
                data.stride = 0;
                let hooks = std::mem::take(&mut data.hooks);
                let mut facts = Vec::new();
                for (index, hook) in hooks.into_iter().enumerate() {
                    if let Some(hook) = hook {
                        let start = index * stride;
                        facts.push((hook, elems[start..start + stride].to_vec()));
                    }
                }
                (elems, facts)
            },
            _ => return Err(Trap::UnknownObject { obj }),
        };
        for (hook, span) in facts {
            self.queue_element_fire(hook, &span);
        }
        for value in removed {
            if let Value::Ref(word) = value {
                self.release_stored(word);
            }
        }
        Ok(())
    }

    /// Concatenates two lists into a fresh object: `lhs`'s elements then
    /// `rhs`'s, the joined length reserved up front (growth is amortized
    /// doubling; a join never re-grows mid-copy). The two strides must
    /// agree (an empty operand is stride-polymorphic and adopts the
    /// other side's); the joined list owns one count per `Ref` element
    /// word it copies; the operand lists keep theirs.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when either reference names no list;
    /// [`Trap::ElementStride`] when two non-empty operands' strides
    /// disagree.
    pub fn concat_lists(&mut self, lhs: u32, rhs: u32) -> Result<u32, Trap> {
        // a claim-carrying element cannot ride the join: the fresh list
        // would copy the claimed words beside the source's own row, one
        // element's death firing twice (the claimed container's copy rule)
        if self.list_claimed(lhs)? || self.list_claimed(rhs)? {
            let obj = if self.list_claimed(lhs)? { lhs } else { rhs };
            return Err(Trap::ClaimCopy { obj });
        }
        // both operands' facts are already recorded: the join inherits them
        // instead of scanning the buffer it just built
        let holds_ref = self.list_holds_ref(lhs)? || self.list_holds_ref(rhs)?;
        let (front_len, front_s) = {
            let (front, stride) = self.list_parts(lhs)?;
            (front.len(), stride)
        };
        let (back_len, back_s) = {
            let (back, stride) = self.list_parts(rhs)?;
            (back.len(), stride)
        };
        let stride = match (front_s, back_s) {
            (0, s) | (s, 0) => s,
            (s, t) if s == t => s,
            (s, t) => {
                return Err(Trap::ElementStride {
                    obj: rhs,
                    // the named operand's own stride, the other side's
                    // width staged against it
                    stride: t,
                    given: s,
                })
            },
        };
        // the joined span comes from the store's span pool; the operands
        // are borrowed again only after the buffer is taken
        let mut elems = self.span_buffer(front_len + back_len);
        let (front, _) = self.list_parts(lhs)?;
        let (back, _) = self.list_parts(rhs)?;
        elems.extend_from_slice(front);
        elems.extend_from_slice(back);
        // the acquires run over the joined buffer before it moves into the
        // payload: both operands stay owned by their own lists
        if holds_ref {
            for value in &elems {
                if let Value::Ref(word) = *value {
                    self.acquire_stored(word);
                }
            }
        }
        Ok(self.alloc_list_strided_holding(elems, stride, holds_ref))
    }

    /// The element words of list object `obj` and its per-element stride:
    /// the payload holds `len * stride` words, element `i` at
    /// `i * stride .. (i + 1) * stride`.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live list object.
    pub fn list_parts(&self, obj: u32) -> Result<(&[Value], usize), Trap> {
        match self.payload_of(obj) {
            Some(Object::List(data)) => Ok((&data.elems, data.stride)),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// The element words of list object `obj`.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live list object.
    pub fn list_at(&self, obj: u32) -> Result<&[Value], Trap> {
        Ok(self.list_parts(obj)?.0)
    }

    /// The list's per-element stride (0 for the empty list).
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no live list object.
    pub fn list_stride(&self, obj: u32) -> Result<usize, Trap> {
        Ok(self.list_parts(obj)?.1)
    }
}

/// A list's payload: the element words inline plus the per-list element
/// stride — how many consecutive words one element spans. The stride is
/// a per-list constant taken from `list[t]`'s compile-time shape: the
/// first append onto an empty list fixes it, later appends must repeat
/// it, and every reader (len, the checked read) divides or slices by it.
/// An empty list carries stride 0 (the invariant: stride 0 iff empty),
/// so an empty list is stride-polymorphic until its first element.
#[derive(Debug)]
pub(super) struct ListData {
    pub(super) elems: Vec<Value>,
    pub(super) stride: usize,
    /// Whether `elems` holds at least one `Ref` word: the fact a copy or a
    /// death reads instead of re-deriving it per word. Only ever set — a
    /// birth that scans, a copy that inherits it from its source, a store
    /// that ORs the incoming span in — so a wrong `false` is impossible:
    /// removals and takes leave it standing, over-reporting at worst.
    pub(super) holds_ref: bool,
    /// The deinit-carrying elements' hook facts, one row per element in
    /// element order, in lockstep with the element count (`None` where no
    /// fact rides; rows exist only from the first fact-carrying store,
    /// padded back to the element count at that store). Empty for lists
    /// whose elements never carried a claim — the scalar hot path pays
    /// nothing. The fact is code identity beside the edge counts: no
    /// count, no ledger row, no stride word. It fires at whichever door
    /// ends the element's life in a loss — the removal doors, the replaced
    /// store, the list's own death cascade — and a claim-carrying list
    /// refuses every deep-copy door (one row, one fire, one owner).
    pub(super) hooks: Vec<Option<ChanHook>>,
}
