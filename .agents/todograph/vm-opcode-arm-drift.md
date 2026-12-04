---
id: vm-opcode-arm-drift
description: No gate derives the tier-1 dispatch arm set from the uop variant list, and six variants have no lowering emission (an intentional ISA surface)
status: done
priority: 3
type: task
tags: [vm, audit, test]
assignee: lane-vmopcode
created_at: 2026-12-04T09:40:10.081730238Z
updated_at: 2026-12-04T13:46:36.242110028Z
done_at: 2026-12-04T13:46:36.242110028Z
---
Found by the tier-1 opcode-boundary audit (lane vmopaudit, round 2, 2026-12-04).

Audited result: the 62 `Uop` variants plus the `RcOp` pair make 64 opcode bytes, each with exactly one dispatch arm (the range arm over `0x18..=0x1c` serves five variants), and the slow fallback answers `Trap::BadEncoding` for every word no arm serves. Two doors landed: the propagation mark re-checks its two reserved operand bytes like every sibling arm, and the fallback's RC branch answers a structured cause instead of unwinding; the pin drives six words through `ModuleVersion::unvalidated`.

LANDED (lane vmopcode): the gate is `every_canonical_opcode_has_exactly_one_serving_arm` in `crates/ds-vm/src/vm.rs`'s test module, with the dispatch's arm list beside the `OP_*` constants as `DISPATCH_ARMS` (`#[cfg(test)]`): one entry per `match` arm, the shift/bitwise quintet folded into the one `ServedArm::Range(OP_SHL_I64, OP_BITOR_I64)`. The canonical byte set is derived from the decoder itself (`canonical_opcode_bytes`: a byte is canonical when a word carrying it decodes at `Inst::decode` under one of the canonicity edge operand halves `0x0000`/`0x8000`/`0x0001`), so no second variant table exists. The pin asserts the flattened arm bytes are unique, equal the canonical set in both directions with the differing bytes named, `0x18..=0x1c` is the one span and covers five bytes, the set is 64 bytes, and each of the six emission-less bytes is served. Both directions were verified red: dropping the `0xc0` entry answers `no arm serves [..]`, adding a `0x05` entry answers `no variant owns [..]`.

Residuals:

- CLOSED: no gate derived the dispatch arm set from the variant list (`crates/ds-vm/src/vm.rs`, the pin above).
- CLOSED as a recorded census: the six emission-less variants are named by byte in `EMISSION_LESS` (`crates/ds-vm/src/vm.rs`) with the emission fact and the ISA rationale, so the arms are not read as dead.
- OPEN: the arm list mirrors the `match` but is not generated from it, so a byte kept in `DISPATCH_ARMS` after its arm was deleted stays green. A behavioral per-arm probe is not reachable through the unvalidated seam for the pool ops (an empty pool panics at the `Kimm` fetch in `crates/ds-vm/src/vm/execute.rs`), so that direction needs either a generated match or a pool-complete fixture against the same seam.
- OPEN: the unvalidated install seam (`ModuleVersion::unvalidated`, `crates/ds-vm/src/module.rs`, `#[cfg(test)]`) is the only route to a noncanonical word, so the canonicity doors are pinned only where that seam is used (the entry-cap pin and the fallback pin, both in `crates/ds-vm/src/vm.rs`). A future in-place word rewrite (a J-variant tier transition, absent from `crates/ds-vm/src/vm/execute.rs` today) needs the same fixture shape.
