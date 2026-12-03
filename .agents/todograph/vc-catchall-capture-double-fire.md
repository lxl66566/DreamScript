---
id: vc-catchall-capture-double-fire
description: A captured claim-carrying union matched through a catchall binder fires the deinit hook twice (the hosted fire plus the closure frame's exit)
status: done
priority: 1
type: task
tags: [M7, S, correctness]
created_at: 2026-12-02T21:14:06.289565363Z
updated_at: 2026-12-02T21:39:45.053279332Z
done_at: 2026-12-02T21:39:45.053279332Z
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

Landed (2026-12-03, lane-cf, eae8036d over main de0783c6): the capture block's copy anchors no claim of the callable's own frame. Root cause: `bind_captures` registered the lambda frame's capture binder with a plain owned `bound` on the premise that the construction refuses deinit captures — true for borrow sources only, so an owning capture's stamp left the block's claim anchors admissible, and a catchall binder's owning `rc_bind` over the captured union armed a second claim beside the closure object's hook fact (the frame's drain fired per call, the object's cascade at the word's death; the two-call probe fired three times). `bind_captures` now marks the block's base word and every claim anchor non-anchoring (`borrowed_answer`) and the span words as capture slots, so every binder shape reads one provenance without shape-specific code: the catchall's registration skips, member payload binders keep their borrowed path, a `var` re-store's claim transfer spends instead of parking over the slot's own count entry (`Placement::copied`'s capture-slot guard — the struct `var` capture re-assigned inside the lambda triple-fired at base), and a consuming use of the captured value refuses through the existing copy-out rule (its note now names the closure object's hook fact). Accept-vs-refuse ruling from the linear model and the 173 owning-copy contract: field projections and member destructures over the captured copy stay accepted — reads whose death the stamp owns, uniform with every other binder shape — while the whole-binding catchall (`g => g`, a consuming move out of the block) refuses at compile time, because the words cannot leave a death the object's stamp owns. Pins (crates/ds-lower/tests/deinit_e2e.rs): the catchall over a captured union (const and var captures) fires once with the heap draining, the same catchall over a local union fires once at the owner's scope end, the whole-binding shape refuses naming the copy-out rule; the named-member over captures stays green from 76-4. Adjacent gap observed, not this card's seam: re-storing a captured claim-carrying `var` replaces the block content and the displaced value's hook never fires (the stamp reads the current content alone) — the CaptureStore contract, one for the capture-discipline card. Sweep: ds-lower 924 green (chan/box/spawn/callable included), build_identity_watch 3 green, the two dsmod generators reseated over the final tree and amended into the commit.
