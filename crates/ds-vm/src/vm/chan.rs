//! Channel steps: the send and receive fast paths, rendezvous parking, and
//! the deadline and wake seams.

use ds_abi::native::{HOOK_STAMP, HOOK_STAMP_GUARDED};

use super::{
    cell::{hook_identity, unpack_stamp_index},
    *,
};

impl Vm {
    /// One channel step: the fast
    /// paths run against the channel's own store through the router
    /// (deposit, pop, the waiter queues), a full send or empty receive
    /// parks the caller in the channel's waiter queue — the payload's
    /// whole word span staged with no count move, the parked frame
    /// keeping its own counts exactly the net send wait's discipline —
    /// and a completed hand-off wakes the parked peer through the
    /// scheduler's delivery and run queue, the peer fiber itself the
    /// resumer (no reactor interest, no deadline). The payload element
    /// spans words at the buffer's element stride (the collection span
    /// seam: a record or tuple payload's whole span crosses, the
    /// recv's answer the tag-less total of its words), the staged span
    /// read past the channel word exactly a `list_push` element's.
    /// A zero-bound channel is the rendezvous: the buffer holds
    /// nothing, so a send with no parked receiver parks with its staged
    /// span, a receive with no staged sender parks — and the first peer
    /// to arrive pairs with its opposite directly (the deposit's edge
    /// counts and the take's ledger claims the buffered hand-off's
    /// own discipline, the buffer never retaining the element).
    pub(super) fn chan_step(
        &mut self,
        channel: ChannelNative,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
        version: VersionIdx,
        module: u32,
    ) -> Result<ChanStep, Trap> {
        match channel {
            ChannelNative::New => {
                let cap = control_i64(&self.stack, fp, caller, 0)?;
                if cap < 0 {
                    return Err(Trap::ChanCapacity { cap });
                }
                let cap = usize::try_from(cap).expect("a non-negative capacity fits usize");
                let word = self.heaps().alloc_chan(cap);
                Ok(ChanStep::Answer(NativeResult::Word(word)))
            },
            ChannelNative::Send => {
                let Value::Ref(chan) = control_word(&self.stack, fp, caller, 0)? else {
                    return Err(Trap::UnknownObject { obj: 0 });
                };
                // the one-word payload keeps the allocation-free read; a
                // wider element's whole staged span rides the vec (the
                // park path owns its copy either way)
                let payload = if usize::from(nargs) == 2 {
                    vec![control_word(&self.stack, fp, caller, 1)?]
                } else {
                    (1..usize::from(nargs))
                        .map(|index| control_word(&self.stack, fp, caller, index))
                        .collect::<Result<Vec<_>, Trap>>()?
                };
                let here = self.current;
                let (payload, hook) =
                    self.chan_hook_stamp(payload, version, module, fp, caller, nargs)?;
                // the terminal fact refuses the send: the close swept
                // the receivers the pairing door would serve, so a
                // sender landing after it names a peer the close's own
                // discipline let race past the stop; the staged span's
                // fact queues count-free (the refusal's teardown fires it)
                // a lookup refusal here is the send's own (the seam's
                // door queues the fact), so the terminal probe defers it
                if self.heaps().chan_is_closed(chan).unwrap_or(false) {
                    return Err(self.refuse_chan_seam(Trap::ChanClosed, hook.as_ref(), &payload));
                }
                // a zero-bound channel's only room is a live parked
                // receiver: the deposit takes the hand-off's edge counts
                // and the release hands the element straight over, the
                // buffer never retaining it; with no receiver the
                // sender parks, its staged span the rendezvous's other
                // door
                if !self.chan_send_paired(chan, hook.as_ref(), &payload)? {
                    if let Err(trap) =
                        self.heaps()
                            .chan_park_sender(chan, here, &payload, hook.as_ref())
                    {
                        return Err(self.refuse_chan_seam(trap, hook.as_ref(), &payload));
                    }
                    if hook.is_some() {
                        self.chan_leases.push((chan, here));
                    }
                    return Ok(ChanStep::Park(None));
                }
                if let Err(trap) = self.heaps().chan_deposit(chan, &payload, hook.as_ref()) {
                    return Err(self.refuse_chan_seam(trap, hook.as_ref(), &payload));
                }
                self.chan_release(chan)?;
                Ok(ChanStep::Answer(NativeResult::Word(Value::I64(0))))
            },
            ChannelNative::Recv => {
                let Value::Ref(chan) = control_word(&self.stack, fp, caller, 0)? else {
                    return Err(Trap::UnknownObject { obj: 0 });
                };
                let here = self.current;
                let Some(elem) = self.heaps().chan_pop(chan)? else {
                    // a zero-bound channel's buffer holds nothing, so
                    // the empty pop pairs with a staged sender first:
                    // the staged span's deposit takes the buffer's edge
                    // count per `Ref` word (the parked sender's frame
                    // keeps its own counts), the wake answers the sender
                    // with the unit word, and the immediate pop hands
                    // the span to this frame — no refill, the next
                    // staged sender has no slot to fill. The pairing
                    // door precedes the terminal check: the drain
                    // discipline keeps a closed channel's staged senders
                    // deliverable, and `none` answers only the drained
                    // and closed channel
                    let Some(sender) = self.chan_take_live_sender(chan)? else {
                        if self.heaps().chan_is_closed(chan).unwrap_or(false) {
                            return Ok(ChanStep::Answer(none_answer()));
                        }
                        self.heaps().chan_park_receiver(chan, here)?;
                        return Ok(ChanStep::Park(None));
                    };
                    self.drop_chan_lease(chan, sender.fiber);
                    if let Err(trap) =
                        self.heaps()
                            .chan_deposit(chan, &sender.payload, sender.hook.as_ref())
                    {
                        return Err(self.refuse_chan_seam(
                            trap,
                            sender.hook.as_ref(),
                            &sender.payload,
                        ));
                    }
                    let elem = self
                        .heaps()
                        .chan_pop(chan)?
                        .expect("the rendezvous deposit precedes its pop");
                    self.wake_chan_waiter(sender.fiber, NativeResult::Word(Value::I64(0)));
                    return Ok(ChanStep::Answer(self.chan_elem_answer(elem, here)));
                };
                let result = self.chan_elem_answer(elem, here);
                self.chan_refill(chan)?;
                Ok(ChanStep::Answer(result))
            },
            ChannelNative::SendDeadline => {
                let Value::Ref(chan) = control_word(&self.stack, fp, caller, 0)? else {
                    return Err(Trap::UnknownObject { obj: 0 });
                };
                let nanos = control_i64(&self.stack, fp, caller, 1)?;
                let payload = (2..usize::from(nargs))
                    .map(|index| control_word(&self.stack, fp, caller, index))
                    .collect::<Result<Vec<_>, Trap>>()?;
                let here = self.current;
                let (payload, hook) =
                    self.chan_hook_stamp(payload, version, module, fp, caller, nargs)?;
                // the terminal fact refuses the deadline send at once:
                // the staged span never enters the channel, the fact the
                // staging minted fires here, and the parked call answers
                // its own cut class — the close is a terminal wait loss
                // the deadline face cannot name
                if self.heaps().chan_is_closed(chan).unwrap_or(false) {
                    self.queue_refused_fire(hook.as_ref(), &payload);
                    return Ok(ChanStep::Answer(timeout_failure_span()));
                }
                if !self.chan_send_paired(chan, hook.as_ref(), &payload)? {
                    // the deadline bounds only the wait: a full channel
                    // beside a past deadline answers the failure span at once,
                    // no park — and the staged span never enters the
                    // channel, so the fact the staging minted (its claim
                    // spent there) fires here, the loss the wheel's own
                    // door fires
                    if nanos <= 0 {
                        self.queue_refused_fire(hook.as_ref(), &payload);
                        return Ok(ChanStep::Answer(timeout_failure_span()));
                    }
                    if let Err(trap) =
                        self.heaps()
                            .chan_park_sender(chan, here, &payload, hook.as_ref())
                    {
                        return Err(self.refuse_chan_seam(trap, hook.as_ref(), &payload));
                    }
                    if hook.is_some() {
                        self.chan_leases.push((chan, here));
                    }
                    return Ok(ChanStep::Park(Some(WorldWait::chan_deadline(
                        chan,
                        true,
                        Instant::now() + Duration::from_nanos(nanos.cast_unsigned()),
                    ))));
                }
                if let Err(trap) = self.heaps().chan_deposit(chan, &payload, hook.as_ref()) {
                    return Err(self.refuse_chan_seam(trap, hook.as_ref(), &payload));
                }
                self.chan_release(chan)?;
                Ok(ChanStep::Answer(ok_tagged(Value::I64(0))))
            },
            ChannelNative::RecvDeadline => {
                let Value::Ref(chan) = control_word(&self.stack, fp, caller, 0)? else {
                    return Err(Trap::UnknownObject { obj: 0 });
                };
                let nanos = control_i64(&self.stack, fp, caller, 1)?;
                let here = self.current;
                let Some(elem) = self.heaps().chan_pop(chan)? else {
                    // the pairing door precedes the terminal check (the
                    // drain keeps a closed channel's staged senders
                    // deliverable); past it a closed channel answers the
                    // cut at once — no park, the deadline face cannot
                    // name the close, and `chan_closed` is the
                    // discriminator a polling worker reads between cuts
                    let Some(sender) = self.chan_take_live_sender(chan)? else {
                        if nanos <= 0 || self.heaps().chan_is_closed(chan).unwrap_or(false) {
                            return Ok(ChanStep::Answer(timeout_failure_span()));
                        }
                        self.heaps().chan_park_receiver(chan, here)?;
                        return Ok(ChanStep::Park(Some(WorldWait::chan_deadline(
                            chan,
                            false,
                            Instant::now() + Duration::from_nanos(nanos.cast_unsigned()),
                        ))));
                    };
                    self.drop_chan_lease(chan, sender.fiber);
                    if let Err(trap) =
                        self.heaps()
                            .chan_deposit(chan, &sender.payload, sender.hook.as_ref())
                    {
                        return Err(self.refuse_chan_seam(
                            trap,
                            sender.hook.as_ref(),
                            &sender.payload,
                        ));
                    }
                    let elem = self
                        .heaps()
                        .chan_pop(chan)?
                        .expect("the rendezvous deposit precedes its pop");
                    self.wake_chan_waiter(sender.fiber, NativeResult::Word(Value::I64(0)));
                    return Ok(ChanStep::Answer(self.chan_deadline_answer(elem, here)));
                };
                let result = self.chan_deadline_answer(elem, here);
                self.chan_refill(chan)?;
                Ok(ChanStep::Answer(result))
            },
            ChannelNative::Close => {
                let Value::Ref(chan) = control_word(&self.stack, fp, caller, 0)? else {
                    return Err(Trap::UnknownObject { obj: 0 });
                };
                // the terminal fact: the first close sweeps the parked
                // plain receivers — the drain serves each an element
                // while the buffer holds one, `none` after — and every
                // later close is the idempotent no-op the shared
                // handle's copies observe. A close never parks, and no
                // chan member parks after it: recv answers `none` (the
                // pairing door first), send refuses, the deadline twins
                // answer their cut at once — the invisible-park class
                // the scheduler's wake analysis cannot see ends here
                if !self.heaps().chan_set_closed(chan)? {
                    self.chan_close_sweep(chan)?;
                }
                Ok(ChanStep::Answer(NativeResult::Word(Value::I64(0))))
            },
            ChannelNative::ClosedK => {
                let Value::Ref(chan) = control_word(&self.stack, fp, caller, 0)? else {
                    return Err(Trap::UnknownObject { obj: 0 });
                };
                Ok(ChanStep::Answer(NativeResult::Word(Value::Bool(
                    self.heaps().chan_is_closed(chan)?,
                ))))
            },
        }
    }

