// The x86-64 stencil source: one C function per lowered instruction form.
//
// Every stencil is a small straight-line C function the compiler turns into
// machine code; the paste copies those bytes and patches the hole immediates
// the magic constants occupy. The machine code is compiler output: the
// extraction step verifies the compiled shape (frame-free, no calls, holes
// in place, one trailing return or indirect jump) and any target whose
// compiler disagrees ships the empty stencil table, degrading the tier to
// interpreted execution.
//
// Contract shared by every stencil but the entry and the return:
// - no stack frame, no calls, no branches: the bytes paste inline;
// - every operand lives in the scratch word array reached through the
//   persistent base register `slots` (r11);
// - the answer pointer rides the persistent register `ans` (r10);
// - the current frame's elision count rides the persistent register
//   `elisions` (r8), the entry's fifth SysV argument: the entry clears it,
//   a tail transfer counts one hop into the frame it reuses, and a plain
//   call's boundary stamps it into the callee region's row (the frame's
//   own count) before the callee's entry clears it for the new frame. The
//   registers between hold no elision argument: they stay the pasted
//   code's own scratch (rdx divides, rcx shifts);
// - each operand is a magic constant the extraction records as a hole; the
//   patch writes the scratch slot index (the addressing carries the 8-byte
//   scale), an immediate, or an absolute paste address;
// - a stencil ends either in `ret` (the paste cuts it) or in an indirect
//   jump whose target is a hole.
//
// The calling stencils are the exception and pay for the exception with
// their own contract lines at their definitions: they hold the only
// `call`s (one per stencil), may move the host stack pointer in balanced
// pairs around it (a shim's frame lives below the host stack pointer at
// the call site, alignment owned by the SysV entry invariant), and write
// the persistent registers back — a C-ABI callee may clobber them, so the
// restore is pinned with an empty asm a dead store to a register variable
// would lose.
//
// The trap stencils are the second exception, their own contract lines at
// their definitions: the checked arithmetic reads its trap edge through
// internal branches, and every trap stencil ends in an indirect jump per
// arm — the exit hole names the page's trap exit, the alt hole the next
// pasted byte — the same compiled shape the conditional transfer
// verified.
//
// The persistent registers are caller-clobbered ones, so the pasted entry
// is free to destroy them and the host frame keeps no assumption about them.

#include <stdint.h>

#include "stencil_ids.h"

register uint64_t *slots asm("r11");
register uint64_t *ans asm("r10");
register uint64_t *elisions asm("r8");
// The paste's reserved frame-pointer register: the stencils run pasted
// inline in the page, so no stencil may own the host frame chain's rbp,
// and the register stays out of the compiler's allocator entirely — a
// calling stencil's save/restore locals spill to the balanced pair of
// pushes (or the transient frame below the host stack pointer) instead.
// Reserved by declaration; the stencils never touch it.
register uint64_t *paste_frame asm("rbp") __attribute__((__unused__));

// The entry: sets the persistent base and answer registers from its two
// call registers, clears the current frame's elision count (the fifth
// argument, read through the register variable rather than declared), and
// clears the stale trap words a previous page's use of the same scratch
// array could leave: the trap kind, and the chain link a trapped callee
// would have written. The caller has already recorded its own call site in
// the base words, and stamped the context word the seam gave it, so the
// entry leaves those standing: the heap stencils read the context exactly
// like the trap report reads the caller record.
void s_entry(uint64_t *s, uint64_t *a) {
    slots = s;
    ans = a;
    *elisions = 0;
    slots[TRAP_KIND_SLOT] = 0;
    slots[TRAP_LINK_SLOT] = 0;
    slots[TRAP_EDGES_SLOT] = 0;
}

// One tail transfer's elision: the callee takes this frame's place, so the
// frame's count grows by the hop. The transfer itself is the pasted jump
// that follows, so this stencil is the whole tail site's only bookkeeping.
void s_tail_count(void) {
    *elisions += 1;
}

// A word copy between scratch slots (block-parameter moves).
void s_move(void) {
    slots[M(move, DST)] = slots[M(move, LHS)];
}

// Constant and frame-entry-zero loads. Each form is its own stencil though
// the compiled shape is one: the immediate hole carries the i64 word, the
// f64 bit pattern, the 0/1 bool, or zero.
void s_load_i64(void) {
    slots[M(load_i64, DST)] = M(load_i64, IMM);
}

void s_load_f64(void) {
    slots[M(load_f64, DST)] = M(load_f64, IMM);
}

void s_load_bool(void) {
    slots[M(load_bool, DST)] = M(load_bool, IMM);
}

void s_load_zero(void) {
    slots[M(load_zero, DST)] = M(load_zero, IMM);
}

// Tag construction: the discriminant word of a tag+payload union. The
// payload words are ordinary register definitions the following
// instructions write, so the stencil reaches no heap and no fiber.
void s_tag_new(void) {
    slots[M(tag_new, DST)] = M(tag_new, IMM);
}

// Wrapping i64 arithmetic and the bitwise trio: signed overflow wraps
// (the wrap build flag), no trap exists.
void s_wrap_add(void) {
    slots[M(wrap_add, DST)] =
        (int64_t)slots[M(wrap_add, LHS)] + (int64_t)slots[M(wrap_add, RHS)];
}

void s_wrap_sub(void) {
    slots[M(wrap_sub, DST)] =
        (int64_t)slots[M(wrap_sub, LHS)] - (int64_t)slots[M(wrap_sub, RHS)];
}

void s_wrap_mul(void) {
    slots[M(wrap_mul, DST)] =
        (int64_t)slots[M(wrap_mul, LHS)] * (int64_t)slots[M(wrap_mul, RHS)];
}

void s_bit_and(void) {
    slots[M(bit_and, DST)] = slots[M(bit_and, LHS)] & slots[M(bit_and, RHS)];
}

void s_bit_xor(void) {
    slots[M(bit_xor, DST)] = slots[M(bit_xor, LHS)] ^ slots[M(bit_xor, RHS)];
}

void s_bit_or(void) {
    slots[M(bit_or, DST)] = slots[M(bit_or, LHS)] | slots[M(bit_or, RHS)];
}

// f64 arithmetic over the word bit patterns; division by zero answers the
// IEEE inf, the value-level contract.
void s_fadd(void) {
    *(double *)&slots[M(fadd, DST)] =
        *(double *)&slots[M(fadd, LHS)] + *(double *)&slots[M(fadd, RHS)];
}

