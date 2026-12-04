---
id: vm-opcode-arm-drift
description: No gate derives the tier-1 dispatch arm set from the uop variant list, and six variants have no lowering emission (an intentional ISA surface)
status: open
priority: 3
type: task
tags: [vm, audit, test]
assignee: lane-vmopaudit
created_at: 2026-12-04T09:40:10.081730238Z
updated_at: 2026-12-04T09:40:21.363945825Z
---
Found by the tier-1 opcode-boundary audit (lane vmopaudit, round 2, 2026-12-04).

Audited result: the 62 `Uop` variants plus the `RcOp` pair make 64 opcode bytes, each with exactly one dispatch arm (the range arm over `0x18..=0x1c` serves five variants), and the slow fallback answers `Trap::BadEncoding` for every word no arm serves. Two doors landed: the propagation mark re-checks its two reserved operand bytes like every sibling arm, and the fallback's RC branch answers a structured cause instead of unwinding; the pin drives six words through `ModuleVersion::unvalidated`.

Residuals:

- No gate derives the dispatch arm set from the variant list. `crates/ds-abi/src/uop/tests.rs` pins every variant's opcode byte and `crates/ds-jit/tests/coverage.rs` classifies every variant for the tier-2 writer, but nothing states that each canonical byte reaches an arm: a new `Uop` variant lands an `UnknownOpcode` report naming a byte the decoder accepts, and a new `RcOp` variant lands the same report where a shared exhaustive match would be a compile error. The dispatch is a flat `match` on raw bytes by design, so closing this is a generated table or an arm-set test, not a match rewrite.
- Six variants have no lowering emission at all: `NeqI64`/`NeqF64`/`NeqStr` (`!=` lowers as the eq op plus `NeqBool` against `true`), `TagTestNot` (matching lowers `TagTest` plus the negated jump, and no kernel stream fuses the pair), and `CvtI2F`/`CvtF2I` (source-level conversion is the `to_float`/`to_int` natives, never the cast uop). They stay in the ISA by contract: the XOR-negated pairs are the compare-and-branch fusion's foundation and the conversions are the JIT differential's operands. This row is a census, so a later reader does not conclude the arms are dead because no plan emits them.
- The unvalidated install seam (`ModuleVersion::unvalidated`, `#[cfg(test)]`) is the only route to a noncanonical word, so the canonicity doors are pinned only where that seam is used (the entry-cap pin and the new fallback pin). A future in-place word rewrite (a J-variant tier transition) needs the same fixture shape.