    /// The first close's receiver sweep: every parked plain receiver
    /// wakes now, the buffered drain serving an element (the ok span
    /// the widened call site overlays) while it holds one and the
    /// predeclared `none` miss after. Stale entries — a nursery cancel
    /// cut them, a release door took them — drop; their entry rode no
    /// count. Staged senders stay parked and pairable: the drain
    /// discipline keeps their spans deliverable to a later recv, and a
    /// sender no receiver ever pairs strands into the honest deadlock.
    fn chan_close_sweep(&mut self, chan: RefId) -> Result<(), Trap> {
        loop {
            let Some(receiver) = self.heaps().chan_take_receiver(chan)? else {
                return Ok(());
            };
            if self
                .pool
                .get(receiver.index())
                .is_none_or(|f| f.state != FiberState::WorldParked)
            {
                continue;
            }
            let result = match self.heaps().chan_pop(chan)? {
                Some(elem) => self.chan_elem_answer(elem, receiver),
                None => none_answer(),
            };
            self.wake_chan_waiter(receiver, result);
        }
    }

    /// The deadline recv's ok answer: the element's word under the ok
    /// discriminant (the fallible union's success member), a wider
    /// element's whole span under the same discriminant (the span
    /// channel's shape, the parked call site's own span staging)
    pub(super) fn chan_deadline_answer(&mut self, elem: ChanPop, fiber: FiberId) -> NativeResult {
        self.chan_elem_answer(elem, fiber)
    }