void s_fsub(void) {
    *(double *)&slots[M(fsub, DST)] =
        *(double *)&slots[M(fsub, LHS)] - *(double *)&slots[M(fsub, RHS)];
}

void s_fmul(void) {
    *(double *)&slots[M(fmul, DST)] =
        *(double *)&slots[M(fmul, LHS)] * *(double *)&slots[M(fmul, RHS)];
}

void s_fdiv(void) {
    *(double *)&slots[M(fdiv, DST)] =
        *(double *)&slots[M(fdiv, LHS)] / *(double *)&slots[M(fdiv, RHS)];
}

// i64 comparisons answer the 0/1 bool word.
void s_eq_i64(void) {
    slots[M(eq_i64, DST)] = slots[M(eq_i64, LHS)] == slots[M(eq_i64, RHS)];
}

void s_neq_i64(void) {
    slots[M(neq_i64, DST)] = slots[M(neq_i64, LHS)] != slots[M(neq_i64, RHS)];
}

void s_lt_i64(void) {
    slots[M(lt_i64, DST)] =
        (int64_t)slots[M(lt_i64, LHS)] < (int64_t)slots[M(lt_i64, RHS)];
}

void s_le_i64(void) {
    slots[M(le_i64, DST)] =
        (int64_t)slots[M(le_i64, LHS)] <= (int64_t)slots[M(le_i64, RHS)];
}

void s_gt_i64(void) {
    slots[M(gt_i64, DST)] =
        (int64_t)slots[M(gt_i64, LHS)] > (int64_t)slots[M(gt_i64, RHS)];
}

void s_ge_i64(void) {
    slots[M(ge_i64, DST)] =
        (int64_t)slots[M(ge_i64, LHS)] >= (int64_t)slots[M(ge_i64, RHS)];
}

// f64 equality and inequality are bit-structural: 0.0 and -0.0 differ and a
// NaN equals only its own payload, so the comparison reads the words as
// integers. The order comparisons are the IEEE partial order with NaN
// answering false, which the C operators carry.
void s_eq_f64_bits(void) {
    slots[M(eq_f64_bits, DST)] =
        slots[M(eq_f64_bits, LHS)] == slots[M(eq_f64_bits, RHS)];
}

void s_neq_f64_bits(void) {
    slots[M(neq_f64_bits, DST)] =
        slots[M(neq_f64_bits, LHS)] != slots[M(neq_f64_bits, RHS)];
}

void s_lt_f64(void) {
    slots[M(lt_f64, DST)] =
        *(double *)&slots[M(lt_f64, LHS)] < *(double *)&slots[M(lt_f64, RHS)];
}

void s_le_f64(void) {
    slots[M(le_f64, DST)] =
        *(double *)&slots[M(le_f64, LHS)] <= *(double *)&slots[M(le_f64, RHS)];
}

void s_gt_f64(void) {
    slots[M(gt_f64, DST)] =
        *(double *)&slots[M(gt_f64, LHS)] > *(double *)&slots[M(gt_f64, RHS)];
}

void s_ge_f64(void) {
    slots[M(ge_f64, DST)] =
        *(double *)&slots[M(ge_f64, LHS)] >= *(double *)&slots[M(ge_f64, RHS)];
}

// Bool comparisons over the 0/1 words.
void s_eq_bool(void) {
    slots[M(eq_bool, DST)] = slots[M(eq_bool, LHS)] == slots[M(eq_bool, RHS)];
}

void s_neq_bool(void) {
    slots[M(neq_bool, DST)] = slots[M(neq_bool, LHS)] != slots[M(neq_bool, RHS)];
}

// The tag tests: the discriminant word against the case's own tag, the
// 0/1 bool word answered. Scalar like the construction.
void s_tag_test(void) {
    slots[M(tag_test, DST)] = slots[M(tag_test, LHS)] == M(tag_test, IMM);
}

void s_tag_test_not(void) {
    slots[M(tag_test_not, DST)] = slots[M(tag_test_not, LHS)] != M(tag_test_not, IMM);
}

// i64 to f64, the one total conversion.
void s_i2f(void) {
    *(double *)&slots[M(i2f, DST)] = (double)(int64_t)slots[M(i2f, LHS)];
}

// The unconditional block transfer: the taken target is a hole.
void s_jmp(void) {
    goto *(void *)M(jmp, TGT);
}

// The conditional transfer: the condition word is a hole, and so are both
// arms' targets. Both arms are indirect jumps so the compiled stencil has
// no return path to cut past.
void s_jmpif(void) {
    if (slots[M(jmpif, COND)]) goto *(void *)M(jmpif, TGT);
    goto *(void *)M(jmpif, ALT);
}

// The one-word return: the answer word is a hole and the compiled return
// is the paste's exit.
void s_ret_one(void) {
    *ans = slots[M(ret_one, LHS)];
}

// The page-to-page plain call. The arguments are staged into the callee's
// parameter slots beforehand (plain word copies over the caller's own
// array), so this stencil only enters the callee and undoes the entry.
//
// Contract lines the call stencil adds to the shared set:
// - the callee is a compiled page entered exactly like the interpreter's
//   seam enters one, so its own entry pair stands until it returns: r10 the
//   answer word's address, r11 the callee's own scratch base;
// - the spill word carries the caller's `ans` and sits one slot past the
//   answer word, so the restores reach it through the callee-left r10
//   alone — a hole-immediate on the caller's base would fold with the
//   region offset under the compiler's constant algebra and patch wrong;
// - the patch writes DSTOFF and BASE as raw byte offsets around the
//   answer word's address, not slot indices;
// - the caller's own function index and this call site's stream pc land in
//   the callee base's record words before the call, so a trap report reads
//   this page's row off the callee's base without a separate buffer. The pc
//   word's high half carries this frame's elision count. Those stores take
//   their own scaled holes: a constant index on a
//   `&slots[M(...)]` pointer local folds with the magic into one immediate
//   no role names, which the extraction refuses and the whole stencil table
//   then degrades;
// - the host stack pointer may move in balanced pairs around the call: the
//   paste stays stack-neutral and the callee-saved registers stay the
//   host's.
void s_call(void) {
    uint64_t *region = &slots[M(call, REGION)];
    uint64_t *answer = &slots[M(call, ANSWER)];
    void *target = (void *)M(call, ENTRY);
    // the context word forwards beside the staged arguments: the callee's
    // entry leaves it standing, so a chain of pages rides the one entry's
    // context. The source is the caller's own record word, indexed by the
    // plain define like every record word; the destination is the one
    // hole — the callee region's word, shifted past the record like every
    // slot operand.
    slots[M(call, CTX_DST)] = slots[TRAP_CTX_SLOT];
    slots[M(call, CALLER_FN)] = M(call, FN);
    // the row carries this frame's elision count beside its call site: the
    // callee's entry clears the count for the frame it pushes
    slots[M(call, CALLER_PC)] = M(call, PC) | (*elisions << 32);
    slots[M(call, SPILL)] = (uint64_t)ans;
    ((void (*)(uint64_t *, uint64_t *))target)(region, answer);
    uint64_t word = *ans;
    uint64_t *at = ans;
    // the spill's offset from the answer word is a hole: a word answer's
    // spill sits one word past it, a span answer's run occupies that word
    // and the spill shifts past the run (the span site's paste carries
    // the offset)
    ans = (uint64_t *)at[M(call, SPILL_OFF)];
    *(uint64_t *)((char *)at + M(call, DSTOFF)) = word;
    slots = (uint64_t *)((char *)at + M(call, BASE));
}

