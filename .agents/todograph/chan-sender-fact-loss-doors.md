---
id: chan-sender-fact-loss-doors
description: "Two sender-fact doors lose the fact a lost-waiter door must queue: chan_refill's stale skip, and the channel death's drain nested under the buffer's arms"
status: done
priority: 3
type: task
tags: [M5, vm, hooks, correctness]
created_at: 2026-12-04T08:39:06.702802733Z
updated_at: 2026-12-04T10:24:27.384247103Z
done_at: 2026-12-04T10:24:22.910361951Z
---
## Current state (audited 2026-12-04, lane/fiberaudit)

A parked sender's hook fact is count-free (the parked frame keeps the span's counts), so its only firing points are the doors that end the entry:

- `cancel_wait`'s `ChanDeadline` arm (`crates/ds-vm/src/vm/wait.rs`) and the wheel's expiry arm queue it through `queue_sender_fire` — two deregistration points, both covered.
- the cut door's `sweep_chan_leases` + `chan_take_sender_of` (`crates/ds-vm/src/vm/chan.rs`) queues it for a plain parked sender.
- `chan_take_live_sender`'s stale branch queues it, and its comment names the hand-assembled tangle a loss door can leave.

Two asymmetries stand beside that invariant:

1. `chan_refill`'s stale branch drops the entry's fact silently (`continue`), where `chan_take_live_sender` queues it. A stale entry is a hand-assembled tangle by construction (every loss door removes its own entry), so the two doors owe the same answer.
2. The channel's death door (`Object::Chan` in `crates/ds-vm/src/object/rc.rs`) drains the parked-sender facts inside the element-facts `else` arm, so a channel whose buffer holds no fact but whose sender queue does fires nothing. The element-hook test is about the *buffer*, the sender drain about the queue: nesting the second under the first loses it whenever the buffer is fact-free.

Cheapest evidence for both: a hand-assembled fixture that parks one fact-carrying sender on a capacity-one channel, then drops the channel's last count (2: the queue's fact never fires; 1: the same, with the buffer holding one free element so the death takes the empty-hooks arm).
## Verdict (lane/chanfires, e86611a1)

Both doors now queue the fact, and both pins fail on the pre-fix tree (no hook line, `left: []`).

- `chan_refill`'s stale skip calls `queue_sender_fire` exactly as `chan_take_live_sender`'s does (`crates/ds-vm/src/vm/chan.rs`).
- the channel death's sender drain moved out of the buffer's `hooks.is_empty()` arm, so a fact-free buffer no longer swallows a queue entry's fact; it drains the queue (and reads `collected`, so a garbage channel's collected sender fact fires over a live span, `a_collected_channels_death_fires_its_parked_senders_fact`).

Third residual in the same files, closed: both drain doors' pending loops broke out of the drive list on a refused hook, stranding every later fire's held edge counts. `drain_chan_fires` and the teardown round now release each taken fire's held span drive by drive, and the boundary door ends the pass on the refusal instead of returning mid-list.

Pins: `crates/ds-vm/src/vm/chan/fire_tests.rs` — `a_stale_sender_entries_fact_fires_once_at_the_refills_skip`, `a_fact_free_channels_death_fires_its_parked_senders_fact`, `a_collected_channels_death_fires_its_parked_senders_fact`, `a_refusing_hook_ends_the_boundary_drain_without_stranding_a_count`, `a_refusing_teardown_hook_releases_every_pending_fires_count`.