    /// The channel switch behind a `CALL` site: the step runs, the
    /// answer overlays argument slot 0, and a park ends the drive with
    /// the world-park event (the resume point the instruction after the
    /// call).
    pub(super) fn chan_switch(
        &mut self,
        channel: ChannelNative,
        active: &Active,
        pc: u32,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
    ) -> Result<ChanOutcome, Trap> {
        // the sending function's module: the hook fact resolves its
        // stamped `$deinit` index through it (the deinit is the payload
        // struct's own synthesized function in the sending module's plan)
        let module = self
            .registry
            .module_id(self.registry.pinned(active.version).name())
            .unwrap_or(u32::MAX);
        match self.chan_step(channel, fp, caller, nargs, active.version, module)? {
            ChanStep::Answer(result) => {
                overlay_native(result, &mut self.stack, caller, fp)?;
                Ok(ChanOutcome::Answered)
            },
            ChanStep::Park(wait) => {
                let kind = wait.map_or(ParkKind::Chan, ParkKind::World);
                match self
                    .park_world(active, CodePc(pc), kind)
                    .map_err(|(trap, _)| trap)?
                {
                    event @ DriveOutcome::WorldPark(_) => Ok(ChanOutcome::Parked(event)),
                    _ => unreachable!("a park answers the park event"),
                }
            },
        }
    }

