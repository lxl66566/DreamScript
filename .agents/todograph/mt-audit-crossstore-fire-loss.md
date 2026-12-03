---
id: mt-audit-crossstore-fire-loss
description: A claimed box or closure returned from a nursery child and dropped by the joiner queues its fire in the dead child's store; no drain reads foreign stores
status: in_progress
priority: 1
type: task
tags: [M7, vm, correctness]
assignee: lane-x
created_at: 2026-12-02T20:33:19.506240972Z
updated_at: 2026-12-02T20:35:50.835418929Z
---
Current state (audited 2026-12-03, lane audit-mt, tip bea40b5b): a claimed container or fact-carrying closure minted in a nursery child, returned through the join answer, and dropped outside the child's drive — by the joiner, or by a failed boundary's discard walk — dies with its fire queued in the MINTING store (the dec routes through the object's owner heap, whose death cascade pushes into that store's fires), and no drain door reads a foreign store: the OP_CALL and OP_HALT drains and the root Died arm all gate on `chan_fires_pending()`, which reads the current store's cascade queue and the VM loss-door queue only. Both executor modes behave identically (no panic, counts release, the heap empties — only the hook is lost). The guarded-channel scratch sends that stage their fact into the sender's own store are unaffected (the mint store is the draining store); the loss needs a value whose home store is another fiber's.

Repro (ambient):

```
struct res: ~Copyable {
  id: int
  deinit { println("res ${self.id} gone") }
}

fn main() -> int | net_err {
  const joined = nursery {
    spawn {
      box[res](res { id: 4 })
    }
  }
  println("len ${joined.len()}")
  const b = joined[0]
  println("got box")
  0
}
```

`ds run x.ds` and `ds run x.ds --multithread-executor` both print `len 1` / `got box` and never `res 4 gone`; the same box minted in main and bound-and-forget fires through the root Died drain. The closure twin (child returns `() => r.id` over `res { id: 8 }`, main binds the join answer) prints `got closure` and loses `lone 8 gone`. A store-replace fire inside the child (`var b = box[res](res { id: 4 })` then a re-store) drains at the child's next CALL in both modes, so only the cross-store queue strands. A failed boundary hits the same hole through `consume_frame`'s discard decs: an earlier-completed child's returned claimed box dies via `dec_walk` when a sibling trapped, the fire queuing in that child's store.

Cause and owning site: `Heaps::dec`/`dec_walk` route the dec to `store(word)` — the owner store's `Objects` (`crates/ds-vm/src/object/heaps.rs:320`, `:336`) — and the cascade pushes the fire into THAT store's `fires` (`crates/ds-vm/src/object/rc.rs:516`, the Cell arm; `:490` the closure arm). Every boundary drain reads only the current store: `chan_fires_pending` (`crates/ds-vm/src/vm/chan.rs:513`), `drain_chan_fires` extending `self.objects.take_fires()` alone (`crates/ds-vm/src/vm/chan.rs:537`), the arms at `crates/ds-vm/src/vm/execute.rs:1502` and `:3154`, the root Died arm (`crates/ds-vm/src/vm/debug.rs:436`), and `consume_frame`'s discard walk (`crates/ds-vm/src/vm/nursery.rs`, the Count/Boundary non-collecting decs) takes no fires at all. `take_store_fires(fiber)` reads one NAMED fiber's store at teardown doors; a dead child is never torn down. Distinct from card child-exit-fire-drop: there the fire queues at the child's own exit drop before its death, and a drain at the completed child's death walk would catch it; here the child is long dead when the fire queues, so that planned fix does not cover this shape.

Next slice: either post the death cascade's fires cross-store to the decing fiber's store (the `settle` foreign-post queue's door, `crates/ds-vm/src/object/heaps.rs:116`) or make the boundary drains sweep every store's pending cascade queue; pin the box-returned and closure-returned shapes in both executor modes, plus the failed-boundary discard variant.
