---
id: nursery-containment-callee-path
description: A callee-mediated cancel escapes the nursery containment proof, so a spawned body reaches the runtime NurseryUncontained behind a clean check
status: done
priority: 2
type: task
tags: [M5, correctness, review]
assignee: lane-nursery
created_at: 2026-12-01T14:30:10.928532022Z
updated_at: 2026-12-01T21:19:08.579774377Z
done_at: 2026-12-01T21:19:08.579774377Z
---
Finding 1 of the 2026-12-01 round review (lane X), medium. Invariant (docs/en/pitfalls/lowering.md): a spawned body's `cancel` payload must be contained in the owning function's return union because that union is where the join re-spans a delivered member. Contradiction: `prove_cancel_contained` (crates/ds-lower/src/func/callable.rs) fires at the spawn site over the block's *direct* `cancel` operands (`plan.rs cancel_operands`), while `cancel_call` skips its own proof in a child frame (`extraction.rs`, `!self.spawn_child`). A spawned body cancelling through a callee therefore keeps only that callee's return-union membership proof, which is satisfied when the callee's return *is* the whole payload type, and the join re-spans a member the mask cannot name.

Probe (clean check, private DS_CACHE):
```
tag bail
fn h(e: bail) -> bail { cancel(e)  e }
fn main() -> () { nursery { spawn { h(bail) } }  println("done") }
```
=> runtime trap `a nursery child failed with an error outside the boundary's return union` at cancel_helper.ds:9:3, exit 1, no diagnostic. The direct spelling in the same shape refuses correctly with DS4009.

Next slice: `cancel_operands` (ds-lower/src/func/plan.rs) walks same-file callee bodies (or the child frame's own proof becomes recursive in the owning return), pinned by the probe above refusing at the check; the reviewed round's claim is already qualified in status.md to "at that site".Verified 2026-12-02 on a28ab771 by the coordinator: the probe still checks clean and traps at run (exit 1, ). 5356bb71 closed the bare-return sibling leg (mask keeps union member bits); the callee-mediated path this card names stands.
Landed 2026-12-02 (lane-nursery): `cancel_operands` and `spawned_cancel_operands` (ds-lower/src/func/plan.rs) follow a plain path callee's planned same-package body through a resolver on FnLower (`cancel_callee_body` in func.rs) — the callee runs on the calling fiber, so its own cancel sites answer the same boundary. The probe refuses at the spawn site at the callee's own cancel span (DS4009 through `ds run`, no clean check reaching the run), and the boundary mask's payloaded walk admits a callee-mediated payloaded member end to end. Generic fn ONE bodies, instances, replayed bodies, and comptime-copy reads stay out of the walk: their facts read under a lens the calling frame cannot substitute. Residual: generic or replayed callee-mediated cancels keep the pre-fix behavior, dot-call and block-local fn callees are not followed, lambda-mediated cancels inside a spawned body stay unproven (pre-existing), cross-package callees unproven. Pins in nursery_e2e: `a_callee_mediated_cancel_refuses_at_the_spawn_site`, `a_callee_mediated_cancel_unions_out_through_the_boundary`, `a_payloaded_member_cancelled_through_a_callee_crosses`. Gates: ds-lower 842 green, ds-cli nursery 10 green, build_identity clean (no ambient drift — the walk adds no emission).
