---
id: repl-interrupt-step-budget
description: "Ctrl-C while a submission computes abandons that submission: the VM's quanta door answers `Trap::Interrupt` and the session's signal route raises it — the Windows console-control arm stays open"
status: done
priority: 3
type: task
deps: [replaudit-residuals]
tags: [vm, repl]
created_at: 2026-12-04T21:05:54.82322768Z
updated_at: 2026-12-05T14:40:00Z
---

## Current state

Closed 2026-12-05. At the prompt Ctrl-C is an event the session survives (the line editor's own `Interrupted`, or the piped read's EINTR); while a submission computes, the process's `SIGINT` handler raises the flag the drive's quanta door consumes, the round answers `Trap::Interrupt` and rolls back exactly a trap's way, and the session returns to its prompt. A runaway submission is no longer unrecoverable.

The card opened on the boundary the module doc named: the VM's drive held no observation point of its own, so Ctrl-C mid-compute killed the process and the session text died with it. Both halves landed; see Landed.

## Direction

The observation point is the VM's per-drive door sequence (the execute observation's quanta doors): one more door reading a flag the host arms from its signal handler lets the drive stop like a trap, and the REPL's existing trap rollback — the drain firing the partial run's deinits exactly once, the resume re-park — gives the session the recoverable answer for free. The session routes the signal to the flag while a submission computes; a host that arms nothing keeps today's behavior. The route is not interactive-only after all: the pins drive the signal into a piped session, so the host face is the process's, not the terminal's.

## Landed

`Vm::set_interrupt_flag(Arc<AtomicBool>)` arms the door (default unarmed: one None test per quanta, no other change on any host's drive). The observation rides the existing quanta sequence inside the dispatch loop beside the shutdown door, so both observation points read it — the taken backward branch and the CALLT/CALLTG tail transfer — at the shared `FUEL_QUANTA` countdown: the granularity is one quanta of the running fiber's own edges (a loop iterating faster than 16,384 edges still answers within one quanta), never mid-instruction and never at a park. The read is a relaxed `swap(false)`: the door is the host's pulse, so one raise abandons one drive and the next drive of the same VM runs as ever, and nothing latches — no message, no exit code, no shutdown observation, no nursery flag. The shutdown cut and a teardown walk both outrank it.

The new cause is `Trap::Interrupt`, rendered by the CLI's `describe_trap` beside `Trap::Shutdown` and matched by no other variant: the interrupted drive keeps its frames for `Vm::backtrace`, its deinit hooks fire exactly once at whichever release door closes them (`Vm::release_interrupted`, or the next run's reset door), and the fiber is not resumable where it stands. That is exactly the shape `Session::execute`'s `Err(trap)` arm already answers — `Vm::repl_rollback` at the parked pc plus the committed-text rollback.

The host route landed 2026-12-05 in `crates/ds-cli/src/repl/interrupt.rs`, with no crate added: a bare `unsafe extern "C"` declaration of the C library's `signal` and an `extern "C" fn` handler. The handler is async-signal-safe by construction — one arming load and one relaxed store into the `Arc<AtomicBool>` the drive already polls, no allocation, no printing, no lock; the flag lives in a `OnceLock` installed before the handler so the handler's read never waits on an initializer, and every VM the session builds (`Session::fresh`) holds a clone, so a rebuilt frame stays abandonable. The handler stays installed for the process's life; the line editor swaps in its own `SIGINT` handler per read and restores the saved one, so the route is the handler standing exactly while a submission computes. Only an arming bit differs between the prompt and compute: `arm` clears any stale pulse and opens the window, `disarm` closes it and clears an unread pulse, so a Ctrl-C at the prompt keeps its existing `Interrupted` meaning and cannot leak into the next submission's drive.

The round's presentation: `Trap::Interrupt` prints one `^C the submission was interrupted` line (stderr) instead of a trap report, then takes the same `repl_rollback` the other traps take, and `Session::submit` answers a new `RoundEnd::Interrupted` that the drive does not count as a failed round — an interrupted submission is the host's event, never a program failure, so a piped session's exit status stays clean exactly as an interactive session's does.

Pinned in `crates/ds-vm/tests/interrupt.rs` (a raise from another thread, the fuel bound answering `OutOfFuel` instead of hanging a missed door): the back edge's trap with the kept frame's hook firing exactly once at the release door and the same VM driving a later entry clean, the tail transfer's trap, and the unarmed drive burning its budget as ever. Pinned in `crates/ds-cli/tests/repl.rs` (unix, the harness sends the signal itself, no TTY): a submission that prints and then loops forever answers the raise, the session survives and the next queued submission answers normally, and the exit status is the clean one; a raise with nothing computing leaves the session untouched and the next submission answers as ever.

## Residuals

- The Windows arm stays open: its Ctrl-C is a console-control event (`SetConsoleCtrlHandler`), a different mechanism from a Unix signal, and no Windows host has a route yet. A Windows pin needs its own test shape (the console handler is installed and driven in-process, not delivered by `kill`).
- The arming is a submission window, not a drive window: a submission parked on a world op (`in_flight`) is not armed, because its continuation runs through the pump between reads rather than a compute window the user waits on. Arming the pump's drive would need its own presentation decision.
