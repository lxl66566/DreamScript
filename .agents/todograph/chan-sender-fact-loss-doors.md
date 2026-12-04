---
id: chan-sender-fact-loss-doors
description: "Two sender-fact doors lose the fact a lost-waiter door must queue: chan_refill's stale skip, and the channel death's drain nested under the buffer's arms"
status: open
priority: 3
type: task
tags: [M5, vm, hooks, correctness]
created_at: 2026-12-04T08:39:06.702802733Z
updated_at: 2026-12-04T08:39:06.702802733Z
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
