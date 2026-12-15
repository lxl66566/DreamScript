//! Randomized code-word property, the nextest-runnable stand-in for the
//! cargo-fuzz target `fuzz_code_words` (the shared leg in
//! `fuzz/words_leg.rs`, included by path so target and mirror can never
//! drift): the body-word decoder answers every word and pc without a
//! panic, and an accepted word re-encodes at its own pc to its own bytes.
//! The census keeps the sweep drawn — a leg that refused every word would
//! pass on the never-panic half alone while proving nothing about the
//! bijection.

#[path = "../../../fuzz/words_leg.rs"]
mod words_leg;

use words_leg::{Census, exercise};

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

/// Bytes per run: five-byte frames, so one run decodes 204 words at three
/// pcs each.
const BYTES_PER_RUN: usize = 1024;

/// Case count for `drawn_words_decode_canonically_or_refuse`; a CI fuzz
/// job can crank it with `FUZZ_RUNS=<n> cargo nextest run`. One case is a
/// few hundred decodes, so the default keeps ordinary runs cheap. Invalid
/// or unset values keep the default.
fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(240)
        .min(20_000)
}

#[test]
fn drawn_words_decode_canonically_or_refuse() {
    let runs = fuzz_runs();
    let mut total = Census::default();
    for seed in 0..runs {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let bytes: Vec<u8> = (0..BYTES_PER_RUN).map(|_| rng.byte()).collect();
        let census = exercise(&bytes);
        total.words += census.words;
        total.accepted += census.accepted;
    }
    assert!(total.words > 0, "the sweep must decode words");
    // the assigned opcodes hold a fifth of the 32-bit space, so an even
    // draw decodes about that share; a refactor that started refusing
    // them would empty the bijection half of the leg
    assert!(
        total.accepted * 6 > total.words,
        "the assigned opcodes' share of the drawn words must decode (got {}/{})",
        total.accepted,
        total.words
    );
}

/// Every committed seed frame holds the property, and the corpus reaches
/// both census paths: the valid-word baseline keeps the campaign's accept
/// path anchored, and the unknown-major frame pins the refusal half. Only
/// `*.frame` files are seeds; extension-less files are local campaign
/// outputs and are skipped so the run stays deterministic.
#[test]
fn corpus_frames_hold_the_property() {
    const DIR: &str = "../../fuzz/corpus/fuzz_code_words";
    let mut seeds: Vec<_> = std::fs::read_dir(DIR)
        .unwrap_or_else(|err| panic!("{DIR}: {err}"))
        .map(|entry| entry.expect("readable dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "frame"))
        .collect();
    seeds.sort();
    assert!(
        seeds.len() >= 5,
        "the committed seed corpus must be present (found {})",
        seeds.len()
    );
    let mut total = Census::default();
    for path in seeds {
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let census = exercise(&bytes);
        total.words += census.words;
        total.accepted += census.accepted;
    }
    assert!(total.words > 0, "the seed frames must decode words");
    assert!(
        total.accepted > 0,
        "the seed frames must reach the accept path (got {}/{})",
        total.accepted,
        total.words
    );
}