// The trap report path out of a page. Every compiled page's scratch array
// holds a seven-word record at its base: the kind code, the trapping word's
// stream pc, the owning function's table index, the calling page's
// function index and call-site stream pc, the offset of the callee base a
// trapped take propagated from, and the per-entry heap context the seam
// stamps and the calls forward. A trap edge writes the trap record
// and jumps to the page's trap exit through the exit hole; the clean arm
// writes the answer and falls through to the next pasted byte through the
// alt hole, the same two-arm shape the conditional transfer verified. The
// exit answers the caller through the ordinary return, registers and stack
// untouched beyond that, and the record words are the only communication:
// the interpreter's call seam and each caller page read them, so a trap
// propagates out of a page-to-page chain verbatim with the innermost
// position standing. The caller record and the link are what name the
// chain's middle pages: one row per compiled hop, innermost first.
//
// The record's positions and the kind codes come from the generated
// header, one spelling with the writer's and the seam's constants.

// Checked i64 arithmetic, trapping exactly where the interpreter's
// dispatch traps.
void s_add_i64(void) {
    int64_t r;
    if (__builtin_add_overflow((int64_t)slots[M(add_i64, LHS)],
                               (int64_t)slots[M(add_i64, RHS)], &r)) {
        slots[TRAP_KIND_SLOT] = TRAP_K_INTEGER_OVERFLOW;
        slots[TRAP_PC_SLOT] = M(add_i64, PC);
        slots[TRAP_FN_SLOT] = M(add_i64, FN);
        goto *(void *)M(add_i64, EXIT);
    }
    slots[M(add_i64, DST)] = (uint64_t)r;
    goto *(void *)M(add_i64, ALT);
}

void s_sub_i64(void) {
    int64_t r;
    if (__builtin_sub_overflow((int64_t)slots[M(sub_i64, LHS)],
                               (int64_t)slots[M(sub_i64, RHS)], &r)) {
        slots[TRAP_KIND_SLOT] = TRAP_K_INTEGER_OVERFLOW;
        slots[TRAP_PC_SLOT] = M(sub_i64, PC);
        slots[TRAP_FN_SLOT] = M(sub_i64, FN);
        goto *(void *)M(sub_i64, EXIT);
    }
    slots[M(sub_i64, DST)] = (uint64_t)r;
    goto *(void *)M(sub_i64, ALT);
}

void s_mul_i64(void) {
    int64_t r;
    if (__builtin_mul_overflow((int64_t)slots[M(mul_i64, LHS)],
                               (int64_t)slots[M(mul_i64, RHS)], &r)) {
        slots[TRAP_KIND_SLOT] = TRAP_K_INTEGER_OVERFLOW;
        slots[TRAP_PC_SLOT] = M(mul_i64, PC);
        slots[TRAP_FN_SLOT] = M(mul_i64, FN);
        goto *(void *)M(mul_i64, EXIT);
    }
    slots[M(mul_i64, DST)] = (uint64_t)r;
    goto *(void *)M(mul_i64, ALT);
}

// i64 divide: zero divide and `MIN / -1` are distinct traps, the zero
// divide answered first, and the guarded divide never raises the
// hardware's own fault.
void s_div_i64(void) {
    int64_t x = (int64_t)slots[M(div_i64, LHS)];
    int64_t y = (int64_t)slots[M(div_i64, RHS)];
    // one record-write site serves both trap edges: the kind word selects
    // branchlessly, so each report hole occurs once
    uint64_t k = TRAP_K_INTEGER_OVERFLOW;
    if (y == 0) {
        k = TRAP_K_DIVIDE_BY_ZERO;
    }
    if (y != 0 && !(y == -1 && x == INT64_MIN)) {
        slots[M(div_i64, DST)] = (uint64_t)(x / y);
        goto *(void *)M(div_i64, ALT);
    }
    slots[TRAP_KIND_SLOT] = k;
    slots[TRAP_PC_SLOT] = M(div_i64, PC);
    slots[TRAP_FN_SLOT] = M(div_i64, FN);
    goto *(void *)M(div_i64, EXIT);
}

// i64 remainder: same trap split as the divide.
void s_mod_i64(void) {
    int64_t x = (int64_t)slots[M(mod_i64, LHS)];
    int64_t y = (int64_t)slots[M(mod_i64, RHS)];
    // one record-write site serves both trap edges: the kind word selects
    // branchlessly, so each report hole occurs once
    uint64_t k = TRAP_K_INTEGER_OVERFLOW;
    if (y == 0) {
        k = TRAP_K_DIVIDE_BY_ZERO;
    }
    if (y != 0 && !(y == -1 && x == INT64_MIN)) {
        slots[M(mod_i64, DST)] = (uint64_t)(x % y);
        goto *(void *)M(mod_i64, ALT);
    }
    slots[TRAP_KIND_SLOT] = k;
    slots[TRAP_PC_SLOT] = M(mod_i64, PC);
    slots[TRAP_FN_SLOT] = M(mod_i64, FN);
    goto *(void *)M(mod_i64, EXIT);
}

