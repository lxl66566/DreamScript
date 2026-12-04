---
id: word1-kstr-claim
description: Ins::LoadStr drops the KSTR versus KSTR_BORROW claim fact the placement pass already decided
status: open
priority: 2
type: decision
tags: [M8, word-1, jit]
created_at: 2026-12-04T07:44:01.546602731Z
updated_at: 2026-12-04T07:44:01.546602731Z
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
