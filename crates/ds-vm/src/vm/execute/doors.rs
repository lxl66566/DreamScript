//! The dispatch's quanta cadence doors: the deadline poll, the shutdown
//! door, the host's interrupt door, the batch pump's stop door, and the
//! cancel adjudication the taken back edge and the tail transfer serve at
//! the shared countdown.

use ds_jit::word1::TrapKind;

use super::*;

impl Vm {
    /// The compiled page's observation: the stop door a back edge serves
    /// at its threshold calls this through the context's shim table, and
    /// the full interpreted cadence answers here — the fuel and heap
    /// charge for the window the page elided, the deadline poll, the
    /// shutdown door, the interrupt door, the batch pump's stop door,
    /// and the cancel check — so every stop discipline a page-resident
    /// loop must answer lives in the code the interpreted edge already
    /// runs, never re-implemented page-side. The answer is the stop
    /// record kind code the calling stencil writes, `None` meaning the
    /// run continues; the page resets its own counter before the call.
    ///
    /// The charge mirrors the dispatch's per-instruction one, windowed:
    /// the door fires once per [`ds_abi::word1::STOP_DOOR_QUANTA`] taken
    /// back edges, so the window pays for the edges it elided — a page
    /// loop burns its budget and meets the heap cap at the same rate an
    /// interpreted loop would, its answer arriving within one window past
    /// the boundary the interpreted charge would have stopped at.
    ///
    /// # Why the answer is a code and not a drive outcome
    ///
    /// The cancel cut and the batch park switch frames and end rides at
    /// the dispatch loop's arms, which this call is not inside: the page
    /// unwinds itself through its trap exit, the seam reads the record's
    /// kind, and the calling arm performs the switch — the adjudication
    /// sees the value-stack picture the interpreted edge would have, the
    /// page chain having pushed nothing. The calling stencil carries the
    /// door's own position in the argument pair (the version from the
    /// context): the sampling cadence the window advances records the
    /// back edge the window closed on, the row the interpreted tick
    /// would have written for the same edge.
    pub(in crate::vm) fn word1_stop_door<const OSR: bool>(
        &mut self,
        version: u32,
        func: u32,
        at: u32,
    ) -> Option<u64> {
        // the sampling tick: the window's edge volume advances the
        // dispatch's own cadence — the charge the fuel arm below makes
        // for the same elision — and every full period the window
        // carries records at the door's position, before the door
        // family runs (the interpreted tick's own rank)
        self.word1_sample_window(version, func, at);
        if self.fuel_armed {
            // the window's charge: the elided edges were one decoded
            // instruction each in the interpreted instantiation, and the
            // cap check rides the same charge point there
            if self.fuel < ds_abi::word1::STOP_DOOR_QUANTA {
                return Some(TrapKind::StopOutOfFuel as u64);
            }
            self.fuel -= ds_abi::word1::STOP_DOOR_QUANTA;
            if self.heap_cap != 0 {
                let words = self
                    .objects
                    .materialized_words()
                    .saturating_sub(self.heap_base);
                if words > self.heap_cap {
                    return Some(TrapKind::StopOutOfHeap as u64);
                }
            }
        }
        // the tick family, run whole: the page's threshold replaces the
        // dispatch's own quanta countdown, which resumes where it paused
        // when the drive returns to interpreted code
        self.poll_race_deadline();
        self.observe_shutdown_door();
        if self.interrupt_door_fired() {
            return Some(TrapKind::StopInterrupt as u64);
        }
        if self.cargo_door_fired() {
            return Some(TrapKind::StopCargoPark as u64);
        }
        // the fairness turn ceiling's OSR exit, the interpreted arm's own
        // rank (after the cargo arm, before the cancel cut) and its own
        // guards, plus the eligibility gate's two halves: the armed shim
        // instantiation (the entry seams stamp it alone) and the marked
        // entered function (the door's fn naming it — a callee page's
        // edges fail the test; a hop child's invocation cannot exist,
        // the body's facts bit having proved no such site). The ride
        // ends at the door's own back edge, the spill run having moved
        // the edge transfer into the anchors: the interpreted cadence
        // takes the frozen frame from here, the level-based wait
        // consumed by no restart.
        if OSR
            && self.fair_yield_due()
            && !self.cancel_requested()
            && self.reentry_depth == 0
            && self.osr_entered == Some(func)
        {
            return Some(TrapKind::StopFairOsr as u64);
        }
        if self.cancel_requested() {
            // the teardown drive's observation refuses, never cuts: the
            // same edge the interpreted back edge refuses at
            if self.teardown_drive {
                return Some(TrapKind::StopTeardownRefused as u64);
            }
            return Some(TrapKind::StopCancelCut as u64);
        }
        // the dev host's suspension request, the interpreted back edge's
        // own block beside the cadence doors, ranking under the cut (this
        // check sits after the cancel arm, the interpreted order): the
        // requested fiber parks at the same observation a cancel uses,
        // the request consumed — one request, one park, else the resumed
        // restart re-parks immediately. Never under a teardown drive (the
        // walk must finish) and never with a hosted reentry live anywhere
        // below (a Rust-side native loop cannot suspend; the whole-VM
        // depth read is the honest form of the dispatch's per-drive
        // sentinel test), the request waiting past both.
        if self.suspend_request == Some(self.current)
            && !self.teardown_drive
            && self.reentry_depth == 0
        {
            self.suspend_request = None;
            return Some(TrapKind::StopSuspendPark as u64);
        }
        None
    }

