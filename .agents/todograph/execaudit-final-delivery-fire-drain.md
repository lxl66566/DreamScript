---
id: execaudit-final-delivery-fire-drain
description: "A fiber dying at the executor's final delivery with a live resumer skips the exit-drop fire drain: hook facts fire late at slot reuse or never"
status: done
priority: 1
type: task
tags: [vm, executor, audit-r1]
assignee: lane-r1-execfix
created_at: 2026-12-04T23:15:28.072524191Z
updated_at: 2026-12-05T05:27:05.26796461Z
done_at: 2026-12-05T05:27:05.26796461Z
---
## Found (2026-12-05, lane w36 r1-execaudit, machine)

A fiber dying at the executor's final delivery while holding a live resumer skips the exit-drop fire drain the other completion doors run. In `enter_woken` the sentinel resume point (an entry frame's pending tail world park, planted at `crates/ds-vm/src/vm.rs:1477`) routes through `final_delivery` (`crates/ds-vm/src/vm/wait.rs:1110-1121`): `complete_current_span` answers `Some(step)` when `pool[fiber].resumer` is `Some` — set only by the `fiber_resume` control switch (`crates/ds-vm/src/vm/fiber.rs:958`) — and the drive moves onto the resumer with no drain of the died fiber's queued fires. The drain the pin table exercises lives in `executor_continue`'s `Woken::Completed` arm (`crates/ds-vm/src/vm/wait.rs:1180-1187`), which `die_current` reaches only when no live resumer stands (the context stays the dead fiber's store, so `drain_completed_fires` — a live-context reader, `crates/ds-vm/src/vm/nursery.rs:281-295` — drains the right queue). With a resumer, `die_current` has already switched the context to the resumer's store before any caller could drain, so the completed fiber's final-scope hook facts sit queued in its pool-slot store: they fire late at the slot-reuse teardown pass, or never when the slot is never reused (the VM's drop). Reachability is the substrate seam alone (the `fiber_resume` builtin, `crates/ds-vm/src/native.rs:836`, over a fiber whose entry frame tail-parks a world op with an exit-drop carrying deinit behind it); the pinned completion-fires shapes (`crates/ds-vm/tests/completion_fires.rs`) all use resumer-less fibers and pass. Fix shape (owner's call): in the `final_delivery` arm, drain the completed fiber's queued fires host-side through the parked-context takeover — the `drain_worker_exit_fires` shape (`crates/ds-vm/src/vm/nursery.rs:303-313`) — before returning `Woken::Step`, mirroring the `Completed` arm's ordering guarantee (the hooks print before the resumer's continuation reports).

## Ruled (2026-12-05, machine, coordinator)

The sentinel final delivery runs the same exit-drop fire drain the Completed arm runs, whatever the resumer's liveness; a live resumer defers nothing. Pins cover the resumer-live case firing at delivery.
## Landed (2026-12-05, machine)

`enter_woken`'s `final_delivery` arm drains the died fiber's exit-drop fires before answering the live resumer's step, through `drain_worker_exit_fires` (`crates/ds-vm/src/vm/wait.rs`, `crates/ds-vm/src/vm/nursery.rs`): the takeover pass drives the hooks on the dead fiber's parked slot store, parks the resumer's context, and re-adopts it for the returned step. Pin: `a_live_resumers_sentinel_delivery_fires_its_exit_drop` (`crates/ds-vm/tests/completion_fires.rs`): a resumer attached through the `fiber_resume` builtin (`BUILTIN_FIBER_RESUME`, builtin 25) on a mint_tail-shaped fiber whose exit drop carries deinit — the hook line prints at the delivery and `objects_at(fiber)` drains. Teeth: the unfixed tree fails the pin on the missing hook line (the fire lost), the fix restored within the same script.