// i64 shifts: the amount must sit in `0..64`, so any negative or
// oversized word traps; the in-range shift is the plain machine shift
// (the right one arithmetic).
void s_shl_i64(void) {
    uint64_t r = slots[M(shl_i64, RHS)];
    if (r >= 64) {
        slots[TRAP_KIND_SLOT] = TRAP_K_OVERSIZED_SHIFT;
        slots[TRAP_PC_SLOT] = M(shl_i64, PC);
        slots[TRAP_FN_SLOT] = M(shl_i64, FN);
        goto *(void *)M(shl_i64, EXIT);
    }
    slots[M(shl_i64, DST)] = slots[M(shl_i64, LHS)] << r;
    goto *(void *)M(shl_i64, ALT);
}

void s_shr_i64(void) {
    uint64_t r = slots[M(shr_i64, RHS)];
    if (r >= 64) {
        slots[TRAP_KIND_SLOT] = TRAP_K_OVERSIZED_SHIFT;
        slots[TRAP_PC_SLOT] = M(shr_i64, PC);
        slots[TRAP_FN_SLOT] = M(shr_i64, FN);
        goto *(void *)M(shr_i64, EXIT);
    }
    slots[M(shr_i64, DST)] = (uint64_t)((int64_t)slots[M(shr_i64, LHS)] >> r);
    goto *(void *)M(shr_i64, ALT);
}

// f64 to i64: NaN and the magnitudes at or past 2^63 trap; -2^63
// itself is exactly i64::MIN and converts. The all-ones exponent
// answers NaN and the infinities, which no magnitude compare would
// exclude. A pattern grows with the magnitude on either sign, but the
// negative half sits above every positive one, so the bounds split on
// the sign bit and compare over the 32-bit high words: a negative
// magnitude past 2^63 reads hi past 0xc3e00000, or hi at the bound with
// a nonzero low word (so -2^63 itself clears), and a positive one reads
// hi at or past 0x43e00000. A full-width pattern compare would need a
// raw imm64, and the extraction holds no hole for one.
void s_f2i(void) {
    uint64_t u = slots[M(f2i, LHS)];
    uint32_t hi = (uint32_t)(u >> 32);
    uint32_t lo = (uint32_t)u;
    if ((hi & 0x7ff00000) == 0x7ff00000
        || (hi & 0x80000000 ? hi > 0xc3e00000 || (hi == 0xc3e00000 && lo != 0)
                            : hi >= 0x43e00000)) {
        slots[TRAP_KIND_SLOT] = TRAP_K_CVT_OUT_OF_RANGE;
        slots[TRAP_PC_SLOT] = M(f2i, PC);
        slots[TRAP_FN_SLOT] = M(f2i, FN);
        goto *(void *)M(f2i, EXIT);
    }
    slots[M(f2i, DST)] = (uint64_t)(int64_t)(*(double *)&slots[M(f2i, LHS)]);
    goto *(void *)M(f2i, ALT);
}

// The heap shims' calling discipline: the context word rides the record's
// seventh slot, the entry leaves it standing, and a page-to-page call
// forwards it beside the staged arguments. The stencils stay frame-free —
// no host-stack traffic at all, the one indirect call the only exception
// — because the callee preserves the paste's persistent registers: a
// compiled page by its own entry contract, a VM shim by the preservation
// its wrapper spells around the Rust body. The SysV entry invariant owns
// the alignment, exactly as the page-to-page call rides it.
//
// A stencil that relied on saving the registers itself could not: the
// compiler drops the matching pops at the terminal computed gotos (the
// arms look like tail transfers to it), and the next pasted byte would
// run on a drifted stack pointer.

typedef uint64_t (*shim_t)(const void *ctx, uint64_t *out, uint64_t a, uint64_t b);

// One shim pointer out of the context's table: the byte offset is the
// hole — spelled through the char pointer so the immediate stays exactly
// the magic (an array-index spelling lets the compiler fold the pointer
// scale into the constant, and the paste would then patch a value the
// addressing does not multiply).
#define SHIM_OF(ctx_var, name) \
    (*(shim_t *)((const char *)(ctx_var) + M(name, SHIM)))

// The one call, spelled inline: the paste runs at the SysV entry
// invariant (the stack pointer stays 16-aligned at every stencil
// boundary), and a call compiled as a statement would make the compiler
// realign for a function entry it assumes — an adjustment whose restore
// never survives the terminal computed gotos, drifting the paste's stack
// pointer one hop per heap stencil. The spelled call moves nothing: the
// operands land in their registers, the persistent triple stays the
// shim's to preserve, and the clobbers name exactly what a SysV callee
// may trash past them.
#define SHIM_CALL(code_var, shim_var, ctx_var, out_var, a_val, b_val) \
    do { \
        __asm__ volatile("call *%[target]" \
                         : [code] "=a"(code_var) \
                         : [target] "r"(shim_var), "D"(ctx_var), "S"(out_var), \
                           "d"(a_val), "c"(b_val) \
                         : "r9", "cc", "memory"); \
    } while (0)


// The borrowing string load: the shim interns the pool text at the baked
// constant index into the running fiber's store and answers the intern
// map's pinned canonical word, claiming no count. The answer lands in the
// word the answer pointer names and the stencil copies it to the
// destination slot; a nonzero return code writes the record (the payload
// riding the answer word) and exits.
void s_kstr_intern(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, kstr_intern);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, ans, M(kstr_intern, KIDX), 0);
    if (code != 0) {
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(kstr_intern, PC);
        slots[TRAP_FN_SLOT] = M(kstr_intern, FN);
        goto *(void *)M(kstr_intern, EXIT);
    }
    slots[M(kstr_intern, DST)] = *ans;
    goto *(void *)M(kstr_intern, ALT);
}

// The string equality pair: the shim routes both operands' words to their
// owning stores (cross-heap through the fiber pool, exactly the
// interpreter's string-content routing) and answers the 0/1 bool word.
// The two stencils are one shape over two table slots; the shim behind
// NEQSTR's pointer answers the negation.
void s_eq_str(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, eq_str);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, ans, slots[M(eq_str, LHS)], slots[M(eq_str, RHS)]);
    if (code != 0) {
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(eq_str, PC);
        slots[TRAP_FN_SLOT] = M(eq_str, FN);
        goto *(void *)M(eq_str, EXIT);
    }
    slots[M(eq_str, DST)] = *ans;
    goto *(void *)M(eq_str, ALT);
}

void s_neq_str(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, neq_str);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, ans, slots[M(neq_str, LHS)], slots[M(neq_str, RHS)]);
    if (code != 0) {
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(neq_str, PC);
        slots[TRAP_FN_SLOT] = M(neq_str, FN);
        goto *(void *)M(neq_str, EXIT);
    }
    slots[M(neq_str, DST)] = *ans;
    goto *(void *)M(neq_str, ALT);
}

