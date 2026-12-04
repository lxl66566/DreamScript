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
// - each operand is a magic constant the extraction records as a hole; the
//   patch writes the scratch slot index (the addressing carries the 8-byte
//   scale), an immediate, or an absolute paste address;
// - a stencil ends either in `ret` (the paste cuts it) or in an indirect
//   jump whose target is a hole.
//
// The call stencil is the one exception and pays for the exception with
// its own contract lines at its definition: it holds the only `call`, may
// move the host stack pointer in balanced pairs around it, and writes
// both persistent registers back.
//
// Both persistent registers are caller-clobbered ones, so the pasted entry
// is free to destroy them and the host frame keeps no assumption about them.

#include <stdint.h>

#include "stencil_ids.h"

register uint64_t *slots asm("r11");
register uint64_t *ans asm("r10");

// The two-argument entry: sets the persistent registers from the call
// registers. The paste starts here; the trailing return is cut.
void s_entry(uint64_t *s, uint64_t *a) {
    slots = s;
    ans = a;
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
// - the host stack pointer may move in balanced pairs around the call: the
//   paste stays stack-neutral and the callee-saved registers stay the
//   host's.
void s_call(void) {
    uint64_t *region = &slots[M(call, REGION)];
    uint64_t *answer = &slots[M(call, ANSWER)];
    void *target = (void *)M(call, ENTRY);
    slots[M(call, SPILL)] = (uint64_t)ans;
    ((void (*)(uint64_t *, uint64_t *))target)(region, answer);
    uint64_t word = *ans;
    uint64_t *at = ans;
    ans = (uint64_t *)ans[1];
    *(uint64_t *)((char *)at + M(call, DSTOFF)) = word;
    slots = (uint64_t *)((char *)at + M(call, BASE));
}
