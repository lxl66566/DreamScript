---
id: r19-audit4-round
description: "Fresh audit round r19 (runtime memory): ds-rt heap/rc/arena/chan, vm death paths"
status: done
priority: 2
type: task
tags: [audit, memory]
assignee: r19audit4
created_at: 2026-12-14T20:43:01.873164255Z
updated_at: 2026-12-14T20:54:06.455897362Z
---

## Findings (fixed on this lane)

- P2 `run_cascade`'s fire stamp flag was loop-sticky: after the first fire-queuing death every later dying object bumped `fires_stamp` without queuing a fire, paying one no-op drain per dispatch boundary (`crates/ds-vm/src/object/rc.rs`).
- P1 `release_pooled_fiber` and the spawn-reuse recycle door skipped the post-pass intern-pin release: `teardown_fiber`'s second hook pass re-pins canonical copies and the doors never dropped them, holding the copies in a Dead slot's store until the next death door (`crates/ds-vm/src/vm/fiber.rs`, `drain_worker_exit_fires` was the pattern's one correct door).
- P1 the owning-container construction (`cell_new`) answered a refused span without queueing the minted hook fact, stranding the payload's deinit — the staging spent the claim, so no frame drop site owns it; every other refusal door of the mint family queues through `queue_refused_fire` (`crates/ds-vm/src/vm/cell.rs`).
- P1 two diag tripwire fixtures were stale against the claiming-intern pin (adc045997): a KSTR claim's dec no longer frees, so `a_dec_naming_a_freed_object_traps` and `a_native_body_freeing_its_staged_word_dies_at_the_funnel` had been failing-red silently under `--features diag` since the pin landed; both now build a count-owning `StrCat` word (`crates/ds-vm/tests/rc_diag.rs`, `crates/ds-vm/src/object/diag_tests.rs`).

## Verified clean

- ds-rt heap/rc/arena/guard/reference: the split dec, the pool tombstone, the LIFO mark discipline, the collector's shadow-count pass and candidate-mark lifecycle.
- Death paths: die_current / cancel_current / release_pooled_fiber / child_death_walk / drain_worker_exit_fires / the word1 root death boundary — claims, pins, kstr rows, arena in the contract order on every door.
- Chan: the deadline twins' deregister double-door (win/loss/cancel), the lease discipline, the close sweep, the drain-then-closed rule, the none-passes-unwrapped wake.
- Claims ledger: saturating release, take_all_except's id-space return, the foreign gate's exact-ownership refusal.
- Fork pool: stage_plan/stage_apply copy-in balance, the fires lane homecoming, the sendability gate.

## Deferred observations (by design, recorded here only)

- A hook firing during a teardown pass can queue new fires after the pass's last take; they wait on the slot's next door (the fire-post guarantee's pool-slot drain), not lost.
- The rc underflow/overflow/dispose-once tripwires exist under the `diag` feature only (default off); the corpora gates run diag-armed.