// The placed RC pair: the shim moves the count the operand word carries
// through the routing face (the owner axis, the claim ledger, the
// cross-heap settling) — exactly the interpreter's routed inc/dec — and
// answers no result word, the count effect being the whole op. The
// operand is the slot kind's own word: a counted slot holds a counted
// word by the lowering's proof, so the shim decodes and moves it. A
// nonzero code writes the record (the payload riding the answer word)
// and exits; the clean arm falls through having moved the count.
void s_rc_inc(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, rc_inc);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, ans, slots[M(rc_inc, LHS)], 0);
    if (code != 0) {
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(rc_inc, PC);
        slots[TRAP_FN_SLOT] = M(rc_inc, FN);
        goto *(void *)M(rc_inc, EXIT);
    }
    goto *(void *)M(rc_inc, ALT);
}

void s_rc_dec(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, rc_dec);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, ans, slots[M(rc_dec, LHS)], 0);
    if (code != 0) {
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(rc_dec, PC);
        slots[TRAP_FN_SLOT] = M(rc_dec, FN);
        goto *(void *)M(rc_dec, EXIT);
    }
    goto *(void *)M(rc_dec, ALT);
}

// The concatenation: the shim reads both operands' words, joins their
// bytes on the running fiber's store, and spends the produced row's
// claim through the claims face — the produced row's count is the
// producer's own, exactly the interpreted arm's placement. The mixed
// operand domains (an arena word beside a counted one) ride the domain
// concat stencil pasted below, not this one: every site this stencil
// serves is the lowering-proved counted pair. The same checked shape as
// the string pair: a nonzero code writes the record (the payload riding
// the answer word) and exits, the clean arm stores the fresh row's word
// and falls through.
void s_str_cat(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, str_cat);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, ans, slots[M(str_cat, LHS)], slots[M(str_cat, RHS)]);
    if (code != 0) {
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(str_cat, PC);
        slots[TRAP_FN_SLOT] = M(str_cat, FN);
        goto *(void *)M(str_cat, EXIT);
    }
    slots[M(str_cat, DST)] = *ans;
    goto *(void *)M(str_cat, ALT);
}

// The back edge's stop door: a page's internal back edges run none of
// the interpreter's cadence, so every taken one ticks the frame's edge
// counter (the record's eighth word, cleared by the entry) and, at the
// threshold, hands the edge to the interpreter's own observation — one
// shim call through the context's table, the answer a stop kind code or
// zero. Zero means the door family ran and nothing stands: the counter
// is already reset and the back edge is taken as ever. A stop code
// writes the record (the door's pc and fn name the position, exactly the
// report words a shim trap carries) and takes the page's trap exit, so
// the stop propagates out of a page-to-page chain through the takes
// verbatim and the seam surfaces it where the interpreted cadence would.
// The threshold rides the IMM hole: a few thousand edges per observation,
// so the door's per-edge cost — one increment, one predicted-not-taken
// compare — stays noise against the dispatch it guards, and the
// observation's whole door family divides by the same count. The call
// carries the door's own position in the shim's argument pair (the
// sampling pair's holes: the clean observation's profiler sample names
// the back edge the window closed on, the words the record arm would
// write), so a page-resident loop's samples land where the interpreted
// tick's would. The calling class: one indirect call, the persistent
// registers preserved by the wrapper the other shims share.
//
// The counter's own accesses are volatile: the compiler canonicalizes
// `x += 1; x == C` into a compare against `C - 1`, an immediate no hole
// names — and the volatile reload pins the compare to the stored value,
// the threshold verbatim. The extra store and reload ride an edge that
// already stored the tick (the array's other words change under the
// compiler, so it could not keep the count in a register anyway).
void s_stop_door(void) {
    *(volatile uint64_t *)&slots[TRAP_EDGES_SLOT] += 1;
    if (*(volatile uint64_t *)&slots[TRAP_EDGES_SLOT] == M(stop_door, IMM)) {
        *(volatile uint64_t *)&slots[TRAP_EDGES_SLOT] = 0;
        const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
        shim_t shim = SHIM_OF(ctx, stop_door);
        uint64_t code;
        SHIM_CALL(code, shim, ctx, ans, M(stop_door, SAMPLE_PC), M(stop_door, SAMPLE_FN));
        if (code != 0) {
            slots[TRAP_KIND_SLOT] = code;
            slots[TRAP_PC_SLOT] = M(stop_door, PC);
            slots[TRAP_FN_SLOT] = M(stop_door, FN);
            goto *(void *)M(stop_door, EXIT);
        }
    }
    goto *(void *)M(stop_door, ALT);
}

// The fires door: the call boundary's hook-fire drain, pasted before
// every covered call site. The interpreter's OP_CALL boundary drains the
// queued hook fires before the call enters, and a page's call sites run
// no dispatch, so this door carries the same contract: the context's
// stamp word names the queued-fire count the fire funnels bump, a zero
// falls through, and a nonzero one hands the boundary to the drain shim
// — the interpreted boundary drain's own body over the driving VM —
// whose refusal writes the record with the site's pc and fn and takes
// the page's trap exit (the trap stashed whole on the VM behind the
// FiresTrap kind), the propagation a shim trap rides. The clean arm
// falls through into the paste that follows. The calling class: one
// indirect call, the persistent registers preserved by the wrapper the
// other shims share.
void s_fires_door(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    // a page the seam never entered names no context, and a harness
    // context may name no stamp face: either way the door falls through,
    // the boundary drain being nobody's to run
    if (ctx != (const void *)0) {
        const volatile uint64_t *stamp = (const volatile uint64_t *)*(
            volatile uint64_t *)((const char *)ctx + M(fires_door, IMM));
        if (stamp != (const volatile uint64_t *)0 && *stamp != 0) {
            shim_t shim = SHIM_OF(ctx, fires_door);
            uint64_t code;
            SHIM_CALL(code, shim, ctx, ans, 0, 0);
            if (code != 0) {
                slots[TRAP_KIND_SLOT] = code;
                slots[TRAP_PC_SLOT] = M(fires_door, PC);
                slots[TRAP_FN_SLOT] = M(fires_door, FN);
                goto *(void *)M(fires_door, EXIT);
            }
        }
    }
    goto *(void *)M(fires_door, ALT);
}

