---
id: execaudit-deadline-poll-cancelled-mask
description: Back-edge deadline poll's race discovery stops at a cancelled ancestor nursery, so a deadline above it never cuts fibers running below (spin past the timeout)
status: done
priority: 1
type: task
tags: [vm, executor, audit-r1]
assignee: lane-r1-execfix
created_at: 2026-12-04T23:15:28.042061226Z
updated_at: 2026-12-05T05:27:05.267636896Z
done_at: 2026-12-05T05:27:05.267636896Z
---
## Found (2026-12-05, lane w36 r1-execaudit, machine)

The back-edge deadline poll's race discovery stops at the first cancelled nursery on the owner chain, so a deadline standing above an already-cancelled ancestor never reaches the fibers running below that ancestor: `expired_race_over_owner_chain` returns `None` on `slot.state != NurseryState::Open || slot.cancelled` (`crates/ds-vm/src/vm/execute/doors.rs:168-180`), while the cached cancel byte reads only the running fiber's own spawn-into link (`Vm::refresh_cancel_armed`, `crates/ds-vm/src/vm.rs:1275-1281`). Concretely: opener G holds race RR over its wheel token and opens block nursery C; G spawns R and S into C; R opens block nursery B and parks (a join or a world wait) after spawning D into B; D is CPU-bound; S traps first, `trap_child` cancels C alone (`crates/ds-vm/src/vm.rs:1245-1253`). RR's deadline passes while the executor stays inside D's drive: D's own back-edge poll walks B (fine) to C (cancelled) and stops, D's cached byte is unarmed (B carries no mark), and the wheel's deadline door fires only at the executor's wait seam, which the never-returning drive never reaches — an unbounded spin past the deadline, masked as a slow timeout. The down-chain marking walk in `poll_race_deadline` (`crates/ds-vm/src/vm/execute/doors.rs:64-81`) marks only the nurseries between the running fiber and the race, so it never rescues the masked discovery; `cut_race_racer`'s racer-owned marks (`crates/ds-vm/src/vm/race.rs:145-160`) land only when the wheel door itself fires. R's cut would tear B down cold and end the spin, but R is parked and its resume never processes inside D's drive. Fix direction (design-sized, owner's call): either the walk continues past a cancelled hop (the cancel is already effective for the fiber's own link, but the race above it still needs discovering and the marking walk re-marks the chain), or a cancel raise cascades down the nursery tree at raise time so descendant block nurseries arm their members' bytes. Doors.rs is read-only for the audit lane (the owner-chain inherit landed 2026-12-05); this card records the finding with evidence.

## Ruled (2026-12-05, machine, coordinator)

A cancelled ancestor hop must not exempt the descendants below it from a race deadline higher in the chain: the walk continues past cancelled hops, the cancelled hop's own flags still apply, and the deadline above still cuts. The early return is the defect.
## Landed (2026-12-05, machine)

`expired_race_over_owner_chain` returns only on the state check: the walk continues past a cancelled hop, the hop's own flags still apply, and a deadline above the cancelled ancestor still cuts the fibers below it (`crates/ds-vm/src/vm/execute/doors.rs`). Pin: `the_deadline_cuts_a_spinning_child_below_a_cancelled_nursery` (`crates/ds-vm/tests/timeout.rs`), staged with the `cancel_racer` fixture over the `race_cancel_block_child` site: the racer's block first spawns a trapper (its DivideByZero cancels the ancestor), then a spinning child, and the outer timeout cuts the spinner through the cancelled hop. Teeth: the unfixed tree hangs the pin into the 120s harness timeout (the masked spin), the fix restored within the same script.
