---
id: closure-worker-fire-panic
description: "A capturing closure in a worker-driven nursery child panics at the next CALL: its hook fire queues on the worker store with no bounce"
status: open
priority: 1
type: bug
tags: [M7, VM, correctness, deinit]
created_at: 2026-12-03T00:00:00.000000000Z
updated_at: 2026-12-03T00:00:00.000000000Z
---
Current state (audited 2026-12-03, lane audit3, tip be217fa0; dev build): a nursery child that constructs a closure capturing a deinit-carrying binding and then makes one more call panics on its worker thread under `--multithread-executor`. The closure's last-use drop queues the capture fact's fire on the worker-owned store, and the next `OP_CALL` hits the invariant assert that no bounce-free run mints a hook fact; `ds run` reports "the CLI body thread died" and stdout stops at nothing.

Repro (ambient, private `DS_CACHE`):

```
struct lone: ~Copyable {
  id: int
  deinit { println("lone ${self.id} gone") }
}

fn main() -> int | net_err {
  const joined = nursery {
    spawn {
      const r = lone { id: 1 }
      const f = () => r.id
      const k = f()
      println("in ${k}")
      0
    }
  }
  println("joined ${joined.len()}")
  0
}
```

`ds run x.ds` (plain) prints `lone 1 gone`, `in 1`, `joined 1`; `ds run x.ds --multithread-executor` panics at `crates/ds-vm/src/vm/execute.rs:1512` `a worker-owned drive queues no hook fire`. The same child without the trailing call (closure unused, or only tail-called, so its death lands at the frame exit instead) does not panic but loses the hook silently (the `child-exit-fire-drop` card).

Cause and owning site: `OP_CLOSURE_NEW` (`crates/ds-vm/src/vm/execute.rs:1200`) is the one hook-fact mint that is not a call, so the host-shadow bounce (`Vm::shadow_bounce`, `crates/ds-vm/src/vm/site.rs:398`) never applies to it; the cell, channel and box mints all answer `nf.cell`/`nf.channel` and bounce the fiber home before the fact is staged. The assert assumes no op-level seam can mint a fact.

Next slice: make the closure construction that mints any capture fact park its bounce (`park_preempted`) under `shadow_dispatch` exactly like a cell mint, so the fact stages host-side; pin it with a ds-vm or ds-cli mx leg (a closure in a `spawn` child, its last-use drop before a call, plain and `--multithread-executor` byte-identical).