    /// Stages one popped channel element as the native answer to fiber
    /// `fiber`: each `Ref` word's edge count becomes the fiber's claim
    /// (the ledger transfer, no count mutation), the one-word element a
    /// word, a wider element the total of its span — both under the ok
    /// discriminant, the widened `t | none` union's success member the
    /// call site overlays (the plain and the deadline recv sites answer
    /// the same shape).
    pub(super) fn chan_elem_answer(&mut self, elem: ChanPop, fiber: FiberId) -> NativeResult {
        match elem {
            ChanPop::One(word) => {
                if let Value::Ref(payload) = word {
                    self.heaps().adopt_claim(fiber, payload);
                }
                ok_tagged(word)
            },
            ChanPop::Span(words) => {
                for word in &words {
                    if let Value::Ref(payload) = word {
                        self.heaps().adopt_claim(fiber, *payload);
                    }
                }
                ok_spanned(words)
            },
        }
    }

    /// Whether channel `chan`'s receiver queue holds a live parked
    /// receiver, dropping the stale head entries a cancel or release
    /// door left (their queue entry rode no state): the rendezvous
    /// send's pairing door reads it without consuming the live entry —
    /// the release the door's deposit precedes performs the take.
    pub(super) fn chan_live_receiver(&mut self, chan: RefId) -> Result<bool, Trap> {
        loop {
            match self.heaps().chan_peek_receiver(chan)? {
                None => return Ok(false),
                Some(fiber) => {
                    if self
                        .pool
                        .get(fiber.index())
                        .is_some_and(|f| f.state == FiberState::WorldParked)
                    {
                        return Ok(true);
                    }
                    self.heaps().chan_take_receiver(chan)?;
                },
            }
        }
    }

