---
id: word1-calls
description: "The word-1 writer's call and trap lanes: intra-module calls and the trap report path out of a page landed; the chained remainders recorded"
status: open
priority: 1
type: task
created_at: 2026-12-04T05:24:14.959241583Z
updated_at: 2026-12-04T06:01:42.202789233Z
---
# Word-1 calls: the writer's covered subset over plain intra-module calls

The H1.5 landing order's third step (the first x86-64 word-1 writer, 996d3dfa) refused every call; this lane grew the writer's subset to `Ins::Call` over a compiled callee in the same module.

## Landed 2026-12-04 (the call half)

- The 34th stencil `s_call` (crates/ds-jit/stencil/x86_64.c): the page-to-page plain call. Contract: the callee page answers with its entry pair standing (`r10` the answer word's address, `r11` its own scratch base), the caller's `ans` spills to the slot beside the answer word, and the restores ride the callee-left `r10` with writer-patched raw byte offsets (DSTOFF/BASE). A hole-immediate on the caller's base would fold with the region offset under gcc's constant algebra, which the extraction cannot patch — the spill-beside-answer design is load-bearing, not stylistic.
- `word1::compile_module` (crates/ds-jit/src/word1.rs): deterministic callees-first DFS over the module's static Uop-call edges; refusal propagates to callers; a call cycle refuses the whole cycle so the interpreter's stack limit still traps (a compiled cycle would grow the host stack unbounded).
- The loader seam compiles the module as one unit behind `Vm::enable_tier2`.
- Pins: page-to-page chain and refusal-propagation tier-pair legs (crates/ds-jit/tests/differential.rs), entry-flip and cycle pins (crates/ds-vm/tests/tier_switch.rs), writer-seam pins (crates/ds-jit/tests/word1.rs).

## Landed 2026-12-04 (the trap report path, the fourth chained remainder)

- The trap record: three words at every page's scratch-array base — kind code, trapping word's stream pc, trapping function's table index — one spelling across the stencil C, the writer, and the VM call seam through build.rs's generated header and trap module. The entry stencil clears the kind word; the eleven new stencils (checked add/sub/mul/div/mod, both shifts, f2i, the post-call take, the bare-return exit) ride the same two-arm indirect-jump shape `s_jmpif` verified: the trap arm writes the record and jumps to the page's own exit hole, the clean arm falls through an alt hole patched to the next pasted byte. The extraction (crates/ds-jit/build.rs) now accepts a checked stencil's internal branches (targets must stay inside the bytes) and a shared record tail reached by internal direct jumps — that answers gcc's return duplication and CSE, which a convergent-arms shape would not.
- The CALL stencil's BASE immediate is written against the page's entry base, so the record words' shift counts into it while DSTOFF stays writer-relative; the post-call take copies a trapped callee's record verbatim, so the innermost position stands through a chain of pages.
- The newly covered op set: the checked i64 add/sub/mul (overflow), div/mod (zero divide, `MIN / -1`), both shifts (the 0..64 window), and the f64-to-i64 conversion (NaN, the 2^63 magnitudes) — the covered subset is no longer trap-free, and `Ins::Binary`/`Ins::Cvt` carry the stream pc. The H7 pc-to-span discipline holds: tier 1's fused load+arith pair attributes the trap to the arith word's own pc, and the page's record spells the same word; pinned.
- The seam and the drive: `word1::call` raises the record's trap with the trapping function and pc; the interpreter's CALL/CALLS sites push the callee's frame for the report (return pc the call site's own word), the tail sites reuse the closed frame the interpreted tail call would (metadata rewrite, tail chain grown, row rename). Trap-pair legs pin trap and backtrace equality per edge, the fused-pc leg, the tail-trap frame-reuse leg, and the chain-trap elision leg.

## Chained remainders, in headroom order

- String/tag/heap words: the KSTR hole patches to the owning fiber's `intern_borrow` call (the H1.5 invariant), so LoadStr/TagNew/RC need a fiber-reachable patch source the page does not hold yet.
- Native and generic callees from inside a page: a re-entry stub that constructs a tier-1 frame and bounces into the interpreter; also span-answer callees (CallSpan) and CALLS over a word no mint names.
- Callable-word bodies: the mint (LoadFunc) refuses, so a CALLS body refuses before its call shape matters.
- Tail-call frame reuse inside pages: CALLT lowers to the plain call, so a tail chain costs one native frame per hop; the page-level jump-with-restaged-args shape is a later optimization.
- Backtrace rows for a compiled chain's middle pages: a trap propagates with the innermost position and every interpreter-side caller position exact, but the pages between ride the host stack and elide from the report (one row per compiled hop); a chain-recording step — each page appending its identity and call-site pc to a seam-owned buffer — would restore the rows.

## Seams the ruling should address

- The compiled-call chain rides the host's native stack with no per-entry limit; acyclicity bounds it, but the H1.5 text should state the host-stack budget for the whole-page tier (the seam already accepted this per entry).
- The stencil verifier trusts semantic facts it cannot check from bytes alone: that the callee leaves the entry pair standing at page exit, and now that the record's kind codes agree with the seam's mapping. The shape checks pin the bytes; the tier-pair legs pin the semantics at runtime; a compiler that broke the invariant would degrade via the differential, not the extraction.
- The near-limit report degradation: a compiled callee that traps under a caller whose value stack cannot take the report frame falls back to the caller's own position (tier 1 would have refused the push with StackOverflow before the callee ran); the trap kind already diverges there by the compiled path's documented bypass of the per-entry limit, so the fallback names the same divergence the call-chain ruling accepted.
