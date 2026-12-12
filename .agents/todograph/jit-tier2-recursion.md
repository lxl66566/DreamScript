---
id: jit-tier2-recursion
description: "fib (103x of C) refuses wholesale: call cycles never compile; compile self-recursion with a depth guard tripping to the interpreted drive"
status: open
priority: 2
type: task
tags: [perf, jit]
created_at: 2026-12-08T21:00:15.590587909Z
updated_at: 2026-12-08T21:00:15.590587909Z
---
## Measured evidence (lane/perf-survey, 2026-12-09, harness over the `ds run` chain in /tmp/tier-ab; wall ratios from benchmarks/README.md 2026-12-09)

fib is the suite's largest C-baseline gap: 824 ms against C's 8 ms, 103x (2026-12-09 table). The tier-2 writer refuses it before its call shape matters: on the stripped fib module (main plus fib), main compiles but `fib` answers `Refused::Callee` — the writer refuses whole call cycles because a compiled cycle would grow the host stack unbounded (word1-calls' cycle rule), and naive recursion is the most common real-world cycle. The per-call machinery tier 2 otherwise covers (plain calls, checked arithmetic, branches, one-word returns) is exactly fib's body, so the 103x kernel is one ruling away from the tier's reach.

## Root cause

Cycle refusal is wholesale: any function participating in a static call cycle refuses, including self-recursion where the interpreter's stack limit is the only bound needed.

## Suggested slices

Compile self-recursive (and eventually mutually recursive) bodies with a depth guard: the page counts its own hops in the existing frame metadata (the elision counter already rides the entry ABI) and trips to the interpreted drive past a bound, where tier 1's own value-stack limit keeps the honest StackOverflow trap. The trap-report chain machinery already renders mixed compiled-interpreted chains, so the fallback position is faithful. Mutual cycles can stay refused in the first slice.

## Acceptance

A tier-pair leg pins fib(34) answering identically compiled and interpreted; a near-limit leg pins the trap tier 1 raises at the same depth (or names the divergence the compiled-chain ruling already accepts); the wallclock fib row moves materially under the tier switch with entry promotion landed; the 1e5-hop self-tail legs stay green.
