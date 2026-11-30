#![no_main]

// Property: the generated program's pipeline stages agree, and the
// formatter twin runs to the same oracle. The execution generator's
// program — well-typed by construction — runs parse, check, lower,
// round trip, install, and a run asserted against its own oracle (a
// lowering refusal on a checker-accepted program is the DS4009-class
// differential failure); then the consumer's formatted text re-runs the
// whole chain as a twin with every other member byte-identical, and
// must answer at the same seam with the same captured stdout. The
// shared leg lives in `run_diff.rs`; the nextest-runnable mirror is
// crates/ds-lower/tests/fuzz_run_diff.rs.
#[path = "../run_diff.rs"]
mod run_diff;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let outcome = run_diff::exercise(data);
    std::hint::black_box((outcome.ran, outcome.twin_checked, outcome.twin_ran));
});
