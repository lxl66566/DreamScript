---
id: child-exit-fire-drop
description: A box or closure fact whose object dies at a completed nursery child's scope end never fires; the post-HALT exit drop queues it undrained
status: in_progress
priority: 1
type: task
tags: [M7, VM, correctness, deinit]
assignee: lane-w
created_at: 2026-12-03T00:00:00Z
updated_at: 2026-12-02T20:17:01.41165197Z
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
