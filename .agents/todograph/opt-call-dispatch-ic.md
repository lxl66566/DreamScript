---
id: opt-call-dispatch-ic
description: Inline caches and call-site specialization for CALLG-class dispatch, the charter's IC promise over the call-shaped C-gap
status: open
priority: 3
type: task
tags: [M9, performance, optimization, parked]
created_at: 2026-12-14T22:37:59.596828776Z
updated_at: 2026-12-14T22:37:59.596828776Z
---
## Current state

Parked. Monomorphic member dot-calls already plan as plain local callees (crates/ds-lower/src/func/tail.rs::is_tail_callee) while trait sites and generic builtin bodies route through CALLG (crates/ds-lower/src/func.rs:305 CALLTG, :539 the ONE body, :566 the sentinel FuncRef the CALLG carries); the VM stages every call through crates/ds-vm/src/vm/call.rs (`stage_closure` :95, `invoke_native` :125, the CALLG park path :282). No inline cache exists in the dispatch; the charter names inline caches a binding baseline promise, and the fusion reject finding gates its own route on a dispatch-cost drop.

## Trigger

- A callgrind or perf attribution of the call-shaped kernels names the dispatch/resolve share above the staging cost, and a call-site census (resolved-at-lowering vs runtime-evidence sites) bounds how many sites a cache serves. No committed census today; both probes are the first slices.

## Baseline

- PINS: wallclock_kernels::combinators 6,832,584,614 Ir, fib 16,909,506,947 Ir. Wall 2026-12-09: combinators 46.1x C, closures 26.9x, fib 103x. Tier-2 record 2026-12-13: combinators flat (main interpreted; the callable-row face rides jit-tier2-real-body-faces).

## Seam

- crates/ds-lower/src/func.rs call planning (CALLG/CALLTG emission) and crates/ds-vm/src/vm/call.rs staging; a cache is VM-side mutable state keyed by pc, never module bytes.

## Risk and interactions

- BL-7 position-independent mmap-able dsmod: the cache lives beside the fiber, the module bytes stay read-only.
- The no-guards rule: a cache stores a resolve, never assumes a type on a data path — no deopt, no invalidation cliff beyond a miss re-resolve.
- Tier-2 writer contract: the compiled page must see the same resolve or the cache is tier-1 only; BL-3's dispatch arm must not lose inlining to new arms (the Value-widening pitfall).

## Next slice

- The call-site census and the attribution; only a named share above the staging cost starts the cache design.
