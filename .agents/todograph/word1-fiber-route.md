---
id: word1-fiber-route
description: A compiled page holds no fiber, so the string and RC holes have no runtime route; decide the route and its contract
status: open
priority: 1
type: decision
tags: [M8, word-1, jit]
created_at: 2026-12-04T07:44:01.522431986Z
updated_at: 2026-12-05T14:10:00.000000000Z
---
A compiled page holds no fiber, so the word-1 heap consumers (a string load's interning, the RC pair's count moves) have no runtime route. H1.5 rules only the shape — "a stencil's KSTR hole patches to the owning fiber's `intern_borrow` call, never a cross-heap constant pointer" — and stays silent on how a page finds the owning fiber, on the callback ABI, and on that call's host-stack budget.

Facts (verified on lane/jitheap, 2026-12-04):
- The page is compiled once per module version and sealed read-execute, so a fiber or object-store pointer baked at seal time is cross-heap: one version's page is entered by every fiber that runs the module.
- `LoadStr`'s dst is a `Ref` slot, and the writer's slot-kind gate (`crates/ds-jit/src/word1.rs`, I64/F64/Bool/Tag only) refuses the whole function before the instruction is seen. A KSTR stencil alone is unreachable.
- An RC word's src is a counted slot: in a frame the gate admits, tier 1's `read_ref` traps `SlotTypeMismatch`, a kind the six-word trap record's four codes cannot carry; over a `Ref`/`Raw` slot the slot-kind gate refuses first.
- The entry contract is two SysV arguments (`rdi` the scratch array, `rsi` the answer word's address). The array's first six words are the trap record; a context word either grows that record (interacting with card word1-scratch-budget) or takes a third entry register.

Options:
1. A base-record word. The seam writes a pointer to a per-entry context (the running fiber's interning and claim faces) into the scratch array before entering; the entry stencil leaves it standing; `s_call` forwards it into the callee region beside the staged arguments. Cost: one scratch word per page and one copy per page hop; the page at rest still holds no fiber. Contract added: the context's layout and lifetime (the seam's frame outlives the whole compiled chain, since every hop rides that one entry).
2. A per-entry thunk. The seam passes a trampoline address (a third entry register, or a page hole patched per entry) that closes over the context; the page's holes call through it. Cost: one executable trampoline per entry, or a wider entry contract; nothing per page. Contract added: the trampoline ABI and its own stack neutrality.
3. A per-fiber page. Compile and seal one page per (version, fiber), so a baked pointer is the owning fiber's by construction. Cost: one page per fiber, and the descriptor flip (today a per-version one-way flip) becomes fiber-dependent, so its word 1 can no longer name one entry.

Decision points: which route; the callback ABI (a single dispatcher with an op kind and operands through the record, versus one function pointer per operation); the host-stack budget of a stencil that calls (the shared `SCRATCH_SLOTS` frame bound does not cover a callee that pushes); and whether a context route settles the intern patch contract at all or only moves it.

Cheapest evidence: prototype (1) behind the tier switch over a hand-assembled body that loads one pool string and answers a scalar, then measure its scratch words, the per-hop copy, and Ir against the tier-1 shape; the same body without the string pins the degradation path. (2) and (3) need no build to price their allocation and flip costs against that measurement.

## Load-form note (2026-12-05, lane r2-kstr, machine)

The load's shape is settled and reaches the writer as data: `Ins::LoadStr { dst, pool, claim }` carries the placement pass's per-word rule truthfully (`claim` set for `KSTR`, cleared for `KSTR_BORROW`), pinned by `crates/ds-jit/tests/coverage.rs`'s `the_load_claim_rides_the_instruction` and `crates/ds-jit/tests/differential.rs`'s `the_two_load_shapes_agree`. Nothing consumes the flag yet: the writer's slot-kind gate refuses the `Ref` destination before any instruction, so no load of either shape is compiled today.

On this card: the stencil's KSTR hole must patch to `intern` or `intern_borrow` off that flag, which is a call through whichever route wins below. Open with the count scope: a borrowing page load needs only the context's intern face, while a claiming one takes a count into a slot the page cannot later drop without a count route — so a route that carries the intern face alone may still refuse `claim: true` bodies.
