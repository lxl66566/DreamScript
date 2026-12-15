---
id: dev-shutdown-door
description: "ds dev exits on the default SIGINT disposition: no shutdown door, so the VM never drops and the dev-served program's spawned children survive Ctrl-C as orphans"
status: done
priority: 1
type: task
tags: [ds-cli, dev, shutdown]
assignee: r16proc
created_at: 2026-12-12T21:20:58.686690636Z
updated_at: 2026-12-12T21:52:45.240492731Z
done_at: 2026-12-12T21:52:45.240492731Z
---
Found by lane r16-cli (2026-12-13) reviewing the dev session's teardown faces. `Command::owns_shutdown_door` (`crates/ds-cli/src/main.rs`) arms the host's shutdown door for `ds run` and the `ds test` re-entry only — `ds dev` is absent, so SIGINT/SIGTERM keep the default disposition and the process dies at the kernel's hand. The module doc spells the shape as intended ("the loop ends only when the process is killed"), but the consequence is not the run face's: `ds run`'s shutdown trap unwinds the drive, the VM drops, and the process surface's sink drop kills-and-reaps every still-running child (the ds-vm proc contract: "a close of a still-running child kills and reaps it, so a dropped VM leaks neither"). A dev session serving a program with spawned children loses that teardown — Ctrl-C orphans the children (they re-parent to init and keep running), and any held state dies un-reaped.
Fix direction: add `Dev` to `owns_shutdown_door`, install and arm the `ShutdownWatch` in `dev()` (the block must precede the body thread, which main.rs already arranges for door owners), and per hot window check `signals.exit_code()` (plus map the armed door's `Trap::Shutdown` in `DevSession::finish` to a silent cut, not a trap report) before tearing the session down gracefully — the VM's drop then runs the child kill-and-reap the run face answers. The single-shot round inherits the run shape directly.
Pin sketch: a dev --hot session whose program spawns a sleeper (`process` surface) and a test that SIGINTs the dev child and asserts the sleeper is gone (no orphan pid) within a bound; a second pin asserts the exit code reads 128+signum.
Ruling (machine-made, 2026-12-13, lane r16-proc): the door landed as the sketch spelled - `Dev` in owns_shutdown_door, ShutdownWatch installed before the session stands and armed on its VM, DevSession::finish mapping Trap::Shutdown to a silent cut (the loop keeps watching, only the served session closes), and the first round plus every hot window checking signals.exit_code() so the die split's exit code answers; the session's drop then runs the sink kill-and-reap, the run face's teardown contract. Pins (dev_hot shutdown_door, linux): hot and single-shot sessions serving a program whose proc face spawned a marker-writing sleeper - SIGINT answers 130 and the sleeper's /proc entry is gone, and both pins red on the unfixed tree (the default disposition carries no exit code). The ctrl-c-during-a-reload-round pin is ruled unreachable deterministically: racing a signal into a compile window is sleep-dependent ordering, the shape the proc pins ban - the hot-window and single-shot cuts carry the face.