// The native call-out: one checked calling stencil over the covered
// builtin rows. The row's shim pointer rides the context's per-row slot
// (the byte offset is the SHIM hole the writer bakes from the row's
// list position), the operand words pass in the shim class's two
// registers, and the answer span address passes where the other shims
// take the answer word: the covered rows write one word or a
// discriminant-free span of words contiguously from there, so the clean
// arm has nothing to copy — the answer already sits in the overlay
// words. A nonzero code writes the record with the call site's own pc
// and function (the payload riding the answer span's first word, the
// same spelling the other shims answer) and exits; the clean arm falls
// through. The payload read takes its own hole (the paste patches it
// with the destination slot's word again): a constant live across the
// call would sit in a callee-saved register, whose save the terminal
// computed gotos drop — the same trap the spill-beside-answer design
// names at the call stencil. The calling class: one indirect call, the
// persistent registers preserved by the wrapper the other shims share.
void s_native_call(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, native_call);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, &slots[M(native_call, DST)],
              slots[M(native_call, LHS)], slots[M(native_call, RHS)]);
    if (code != 0) {
        *ans = slots[M(native_call, PAYLOAD)];
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(native_call, PC);
        slots[TRAP_FN_SLOT] = M(native_call, FN);
        goto *(void *)M(native_call, EXIT);
    }
    goto *(void *)M(native_call, ALT);
}

// The span call-out: one checked calling stencil over the covered span
// rows (the list store's hooked pushes, whose hook fact mint runs through
// the context's version and module faces). The staged span was parked
// beforehand into consecutive scratch words with a trailing kinds word
// the writer packed from the staged words' kinds; this stencil passes the
// window's base address (the slot hole, the addressing's scale the
// compiler's own choice) and the span's word count through the shim
// class's two registers, and the answer span address passes where the
// other shims take the answer word — the covered span rows write one
// word, so the clean arm copies nothing. A nonzero code writes the record
// with the call site's own pc and function (the payload riding the
// destination word, the same spelling the other shims answer) and exits;
// the clean arm falls through. The payload read takes its own hole (the
// paste patches it with the destination slot's word again): a constant
// live across the call would sit in a callee-saved register, whose save
// the terminal computed gotos drop. The calling class: one indirect call,
// the persistent registers preserved by the wrapper the other shims
// share.
void s_native_call_span(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, native_call_span);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, &slots[M(native_call_span, DST)],
              (uint64_t)(slots + M(native_call_span, SPAN_BASE)),
              M(native_call_span, IMM));
    if (code != 0) {
        *ans = slots[M(native_call_span, PAYLOAD)];
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(native_call_span, PC);
        slots[TRAP_FN_SLOT] = M(native_call_span, FN);
        goto *(void *)M(native_call_span, EXIT);
    }
    goto *(void *)M(native_call_span, ALT);
}

// The generic call-out: one checked calling stencil over the covered
// generic rows. The staged words (the real arguments, then the evidence
// words, the overlay order the CALLG site stages) were parked beforehand
// into consecutive scratch words with a trailing kinds word the writer
// packed from the staged words' kinds; this stencil passes the window's
// base address and one packed immediate through the shim class's two
// registers, the staged word count in the immediate's low half and the
// answer's overlay width in the high half — the shim marshals at most that
// width's words into the destination overlay and trips the record over a
// wider answer. A nonzero code writes the record with the call site's own
// pc and function (the payload riding the destination word, the same
// spelling the other shims answer) and exits; the clean arm falls through.
// The payload read takes its own hole (the paste patches it with the
// destination slot's word again): a constant live across the call would
// sit in a callee-saved register, whose save the terminal computed gotos
// drop. The calling class: one indirect call, the persistent registers
// preserved by the wrapper the other shims share.
void s_generic_call(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, generic_call);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, &slots[M(generic_call, DST)],
              (uint64_t)(slots + M(generic_call, SPAN_BASE)),
              M(generic_call, IMM));
    if (code != 0) {
        *ans = slots[M(generic_call, PAYLOAD)];
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(generic_call, PC);
        slots[TRAP_FN_SLOT] = M(generic_call, FN);
        goto *(void *)M(generic_call, EXIT);
    }
    goto *(void *)M(generic_call, ALT);
}

// The post-call trap take: reads the callee's record where its scratch
// array sits (the caller's region words), copies it verbatim into this
// page's own record so the innermost position stands through the chain,
// records the callee base's offset as the chain link, and exits; a clean
// callee falls through. A shim kind's payload rides the answer word the
// call boundary copied into the destination slot, so the trap arm
// forwards it into the word the answer pointer names — the entered page's
// own answer word, the one the seam reads after the chain unwinds.
void s_trap_take(void) {
    if (slots[M(trap_take, DST)]) {
        *ans = slots[M(trap_take, PAYLOAD)];
        slots[TRAP_KIND_SLOT] = slots[M(trap_take, DST)];
        slots[TRAP_PC_SLOT] = slots[M(trap_take, LHS)];
        slots[TRAP_FN_SLOT] = slots[M(trap_take, RHS)];
        slots[TRAP_LINK_SLOT] = M(trap_take, LINK);
        goto *(void *)M(trap_take, EXIT);
    }
    goto *(void *)M(trap_take, ALT);
}

// The page's trap exit: one bare return every gate and take jumps to.
void s_trap_exit(void) {
}

// The arena bracket trio. All three read the running fiber's arena
// through the context's arena face — the same arena the interpreted ops
// run — and carry the checked calling shape: a nonzero code writes the
// record (the payload riding the answer word) and takes the trap exit;
// the clean arm falls through.

// The loop-head mark: the shim answers the packed cursor, the word the
// paired restore reads at the back edge.
void s_arena_mark(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, arena_mark);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, ans, 0, 0);
    if (code != 0) {
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(arena_mark, PC);
        slots[TRAP_FN_SLOT] = M(arena_mark, FN);
        goto *(void *)M(arena_mark, EXIT);
    }
    slots[M(arena_mark, DST)] = *ans;
    goto *(void *)M(arena_mark, ALT);
}

// The back-edge restore: the shim rewinds the arena to the cursor word
// the paired mark answered and answers no result word — the reclamation
// is the whole op.
void s_arena_restore(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, arena_restore);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, ans, slots[M(arena_restore, LHS)], 0);
    if (code != 0) {
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(arena_restore, PC);
        slots[TRAP_FN_SLOT] = M(arena_restore, FN);
        goto *(void *)M(arena_restore, EXIT);
    }
    goto *(void *)M(arena_restore, ALT);
}

