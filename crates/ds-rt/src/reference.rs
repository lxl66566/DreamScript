//! The checked reference's word: two `I64` slots naming one arena element.
//!
//! The layout authority: the store's mint site, its deref check and every
//! later JIT elision read the pack/unpack below. A reference carries no count,
//! no claim and no ledger row, so the word stays plain scalars.

/// One checked reference (`ref[t]`): the backing arena's object id and the
/// element's slot index in word 0, the arena object's identity mint and the
/// slot's remembered generation in word 1.
///
/// Two `I64` slots, so no ABI slot class is added and no `Ref` word carries
/// it. Each field stays inside its own 32 bits, so one half reaching its
/// maximum never bleeds into its neighbour's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference {
    /// `arena: u32 | slot: u32` - the low half the backing arena's object id
    /// in the owning fiber's store, the high half the element's slot index.
    arena_word: i64,
    /// `mint: u32 | generation: u32` - the low half the arena object's
    /// identity mint, the high half the slot's remembered generation.
    stamp_word: i64,
}

impl Reference {
    /// Packs the four halves into the two-slot word.
    #[must_use]
    pub const fn pack(arena: u32, slot: u32, mint: u32, generation: u32) -> Self {
        Self {
            arena_word: pair(arena, slot),
            stamp_word: pair(mint, generation),
        }
    }

    /// The two value slots, word 0 first.
    #[must_use]
    pub const fn words(self) -> [i64; 2] {
        [self.arena_word, self.stamp_word]
    }

    /// Rebuilds the word from its two value slots.
    #[must_use]
    pub const fn from_words(words: [i64; 2]) -> Self {
        Self {
            arena_word: words[0],
            stamp_word: words[1],
        }
    }

    /// The backing arena's object id in the owning fiber's store.
    #[must_use]
    pub const fn arena(self) -> u32 {
        low(self.arena_word)
    }

    /// The element's slot index.
    #[must_use]
    pub const fn slot(self) -> u32 {
        high(self.arena_word)
    }

    /// The arena object's identity mint the reference remembered.
    #[must_use]
    pub const fn mint(self) -> u32 {
        low(self.stamp_word)
    }

    /// The slot's generation the reference remembered.
    #[must_use]
    pub const fn generation(self) -> u32 {
        high(self.stamp_word)
    }
}

/// Packs two halves into one value slot, `low` first.
#[allow(clippy::cast_lossless)]
const fn pair(low: u32, high: u32) -> i64 {
    low as i64 | (high as i64) << 32
}

/// The low 32 bits of one value slot.
#[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
const fn low(word: i64) -> u32 {
    (word & 0xffff_ffff) as u32
}

/// The high 32 bits of one value slot.
#[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
const fn high(word: i64) -> u32 {
    ((word >> 32) & 0xffff_ffff) as u32
}
