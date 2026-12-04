---
id: vm-quanta-door-macro
description: The quanta cadence door sequence exists twice in execute.rs (the jump! macro and tail_transfer_observation!); one macro serves both
status: done
priority: 2
type: task
tags: [M3, refactor]
assignee: lane-vmstruct
created_at: 2026-12-03T20:23:06.453830462Z
updated_at: 2026-12-03T21:21:38Z
done_at: 2026-12-03T21:21:38Z
---
Verified 2026-12-04 (lane core-review): crates/ds-vm/src/vm/execute.rs:152-175 vs :241-262 duplicate the poll_race_deadline / observe_shutdown_door / cargo_door_fired -> park + cancel_requested -> teardown-refuse sequence; the cargo door already had to land twice. Extract the shared door sequence into one macro both observation points invoke; the next door lands once.
## Landed (2026-12-04, lane vmstruct)

One `quanta_doors!($quanta_gate, $cancel_gate)` macro in execute.rs now sits behind both observation points: `jump!` invokes `quanta_doors!(t <= pc.0, t <= pc.0 && self.cancel_requested())` (the expansion is token-identical to the old inline bodies), and `tail_transfer_observation!` invokes `quanta_doors!(true, self.cancel_requested())` (the tail transfer is always an observation, so the gates fold away). The countdown tick, the three doors (deadline poll, shutdown door, batch pump stop door), and the cancel adjudication now exist once; the next door lands in the macro, never at the call points. Gates: nextest -p ds-vm 687 passed, clippy -p ds-vm --all-targets -D warnings clean, cargo fmt + tombi fmt no-op.
