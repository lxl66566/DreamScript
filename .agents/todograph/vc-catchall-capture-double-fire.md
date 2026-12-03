---
id: vc-catchall-capture-double-fire
description: A captured claim-carrying union matched through a catchall binder fires the deinit hook twice (the hosted fire plus the closure frame's exit)
status: open
priority: 1
type: task
tags: [M7, S, correctness]
created_at: 2026-12-02T21:14:06.289565363Z
updated_at: 2026-12-02T21:14:06.289565363Z
---
Current state (filed 2026-12-03, lane-vc; repro verified at 9d034df6 through `ds run` under a private `DS_CACHE`): a captured claim-carrying union matched through a catchall binder fires the captured deinit hook twice — the closure object's hosted fire plus the closure frame's own exit. Noticed at 76-4's band landing (its improvement note), reproduced today.

Repro (`ds run`, worktree 9d034df6):

```
struct res: ~Copyable { id: int
  deinit { println("res ${self.id} gone") } }
struct oops { note: string }

fn main() -> int {
  const v: res | oops = res { id: 6 }
  const f = () => match v {
    oops => 0
    g => g.id
  }
  println("read ${f()}")
  0
}
```

prints `res 6 gone` TWICE before `read 6`. Control: the same match over a local (non-captured) union fires once; a named-member pattern over the same capture fires once (the 76-4 pins stay green). So the trigger is exactly capture + catchall binder.

Mechanism sketch: the capture spends the enclosing binding's claim and plants the object's hook fact, so the object's death cascade fires once; the catchall binder's read of the captured union re-arms (or fails to mark spent) the claim at the lambda frame's own exit, firing the hook a second time. The narrowed-binder path marks the claim, the catchall path misses. The seam sits in the ds-lower capture/claim placement beside the match binder walk (child_callable's capture staging, the place/claims and pattern/bind walk), not in the VM cascade (vm/cell's stamp enumeration fires each fact once).

Next slice: decide where the catchall binder's read of a captured claim must route through the borrowed/narrowed path (the capture sink's per-binder re-arm), pin both spellings in `crates/ds-lower/tests/deinit_e2e.rs`, and sweep the box/chan captured payloads for the same binder shape. Related: 76-4 (the capture machinery this fell out of), chan-handle-capture-single-use (the capture discipline).