    /// Whether a send finds the buffer's room or a live parked receiver
    /// (the rendezvous's other door): either lookup's refusal the staging's
    /// own door, the minted fact queued count-free before the trap answers.
    fn chan_send_paired(
        &mut self,
        chan: RefId,
        hook: Option<&ChanHook>,
        payload: &[Value],
    ) -> Result<bool, Trap> {
        let room = match self.heaps().chan_room(chan) {
            Ok(room) => room,
            Err(trap) => return Err(self.refuse_chan_seam(trap, hook, payload)),
        };
        if room {
            return Ok(true);
        }
        match self.chan_live_receiver(chan) {
            Ok(live) => Ok(live),
            Err(trap) => Err(self.refuse_chan_seam(trap, hook, payload)),
        }
    }

    /// Pops the head live staged sender off channel `chan`, dropping
    /// the stale entries a cancel or release door left (the payload's
    /// counts were the parked frame's own, released by whoever cut it):
    /// the rendezvous receive's pairing door.
    pub(super) fn chan_take_live_sender(
        &mut self,
        chan: RefId,
    ) -> Result<Option<ChanSender>, Trap> {
        loop {
            match self.heaps().chan_take_sender(chan)? {
                None => return Ok(None),
                Some(sender) => {
                    if self
                        .pool
                        .get(sender.fiber.index())
                        .is_some_and(|f| f.state == FiberState::WorldParked)
                    {
                        self.drop_chan_lease(chan, sender.fiber);
                        return Ok(Some(sender));
                    }
                    // a stale entry whose sender is gone: its loss door
                    // already took the fact — but a hand-assembled tangle
                    // can leave one queued, so the fact queues here rather
                    // than dropping with the entry
                    self.queue_sender_fire(sender);
                },
            }
        }
    }

    /// Hands one buffered payload element to the head live receiver
    /// after a deposit: each `Ref` word's buffer edge count becomes the
    /// receiver's claim (the ledger transfer, no count mutation), the
    /// delivery staged — the one-word element as a word, a wider one as
    /// the tag-less total of its span — and the receiver queued ready.
    /// Stale waiters — a nursery cancel cut them, a release door took
    /// them — drop; their entry rode no count.
    pub(super) fn chan_release(&mut self, chan: RefId) -> Result<(), Trap> {
        loop {
            let Some(receiver) = self.heaps().chan_take_receiver(chan)? else {
                return Ok(());
            };
            if self
                .pool
                .get(receiver.index())
                .is_none_or(|f| f.state != FiberState::WorldParked)
            {
                continue;
            }
            let elem = self.heaps().chan_pop(chan)?;
            let Some(elem) = elem else {
                // a woken receiver parks only over an empty buffer and
                // the deposit preceded, so this names hand-assembled
                // waiter tangle; the receiver goes back empty-handed
                self.heaps().chan_park_receiver(chan, receiver)?;
                return Ok(());
            };
            let result = self.chan_elem_answer(elem, receiver);
            self.wake_chan_waiter(receiver, result);
            return Ok(());
        }
    }

