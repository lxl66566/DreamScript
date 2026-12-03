---
id: a6-pair-answer-stack-pointer-doc-seam
description: The pair answer's copy-out runs after the foreign frame returns; the doc's 'before the frame returns' claim is false, a stack-pointed answer reads dead bytes
status: done
priority: 3
type: task
tags: [ffi, marshaling]
created_at: 2026-12-02T23:08:32.740771314Z
updated_at: 2026-12-03T06:33:00.035901103Z
done_at: 2026-12-03T06:33:00.035901103Z
---
## Current state (tip f76de7b2)

`ds-ffi`'s docs promise the pair answer is copied out "before the foreign frame returns" (crates/ds-ffi/src/lib.rs, the marshal face paragraph; bound.rs's answer_value comment repeats it). The implementation cannot: both dispatch tiers return the (ptr, len) pair BY VALUE and `Pair::copy_out` runs after the callee returned (marshal.rs `call_enumerated`/`call_wide`; the SAFETY comment on `copy_out` says "live ... through the call's return staging, which is exactly this copy").

For static/heap buffers the behavior is correct (probed: string/bytes round trips, 1..2000-byte answers, echo through both tiers — all byte-exact). But a callee answering a pointer into its own stack frame — which the lib.rs wording suggests is supported — reads dead-frame memory: the copy-out's own allocation and any intervening call reuse the dead frame before the memcpy. Verified repro: a C export `ds_pair dsx_ret_stack_s(void) { volatile uint8_t buf[9] = {65,...,72,0}; return {buf, 8}; }` bound as `extern "math" fn dsx_ret_stack_s () -> string` answers " BCDEFGH" (first byte silently wrong); the bytes variant answers garbage in most bytes. No trap, no diagnostic — wrong data flows into the ds heap as the answer.

Scratch repro: /root/programs/DreamScript-wt/audit-ffi-scratch pkgs/probe_dbg, `ds run --print-result` prints `bytes[224, 16, 0, 116, 141, 122, 0, 0]` and `" BCDEFGH"` where the C fixture answers 1..8 / "ABCDEFGH".

## Cause / owning site

crates/ds-ffi/src/lib.rs (the marshal-face paragraph's "before the foreign frame returns") vs crates/ds-ffi/src/marshal.rs `Pair::copy_out` (the copy runs after return). Returning automatic storage is already UB in C, so no guard is possible at the face; the seam is the doc claiming a phase the FFI return protocol cannot deliver.

## Landed 2026-12-03 (lane/practice)

Reworded the contract to the deliverable truth — the callee's buffer must live at the copy-out, which runs after the callee returned — at every doc site carrying the false "before the foreign frame returns" phase: crates/ds-ffi/src/lib.rs (the marshal-face paragraph plus a new paragraph naming the stack-returned pair silent garbage with no trap possible), crates/ds-ffi/src/marshal.rs (module header, `Pair` doc, the `copy_out` SAFETY comment), crates/ds-vm/src/bound.rs (`answer_value`), crates/ds-vm/src/vm/call.rs (`invoke_bound`), crates/ds-abi/src/layout.rs (`BoundRet::Str`/`Bytes`), and the two test headers (crates/ds-vm/tests/bound_dispatch.rs, crates/ds-lower/tests/bound_extern_refusals.rs). Comments only, no behavior change; the copy-out's actual timing (post-return) is unchanged.
