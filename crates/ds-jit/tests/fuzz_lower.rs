//! Randomized lowering property, the nextest-runnable stand-in for the
//! cargo-fuzz target `fuzz_lower` (the shared leg in `fuzz/ssa_leg.rs`,
//! included by path so target and mirror cannot drift): the dsmod reader
//! and [`ds_jit::lower`] never panic, an accepted module's SSA re-reads
//! consistently, lowering the same module again answers the identical IR,
//! and every refusal is a typed `LowerError`.
//!
//! The reader's hash gate makes arbitrary bytes useless past the never-panic
//! half, so the dense half draws structurally valid modules — typed
//! straight-line bodies and their refusal shapes — writes them, reads them
//! back, and lowers the result. The census keeps that draw honest: a sweep
//! that lowered every module or refused every module would pass one half of
//! the property alone.

#[path = "../../../fuzz/ssa_leg.rs"]
mod ssa_leg;

#[path = "../../../fuzz/drawn.rs"]
mod drawn;

use drawn::{Rng, drawn_module};
use ds_mod::write;
use ssa_leg::{Census, exercise, inspect, record};

/// Case count for the drawn-module sweep; a CI fuzz job can crank it with
/// `FUZZ_RUNS=<n> cargo nextest run`. Invalid or unset values keep the
/// default. One case is a handful of blocks, so the default stays cheap.
fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(120)
        .min(20_000)
}

/// The never-panic half over arbitrary bytes, module-header scale included.
#[test]
fn arbitrary_bytes_never_panic() {
    for seed in 0..96u64 {
        let len = usize::try_from(seed % 16).expect("fits") * 71;
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let bytes: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        // pure noise answers at the reader's framing, hash and directory
        // gates; the never-panic half is the whole claim here
        std::hint::black_box(exercise(&bytes));
    }
}

/// The dense half: drawn modules lower or refuse, and both verdicts occur.
#[test]
fn drawn_modules_lower_or_refuse_typed() {
    let runs = fuzz_runs();
    let mut total = Census::default();
    for seed in 0..runs {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let bytes = write(&drawn_module(&mut rng));
        let module = ds_mod::read(&bytes).expect("a drawn module reads back");
        record(&mut total, inspect(&module));
    }
    assert!(
        total.modules == runs,
        "every drawn module reaches the lowering (got {})",
        total.modules
    );
    assert_eq!(
        total.modules,
        total.lowered + total.refused,
        "each accepted module answers exactly one verdict"
    );
    assert!(
        total.lowered * 4 > total.modules,
        "the typed draw must lower (got {}/{})",
        total.lowered,
        total.modules
    );
    assert!(total.refused > 0, "the draw must reach the refusal paths");
}

/// Every committed seed of the fuzz corpus holds the property and the whole
/// corpus reaches the accept path. Only `*.dsmod` files are seeds; other
/// files in the directory are local campaign outputs and are skipped.
#[test]
fn corpus_seeds_hold_the_property() {
    const DIR: &str = "../../fuzz/corpus/fuzz_lower";
    let mut seeds: Vec<_> = std::fs::read_dir(DIR)
        .unwrap_or_else(|err| panic!("{DIR}: {err}"))
        .map(|entry| entry.expect("readable dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "dsmod"))
        .collect();
    seeds.sort();
    assert!(
        seeds.len() >= 3,
        "the committed seed corpus must be present (found {})",
        seeds.len()
    );
    let seed_count = u64::try_from(seeds.len()).expect("seed count fits u64");
    let mut total = Census::default();
    for path in seeds {
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        record(
            &mut total,
            inspect(&ds_mod::read(&bytes).expect("a seed is a module")),
        );
    }
    assert_eq!(total.modules, seed_count, "every seed reaches the lowering");
    assert!(
        total.lowered > 0,
        "the seed corpus must reach the accept path"
    );
    assert!(
        total.refused > 0,
        "the seed corpus must reach a typed refusal"
    );
}
