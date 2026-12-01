---
id: d6-trap-honesty
description: ReentrancyRefused renders one story for ten gates; CallLayout Debug-prints SlideError; the bridge maps unknown handles differently than the reactor
status: done
priority: 2
type: task
tags: [review-2026-12-01, vm, diag]
assignee: lane-w
created_at: 2026-11-30T23:39:21.889278564Z
updated_at: 2026-11-30T23:55:43.408222471Z
done_at: 2026-11-30T23:55:43.408222471Z
---
Review 2026-12-01 item D6: (1) Trap::ReentrancyRefused covers at least ten distinct gates but renders only one gate's semantics - every refusal prints "a native container call's lambda ended its fiber" whether the door was teardown-spawn, world park, the race seam, or something else; give each door an honest variant (or a per-door payload the renderer uses) so the user reads the real cause. (2) Trap::CallLayout puts SlideError's Debug straight into the user face - render it through the house diagnostic tone instead. (3) the bridge's unknown-handle and bad-parameter errors map to net_err::refused while the reactor path maps the same conditions to net_other - align on one classification. Sweep the gates by rg over the ReentrancyRefused constructions; pins for each rendered family where the trap-rendering tests live.
Done on lane/r3-d6 (16731712): Trap::ReentrancyRefused now carries a pub ReentrancyDoor payload — 9 gates name their own door (LambdaEnded/LambdaHostPark/LambdaWorldPark/HostedRace/TeardownCancel/TeardownForkJoin/TeardownNurserySeam/InterceptedBody), rendered per door in ds-cli describe_trap; CallLayout renders SlideError arms in words; wait seam refusal spans floor on net_other so the bridge twin matches the reactor path (pinned both paths in ds-vm/tests/bridge.rs). No trap serialization boundary exists (trap stays in-memory; ds-ffi untouched). wait.rs got the minimal payload change only (class flip + comment). Note: teardown-gate refusals stay silent by design (the pass never surfaces a user-hook failure), so their honesty shows in the renderer pins and teardown_deinit behavior tests; scratch repros world_park.ds/hosted_race.ds show old vs new messages. Pre-existing on main, untouched: clippy warnings in ds-check/ds-meta/ds-cli package.rs/run.rs lines 677-871 (not this lane's files' changed regions).