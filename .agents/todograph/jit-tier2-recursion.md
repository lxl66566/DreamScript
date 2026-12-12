---
id: jit-tier2-recursion
description: "fib (103x of C) refuses wholesale: call cycles never compile; compile self-recursion with a depth guard tripping to the interpreted drive"
status: done
priority: 2
type: task
tags: [perf, jit]
assignee: lane-t2rec
created_at: 2026-12-08T21:00:15.590587909Z
updated_at: 2026-12-09T21:19:31.077761253Z
done_at: 2026-12-09T21:19:31.077761253Z
---
## Measured evidence (lane/perf-survey, 2026-12-09, harness over the `ds run` chain in /tmp/tier-ab; wall ratios from benchmarks/README.md 2026-12-09)

fib is the suite's largest C-baseline gap: 824 ms against C's 8 ms, 103x (2026-12-09 table). The tier-2 writer refuses it before its call shape matters: on the stripped fib module (main plus fib), main compiles but `fib` answers `Refused::Callee` — the writer refuses whole call cycles because a compiled cycle would grow the host stack unbounded (word1-calls' cycle rule), and naive recursion is the most common real-world cycle. The per-call machinery tier 2 otherwise covers (plain calls, checked arithmetic, branches, one-word returns) is exactly fib's body, so the 103x kernel is one ruling away from the tier's reach.

## Root cause

Cycle refusal is wholesale: any function participating in a static call cycle refuses, including self-recursion where the interpreter's stack limit is the only bound needed.

## Suggested slices

Compile self-recursive (and eventually mutually recursive) bodies with a depth guard: the page counts its own hops in the existing frame metadata (the elision counter already rides the entry ABI) and trips to the interpreted drive past a bound, where tier 1's own value-stack limit keeps the honest StackOverflow trap. The trap-report chain machinery already renders mixed compiled-interpreted chains, so the fallback position is faithful. Mutual cycles can stay refused in the first slice.

## Acceptance

A tier-pair leg pins fib(34) answering identically compiled and interpreted; a near-limit leg pins the trap tier 1 raises at the same depth (or names the divergence the compiled-chain ruling already accepts); the wallclock fib row moves materially under the tier switch with entry promotion landed; the 1e5-hop self-tail legs stay green.

## Ruling (2026-12-10, machine-made, lane t2rec): the guarded hop runs on fresh C frames, not the caller's scratch window

The plain self-call cannot carve its child from the caller's scratch array: the whole recursive chain would live in the one seam buffer (71 words), so the depth would stop at two or three levels and fib(34) would trip before any win. The per-level frame therefore moves off the buffer onto the host stack: the writer admits a len-1 plain self-loop and compiles each plain self site as a two-stencil paste. `rec_gate` tests the frame's hop counter (the elision register `r8`, the entry ABI's fifth argument, cleared once at the entry and bumped by the hop) against the baked bound [`ds_abi::word1::REC_DEPTH_BOUND`, 128]; under the bound the following `rec_hop` paste takes the call: one fresh `SCRATCH_SLOTS`-word frame below the host stack pointer, the child's record words stamped (the entry's work: kind/link/edges cleared, the context forwarded, the caller row), the hop counted into the frame's counter, and the callee's body entered past its entry (the tail transfer's skip). Over the bound the gate calls the context's new `REC_TRIP` shim, which runs the callee interpreted through `Vm::call_hosted` and marshals the answer into the site's destination slot; a hosted trap rides the existing `HostedTrap` face (kept reentry rows), so the mixed chain renders where tier 1's report would. The bound's arithmetic: 40 nested hosted drives (the seam's own reentry limit) times 128 hops times a ~0.6 KB frame stays inside the 8 MiB host stack. Named divergences (all under the compiled-chain rulings): a near-limit guarded run answers the hosted seam's own `ReentryOverflow` where tier 1 answers `StackOverflow` (the compiled prefix pushes no value-stack frames, so tier 1's limit alone cannot bound the chain); the guarded chain's middle report rows truncate at the seam buffer's edge (the existing link-outside-buffer degradation); the row's elision high half mixes the chain's hops with tail hops. Mutual cycles stay refused in this slice. A new C stencil is strictly required: the task brief's "no new stencil" assumption does not hold, because per-level host-stack frames need a stack-moving calling stencil and no existing stencil moves the stack around a body entry.
## Landed (lane-t2rec, 2026-12-10, worktree r1-t2rec branch lane/t2-recursion): guarded self-recursion compiles, acceptance met

The len-1 plain self cycle compiles under the depth gate; mutual cycles stay refused (the cycle walk admits only members.len() == 1). Legs: tier_pair_fib_thirty_four_answers_identically (fib(34) = 5702887 identical both tiers), tier_pair_guarded_self_recursion_answers_identically (n 0/1/2/10/20), tier_pair_the_mixed_chain_answers_identically (spin(1000) answers 1000 through 7 trip cycles), tier_pair_the_near_limit_run_traps_honestly_on_both_tiers (off: StackOverflow; on: ReentryOverflow { depth: 41, limit: 40 } on a wide host stack), all 1e5-hop self-tail legs green; 1057 tests across ds-abi/ds-jit/ds-vm pass, clippy clean. Wallclock fib(34) row (release ds run, whole-process medians of 5, flock -x): off 812 ms vs on 113 ms, 7.2x; the compute itself (minus ~100 ms process/compile overhead) is roughly 50x.

Confirmed faces beyond the ruling (machine-made, 2026-12-10): (1) the near-limit face needs a host stack the nesting fits — the trip rides the calling thread stack, about REC_DEPTH_BOUND x 0.6 KB per nested drive, so on a 2 MiB test-worker thread the chain dies on the guard page around 10 nested drives before the seam reentry bound (40) can trip; the CLI main-thread face (8 MiB) holds and the leg pins the bound on a wide thread. A host-stack headroom check in the trip path would make the bound honest on any thread size — follow-up card if this matters outside tests. (2) The trip subtree runs wholly interpreted per trip while the drive's own calls re-enter compiled pages (the mixed chain), so a guarded chain at depth d spends about d/129 value-stack frames, and the honest bound is the seam reentry limit, not tier 1 value stack. (3) The two new calling stencils forced build flags -ffixed-rbx/r12-r15/rbp -mno-red-zone (terminal computed gotos drop epilogues; the frame must be asm-bracketed) and the hop body call must pin its child argument to a fixed clobbered register (rdx) or GCC spills the elision register around the block and the tracked rsp ledger unbalances the extraction. Debug-protocol hazards recorded in the stencil comments.
