---
id: vm-construction-span-settle-mismatch
description: "`acquire_construction_span` queues on `current` but settles `owner`, so a parked-form router would leave a foreign word's edge count queued and the quiescence shortcut would lie"
status: open
priority: 2
type: decision
tags: [memory, correctness]
assignee: lane-r6-rtaudit
created_at: 2026-12-05T15:30:00Z
updated_at: 2026-12-05T15:30:00Z
---
Facts: `Heaps::acquire_construction_span` (crates/ds-vm/src/object/heaps.rs:761-764) queues the span's count ops with `self.current.acquire_span(words)` and then drains with `self.settle(self.owner)`. `Objects::acquire_span` (crates/ds-vm/src/object/rc.rs:159) queues a foreign word on its own store's pending list — here `self.current` — while `Heaps::settle(from)` (heaps.rs:130) reads `from`'s queue: `self.current.queued()` only when `live && from == owner`, otherwise `pool[from].objects`. Under the router's parked form (`Heaps::new(..., live: false)` at crates/ds-vm/src/vm/host.rs:366-376, `heaps_walk`) `self.current` is the stale context store, so the queued `ForeignOp::Inc`s sit there while the drain probes the owner's pool slot: the fast path answers a quiet queue and returns, and `diag`'s tripwire in that same arm fires ("ds-vm diag: a cross-heap op queued outside the mutated store", heaps.rs:136-141). A release build would adopt the foreign word's edge without ever taking its count, and the adopter's death cascade would then release a count it never acquired (a premature free). The same shape covers the only callers, `alloc_cell` and `alloc_shared_cell` (heaps.rs:737-757). Reach: natives execute only with `ctx_live`, so a construction through the parked form is latent today rather than observed; it is precisely the invariant `settle`'s doc claims ("every queued operation lands on the store whose own mutation observed the foreign word", heaps.rs:120-129).

Options: (1) drain the store the span was actually queued on — the parked form cannot name `self.current` as a `FiberId`, so this needs the construction's store to be reached through the pool swap (owner's slot) or the parked form to refuse a construction outright; (2) pin the invariant where it bites (`debug_assert!(self.live)` in `acquire_construction_span`) and leave the parked form allocation-free by contract. Needs a ruling because (1) moves the router's parked-drive shape. Outside this lane's ds-rt fix scope (ds-rt has no queue); recorded because the audit's foreign-mutation class names it and it is one `settle` argument away from a silent refcount leak.
