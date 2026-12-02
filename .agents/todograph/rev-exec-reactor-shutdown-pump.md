---
id: rev-exec-reactor-shutdown-pump
description: "Review: the batch pump sources shutdown from the flag door only; a reactor-interest wake (Linux CLI signalfd) never stops a running batch"
status: open
priority: 2
type: task
deps: [164-3]
tags: [M5, executor, review]
created_at: 2026-12-01T23:48:39.637699429Z
updated_at: 2026-12-01T23:48:39.637699429Z
---
Static review of the merged chain (dd8fa443..d82ae364), lane rev, 2026-12-02.

Current state
- exec_batch's pump reads two raise sources: the blocking-twin flag door (set_shutdown_flag's Arc) and a trapped sibling's published notice (forkpool.rs exec_batch). shutdown_woken covers only an already-raised interest at dispatch.
- The sequential drive observes shutdown at the quanta cadence through observe_shutdown_door (vm.rs:1149): the flag OR a zero-timeout reactor poll under shutdown_interest. A worker VM carries neither (fresh Vm), so a riding cargo's back edges observe nothing.
- Reachable hang: host installs a reactor + watch_shutdown (the Linux CLI's signalfd arm, ds-cli/src/shutdown.rs:98 — it never calls set_shutdown_flag on this path), enables the multithread executor, joins a nursery whose gate-passing children loop forever. SIGINT wakes the signalfd; nobody polls it mid-batch; the loopers never fire their doors; exec_batch blocks forever. The sequential executor cuts at the first quanta. The stop-bound contract (one beat plus one quanta) silently assumes the flag door.
- enable_multithread_executor has no CLI caller yet, so this hangs the embedding shape and the first integrator (slice 164-5's CLI opt-in) on the flagship platform.

Next slice
- Give the pump a host-side shutdown probe: extract a poll closure (or an Arc flag the reactor path also flips) before dispatch and call it next to the flag-door read; or make the Linux signalfd arm also arm a flag twin. Either way the stop bound regains its second source.
- Pin: reactor-only host, a looping batch, the signalfd wake (or the probe's stand-in), asserting the join returns bounded; the flag-door pin already stands.