    /// The page door's sampling record: the window's edge volume
    /// advances the shared cadence the interpreted back edge advances
    /// per edge, and every full period the window carries records the
    /// door's own position into the histogram. The weights agree across
    /// tiers — one tick per taken edge either way (the page's windows
    /// pay the same volume the fuel arm charges), page rows quantized to
    /// whole windows, the tail below one window unrecorded (the
    /// interpreted run's own exit-residue class) — so a loop whose taken
    /// back edges are a whole window multiple accrues the identical
    /// histogram both tiers, and a mixed run weights interpreted and
    /// page edges at one rate.
    fn word1_sample_window(&mut self, version: u32, func: u32, at: u32) {
        if self.sample_every == 0 {
            return;
        }
        let window =
            u32::try_from(ds_abi::word1::STOP_DOOR_QUANTA).expect("the door window fits u32");
        self.sample_tick = self.sample_tick.saturating_add(window);
        while self.sample_tick >= self.sample_every {
            self.sample_tick -= self.sample_every;
            *self.samples.entry((version, func, at)).or_insert(0) += 1;
        }
    }

    /// The compiled page's fires door: the boundary drain a covered call
    /// site serves through the context's shim. The stamp gates it (a
    /// stale nonzero word costs one no-op call), the drain runs the
    /// interpreted boundary's own body — every queued hook fires under
    /// its hosted drive before the call the door precedes enters — and a
    /// refusal stashes whole on the VM behind the [`TrapKind::FiresTrap`]
    /// kind, the seam reading the stash into the record the calling
    /// stencil wrote (the record's one payload word cannot spell it).
    /// The dispatch's boundary discipline carries whole: the drain
    /// skips under the teardown drive flag (a hook's own deaths drain
    /// at the drive's caller's next boundary, never mid-walk), the
    /// stamp staying armed for that boundary.
    pub(in crate::vm) fn word1_fires_door(&mut self) -> u64 {
        if self.teardown_drive {
            return 0;
        }
        if !self.chan_fires_pending() {
            self.objects.clear_fire_stamp();
            return 0;
        }
        self.objects.clear_fire_stamp();
        match self.drain_chan_fires() {
            Ok(()) => 0,
            Err(trap) => {
                self.page_fires_trap = Some(trap);
                TrapKind::FiresTrap as u64
            },
        }
    }

    /// Whether the running fiber observes a cancel discipline:
    /// its own nursery's raised flag at a taken backward branch, or the
    /// host's shutdown standing — the
    /// cut is the same sentinel death either way. Only nurseries with
    /// live children are ever cancelled, so a stale id cannot fire
    /// here. A timeout racer's own nursery is its race's: the wheel's
    /// deadline door and the back-edge deadline poll raise the same
    /// flag, so the racer observes its deadline exactly a user cancel's
    /// flag. A descendant the racer spawned reads the same raise through
    /// the poll's owner-chain marks on its own nursery. The nursery half
    /// is the cached byte ([`Vm::refresh_cancel_armed`]); the shutdown
    /// half stays a live read beside it.
    #[inline]
    pub(super) fn cancel_requested(&self) -> bool {
        self.shutdown || self.cancel_armed
    }

