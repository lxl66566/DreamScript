---
id: jit-tier2-entry-promotion
description: Vm::run never enters a compiled page; only call sites route there, so fully-compiled mains show zero speedup; add the entry check
status: done
priority: 1
type: task
tags: [perf, jit, tier2]
created_at: 2026-12-08T21:00:09.360287737Z
updated_at: 2026-12-08T22:08:44.675812874Z
done_at: 2026-12-08T22:04:12.970179171Z
---
## Measured evidence (lane/perf-survey, 2026-12-09, harness over the `ds run` chain in /tmp/tier-ab, exclusive flock, release checked profile, 7-rep wall medians; whole-process callgrind Ir, one pass per tier)

The word-1 seam routes to pages only from interpreted call sites: every `word1::call` entry lives in the CALL/CALLT/CALLS/CALLG and native-call arms of `crates/ds-vm/src/vm/execute.rs`, and `Vm::run` entering a flipped function still dispatches its interpreted body. Measured directly: loops-arith and float-loop mains (stripped modules) compile 1/1, yet tier 1 against tier 2 answers loops-arith 853.9 against 855.4 ms and float-loop 642.7 against 642.4 ms — zero realized speedup on fully-compiled bodies. The same Lehmer loop placed inside a callee that main calls once (hotcall synthetic) answers 616.9 against 54.9 ms, an 11.2x wall ratio, because the CALL seam reaches the page and the whole 10M-iteration loop then runs compiled.

Callgrind pins the ratio on the same shape (whole-process Ir, one pass per side): tier 1 answers 12,003,524,419 Ir of which `Vm::execute` plus `write_slot` alone hold 11,700,010,518 (8,700,010,458 + 3,000,000,060; about 1,170 Ir per iteration on the checked profile), while tier 2 answers 1,623,841,129 Ir of which the compiled page's anonymous code region holds 1,320,024,516 (about 132 Ir per iteration over the same loop) and the tier-2 install's own lowering-plus-compile costs about 20M Ir (native install median 0.02-0.06 ms) — an 8.9x Ir ratio on the loop body and the 11.2x wall ratio beside it. Against the committed wall-clock table (loops-arith 10.6x of C, float-loop 22.8x of C), a compiled loop body lands near C: this is the whole tier-2 win the coverage work has been waiting to realize, blocked at the entry.

## Root cause

No entry promotion. The H1.5 tiering-door ruling (2026-12-04) ordered loop-body OSR first with whole-body promotion generalizing the same machinery later; the call-site seam landed, the entry face did not.

## Suggested slices

The frame-entry path checks the entered function's descriptor word 1 and enters the page through the same entry contract and facts rows the call seam uses (the entry stencil, the trap record, the observation shim and the back-edge stop door already bound page-resident loops). Either a drive-entry check (small, no OSR) or the ruled loop-body OSR route; the drive-entry check is the smaller slice and covers whole-body promotion for entry-called functions, with OSR still open for mid-frame promotion.

## Acceptance

A tier-pair leg pins `vm.run` of a flipped function answering identically; a callgrind census over the same body shows the interpreted dispatch Ir collapsing to the entry's own cost; the hotcall-shaped A/B keeps its ratio from the entry instead of only the callee hop; the stop-door legs cover a loop entered as the page's body; the switch-off drive stays byte-identical.

## Closed as absorbed (2026-12-09, machine-made, lane-clit2 bookkeeping)

The substance landed inside jit-tier2-module-granularity's ruling: the root-entry door rides `run_budgeted` (commit f34c40ad on lane/tier2-gran) — the drive entry stages the entry frame's parameters into the outgoing-argument area and enters the flipped page through the existing `word1::call` seam, the drive-entry-check shape this card's slices named the smaller route, disengaging under the debugger and the batch pump's cargo door, refused or unflipped entries keeping the interpreted dispatch byte for byte. Acceptance evidence: the new tier_switch legs pin a flipped entry answering tier-1 identically (mixed module, mixed-boundary trap), and the granularity lane's before/after sweep answers loops-arith 855.5/159.1 ms and hotcall 617.3/54.9 ms through the root entry with identical digests across every tier pair. The interpreted-dispatch Ir collapse and the stop-door coverage ride the same landing's pins; the switch-off drive keeps the one-way byte-identical pins. Mid-frame OSR stays out of scope here (the slices already named it a separate route).
Closed by absorption: the granularity ruling (2026-12-09) added the run_budgeted root-entry door — Vm::run's entry rides its page behind the existing seam, debugger and cargo doors excepted — so this card's named mechanism landed inside 8a527438; the residual faces (fiber spawn entries interpreting, per-page pool ctx re-covering on hops) live on jit-tier2-real-body-faces and the granularity card's Next slice.