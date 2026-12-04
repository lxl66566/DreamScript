//! The string intern rows: the content-keyed canonical objects and their fixed-seed hasher.

use super::*;

/// One intern row: the canonical object holding the content plus whether
/// the map's own pin holds a count on it. A pinned entry never decs to
/// zero, so its object never frees and its row never unbinds — the exact
/// lifetime a `KSTR_BORROW` word borrows.
#[derive(Clone, Copy, Debug)]
pub(super) struct Interned {
    pub(super) id: u32,
    pub(super) pinned: bool,
}

/// The intern map: content → its canonical object. Hashed by content
/// through a fixed-seed word hasher, so a load never pays the default
/// SipHash.
pub(super) type InternMap = HashMap<Box<str>, Interned, BuildHasherDefault<InternHasher>>;

/// The intern map's content hasher: the same multiply-rotate round the
/// claim ledger uses, one per 64-bit word of key bytes. The seed is
/// fixed, never per-process random, so a fuzz run replays exactly.
#[derive(Default)]
pub(super) struct InternHasher(pub(super) u64);

impl InternHasher {
    pub(super) fn mix(&mut self, word: u64) {
        self.0 = self.0.rotate_left(13) ^ word;
        self.0 = self.0.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

impl Hasher for InternHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        // the length rides its own round, so zero padding a short tail
        // never aliases a shorter key
        self.mix(bytes.len() as u64);
        let (words, tail) = bytes.as_chunks::<8>();
        for word in words {
            self.mix(u64::from_le_bytes(*word));
        }
        if !tail.is_empty() {
            let mut padded = [0u8; 8];
            padded[..tail.len()].copy_from_slice(tail);
            self.mix(u64::from_le_bytes(padded));
        }
    }

    fn write_u64(&mut self, n: u64) {
        self.mix(n);
    }
}
