---
id: rev-b6-impl
description: "B6 implementation: buffered-candidate trial deletion with shadow counts, entirely inside Objects, flags bit 0 as the candidate marker"
status: in_progress
priority: 2
type: task
tags: [review, correctness, memory]
assignee: lane-e2
created_at: 2026-11-29T20:52:13.590039109Z
updated_at: 2026-11-29T21:11:29.059845001Z
---
Adjudicated design (lane-a report, 2026-11-30): per-Objects candidates: Vec<u32> plus allocs_since_scan; RcHeader.flags bit 0 marks a buffered candidate (bits 1-31 stay reserved for the weak-ref hook). Eligible kinds are exactly the Object variants whose free() extracts Ref words (List, Map, Closure, Cell, Chan, Arena); Str/Bytes never buffer, keeping pinned intern rows out. Hook sites: Objects::dec after a dec that does not hit zero (rc.rs:247) and the cascade child-dec loop's survived branch (rc.rs:391-401). Trigger from Objects::alloc when allocs_since_scan >= 8192 or candidates > 1024 and the buffer is non-empty. Collection pass: shadow sim map seeded from real counts, walk owned Ref children read-only with the same extraction free() uses, external words (outside the set or foreign-owned) are witnesses; garbage = sim==0 at fixpoint; free() them with the cascade child-dec loop skipping decs whose target is in the garbage set (today that state panics at rc.rs:397; keep the strict panic for all non-collector cascades). Survivors just clear the flag and may re-buffer later; no restore phase, which is why shadow beats destructive trial deletion here. Host opt-out as Vm::set_cycle_collection(bool) for pin determinism, no env var. Invariants held: counts only mutate in the owning heap, foreign words are witnesses, claim-ledger counts keep frame-owned members alive, chan/deinit hooks ride the existing fires queue; deinit order inside a cycle is unspecified but deterministic, one sentence owed in reference.md. Tests: self-cycle, box-list cycle, closure-capture cycle, chan-fact cycle collected once at the next door, frame-held partial cycle survives, cross-fiber boundary negative test, heap-mirror fuzz extended with cyclic shapes, PINS re-run.
