//! The dispatch's ride-end park: the preempt park the quanta cadence
//! doors and the dispatch's host-owned seams share, the breakpoint
//! park's shape.

use super::*;

impl Vm {
    /// Parks the running fiber at `pc` Preempted with the instruction
    /// itself as the resume point: the ride-end park shared by the two
    /// worker doors. The host-shadow bounce reaches it when the
    /// dispatcher meets a host-owned seam on a worker (a channel,
    /// timer, control, cell, or platform native, a bound callee, or a
    /// resolution only the host's tables can answer) before any staging
    /// or commit; the batch pump's raised stop door reaches it at the
    /// quanta cadence. Either way the cargo comes home and the host
    /// re-executes the instruction against its own state — the
    /// breakpoint park's shape, whose resume re-takes the parked pc.
    pub(super) fn park_preempted(&mut self, active: &Active, pc: CodePc) -> DriveOutcome {
        let fiber = &mut self.pool[self.current.index()];
        fiber.resume = Some(ResumePoint {
            version: active.version,
            func: active.func,
            pc,
            park: pc,
        });
        fiber.state = FiberState::Preempted;
        DriveOutcome::Yielded(Value::Tag(PLATFORM_NONE))
    }
}
