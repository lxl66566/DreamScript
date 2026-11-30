---
id: r1-check-semantics
description: P0-3 `?` in a unit-return body is a silent no-op; B4 self.file leaks; B5 literal tables drifted; C3 weak diagnostics; B12 facts underflow; C2 conversions
status: in_progress
priority: 0
type: task
tags: [review-2026-12-01, check]
assignee: lane-c
created_at: 2026-11-30T21:40:50.324238573Z
updated_at: 2026-11-30T21:41:46.26010627Z
---
Lane r1-check (sp-c), worktree wt/r1-check, branch lane/r1-check.
Review source: docs/reviews/2026-12-01-full.md items P0-3, B4, B5, C3, B12, C2.
- P0-3 RULING (manager): compile-time refusal. `?` inside a body whose declared return is () has nowhere to propagate: the checker must refuse (pick or mint the right code per docs/en/errors.md), naming the failure members and suggesting is-narrowing, the unwrap family, or a failing return type. Sweep ambient.ds bodies, examples, and conformance for existing `?`-in-`() ` uses and fix them to explicit handling.
- B4: self.file leaks on early return - crates/ds-check/src/type_of/solve.rs:229-247 and type_of/pattern.rs:959-968 store self.file into a local then `?` past the restore. Replace the hand-written save/restore with a with_file-style guard across the checker (rg for the same discipline), and pin the cross-file shadow (type/tag resolution reading the enum-decl file's tables after an early return).
- B5: integer-literal word tables drifted - import.rs:183-191 accepts 0X/0B/0O and folds the sign; type_of/mod.rs:1832-1839 accepts lowercase only. RULING: uppercase prefixes are valid; extract one shared word walker both call, so ConstFact::of_literal answers identically and `pub const A = 0XFF` binds across packages.
- C3: println(42) (DS2001) gains a str(42)-style suggestion when the single argument is show-able (parity with the "a" + 1 suggestion); {"a": 1} (DS1001) names the map[string,int]() + set spellings. Follow docs/en/errors.md wording conventions.
- B12: crates/ds-lower/src/func/facts.rs:71/:88 build (0..len - 1) before the empty-path early-out at :97 - debug panic / release OOB when a replayed linked generic body carries a written `for comptime` loop and facts are read outside. Hoist the empty-path out above both ranges.
- C2: add int.to_float (total, exact) and float.to_int to crates/ds-stdlib/ambient.ds. RULING: float.to_int answers int | none on NaN/out-of-range (no trapping twin this round), mirroring the existing option-face members; regenerate the ambient artifacts the way the prior chore(stdlib) regen commits did, in the same commit.
Verify: manual repro of P0-3/B5 before/after; flock -s /tmp/myflock.lock timeout-bounded nextest -p ds-check -p ds-lower -p ds-stdlib -p ds-cli.