    /// Moves one parked sender's staged payload span into the slot a
    /// receive freed: the deposit takes the buffer's edge count per
    /// `Ref` word on the payload's own heap (the count funnel), the sender
    /// woken with the unit word. Stale senders drop — the payload's
    /// counts were the parked frame's own, released by whoever cut it —
    /// and the entry's fact queues here: a hand-assembled tangle can leave
    /// one queued, and the pairing door's skip answers the same way.
    pub(super) fn chan_refill(&mut self, chan: RefId) -> Result<(), Trap> {
        loop {
            let Some(sender) = self.heaps().chan_take_sender(chan)? else {
                return Ok(());
            };
            if self
                .pool
                .get(sender.fiber.index())
                .is_none_or(|f| f.state != FiberState::WorldParked)
            {
                self.queue_sender_fire(sender);
                continue;
            }
            self.drop_chan_lease(chan, sender.fiber);
            if let Err(trap) =
                self.heaps()
                    .chan_deposit(chan, &sender.payload, sender.hook.as_ref())
            {
                return Err(self.refuse_chan_seam(trap, sender.hook.as_ref(), &sender.payload));
            }
            self.wake_chan_waiter(sender.fiber, NativeResult::Word(Value::I64(0)));
            return Ok(());
        }
    }

    /// Whether `fiber` stands parked on a channel deadline wait — the
    /// win doors' answer shaping reads the row before the wake's own
    /// deregistration drops it.
    pub(super) fn chan_deadline_parked(&self, fiber: FiberId) -> bool {
        self.sched.waits.iter().any(|(_, entry)| {
            entry.fiber == fiber && matches!(entry.wait, WorldWait::ChanDeadline { .. })
        })
    }

    /// Wakes one channel-parked fiber with `result`: the delivery and
    /// run-queue push the net wake performs, minus the wait table (a
    /// channel waiter registers in the channel's own data, never the
    /// scheduler's — nothing to deregister, no deadline to cancel). A
    /// deadline waiter is the one exception: its row (and its wheel
    /// entry, stale on pop) drops here, the win door's own
    /// deregistration, so the fired wheel never meets a delivered fiber
    /// — and its win answer rides the two-word ok span its parked call
    /// site overlays (the plain waiter's one-word answer would leave the
    /// span's payload word stale at the site).
    /// The send's trailing stamp read: a deinit-carrying payload stages
    /// its module-scoped `$deinit` index word (the function-table index
    /// beside the declaring module's dep encoding) then the reserved
    /// stamp tag after the payload span, so the last staged word decides
    /// the staging's shape — the mint point of the channel hook fact
    /// (code identity beside the buffer's edge counts; no count, no
    /// ledger row), decoded to the declaring module's own identity. A guarded payload stages its
    /// guard band ahead of the index: one packed member word per union nesting level (the member
    /// tag with the payload word holding it, outermost first), then the
    /// window word packing the hook's argument window (offset plus width)
    /// beside the band's member count — the fire doors test every level's
    /// tag word and stage the hook's arguments from the innermost member's
    /// window. The stamp words strip off the payload span the doors read.
    fn chan_hook_stamp(
        &mut self,
        mut payload: Vec<Value>,
        version: VersionIdx,
        module: u32,
        fp: usize,
        caller: &FrameLayout,
        nargs: u8,
    ) -> Result<(Vec<Value>, Option<ChanHook>), Trap> {
        let stamp = control_word(&self.stack, fp, caller, usize::from(nargs) - 1)?;
        let hook = match stamp {
            Value::Tag(tag) if tag == HOOK_STAMP => {
                let idx = control_i64(&self.stack, fp, caller, usize::from(nargs) - 2)?;
                payload.pop();
                let (func, dep) = unpack_stamp_index(idx);
                let (module, version) = hook_identity(&self.registry, version, module, dep)?;
                payload.pop();
                Some(ChanHook {
                    version,
                    module,
                    func,
                    width: u8::try_from(payload.len()).map_err(|_| Trap::MalformedHookStamp)?,
                    guard: None,
                })
            },
            Value::Tag(tag) if tag == HOOK_STAMP_GUARDED => {
                let window_at = usize::from(nargs)
                    .checked_sub(3)
                    .ok_or(Trap::MalformedHookStamp)?;
                let window = control_i64(&self.stack, fp, caller, window_at)?;
                let count = HookGuard::members_in(window).ok_or(Trap::MalformedHookStamp)?;
                let band_at = window_at
                    .checked_sub(count)
                    .ok_or(Trap::MalformedHookStamp)?;
                let idx = control_i64(&self.stack, fp, caller, window_at + 1)?;
                // the band stages outermost first, directly after the payload
                let mut members = Vec::with_capacity(count);
                for level in band_at..window_at {
                    members.push(control_i64(&self.stack, fp, caller, level)?);
                }
                for _ in 0..count + 3 {
                    payload.pop();
                }
                let (func, dep) = unpack_stamp_index(idx);
                let (module, version) = hook_identity(&self.registry, version, module, dep)?;
                Some(ChanHook {
                    version,
                    module,
                    func,
                    width: u8::try_from(payload.len()).map_err(|_| Trap::MalformedHookStamp)?,
                    guard: Some(
                        HookGuard::decode(&members, window).ok_or(Trap::MalformedHookStamp)?,
                    ),
                })
            },
            _ => None,
        };
        Ok((payload, hook))
    }

