---
id: dev-shutdown-door
description: "ds dev exits on the default SIGINT disposition: no shutdown door, so the VM never drops and the dev-served program's spawned children survive Ctrl-C as orphans"
status: in_progress
priority: 1
type: task
tags: [ds-cli, dev, shutdown]
assignee: r16proc
created_at: 2026-12-12T21:20:58.686690636Z
updated_at: 2026-12-12T21:23:16.585164067Z
---
Found by lane r16-cli (2026-12-13) reviewing the dev session's teardown faces. `Command::owns_shutdown_door` (`crates/ds-cli/src/main.rs`) arms the host's shutdown door for `ds run` and the `ds test` re-entry only — `ds dev` is absent, so SIGINT/SIGTERM keep the default disposition and the process dies at the kernel's hand. The module doc spells the shape as intended ("the loop ends only when the process is killed"), but the consequence is not the run face's: `ds run`'s shutdown trap unwinds the drive, the VM drops, and the process surface's sink drop kills-and-reaps every still-running child (the ds-vm proc contract: "a close of a still-running child kills and reaps it, so a dropped VM leaks neither"). A dev session serving a program with spawned children loses that teardown — Ctrl-C orphans the children (they re-parent to init and keep running), and any held state dies un-reaped.
Fix direction: add `Dev` to `owns_shutdown_door`, install and arm the `ShutdownWatch` in `dev()` (the block must precede the body thread, which main.rs already arranges for door owners), and per hot window check `signals.exit_code()` (plus map the armed door's `Trap::Shutdown` in `DevSession::finish` to a silent cut, not a trap report) before tearing the session down gracefully — the VM's drop then runs the child kill-and-reap the run face answers. The single-shot round inherits the run shape directly.
Pin sketch: a dev --hot session whose program spawns a sleeper (`process` surface) and a test that SIGINTs the dev child and asserts the sleeper is gone (no orphan pid) within a bound; a second pin asserts the exit code reads 128+signum.