// The domain-carrying concatenation: one checked calling stencil over
// the arena bracket's concat and the mixed-domain STRCAT sites. The two
// operand words and the site's domain byte were parked beforehand into
// consecutive scratch words (the window the writer packs: lhs, rhs,
// domains trailing); this stencil passes the window's base address
// where the other shims take an operand word, and the shim reads the
// three words from it — the destination answer lands in the word the
// out pointer names (the arena handle or the fresh claimed row, per
// shim). A nonzero code writes the record (the payload riding the
// destination word) and takes the trap exit; the clean arm falls
// through.
void s_strcat_domain(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, strcat_domain);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, &slots[M(strcat_domain, DST)],
              (uint64_t)(slots + M(strcat_domain, SPAN_BASE)), 0);
    if (code != 0) {
        *ans = slots[M(strcat_domain, PAYLOAD)];
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(strcat_domain, PC);
        slots[TRAP_FN_SLOT] = M(strcat_domain, FN);
        goto *(void *)M(strcat_domain, EXIT);
    }
    goto *(void *)M(strcat_domain, ALT);
}

// The closure construction: one checked calling stencil over CLOSURE_NEW.
// The header word and the capture block were parked beforehand into
// consecutive scratch words with a trailing kinds word the writer packed
// from the captures' static kinds; this stencil passes the window's base
// address and the capture count through the shim class's two registers,
// and the fresh closure's Ref lands in the destination word the shim
// writes through. A nonzero code writes the record (the payload riding
// the destination word, the same spelling the other shims answer) and
// takes the trap exit; the clean arm falls through. The calling class:
// one indirect call, the persistent registers preserved by the wrapper
// the other shims share.
void s_closure_new(void) {
    const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
    shim_t shim = SHIM_OF(ctx, closure_new);
    uint64_t code;
    SHIM_CALL(code, shim, ctx, &slots[M(closure_new, DST)],
              (uint64_t)(slots + M(closure_new, SPAN_BASE)),
              M(closure_new, IMM));
    if (code != 0) {
        *ans = slots[M(closure_new, PAYLOAD)];
        slots[TRAP_KIND_SLOT] = code;
        slots[TRAP_PC_SLOT] = M(closure_new, PC);
        slots[TRAP_FN_SLOT] = M(closure_new, FN);
        goto *(void *)M(closure_new, EXIT);
    }
    goto *(void *)M(closure_new, ALT);
}

// ---------------------------------------------------------------------------
// The guarded self-call's pair. The recursion card's slice compiles a plain
// self-call cycle with a depth guard: `rec_gate` reads the frame's hop
// counter (the elision register, the entry's fifth argument — the entry
// clears it once per entry chain, the hop grows it by one per level and
// restores it after) against the baked bound; under the bound the hop paste
// that follows takes the call onto a fresh frame below the host stack
// pointer, over the bound the trip shim runs the callee interpreted through
// the hosted call seam and the answer lands in the destination slot
// directly. The whole compiled cycle is two pages deep at most in the
// caller's own scratch: every recursive level's scratch lives in the hop's
// fresh frame, so the caller's window stays one level wide whatever the
// depth. The pair appends at the file's end so the stencils it shares the
// contract with keep their extraction order.
// ---------------------------------------------------------------------------

// The depth gate. The gate reads the frame's hop counter against the
// baked bound; under it the hop paste that follows takes the call (the
// ALT jump falls into it), over it the trip shim answers the site and
// the OVER jump skips the hop — the answer already in the destination
// slot. A trap kind code (the hosted seam's honest surfaces: its
// reentry bound, or a trap the interpreted subtree raised, the kept
// reentry rows riding the VM's stash) writes the record and exits, the
// propagation a shim trap rides. The calling class: one indirect call,
// the persistent registers preserved by the wrapper.
void s_rec_gate(void) {
    // the bound rides an opaque local: the compiler canonicalizes a
    // compare against a known constant into one against the constant
    // minus one, an immediate no hole names (the stop door's volatile
    // reload pins its threshold the same way)
    uint64_t bound = M(rec_gate, BOUND);
    __asm__ volatile("" : "+r"(bound));
    if (*elisions >= bound) {
        const void *ctx = (const void *)slots[TRAP_CTX_SLOT];
        shim_t shim = SHIM_OF(ctx, rec_gate);
        // the magics move through opaque locals: the paste's algebra
        // must not fold one into another (the extraction names each hole
        // by its exact magic, and a derived constant names no role)
        uint64_t *site = &slots[M(rec_gate, DST)];
        __asm__ volatile("" : "+r"(site));
        uint64_t *window = slots + M(rec_gate, SPAN_BASE);
        __asm__ volatile("" : "+r"(window));
        uint64_t packed = M(rec_gate, COUNT);
        __asm__ volatile("" : "+r"(packed));
        uint64_t code;
        SHIM_CALL(code, shim, ctx, site, (uint64_t)window, packed);
        if (code != 0) {
            *ans = slots[M(rec_gate, PAYLOAD)];
            slots[TRAP_KIND_SLOT] = code;
            slots[TRAP_PC_SLOT] = M(rec_gate, PC);
            slots[TRAP_FN_SLOT] = M(rec_gate, FN);
            goto *(void *)M(rec_gate, EXIT);
        }
        goto *(void *)M(rec_gate, OVER);
    }
    goto *(void *)M(rec_gate, ALT);
}

