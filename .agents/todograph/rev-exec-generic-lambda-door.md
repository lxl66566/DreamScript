---
id: rev-exec-generic-lambda-door
description: "Review: the shadow door misses lambda-taking generics; a bounced lambda inside list_map refuses with the wrong ReentrancyDoor"
status: open
priority: 2
type: task
deps: [164-4]
tags: [M5, executor, review]
created_at: 2026-12-01T23:48:32.728449506Z
updated_at: 2026-12-01T23:48:32.728449506Z
---
Static review of the merged chain (dd8fa443..d82ae364), lane rev, 2026-12-02.

Current state
- The CALLG arm bounces only fork-join generics (execute.rs:2447, is_fork_join = par_map/par_reduce); CALLTG refuses only TailForkJoin. The lambda-taking generic tier (list_map/list_partition/list_sort_by, generic.rs GENERIC_NATIVES) runs worker-side and drives each lambda through call_hosted.
- call_hosted classifies the outcome (host.rs:290-297): Died -> LambdaEnded, Yielded -> LambdaHostPark, WorldPark -> LambdaWorldPark.
- Divergence: a gate-passing child calls list_map with a lambda whose body reaches any bounce seam (chan native, control, timer, cell, world, bound). Sequential (opt-in off): the lambda's chan park returns WorldPark -> Trap::ReentrancyRefused{door: LambdaWorldPark}. Batched (opt-in on): the same call hits the shadow bounce -> park_preempted -> Yielded -> Trap::ReentrancyRefused{door: LambdaHostPark}. Same trap kind, different door payload; trap payloads are observable (CLI prints them, tests compare them). Violates the door's byte-identity contract.
- Reachability: the child needs only a scalar entry; list_new/list_map are pure worker-runnable bodies; the bounce fires inside the first lambda element.

Next slice
- Cheapest sound fix: bounce the whole generic tier (or every lambda-taking row) in shadow mode at CALLG, and rely on CALLTG's standing TailForkJoin shape for the tail arm — the bounce parks before any staging or commit, so re-execution host-side is exact. Alternative: map Yielded-under-shadow to LambdaWorldPark in call_hosted (uglier, touches the sequential classification).
- Pin: opt-in off/on differential on the list_map-plus-chan-lambda program asserting identical trap payloads; it fails before the fix.

Verified against the standing invariants: default-off unchanged (host-side path never sees the bounce); C4 untouched (no count traffic in the divergent path).