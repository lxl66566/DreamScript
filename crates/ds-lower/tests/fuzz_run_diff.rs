//! Randomized parse-to-run differential, the nextest-runnable stand-in
//! for the cargo-fuzz target `fuzz_run_diff` (the shared leg in
//! `fuzz/run_diff.rs`, included by path so target and mirror can never
//! drift): the execution generator's program — well-typed by
//! construction, its oracle carried in the draw — runs the whole chain
//! (parse, check, lower, round trip, install, run) with the stage
//! agreement asserted, then the consumer's formatted text runs the same
//! chain as a twin with every other member byte-identical and must
//! answer at the same seam with the same oracle stdout. The census keeps
//! the runnable vocabulary drawn: most inputs run, and the twins keep
//! pace.

#[path = "../../../fuzz/run_diff.rs"]
mod run_diff;

use run_diff::exercise;

/// xorshift64* PRNG: deterministic, no dependency, good enough for byte noise.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn byte(&mut self) -> u8 {
        u8::try_from(self.next_u64() >> 56).expect("top 8 bits fit u8")
    }
}

fn rng_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut rng = Rng(seed | 1);
    (0..len).map(|_| rng.byte()).collect()
}

/// Case count for `stages_agree`; a CI fuzz job can crank it with
/// `FUZZ_RUNS=<n> cargo nextest run`. One input compiles the program
/// twice and runs both, so the knob is capped like the other
/// generated-program legs. Invalid or unset values keep the default.
fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(40)
        .min(120)
}

#[test]
fn stages_agree() {
    let mut ran = 0u64;
    let mut twin_checked = 0u64;
    let mut twin_ran = 0u64;
    let runs = fuzz_runs();
    for seed in 0..runs {
        let len = 16 + usize::try_from(seed % 24).expect("len fits") * 11;
        let outcome = exercise(&rng_bytes(seed, len));
        ran += u64::from(outcome.ran);
        twin_checked += u64::from(outcome.twin_checked);
        twin_ran += u64::from(outcome.twin_ran);
    }
    // the execution vocabulary runs by construction: most inputs run,
    // and the twins keep pace (a formatter that turns a run into a
    // refusal fails inside the leg first)
    assert!(ran * 4 > runs, "most inputs must run (got {ran}/{runs})");
    assert!(
        twin_checked * 4 > runs,
        "most inputs must compile the formatted twin (got {twin_checked}/{runs})"
    );
    assert!(
        twin_ran > 0,
        "some formatted twins must run to their oracle (got {twin_ran}/{runs})"
    );
}
