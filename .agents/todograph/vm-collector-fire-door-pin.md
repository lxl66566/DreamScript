---
id: vm-collector-fire-door-pin
description: "No fixture drives a collector-staged hook fact through a drain door: the collector exemption and the teardown round's break-on-refusal rest on reasoning alone"
status: done
priority: 2
type: task
tags: [M3, vm, deinit, test]
assignee: lane/chanfires
created_at: 2026-12-04T07:32:54.163623006Z
updated_at: 2026-12-04T10:24:30.659700475Z
done_at: 2026-12-04T10:24:22.948511236Z
---
Found by the tier-1 runtime audit (lane vmaudit, 2026-12-04). The fires queue now has one gate (`ChanFire::gated_out`, read through `Vm::fire_gated_out`) that both drain doors call, and a unit test pins its rule (`crates/ds-vm/src/object/hooks.rs`), but nothing drives a collector-staged fact through a door: no test or corpus program stages a claimed payload inside a reference cycle, forces the pass, and asserts the hook fires once with its held counts released. The store-level suite (`crates/ds-vm/src/object/cycle_tests.rs`) stops at "the fact survived the pass".

Two things that pin would settle, both currently reason-only:

- A collector-staged span names members the same pass freed, and the fire door stages the whole span as the hook's arguments (`call_hook_hosted` incs one count per `Ref` argument). An inc on a freed id traps `UnknownObject`, so the boundary drain's accepted exemption (`fire.collected`) needs a witness that the hook body actually runs — or that the door reports something honest instead.
- The teardown round's pending loop `break`s out of its drive list on a refused hook, so one unresolvable fact strands the remaining drives' held counts. A program shape that reaches that path decides whether the loop should release per fire instead.

Reaching the shape needs a fixture: a claimed payload (`chan[res]` element, a list element with a `deinit` payload, or a claimed box) inside a self-referential container, enough allocation churn to cross `SCAN_ALLOCATIONS`, then a teardown door (`Vm::release_interrupted`, a cut child, a pool-slot reuse) before any dispatch boundary drains the queue. The store half already exists — `a_chan_payload_cycle_stages_its_fact_fire_once` builds the cycle and reads the queued fact — so the missing half is the drive and the hook.
## Verdict (lane/chanfires, e86611a1)

The pin exists and it decided the question the card left open: the exemption was a trap. Driving a collector-staged fact whose span names a member the same pass freed handed the hook a dead id, and `call_hook_hosted`'s one count per `Ref` argument answered `Trap::UnknownObject` at the boundary door (reproduced before the fix) — and at the teardown round it was worse, because the pending loop `break`s, so the fires behind the refusal stranded their held counts.

The gate's rule is now: a collector-staged fire fires exactly when its span still names live words, and releases its filtered held span at the gate otherwise (the pass already freed what the hook would have read, so there is nothing to run it on); a refused hook at either door releases every taken fire's held counts. Both doors read the one gate.

Pins in `crates/ds-vm/src/vm/chan/fire_tests.rs`: `a_collector_staged_fact_fires_its_hook_at_the_boundary` (the hook body runs once and the buffer's edge count releases), `a_collector_staged_fact_naming_a_freed_member_fires_nothing` (no trap, no hook, the surviving held count releases), and the two refusal pins.

Residuals:

- the mixed-span shape (a live payload beside a garbage member under one fact) is hand-assembled only: a language-surface cycle whose deinit payload names another member needs a recursive type, so this shape pins the gate rather than a corpus program.
- a refused fire's drive keeps its argument hand-off on the kept frames (a trapped hosted call's own accounting, `Vm::call_hosted_in_driven`); the pins read that one count as belonging to the fiber's release, not the fire's.
