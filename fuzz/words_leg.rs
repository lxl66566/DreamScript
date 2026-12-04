//! The shared leg for the code-word fuzz target: one function body's
//! 32-bit instruction words, decoded at a drawn pc. `ds_abi::uop::Inst`'s
//! decoder is the canonicity authority its consumers read — the loader's
//! body validation, the tier-1 dispatch, the claims pass, the REPL's last
//! word, and both compiled tiers' lowering — and the contract is a
//! bijection, not a filter: an accepted word re-encodes at its own pc to
//! its own bytes, and a refusal is the only other outcome. A module-scaled
//! input cannot state that, since the framing, the hash and the directory
//! gates answer before any word does, so this leg decodes words without a
//! module around them. Included by the cargo-fuzz target `fuzz_code_words`
//! and by the nextest mirror in `crates/ds-abi/tests/fuzz_code_words.rs`.

use ds_abi::uop::Inst;

/// One decoded frame: four little-endian bytes of a word plus one pc
/// selector.
const FRAME_LEN: usize = 5;

/// What one input drove: the word/pc pairs decoded and how many the
/// decoder accepted. The mirror asserts the acceptance rate stays real, so
/// a sweep that refuses everything cannot pass on the never-panic half
/// alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct Census {
    /// Word/pc pairs decoded.
    pub words: u64,
    /// Pairs the decoder accepted.
    pub accepted: u64,
}

/// The pcs one drawn word is decoded at: the selector's own index, its
/// mirror near the top of the pc range, and the last pc — the biased jump
/// arithmetic must not overflow at the top of the space.
fn pcs(selector: u8) -> [u32; 3] {
    let selector = u32::from(selector);
    [selector, u32::MAX - selector, u32::MAX]
}

/// Decodes the drawn words of `data`; a trailing partial frame is zero
/// padded, so a short input still drives a word.
pub fn exercise(data: &[u8]) -> Census {
    let mut census = Census::default();
    let mut frame = [0u8; FRAME_LEN];
    for chunk in data.chunks(FRAME_LEN) {
        frame.fill(0);
        frame[..chunk.len()].copy_from_slice(chunk);
        let word = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
        for pc in pcs(frame[4]) {
            census.words += 1;
            let Ok(inst) = Inst::decode(pc, word) else {
                continue;
            };
            census.accepted += 1;
            let encoded = inst.encode(pc).unwrap_or_else(|error| {
                panic!("word {word:#010x} at pc {pc} decodes but does not re-encode: {error:?}")
            });
            assert_eq!(
                encoded, word,
                "an accepted word must re-encode to its own bytes at its own pc"
            );
        }
    }
    census
}
