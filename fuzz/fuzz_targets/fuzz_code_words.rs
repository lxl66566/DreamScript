#![no_main]

// Property: a module body's 32-bit instruction words decode under a total
// function — no word and no pc panics — and every accepted word
// re-encodes at its own pc to its own bytes, the bijection `ds-abi`'s
// encoding documents. Arbitrary bytes drive the decoder densely here;
// behind a whole module the framing, hash and directory gates answer
// first. The shared leg lives in `words_leg.rs`; the nextest-runnable
// mirror is crates/ds-abi/tests/fuzz_code_words.rs.
#[path = "../words_leg.rs"]
mod words_leg;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let census = words_leg::exercise(data);
    std::hint::black_box((census.words, census.accepted));
});
