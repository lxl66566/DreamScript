---
id: closure-worker-fire-panic
description: "A capturing closure in a worker-driven nursery child panics at the next CALL: its hook fire queues on the worker store with no bounce"
status: done
priority: 1
type: task
tags: [M7, VM, correctness, deinit]
assignee: lane-u
created_at: 2026-12-03T00:00:00Z
updated_at: 2026-12-02T20:26:08.444003693Z
done_at: 2026-12-02T20:26:08.444003693Z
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
Landed (2026-12-03, lane-u, 1a5b1c50 on lane/m7-closure-bounce, base bea40b5b): reproduced at HEAD unchanged — the two commits since the audit (7f23b002, 76c39be9) did not close it — and fixed per the next slice. OP_CLOSURE_NEW probes the staged capture block's trailing stamp word read-only before the span buffer or any wrapper mint moves (cell::stages_hook_fact, the read-only twin of strip_hook_stamp's entry test, so the discriminator cannot drift) and parks the instruction Preempted under shadow_dispatch; the host re-executes the mint and the capture fact stages host-side. The OP_CALL drain's seam list names the closure mint. site.rs needed no change: the construction has no Resolved for shadow_bounce to classify, so the park lives in the arm itself, the quanta-door shape. Witness: ds-cli multithread_executor_run a_child_closures_capture_fact_fires_either_way (a spawn child whose capture drop precedes a call, plain vs --multithread-executor byte-identical; verified load-bearing — it fails on the pre-fix tree). Gates: ds-vm 679/679, clippy -D warnings clean, fmt clean, build_identity_watch green without a reseat. Residual noted for child-exit-fire-drop: the same child without a trailing call still loses the hook silently, now under both executors byte-identically (plain also drops it at the child frame exit).