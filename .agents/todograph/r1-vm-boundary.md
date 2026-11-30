---
id: r1-vm-boundary
description: B6 KSTR borrow on an unpinned row; B7 wild-Ref str_content; B8 HUP/ERR dropped; B9 no flush before a read; B13 off-Linux proc_read blocks; R4 the fmt gate glob
status: in_progress
priority: 1
type: task
tags: [review-2026-12-01, vm]
assignee: lane-d
created_at: 2026-11-30T21:40:55.769606477Z
updated_at: 2026-11-30T21:41:46.273713605Z
---
Lane r1-vm (sp-d), worktree wt/r1-vm, branch lane/r1-vm.
Review source: docs/reviews/2026-12-01-full.md items B6, B7, B8, B9, B13, R4.
- B6: crates/ds-vm/src/vm/site.rs:757-776 - a KSTR_BORROW hit on an entry whose pinned is false (first load went through claim, pinned = !claim) returns the id after content-check only, while the intern row holds no count; when the claimant drops to zero the borrow reads a freed/reused id. Fix: a hit with pinned false falls back to intern_borrow. Contract: execute.rs:590-596 and the KstrId docs.
- B7: crates/ds-vm/src/vm/value.rs:466 - str_content indexes &pool[id.fiber().index()] directly; a host-planted wild Ref panics instead of trapping. Route through the same get().ok_or(Trap::UnknownObject) the object/heaps.rs face uses.
- B8: crates/ds-vm/src/vm/wait.rs:627/:651 - the net wake filter reads only event.read / event.write while the proc arms already accept hup (:575/:601). An RST peer reports only ERR/HUP, the event is dropped, and level-triggered ERR spins wait_world to a fake timeout. Add hup/err to both arms; regression test with a listener force-closing (SO_LINGER 0) or the closest unit-level pin if the loop is mockable.
- B9: crates/ds-vm/src/native/sink.rs:251 - print writes stdout through a LineWriter that flushes only on newline, so print("name: ") + read_line() hangs with no output. RULING: flush at the entry of the input-reading natives, not per print (keeps hot print loops unflushed).
- B13: crates/ds-vm/src/native/proc.rs - Procs::read is one bare read; off-Linux a quiet child blocks it forever and the stop flag is unobservable. Mirror proc_wait's switchable polling behind cfg for the non-Linux path; Linux behavior unchanged; compile-gated pins only.
- R4: .github/workflows/ci.yml:116 - the fmt gate's single-level globs miss conformance/packages/** (22 files) and benchmarks/startup/*.ds while claiming every .ds. Switch to git ls-files (or globstar) and emulate the command locally to verify the file set.
Verify: flock -s /tmp/myflock.lock timeout-bounded nextest -p ds-vm -p ds-rt -p ds-cli; targeted regression test per fix where practical.
