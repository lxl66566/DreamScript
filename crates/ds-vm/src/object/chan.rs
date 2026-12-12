//! Channel payloads: the bounded FIFO and the parked-fiber queues.

use super::*;

impl Objects {
    /// Allocates a fresh bounded channel of capacity `cap` (zero the
    /// rendezvous bound, the constructor native refusing a negative
    /// bound ahead of the allocation), owned by the caller: the birth
    /// count is the creating frame's, exactly a fresh list's.
    pub fn alloc_chan(&mut self, cap: usize) -> u32 {
        self.alloc(Object::Chan(ChanData {
            cap,
            elems: VecDeque::new(),
            stride: 0,
            hooks: VecDeque::new(),
            senders: VecDeque::new(),
            receivers: VecDeque::new(),
            closed: false,
        }))
    }

    /// Deposits one payload element — its whole inline word span — onto
    /// channel object `obj`'s buffer tail, the `list_push` staging
    /// shape at the channel's hand-off: the buffer's store takes the
    /// words and acquires one edge count per `Ref` word exactly like
    /// list elements — a local word through the store's own inc, a
    /// foreign word by posting the inc to the pending queue for the
    /// router to drain (the foreign-post funnel, the channel's
    /// cross-heap seam). The first deposit fixes the buffer's element
    /// stride; a later deposit must repeat it exactly, so a
    /// hand-assembled mismatch traps instead of misaligning the FIFO.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no channel;
    /// [`Trap::ElementStride`] when the staged span's width disagrees
    /// with the stride the first deposit fixed.
    /// `hook` — the element's deinit hook fact when its payload carries
    /// one: the fact row rides the FIFO beside the element's words (the
    /// row deque pads to the element count at the first fact deposit, so
    /// the rows stay in lockstep with the buffer's elements). The row
    /// holds a copy, so a refusal leaves the fact with the caller.
    pub(crate) fn chan_deposit(
        &mut self,
        obj: u32,
        words: &[Value],
        hook: Option<&ChanHook>,
    ) -> Result<(), Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::Chan(_)) {
            return Err(Trap::UnknownObject { obj });
        }
        if let Object::Chan(data) = self.heap.payload::<Object>(header)
            && data.stride != 0
            && data.stride != words.len()
        {
            return Err(Trap::ElementStride {
                obj,
                stride: data.stride,
                given: words.len(),
            });
        }
        // the acquire happens before the store: a bogus element
        // reference leaves the buffer untouched, releasing the counts the
        // span's earlier words took (a foreign element word queues, so the
        // owning heap takes the buffer's count)
        self.acquire_span(words)?;
        match self.heap.payload_mut::<Object>(header) {
            Object::Chan(data) => {
                if data.stride == 0 {
                    data.stride = words.len();
                }
                if hook.is_some() || !data.hooks.is_empty() {
                    // pad the row deque back to the pre-deposit element
                    // count, so the rows stay one-per-element from the
                    // first fact deposit on
                    let elements = data.elems.len() / data.stride.max(1);
                    let rows = data.hooks.len();
                    for _ in rows..elements {
                        data.hooks.push_front(None);
                    }
                    data.hooks.push_back(hook.cloned());
                }
                data.elems.extend(words);
                Ok(())
            },
            _ => Err(Trap::UnknownObject { obj }),
        }?;
        self.charge_span(words.len());
        Ok(())
    }

    /// Pops one payload element off channel object `obj`'s buffer head
    /// — its whole word span. The popped words keep the counts they
    /// hold — the buffer's edge counts become the receiving frame's
    /// backing — so no count moves here; the receiver's ledger takes
    /// one claim per `Ref` word through the routed face.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no channel.
    pub fn chan_pop(&mut self, obj: u32) -> Result<Option<ChanPop>, Trap> {
        let header = self.header_of(obj)?;
        if !matches!(self.heap.payload::<Object>(header), Object::Chan(_)) {
            return Err(Trap::UnknownObject { obj });
        }
        match self.heap.payload_mut::<Object>(header) {
            // stride 0 names the never-deposited channel, whose buffer
            // is empty; the one-word element rides the allocation-free
            // arm, a wider one its span. The element's fact row pops with
            // it: a delivery discards the fact (the receiver's own
            // registration owns the hook from there), the loss doors
            // having taken theirs from the fires queue.
            Object::Chan(data) => Ok(match data.stride {
                0 | 1 => {
                    let _ = data.hooks.pop_front();
                    data.elems.pop_front().map(ChanPop::One)
                },
                stride => (data.elems.len() >= stride).then(|| {
                    let _ = data.hooks.pop_front();
                    ChanPop::Span(data.elems.drain(..stride).collect())
                }),
            }),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Lands the channel's terminal fact, answering whether this call
    /// was the one that set it (the close sweep runs once, on the first
    /// close; a second close is the idempotent no-op the shared
    /// handle's copies all observe).
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no channel.
    pub fn chan_set_closed(&mut self, obj: u32) -> Result<bool, Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload_mut::<Object>(header) {
            Object::Chan(data) => Ok(std::mem::replace(&mut data.closed, true)),
            _ => Err(Trap::UnknownObject { obj }),
        }
    }

    /// Whether the channel's terminal fact stands.
    ///
    /// # Errors
    ///
    /// [`Trap::UnknownObject`] when the reference names no channel.
    pub fn chan_is_closed(&self, obj: u32) -> Result<bool, Trap> {
        Ok(self.payload_chan(obj)?.is_some_and(|data| data.closed))
    }

    /// The channel payload behind `obj`, shared, when the object is a
    /// channel: `None` hands the caller a structured refusal for a
    /// non-channel object, `Err` a freed id.
    pub(super) fn payload_chan(&self, obj: u32) -> Result<Option<&ChanData>, Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload::<Object>(header) {
            Object::Chan(data) => Ok(Some(data)),
            _ => Ok(None),
        }
    }

    /// The channel payload behind `obj`, exclusive.
    pub(super) fn payload_chan_mut(&mut self, obj: u32) -> Result<Option<&mut ChanData>, Trap> {
        let header = self.header_of(obj)?;
        match self.heap.payload_mut::<Object>(header) {
            Object::Chan(data) => Ok(Some(data)),
            _ => Ok(None),
        }
    }
}

