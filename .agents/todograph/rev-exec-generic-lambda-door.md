---
id: rev-exec-generic-lambda-door
description: "Review: the shadow door misses lambda-taking generics; a bounced lambda inside list_map refuses with the wrong ReentrancyDoor"
status: done
priority: 2
type: task
deps: [164-4]
tags: [M5, executor, review]
assignee: lane-ldoor
created_at: 2026-12-01T23:48:32.728449506Z
updated_at: 2026-12-02T04:35:45.33354977Z
done_at: 2026-12-02T04:35:45.33354977Z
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
Landed 2026-12-02, lane-ldoor, branch lane/ldoor, commit d32ae7a3.

- Ruling: close the door (option A). Premise verified in code before deciding: both modes refuse at the same hosted-drive point — the sequential drive refuses `ReentrancyRefused{door: LambdaWorldPark}` (call_hosted's WorldPark classification, vm/host.rs), the shadow drive refuses `{door: LambdaHostPark}` (the same classification's Yielded arm, the worker-side bounce seam's park_preempted). Both refuse; only the payload forks, so closing the door at dispatch creates no capability difference.
- Implementation: the CALLG arm's shadow-mode bounce now covers every callable-taking generic row — `GenericFunction::takes_callable` (the row's real arguments stage an `Fn` word): list_map/list_filter/list_count/map_count/list_reduce/list_partition/list_sort/list_sort_by/max/min, subsuming the fork-join rows' standing bounce. The whole call parks Preempted at the dispatch, before any staging or commit; the host re-executes the row whole. The CALLTG tail arm keeps its standing TailForkJoin refusal: a generic CALLTG lowers only from main's root-frame tail (ds-lower's native_tail_return lowers every non-root generic tail in place), and main never rides a worker, so the tail arm is unreachable by a pooled cargo.
- Pin: ds-vm/tests/multithread_executor.rs `a_lambda_parking_inside_list_map_refuses_the_same_door_across_the_opt_in` — a scalar-entry child builds a one-element list and CALLGs list_map with a lambda that parks on an empty-chan recv; executor off and on both answer `Trapped(ReentrancyRefused{door: LambdaWorldPark})`, byte-identical, with worker_owned_drives() == 1 on the opt-in run. Verified failing before the fix with the exact divergence face: the on-run answered `LambdaHostPark` against the off-run's `LambdaWorldPark`.
- Gates: tools/check_comment_refs.py exit 0; nextest -p ds-vm -j 4: 663 passed, 0 failed; clippy -p ds-vm --all-targets clean; cargo fmt clean. No other crate reaches the shadow dispatch (the multithread executor has no CLI or pins surface yet), so the gate stays within ds-vm.
