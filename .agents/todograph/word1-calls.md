---
id: word1-calls
description: "The word-1 writer's call lane: intra-module calls to compiled callees landed; the chained remainders recorded"
status: open
priority: 1
type: task
created_at: 2026-12-04T05:24:14.959241583Z
updated_at: 2026-12-04T05:24:14.959241583Z
---
# Word-1 calls: the writer's covered subset over plain intra-module calls

The H1.5 landing order's third step (the first x86-64 word-1 writer, 996d3dfa) refused every call; this lane grew the writer's subset to `Ins::Call` over a compiled callee in the same module.

## Landed 2026-12-04 (this card's landed half)

- The 34th stencil `s_call` (crates/ds-jit/stencil/x86_64.c): the page-to-page plain call. Contract: the callee page answers with its entry pair standing (`r10` the answer word's address, `r11` its own scratch base), the caller's `ans` spills to the slot beside the answer word, and the restores ride the callee-left `r10` with writer-patched raw byte offsets (DSTOFF/BASE). A hole-immediate on the caller's base would fold with the region offset under gcc's constant algebra, which the extraction cannot patch — the spill-beside-answer design is load-bearing, not stylistic.
- `word1::compile_module` (crates/ds-jit/src/word1.rs): deterministic callees-first DFS over the module's static Uop-call edges; refusal propagates to callers; a call cycle refuses the whole cycle so the interpreter's stack limit still traps (a compiled cycle would grow the host stack unbounded).
- The loader seam compiles the module as one unit behind `Vm::enable_tier2`.
- Pins: page-to-page chain and refusal-propagation tier-pair legs (crates/ds-jit/tests/differential.rs), entry-flip and cycle pins (crates/ds-vm/tests/tier_switch.rs), writer-seam pins (crates/ds-jit/tests/word1.rs).

## Chained remainders, in headroom order

- String/tag/heap words: the KSTR hole patches to the owning fiber's `intern_borrow` call (the H1.5 invariant), so LoadStr/TagNew/RC need a fiber-reachable patch source the page does not hold yet.
- Native and generic callees from inside a page: a re-entry stub that constructs a tier-1 frame and bounces into the interpreter; also span-answer callees (CallSpan) and CALLS over a word no mint names.
- Callable-word bodies: the mint (LoadFunc) refuses, so a CALLS body refuses before its call shape matters.
- Trapping arithmetic and other trap edges: a trap report path out of the page (the current covered subset is trap-free by construction).
- Tail-call frame reuse inside pages: CALLT lowers to the plain call, so a tail chain costs one native frame per hop; the page-level jump-with-restaged-args shape is a later optimization.

## Seams the ruling should address

- The compiled-call chain rides the host's native stack with no per-entry limit; acyclicity bounds it, but the H1.5 text should state the host-stack budget for the whole-page tier (the seam already accepted this per entry).
- The stencil verifier now trusts a semantic contract it cannot check from bytes alone: that the callee leaves the entry pair standing at page exit. The shape checks pin the bytes; the tier-pair legs pin the semantics at runtime; a compiler that broke the invariant would degrade via the differential, not the extraction.