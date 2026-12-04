---
id: vm-collector-fire-door-pin
description: "No fixture drives a collector-staged hook fact through a drain door: the collector exemption and the teardown round's break-on-refusal rest on reasoning alone"
status: open
priority: 2
type: task
tags: [M3, vm, deinit, test]
assignee: lane-vmaudit
created_at: 2026-12-04T07:32:54.163623006Z
updated_at: 2026-12-04T07:32:54.163623006Z
---
Found by the tier-1 runtime audit (lane vmaudit, 2026-12-04). The fires queue now has one gate (`ChanFire::gated_out`, read through `Vm::fire_gated_out`) that both drain doors call, and a unit test pins its rule (`crates/ds-vm/src/object/hooks.rs`), but nothing drives a collector-staged fact through a door: no test or corpus program stages a claimed payload inside a reference cycle, forces the pass, and asserts the hook fires once with its held counts released. The store-level suite (`crates/ds-vm/src/object/cycle_tests.rs`) stops at "the fact survived the pass".

Two things that pin would settle, both currently reason-only:

- A collector-staged span names members the same pass freed, and the fire door stages the whole span as the hook's arguments (`call_hook_hosted` incs one count per `Ref` argument). An inc on a freed id traps `UnknownObject`, so the boundary drain's accepted exemption (`fire.collected`) needs a witness that the hook body actually runs — or that the door reports something honest instead.
- The teardown round's pending loop `break`s out of its drive list on a refused hook, so one unresolvable fact strands the remaining drives' held counts. A program shape that reaches that path decides whether the loop should release per fire instead.

Reaching the shape needs a fixture: a claimed payload (`chan[res]` element, a list element with a `deinit` payload, or a claimed box) inside a self-referential container, enough allocation churn to cross `SCAN_ALLOCATIONS`, then a teardown door (`Vm::release_interrupted`, a cut child, a pool-slot reuse) before any dispatch boundary drains the queue. The store half already exists — `a_chan_payload_cycle_stages_its_fact_fire_once` builds the cycle and reads the queued fact — so the missing half is the drive and the hook.