    /// The fairness turn ceiling's door: whether the running fiber's turn
    /// ends here so the drive owner's bounded pass can fire what expired.
    /// Armed only under the contained drives (the sweep's and the
    /// executor's owned-child steps — the drives whose loop re-queues a
    /// preempted fiber and gives the scheduler its pass between turns),
    /// never under a host drive (its contract runs the fiber to its own
    /// park or death), a teardown walk (which must finish), or the
    /// multithread executor's sweeps (its pump owns that cadence). The
    /// gate is a standing wait or timer: a pure fork-join program (no
    /// parks) never satisfies it, so the spawn-order drive is untouched,
    /// and a mixed program's reordering sits in the documented regime
    /// where a sibling's park makes sibling-observable order unspecified.
    #[inline]
    pub(super) fn fair_yield_due(&self) -> bool {
        self.fair_drive
            && !self.teardown_drive
            && !self.multithread_executor
            && self.sched.can_wake()
    }

    /// The drive's tier-1 observation of the host's shutdown door, run
    /// at the dispatch loop's existing quanta cadence (beside the
    /// deadline poll, at the taken back edge and the CALLT transfer): a
    /// pure compute loop reaches no parked wait and no blocking twin's
    /// poll cycle, so this is the one point its drive can see the event
    /// through. With no door armed it is two tested booleans; with the
    /// flag door armed it is one relaxed load per quanta; with the
    /// reactor door armed it is the drain's zero-timeout poll every
    /// [`DOOR_DRAIN_QUANTA`] quanta — a standing wake answers, nothing
    /// waits. A raised door flows through [`Vm::shutdown_raised`], so
    /// the cut is the standing discipline: the same edge's cancel cut
    /// with the sentinel, the deinit hooks firing, and the host's own
    /// exit code. Readiness reported under other tokens stays standing —
    /// level-triggered, the next parked pump's poll re-reports it — so a
    /// mid-drive drain never consumes a parked fiber's wake.
    pub(super) fn observe_shutdown_door(&mut self) {
        if !self.shutdown_door_stands() {
            return;
        }
        if self.shutdown_flag_raised() {
            return;
        }
        if self.shutdown_interest {
            self.drain_tick = self.drain_tick.wrapping_sub(1);
            if self.drain_tick == 0 {
                self.drain_tick = DOOR_DRAIN_QUANTA;
                self.shutdown_wake_standing();
            }
        }
    }

    /// Whether a host shutdown door still stands to be read: a reactor
    /// interest or a stop flag, neither raised yet.
    #[inline]
    pub(crate) fn shutdown_door_stands(&self) -> bool {
        !self.shutdown && (self.shutdown_interest || self.shutdown_flag.is_some())
    }