    /// Drops the fact lease one fiber's entry held on `chan`: a delivery
    /// took the entry, and the fact dies with it — the receiver's own
    /// registration owns the hook from here.
    pub(super) fn drop_chan_lease(&mut self, chan: RefId, fiber: FiberId) {
        self.chan_leases
            .retain(|&(lease, owner)| !(lease == chan && owner == fiber));
    }

    /// Queues one entry's fact as a fire with no held counts (the
    /// staged span rode none): the stale-entry skip's and the deadline
    /// wake's loss shape.
    pub(crate) fn queue_sender_fire(&mut self, sender: ChanSender) {
        if let Some(hook) = sender.hook {
            self.queue_span_fire(hook, sender.payload);
        }
    }

    /// Queues one staged span's fact as a fire whose counts stay where
    /// they staged: the stale-entry skip's loss shape and the refusal
    /// door's, neither of which the channel ever takes the span over for.
    pub(super) fn queue_span_fire(&mut self, hook: ChanHook, payload: Vec<Value>) {
        self.objects.note_fire();
        self.chan_fires
            .push(ChanFire::count_free(hook, payload, false));
    }

    /// Queues a minted fact whose hooked store refused the staged span: the
    /// staging spent the claim, so the frame's own drop site fires nothing
    /// and the refusal's teardown owns the fire. The staged words stay the
    /// caller frame's own, so the fire holds no count (the drain releases
    /// them).
    pub(super) fn queue_refused_fire(&mut self, hook: Option<&ChanHook>, words: &[Value]) {
        if let Some(hook) = hook {
            self.queue_span_fire(hook.clone(), words.to_vec());
        }
    }

    /// Answers one channel seam's refusal after the staging minted its fact:
    /// a deposit, park or lookup refusal drops the staged span before the
    /// channel takes it over, so the fact queues count-free here and the
    /// trap's teardown fires it. `trap` is the seam's own refusal.
    fn refuse_chan_seam(&mut self, trap: Trap, hook: Option<&ChanHook>, payload: &[Value]) -> Trap {
        self.queue_refused_fire(hook, payload);
        trap
    }

    /// The cut door's sweep: every entry the dying fiber parked on some
    /// channel, taken with its fact. The sweep runs before the frame
    /// hooks (the queued span is the innermost value's death) and before
    /// the drain releases the frame's counts, so the hook's objects
    /// still live.
    pub(crate) fn sweep_chan_leases(&mut self, fiber: FiberId) -> Vec<ChanFire> {
        let mut fires = Vec::new();
        let leases = std::mem::take(&mut self.chan_leases);
        for (chan, owner) in leases {
            if owner != fiber {
                self.chan_leases.push((chan, owner));
                continue;
            }
            let Ok(taken) = self.heaps().chan_take_sender_of(chan, fiber) else {
                continue; // a dead channel: the lease row drops with it
            };
            for sender in taken {
                if let Some(hook) = sender.hook {
                    fires.push(ChanFire::count_free(hook, sender.payload, false));
                }
            }
        }
        fires
    }

