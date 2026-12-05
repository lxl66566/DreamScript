---
id: word1-kstr-claim
description: Ins::LoadStr drops the KSTR versus KSTR_BORROW claim fact the placement pass already decided
status: done
priority: 2
type: decision
tags: [M8, word-1, jit]
created_at: 2026-12-04T07:44:01.546602731Z
updated_at: 2026-12-05T14:10:00.000000000Z
done_at: 2026-12-05T14:10:00.000000000Z
---
`Ins::LoadStr` erases the KSTR versus KSTR_BORROW distinction: the lowering collapses both uops into one SSA instruction ("KSTR_BORROW is KSTR without the count claim: no dataflow difference, so one SSA spelling serves both", `crates/ds-jit/src/ssa.rs`), which is sound for the test SSA reader because its heap carries no claims. A compiled page cannot choose `intern` versus `intern_borrow` from that fact, and the choice is observable: a claiming load owns a count the caller's slot receives, a borrow load leaves the intern map's pin as the only support.

H1.5's KSTR invariant names the `intern_borrow` call specifically, so the ruling presupposes the borrow shape while a compiled body may hold either one. The gap sits in ds-jit's own lowering, not in a fold crate: the uop and dsmod already carry the distinction (`KSTR` 0x02 versus `KSTR_BORROW` 0x03, the placement pass rewriting a literal load whose count never moves).

Options:
1. Carry the claim on the instruction: `Ins::LoadStr { dst, pool, claim: bool }`, set from the uop kind in `crates/ds-jit/src/lower.rs`. A ds-jit-only change; costs one bool in the IR and a reader-visible field the test interpreter ignores.
2. Carry it per function (a "no count transit" flag on `SsaFunction`): wrong for a body mixing both shapes, and the placement pass decides per word.
3. Fix the page's shape to borrows only and refuse a body holding a claiming load: sound only while no `Ref` leaves the page, which is exactly the subset the fiber route has to decide; it refuses the common literal-load shape the placement pass already rewrote to borrow, so it buys nothing over (1).
4. Have the seam decide at runtime from the placement's claim ledger: no instruction fact to carry, but the page's KSTR then cannot be a compile-time call choice and every load pays a runtime lookup.

Decision points: whether the claim is instruction data or a per-function fact; whether the test SSA reader must model claims once the fact exists; and whether a claiming load inside a compiled page may take a count at all before the fiber-route card rules the page's count scope.

Cheapest evidence: one lowering unit test per uop pinning the flag (`Kstr` sets it, `KstrBorrow` clears it), plus a grep of the placed corpus for bodies holding both shapes; the writer's refusal of a claiming body until the fiber route lands is the no-change fallback either way.

## Landed (2026-12-05, lane r2-kstr, machine)

Option 1: the claim is instruction data. `Ins::LoadStr` carries `claim: bool`, set from the uop kind in the lowering — `Kstr` sets it, `KstrBorrow` clears it — so the page's intern call is the placement pass's per-word decision, with no per-function flag and no runtime lookup. The two words keep one SSA spelling (no dataflow difference), and the test SSA reader carries the field as data it does not model: its heap interns one object per content, and the arm says so.

Pins: `crates/ds-jit/tests/coverage.rs`'s `the_load_claim_rides_the_instruction` lowers one body per uop and reads the flag and the pool index off the instruction (red-checked against a lowering that never clears it); the same file's row table still renders both shapes as one `LoadStr->Ret` spelling. `crates/ds-jit/tests/differential.rs`'s `the_two_load_shapes_agree` runs one frame holding both shapes — a borrowed and a claimed load of the same content, compared through `EqStr` and `NeqStr` — on tier 1 and on the test SSA reader and demands one answer.

Where the claim flows today: nowhere. The word-1 writer refuses `Ins::LoadStr` wholesale at its instruction gate, and its slot-kind gate refuses the load's `Ref` destination (`Refused::SlotKind`) before any instruction is inspected, so no compiled body reaches a load of either shape. The flag is therefore a fact with no consumer yet; `word1-fiber-route` owns the consumer.

Corpus census (recorded, no corpus change): the compiler reaches both shapes, and a frame mixing them is already in the corpus. `crates/ds-lower/tests/loop_claims.rs`'s `the_ref_kernel_pays_the_semantic_minimum_per_iteration` compiles a `var s` loop over `str_concat` and pins `(Kstr, KstrBorrow) == (1, 1)` in `main`'s placed sequence: the carried word acquires, its in-body argument literal borrows. Option 2's per-function flag would be wrong on that body. `crates/ds-lower/tests/placement.rs`'s `designated_temporaries_carry_zero_rc_ops` pins a borrow-only frame, and its `escaping_and_carried_literals_keep_their_counts` a claiming-only one (the exit transfer and the loop carry).