    /// The stop-flag door: one relaxed load, the drive raised when it
    /// stands.
    fn shutdown_flag_raised(&mut self) -> bool {
        let raised = self
            .shutdown_flag
            .as_ref()
            .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed));
        if raised {
            self.shutdown_raised();
        }
        raised
    }

    /// The reactor door's one zero-timeout drain of its reserved
    /// interest, the drive raised on a standing wake.
    fn shutdown_wake_standing(&mut self) {
        let Some(mut installed) = self.reactor.take() else {
            return;
        };
        let woken = crate::reactor::poll_shutdown_wake(installed.driver());
        self.reactor = Some(installed);
        if woken {
            self.shutdown_raised();
        }
    }

    /// The parked wait loop's shutdown read: a timer-only wait holds no
    /// reactor interest at all, so the loop is the only reader of the
    /// host's door between the wait's arming and its deadline — it
    /// reads both doors whole each round instead of the dispatch
    /// cadence's ticked drain.
    pub(crate) fn poll_shutdown_door(&mut self) {
        if !self.shutdown_door_stands() {
            return;
        }
        if self.shutdown_flag_raised() {
            return;
        }
        self.shutdown_wake_standing();
    }

    /// Whether the batch pump raised the running cargo's stop door: one
    /// None-tested option read at the quanta cadence, zero cost on the
    /// host VM and the fork-pool drives where no door is armed.
    #[inline]
    pub(super) fn cargo_door_fired(&self) -> bool {
        self.cargo_door
            .as_ref()
            .is_some_and(|(flags, at)| flags.fired(*at))
    }

    /// The host's interrupt door: one relaxed load at the quanta cadence,
    /// consuming the host's raise — [`Trap::Interrupt`] ends the drive
    /// when it stands. The observation point is the same edge the cancel
    /// and deadline cuts ride (a taken backward branch, a CALLT/CALLTG
    /// tail transfer), so the interrupt's granularity is one quanta
    /// ([`FUEL_QUANTA`] edges) of the running fiber's own code — never a
    /// mid-instruction cut, and never a park: a fiber parked on a world
    /// op is the host's own to cut at its read.
    ///
    /// The flag is a pulse, so the read swaps it down: one raise abandons
    /// one drive, and the next drive of the same VM runs as ever. Nothing
    /// latches, so a host that raises it between drives burns nothing.
    /// The raise is the host's to route, and the host keeps it: the engine
    /// stores no observation for it. Two doors outrank it — the shutdown
    /// cut stands over every drive, and a teardown walk must finish
    /// (its hook's drive never cuts the fiber whose death drives it).
    /// With no flag armed it is one None test per quanta, the batch stop
    /// door's cost.
    #[inline]
    pub(super) fn interrupt_door_fired(&mut self) -> bool {
        let Some(flag) = self.interrupt_flag.as_ref() else {
            return false;
        };
        if self.shutdown || self.teardown_drive {
            return false;
        }
        flag.swap(false, std::sync::atomic::Ordering::Relaxed)
    }

    /// The back-edge deadline poll: the nearest race over the running
    /// fiber's owner chain compares its deadline against the clock —
    /// the fiber's own race first, then every race above it, because a
    /// racer's block nursery carries no race of its own and the chain
    /// is what lets the wheel's marks reach the block's children. Past
    /// it, the expiry is recorded — the wheel's deadline door's own
    /// marks: the race nursery's cancel flag and `race.expired`, the
    /// flag on every open nursery the walk stands under, and the flag
    /// on every open nursery the racer owns — so the running
    /// descendant's own cached byte reads the raise at this same edge
    /// and the cut at this edge answers the failure span through the
    /// race's ordinary resolution. No scheduler state moves here: a
    /// parked owner's delivery stays the racer-death resolution's, and
    /// the pool slots hold every other fiber's true store while this
    /// drive runs, so the flag write never meets a checked-out context.
    pub(super) fn poll_race_deadline(&mut self) {
        let Some(race) = self.expired_race_over_owner_chain() else {
            return;
        };
        let slot = race.index();
        self.nurseries[slot].cancelled = true;
        if let Some(expired) = self.nurseries[slot].race.as_mut() {
            expired.expired = true;
        }
        // the walk's nurseries below the race take the flag too: the
        // running fiber's own nursery is one of them, and the cached
        // byte reads that link alone
        let mut chain = self.pool[self.current.index()].nursery;
        while let Some(id) = chain {
            if id == race {
                break;
            }
            let nursery = &mut self.nurseries[id.index()];
            let owner = nursery.owner;
            if nursery.state == NurseryState::Open {
                nursery.cancelled = true;
            }
            chain = owner
                .and_then(|owner| self.pool.get(owner.index()).and_then(|fiber| fiber.nursery));
        }
        // the wheel's own cut marks every open nursery the racer owns,
        // a side block of the racer's whose own children run elsewhere
        let racer = self.nurseries[slot]
            .children
            .first()
            .copied()
            .filter(|&racer| self.pool[racer.index()].nursery == Some(race));
        if let Some(racer) = racer {
            for nursery in &mut self.nurseries {
                if nursery.state == NurseryState::Open && nursery.owner == Some(racer) {
                    nursery.cancelled = true;
                }
            }
        }
        // the same back edge bounds this flag and checks it, so the cached
        // byte must carry the raise before the check runs
        self.refresh_cancel_armed();
    }

    /// The owner-chain walk: the running fiber's nursery, then each
    /// opener fiber's own nursery, up to the root. Answers the first
    /// open race on the chain whose deadline has passed, `None` when
    /// none stands — one or two hops of Option reads for ordinary
    /// fibers, the clock read only where a race stands. An unexpired
    /// race stands in a deeper racer's place: the walk continues past
    /// it, so an outer deadline still cuts a block's child the inner
    /// race has not reached. Every hop moves to a strictly older fiber
    /// or nursery, so the walk terminates. A cancelled hop does not stop
    /// the walk either: its own flag still applies — its members' cached
    /// bytes read it — and the walk proceeds past it, the deadline above
    /// still cutting the blocks standing below, a first failure in one
    /// block never masking an outer race's expiry from a deeper spinner.
    fn expired_race_over_owner_chain(&self) -> Option<NurseryId> {
        let mut nursery = self.pool[self.current.index()].nursery?;
        loop {
            let slot = &self.nurseries[nursery.index()];
            if slot.state != NurseryState::Open {
                return None;
            }
            if slot
                .race
                .as_ref()
                .is_some_and(|race| race.deadline <= Instant::now())
            {
                return Some(nursery);
            }
            let owner = slot.owner?;
            nursery = self.pool[owner.index()].nursery?;
        }
    }
}
