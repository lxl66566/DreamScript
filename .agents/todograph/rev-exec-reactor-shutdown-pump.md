---
id: rev-exec-reactor-shutdown-pump
description: "Review: the batch pump sources shutdown from the flag door only; a reactor-interest wake (Linux CLI signalfd) never stops a running batch"
status: done
priority: 2
type: task
deps: [164-3]
tags: [M5, executor, review]
assignee: lane-exec4
created_at: 2026-12-01T23:48:39.637699429Z
updated_at: 2026-12-02T04:33:23.14301508Z
done_at: 2026-12-02T04:33:23.14301508Z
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
Landed 2026-12-02 (lane-exec4, commit 79e139e2 on lane/ex4): the poll-closure shape — ship_frame_batch hands exec_batch the host's reactor driver (&mut dyn Reactor) for the batch's duration (the host drive is parked inside the join, so the borrow is exclusive) and the pump drains the reserved shutdown token zero-timeout beside the flag read, each beat. The drain is one shared helper (reactor::poll_shutdown_wake) that observe_shutdown_door now reuses too; level-triggered drivers keep the wake readable for the drive's own drain after the batch lands. Pin added: the_reactor_wake_cuts_a_running_batch (ds-vm tests/multithread_executor.rs) — a test-shaped reactor answering the reserved token (cross-platform stand-in for signalfd), no flag door, two looping children, the wake landing mid-batch; the join returns bounded with the flag pin's exact shape (Failed Cancelled/Cancelled, shutdown_observed, both fibers and nursery Dead). Flag twin on the Linux signalfd arm was rejected: the arm owns no thread to flip the twin mid-batch and a sigwait twin would race the fd for the siginfo; the engine-side probe fixes every embedding shape, not the CLI alone.