#[derive(Debug)]
pub(crate) struct ChanData {
    /// The bound (`chan_new`'s capacity; zero is the rendezvous bound —
    /// the buffer holds nothing and every hand-off is a direct pairing
    /// of a parked sender's staged span with a receiving fiber).
    pub(crate) cap: usize,
    /// The buffered payload words, FIFO — `stride` consecutive words per
    /// buffered element.
    pub(crate) elems: VecDeque<Value>,
    /// How many consecutive words one payload element spans; 0 until
    /// the first deposit fixes it, sticky across drains (the buffer
    /// empties while the payload type's width stays the channel's own
    /// fact, so a drained channel keeps trapping a disagreeing width).
    /// The list element stride's exact sibling.
    pub(crate) stride: usize,
    /// The buffered elements' hook facts, one row per buffered element
    /// in FIFO lockstep with `elems` (`None` where no fact rides; rows
    /// exist only from the first fact-carrying deposit, padded back to
    /// the element count at that deposit). Empty for channels whose
    /// payload never carried a claim — the scalar hot path pays nothing.
    pub(crate) hooks: VecDeque<Option<ChanHook>>,
    /// The parked senders in park order, each with its staged payload
    /// span (the frame keeps the counts; the entry is a borrow).
    pub(crate) senders: VecDeque<ChanSender>,
    /// The parked receivers in park order.
    pub(crate) receivers: VecDeque<FiberId>,
    /// The channel's terminal fact: `chan_close` landed. recv drains
    /// the buffered elements and pairs the staged senders first, then
    /// answers the `none` miss; a fresh send refuses; a close sweeps
    /// the parked plain receivers (an element where the drain serves
    /// one, `none` after). Parked senders keep their staged spans
    /// pairable — the drain discipline's own buffer extension — and a
    /// sender no receiver ever pairs strands into the honest deadlock
    /// the stall guard names.
    pub(crate) closed: bool,
}
