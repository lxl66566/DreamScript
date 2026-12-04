#![no_main]

// Property: the typed-SSA lowering is total over arbitrary module bytes —
// the dsmod reader refuses what is not a module, and every module it
// accepts either lowers to an SSA that re-reads consistently (each
// register's kind is the one its operation reads or writes, every block
// parameter and edge argument vector is the frame's whole body environment
// in slot order, every terminator target is a block) or refuses with one of
// the typed `LowerError` classes, never with a panic or a placeholder. The
// reader's hash and directory gates answer first, so the property lives in
// the shared leg (`ssa_leg.rs`) with a seeded corpus beside it; the
// nextest-runnable mirror is crates/ds-jit/tests/fuzz_lower.rs.
#[path = "../ssa_leg.rs"]
mod ssa_leg;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let census = ssa_leg::exercise(data);
    std::hint::black_box((census.modules, census.lowered, census.refused));
});