    /// Whether any channel fire waits: the dispatch boundaries' one
    /// check — the VM's loss-door queue plus the current store's
    /// cascade-observed deaths.
    pub(crate) fn chan_fires_pending(&self) -> bool {
        !self.chan_fires.is_empty() || self.objects.fires_pending()
    }

    /// The dying fiber's store-cascade fires, taken for a door.
    pub(crate) fn take_store_fires(&mut self, fiber: FiberId) -> Vec<ChanFire> {
        if fiber == self.current && self.ctx_live {
            self.objects.take_fires()
        } else {
            self.pool[fiber.index()].objects.take_fires()
        }
    }

    /// Fires every waiting channel hook: each hook drives under the fire
    /// flag — a hook must return to its fire door (parking, dying,
    /// trapping, or a raised cancel flag refuses with
    /// `Trap::ReentrancyRefused`, its effects standing, the fire
    /// consumed) — then releases the fire's held edge counts through the
    /// funnels, the fire-before-release door order. A guarded fact whose
    /// payload carries another arm (the error member), a stale queue fire,
    /// a corrupted fact, and a collector-staged span naming a freed member
    /// each fire nothing, their held counts releasing alone. The refusal
    /// ends the pass but strands no count: every fire the door took
    /// releases what it held.
    pub(crate) fn drain_chan_fires(&mut self) -> Result<(), Trap> {
        let mut fires = std::mem::take(&mut self.chan_fires);
        fires.extend(self.objects.take_fires());
        self.objects.clear_fire_stamp();
        let mut refusal = None;
        for fire in fires {
            // a gated fact (a stale queue entry, a corrupted width, a
            // collector-staged span naming a freed member) and a guarded fact
            // whose payload carries another arm drive no hook; either way the
            // held edge counts the fact kept alive release below
            let args = if refusal.is_none() && !self.fire_gated_out(&fire) {
                fire.hook.member_args(&fire.words)
            } else {
                None
            };
            if let Some(args) = args {
                self.teardown_drive = true;
                let driven = self.call_hook_hosted(
                    fire.hook.version,
                    FuncRef::new(fire.hook.module, fire.hook.func),
                    args,
                );
                self.teardown_drive = false;
                // a refusing hook ends the pass (its effects stand), and every
                // fire it ends still releases its held edge counts rather than
                // stranding them
                if let Err(trap) = driven {
                    refusal = Some(trap);
                }
            }
            for word in &fire.held {
                if let Value::Ref(id) = word {
                    self.heaps().dec_edge(*id)?;
                }
            }
        }
        refusal.map_or(Ok(()), Err)
    }

    pub(super) fn wake_chan_waiter(&mut self, fiber: FiberId, result: NativeResult) {
        if self
            .pool
            .get(fiber.index())
            .is_some_and(|f| f.state == FiberState::WorldParked)
        {
            // the ok wrap keys on the deadline row alone: the widened
            // plain sites answer the same tagged span, and the close
            // wake's `none` miss passes through un-wrapped (it is the
            // union's own member, never the success payload)
            let result = if self.chan_deadline_parked(fiber) {
                match result {
                    NativeResult::Word(word) => ok_tagged(word),
                    // a wider element's span rides the ok discriminant
                    // the deadline call site overlays
                    NativeResult::Total { words } => ok_spanned(words),
                    other => other,
                }
            } else {
                result
            };
            self.cancel_wait(fiber);
            self.pool[fiber.index()].state = FiberState::Suspended;
            self.sched.deliveries.insert(fiber, Wake::Answer(result));
            self.sched.push_ready(fiber);
        }
    }
}

#[cfg(test)]
mod fire_tests;
