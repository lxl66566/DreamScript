//! The dispatch's quanta cadence doors: the deadline poll, the shutdown
//! door, the batch pump's stop door, and the cancel adjudication the
//! taken back edge and the tail transfer serve at the shared countdown.

use super::*;

impl Vm {
    /// Whether the running fiber observes a cancel discipline:
    /// its own nursery's raised flag at a taken backward branch, or the
    /// host's shutdown standing — the
    /// cut is the same sentinel death either way. Only nurseries with
    /// live children are ever cancelled, so a stale id cannot fire
    /// here. A timeout racer's own nursery is its race's: the wheel's
    /// deadline door and the back-edge deadline poll raise the same
    /// flag, so the racer observes its deadline exactly a user cancel's
    /// flag. The nursery half is the cached byte
    /// ([`Vm::refresh_cancel_armed`]); the shutdown half stays a live
    /// read beside it.
    #[inline]
    pub(super) fn cancel_requested(&self) -> bool {
        self.shutdown || self.cancel_armed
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

    /// The back-edge deadline poll: the running fiber's own race
    /// compares its deadline against the clock. Past it, the expiry is
    /// recorded — the wheel's deadline door's own marks — and the
    /// nursery's cancel flag rises, so the cut at this same edge answers
    /// the failure span through the racer's ordinary cancel death. No
    /// scheduler state moves here: a parked owner's delivery stays the
    /// racer-death resolution's, and the pool slots hold every other
    /// fiber's true store while this drive runs, so the flag write
    /// never meets a checked-out context.
    pub(super) fn poll_race_deadline(&mut self) {
        let Some(n) = self.pool[self.current.index()].nursery else {
            return;
        };
        let slot = n.index();
        let nursery = &self.nurseries[slot];
        if nursery.state != NurseryState::Open
            || nursery.cancelled
            || nursery
                .race
                .as_ref()
                .is_none_or(|race| race.deadline > Instant::now())
        {
            return;
        }
        let nursery = &mut self.nurseries[slot];
        nursery.cancelled = true;
        if let Some(race) = nursery.race.as_mut() {
            race.expired = true;
        }
        // the same back edge bounds this flag and checks it, so the cached
        // byte must carry the raise before the check runs
        self.refresh_cancel_armed();
    }
}