// The hop. One fresh scratch frame per level (the writer's budget widths
// it, the DS_WORD1_SCRATCH define), the entry's work done by hand into
// the child's record (the trap words cleared — a skipped entry leaves no
// stale kind or link behind — the context forwarded, the caller row
// stamped with this site's pc), the staged arguments copied into the
// child's parameter slots, and the callee's body entered past its entry
// with the hop counted into the frame's counter and restored after. The
// child returns with the answer word in its frame; a kind word left
// standing is the child's trap, this frame joining the chain through the
// link to the child's base (the word offset the report's walk reads).
// The gate hands this paste the under-bound arm alone, so the flow is
// straight-line: the compiler cannot clone the arms' jumps past the
// work. The calling class: one indirect call, the frame below the host
// stack pointer in a spelled pair (the terminal computed gotos drop an
// epilogue a C array's restore would ride), the persistent registers
// live across the call, the caller's base register saved around it.
void s_rec_hop(void) {
    // the caller's answer and base registers save around the call, and
    // the pair's sixteen bytes with the frame's own width keep the SysV
    // entry invariant at the body call: the paste's stack stays
    // 16-aligned at every stencil boundary. The frame's restore precedes
    // every exit: the ret the paste cuts falls through restored, and the
    // trap jump leaves with the entry's stack pointer.
    __asm__ volatile("push %%r10; push %%r11" : : : "memory");
    // the frame starts eight bytes above the stack pointer: the
    // compiler's own spill slots sit below it (it tracks the stack
    // pointer through the bracketing asms as unchanged, so a spill
    // would land at [rsp] — the child's kind word — and the call's
    // return address would sit beside it)
    __asm__ volatile("sub %0, %%rsp" : : "i"(DS_WORD1_SCRATCH * 8 + 8) : "memory");
    uint64_t *child;
    __asm__ volatile("lea 8(%%rsp), %0" : "=r"(child) : : "memory");
    child[TRAP_KIND_SLOT] = 0;
    child[TRAP_LINK_SLOT] = 0;
    child[TRAP_EDGES_SLOT] = 0;
    child[TRAP_CTX_SLOT] = slots[TRAP_CTX_SLOT];
    child[TRAP_CALLER_FN_SLOT] = M(rec_hop, FN);
    child[TRAP_CALLER_PC_SLOT] = M(rec_hop, PC);
    // the magics move through opaque locals: the paste's algebra must
    // not fold one into another or scale one into an addressing the
    // patch does not name (the extraction matches each hole by its exact
    // magic, unscaled for the raw words)
    uint64_t count = M(rec_hop, COUNT);
    __asm__ volatile("" : "+r"(count));
    uint64_t *window = slots + M(rec_hop, SPAN_BASE);
    __asm__ volatile("" : "+r"(window));
    for (uint64_t i = 0; i < count; i++) {
        child[TRAP_WORDS + i] = window[i];
    }
    *elisions += 1;
    // the body call is one asm block, the magics immediates in its
    // template: a call compiled as a statement makes the compiler
    // realign for a function entry it assumes — an adjustment whose
    // restore never survives the trap jump — and no value lives across
    // the block in a register the prologue would save. The child rides
    // one fixed call-clobbered register: an unconstrained input can land
    // its move in the elision register, a register variable the compiler
    // then spills around the whole block — a frame slot its sub tracks
    // and the pops do not unwind, the ledger the extraction balances.
    // The child's frame and its answer word's position land in the
    // persistent pair, the entry contract the callee's own pastes read;
    // the callee preserves them past its return by the same contract, so
    // the answer word reads through the answer pointer after the return.
    // The child's boundary mark rides the same block: a boundary-
    // bracketed body's clean exits restore the child's own entry cursor,
    // so the hop serves the mark the skipped entry would have pasted —
    // the cursor here is the child's entry cursor, no allocation runs
    // between the transfer and the body. The sentinel names no boundary
    // (the writer fills the slot index only when the body carries the
    // bracket), and the guard jumps over the mark call's bytes, keeping
    // the second shim call off the non-boundary recursion that rides
    // this same stencil. The mark shim's wrapper preserves the
    // persistent pair and the elision register, the one calling class
    // every shim call rides; the mark runs before the body call's
    // r10/r11 re-entry stamping, over the pair the block keeps standing.
    // The shim's code rides ignored: the mark's pack fails only past the
    // limit the child's own first concat fails at (the mark packs the
    // widest len field), and that ArenaExhausted trap — the concat's own
    // word, the position tier 1 names — preempts every reader of the
    // word, so the failure surfaces nowhere else.
    __asm__ volatile(
        "movq %[child], %%r11\n\t"
        "movabs %[boundary], %%rax\n\t"
        "cmpq $-1, %%rax\n\t"
        "je 2f\n\t"
        "leaq %c[tw](%%r11,%%rax,8), %%rsi\n\t"
        "movq %c[tc](%%r11), %%rdi\n\t"
        "movabs %[shim], %%rcx\n\t"
        "movq (%%rdi,%%rcx,1), %%rax\n\t"
        "xorl %%edx, %%edx\n\t"
        "xorl %%ecx, %%ecx\n\t"
        "call *%%rax\n\t"
        "2:\n\t"
        "movabs %[answer_at], %%rax\n\t"
        "lea (%%rsp,%%rax,8), %%r10\n\t"
        "movabs %[entry], %%rax\n\t"
        "call *%%rax"
        : [child] "+d"(child)
        : [answer_at] "i"(M(rec_hop, ANSWER_AT)),
          [entry] "i"(M(rec_hop, ENTRY)),
          [shim] "i"(M(rec_hop, SHIM)),
          [boundary] "i"(M(rec_hop, BOUNDARY)),
          [tw] "n"(TRAP_WORDS * 8),
          [tc] "n"(TRAP_CTX_SLOT * 8)
        : "rax", "rcx", "rsi", "rdi", "r9", "cc", "memory");
    *elisions -= 1;
    uint64_t *me;
    __asm__ volatile("lea 8(%%rsp), %0" : "=r"(me) : : "memory");
    // the child's answer reads through the answer pointer BEFORE the
    // pair's pops: the pops restore the caller's own answer address, and
    // the caller's word is not the child's. The slot stores wait until
    // after the pops — the compiler cannot see the asm's write to the
    // base register, and a store it hoisted above them would land in the
    // child's frame
    uint64_t word = *ans;
    uint64_t kind = me[TRAP_KIND_SLOT];
    uint64_t cpc = me[TRAP_PC_SLOT];
    uint64_t cfn = me[TRAP_FN_SLOT];
    uint64_t link = (uint64_t)(me - slots);
    __asm__ volatile("add %0, %%rsp" : : "i"(DS_WORD1_SCRATCH * 8 + 8) : "memory");
    __asm__ volatile("pop %%r11; pop %%r10" : : : "memory");
    if (kind != 0) {
        // the child's trap: this frame joins the chain through the link
        // to the child's base, the word offset the report's walk reads
        slots[TRAP_KIND_SLOT] = kind;
        slots[TRAP_PC_SLOT] = cpc;
        slots[TRAP_FN_SLOT] = cfn;
        slots[TRAP_LINK_SLOT] = link;
        goto *(void *)M(rec_hop, EXIT);
    }
    slots[M(rec_hop, DST)] = word;
    goto *(void *)M(rec_hop, ALT);
}

void s_ans_store(void) {
    ans[M(ans_store, IDX)] = slots[M(ans_store, SRC)];
}
