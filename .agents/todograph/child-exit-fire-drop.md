---
id: child-exit-fire-drop
description: A box or closure fact whose object dies at a completed nursery child's scope end never fires; the post-HALT exit drop queues it undrained
status: done
priority: 1
type: task
tags: [M7, VM, correctness, deinit]
assignee: lane-w
created_at: 2026-12-03T00:00:00Z
updated_at: 2026-12-02T20:39:08.471112062Z
done_at: 2026-12-02T20:39:08.471112062Z
---
Current state (audited 2026-12-03, lane audit3, tip be217fa0): a container hook fact whose object's death is the frame's scope end loses its fire when that frame is a completed nursery child. The plain claim path is fine (the deinit `CALL` runs before HALT), and a fact whose object dies at a last use before a later call is drained at that call; only the exit-drop decs that stage after `OP_HALT` are dropped. Both executor modes behave the same (no panic, no hook print), and the store still empties (the held counts release with the object), so the only symptom is the missing hook.

Repro (ambient): a spawned child ends with an unused box over a deinit payload (or an unused capturing closure). `ds run x.ds` and `ds run x.ds --multithread-executor` both print only `joined 1`; expected `res 1 gone` before it, as the same box in `main` prints.

```
struct res: ~Copyable {
  id: int
  deinit { println("res ${self.id} gone") }
}

fn boxit[t](move x: t) -> box[t] {
  box[t](x)
}

fn main() -> int | net_err {
  const joined = nursery {
    spawn {
      const b = boxit(res { id: 1 })
      0
    }
  }
  println("joined ${joined.len()}")
  0
}
```

The closure twin is the same child with `const r = res { id: 1 }` and `const f = () => r.id`. Adding a call after the container (`println("in")`) does not help: the death is still the scope end, after the HALT drain (`crates/ds-vm/src/vm/execute.rs:3154`).

Cause and owning site: a completed child returns `DriveOutcome::Died` from `Vm::drive_step` (`crates/ds-vm/src/vm/nursery.rs:239`) and is already `FiberState::Dead`, so the sweep skips `child_death_walk` and nothing takes `take_store_fires(child)` (`crates/ds-vm/src/vm/chan.rs:518`); the pending fires only drain through `teardown_fiber` for trapped/cut children (`crates/ds-vm/src/vm/teardown.rs:125`). The root drive gained the equivalent completion door for main's final exit drops (card 156); the completed-child twin has none.

Next slice: run the store's pending fires once at the completed child's death walk (or a second drain after the exit drop) and pin both container kinds under a nursery, both executor modes; assert the hook body's interned literals drain too.
Landed (2026-12-03, lane-w, commit 6a22ad61 on lane/m7-child-exit). Reproduced at HEAD bea40b5b in all four shapes (box and closure twins, plain and --multithread-executor): only joined 1 printed, the hook lost silently, no bounce-assert panic — under the multithread executor the child bounces at the cell/closure mint and dies host-side, so one door covers both modes.Fix: the drive's death is the drain door, mirroring the root drive's completion arm (release_pins + intern-row reclaim after the drain). Three sites in crates/ds-vm/src/vm/nursery.rs: drive_step's Died arm (drain_completed_fires) serves the sweep, the racers, and the eager-start owned children; drive_owned_child's Died arm serves the interlock continuation's death (a child that joined a nested nursery in-language bypasses drive_step); both worker homecomings (try_fork_pool, ship_frame_batch) drain a Dead cargo whose store rode home with the exit-drop fires queued (drain_worker_exit_fires — the fork-pool child mints hook facts without a bounce, the batch's bounce-free contract keeps its gate). chan.rs and teardown.rs needed no edits: the door reuses drain_chan_fires on a live death and fire_teardown_hooks on a pool death.Pins: crates/ds-cli/tests/nursery_exit_hooks.rs — 4 tests (box, closure, each in both executor modes) asserting the hook's bytes land before the join reports and the child's store drains whole, the hook body's interned literals included; all 4 fail on the pre-fix tree. Suites: ds-vm 678/678, ds-cli 745/745, clippy -D warnings clean.Residuals observed, not chased (pre-existing, outside this card): main's answer span width differs between the box and closure probes (3 words vs 1) and the box probe's unused tail word carries a stale Ref of joined, whose delivered count then lives until the stores die (the documented host-delivery behavior; the root store, not the child's). The executor's HostAnswer arm (the root parked world-side dying inside an owned drive) has no fire drain of its own; the owned-drive door drains the common shape, that arm stays the root drive's shape. A separate cross-store fire-loss gap (fires queued in the owner store via Heaps::dec while boundary drains read the current store alone) is mt-audit-crossstore-fire-loss, not this card.