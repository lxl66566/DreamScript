---
id: ref-self-assign-trap
description: A Ref-typed var self-assignment traps the VM (reference 0 names no heap object); the placement decs the word it re-stores
status: done
priority: 1
type: task
tags: [M3, S, correctness, corpus-found]
assignee: r2o
created_at: 2026-11-29T13:38:58.156257481Z
updated_at: 2026-11-29T14:10:00.000000000Z
done_at: 2026-11-29T14:10:00.000000000Z
---
Found 2026-11-29 by the real-program corpus (lane r2h, reproducible on pristine main): a Ref-typed var SELF-ASSIGNMENT traps the VM. Minimal repro: `var out = "seed"; out = out; println(out)` — the run answers `trap: reference 0 names no heap object`; the same misfire walks one aliasing read (assigning through a second binding that read the first). Scalars and the `x = f(x)` shapes are fine, so the seam is the self-assignment's own dup/drop placement over a Ref word: the placement likely decs the old value before (or beside) re-storing the same reference, leaving the slot's count spent while the re-stored word still points at the freed object (reference 0 = the freed slot).

Expected behavior: a self-assignment keeps the value alive (Perceus: the read side of the assignment needs the dup on the same word the store will own); the trap is a miscompile, not a ruled refusal. Probe the emitted instruction sequence for the scalar vs Ref shapes to pin where the dec lands, fix the placement (crates/ds-lower, the dup/drop placement over assignments — func/ownership.rs's placement walk), and pin the e2e: the direct self-assignment, the aliasing-read variant, and the scalar twin staying green.

Done 2026-11-29 (lane r2o): the placement pinned the misfire exactly — `out = out` over a Ref word emitted a lone `Rc(Dec)` over the var's own word (the replacement release decs the word the RHS read still occupies; the re-store is the in-place no-op), leaving the slot a spent count. The release now subtracts the incoming value's word addresses (a self-store replaces nothing: no count, no claim, no hook) at both store sites (`assign_value`'s plain and claim branches, the field-terminated place tail), and the union widen path keeps its self-spend no-op beside the struct path's transfer rule. Pins: the placed sequence (no rc op at the store, the one dec at the call's flush) and the run-level suite (direct, aliasing-read, scalar twin, struct/union/field spans, the deinit var firing no hook, the loop rollover, the last-use drain).