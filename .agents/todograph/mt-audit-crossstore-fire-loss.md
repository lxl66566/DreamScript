---
id: mt-audit-crossstore-fire-loss
description: A claimed box or closure returned from a nursery child and dropped by the joiner queues its fire in the dead child's store; no drain reads foreign stores
status: done
priority: 1
type: task
tags: [M7, vm, correctness]
assignee: lane-x
created_at: 2026-12-02T20:33:19.506240972Z
updated_at: 2026-12-02T21:32:26.607541287Z
done_at: 2026-12-02T21:32:26.607541287Z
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
Landed (2026-12-03, lane-x, commits d7a8e4d7 + ffdfee2a, branch lane/m7-crossstore): fixed at the SOURCE per the ruling — the settle funnel posts the death cascade's fires cross-store to a queue the decing side's doors already read. Verified the settle transport itself carries count ops only (ForeignOp::Inc|Dec, no hook facts), so per the ruling's fallback clause the post lands in existing queues and every boundary drain stays untouched: crates/ds-vm/src/object/heaps.rs gained Heaps::loss_fires (an optional wired target) + with_loss_fires + post_cascade_fires, called at both settle exits (the fast path checks just the mutated store's queue; the pending loop's exit sweeps the pool); the posting target is the live context store (the dispatch boundaries read it), the owner's pool slot under a parked drive (the teardown doors take it via take_store_fires, so a teardown claim-drain's foreign cascade now fires at the second pass — a bonus fix), or the VM loss queue for heaps_walk (crates/ds-vm/src/vm/host.rs wires it, because a walk's owner may name a fiber that never drives again — the dead current a consumption ran under). Worker rides are untouched: the sendability gate keeps every reachable word own-store, so the bounce-free-run invariant holds and the change never mints a fact. Pins: crates/ds-vm/tests/crossstore_fires.rs (6 tests, both executor modes each) — box-returned, closure-returned (capture fact), nested-return (mid-cascade foreign dec), failed-boundary discard (the walk's no-ledger dec posts via the loss queue; the fire fires at the host release door's teardown pass), store-replace-in-child green in order, and the main-minted twin byte-identical. Gates: cargo fmt, clippy -p ds-vm --all-targets -D warnings clean, ds-vm 685/685, ds-cli 742/742, ds-stdlib+ds-lower+ds-check 1523/1523, ds-cli build_identity_watch 3/3 (no ambient.dsmod reseat demanded). Residuals: the raw RcOp::Dec arm of Heaps::dec keeps its early no-claim return (no dec, no fire — correct); a collector pass minting fires on a foreign store outside any settle-mediated dec (copy_map's alloc on the map's store) still rides the pre-existing store-local doors; the ambient b7 probe's mode difference (plain completes the box child pre-trap, MT cuts it pre-mint under the first-failure flag) is correct executor containment, not a fire loss, and the instrumented variant matches in both modes.