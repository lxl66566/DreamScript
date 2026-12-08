//! The word-1 heap context: the per-entry faces a compiled page reaches
//! through the trap record's context word.
//!
//! A compiled page is built once per module version and entered by every
//! fiber that runs it, so the page itself bakes no fiber id, object id, or
//! heap address. The entering call seam stamps the record's context word
//! with a pointer to one [`Ctx`], built from the running fiber's faces and
//! the entered function's pool, whose frame outlives the whole compiled
//! chain the entry starts. Every heap stencil loads that word and calls
//! the one shim its operation names through the table, and a page-to-page
//! call forwards the word beside the staged arguments, so a chain of pages
//! rides the one entry's context.
//!
//! The layout is an opaque word array with named indices: this crate owns
//! the spelling, the writer bakes the table offsets as stencil immediates,
//! and the VM builds and reads the words, so the three cannot drift. The
//! shim table holds one function pointer per operation in fixed order —
//! never a kind-dispatching entrypoint — and a new operation appends its
//! pointer, keeping every baked offset stable.

/// The context's word indices. The shim pointers come first; the faces
/// follow.
pub mod ctx {
    /// The borrow-intern shim (`KSTR_BORROW`'s op).
    pub const INTERN_BORROW: usize = 0;
    /// The string-equality shim (`EQSTR`'s op).
    pub const EQ_STR: usize = 1;
    /// The string-inequality shim (`NEQSTR`'s op).
    pub const NEQ_STR: usize = 2;
    /// The entered function's constant pool base: the `Const` slice the
    /// string loads index, carried here because the lowering's module
    /// carries no pool and the writer stays pool-agnostic.
    pub const POOL: usize = 3;
    /// The entered function's constant pool length.
    pub const POOL_LEN: usize = 4;
    /// The fiber pool base, the cross-heap routing table a word's owner
    /// half indexes.
    pub const FIBERS: usize = 5;
    /// The fiber pool length.
    pub const FIBERS_LEN: usize = 6;
    /// The running fiber's object store, the intern face's receiver.
    pub const OBJECTS: usize = 7;
    /// The running fiber's id.
    pub const CURRENT: usize = 8;
    /// Whether the store face is live (the seam runs only while it is).
    pub const CTX_LIVE: usize = 9;
    /// The context's word count.
    pub const WORDS: usize = 10;
}

/// One heap shim: the context pointer, the answer word's address, two
/// operand words, and the returned kind code. Zero answers a clean op with
/// the result word in the answer word; a nonzero return names a trap
/// record kind code with the trap's payload in the answer word, and the
/// calling stencil writes the record and takes the page's trap exit. The
/// operands' meanings are the op's own (a pool index, a raw word): this
/// crate spells the calling convention, the VM spells each shim's face.
pub type Shim = unsafe extern "C" fn(*const Ctx, *mut u64, u64, u64) -> u64;

/// The per-entry context a compiled page's heap stencils reach through the
/// record's context word. Opaque words at the named indices: the VM builds
/// it on the seam's frame, the writer patches only the table offsets.
#[repr(C)]
pub struct Ctx {
    words: [u64; ctx::WORDS],
}

impl Ctx {
    /// A zeroed context, ready for the seam's stamping.
    #[must_use]
    pub const fn zeroed() -> Self {
        Self {
            words: [0; ctx::WORDS],
        }
    }

    /// Writes one face word.
    #[must_use]
    pub const fn with_word(mut self, at: usize, word: u64) -> Self {
        self.words[at] = word;
        self
    }

    /// Reads one face word.
    #[must_use]
    pub const fn word(&self, at: usize) -> u64 {
        self.words[at]
    }

    /// Writes one shim pointer into the table.
    #[must_use]
    pub fn with_shim(mut self, at: usize, shim: Shim) -> Self {
        self.words[at] = shim as usize as u64;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::{Ctx, Shim, ctx};

    /// A shim round-trips through the word array at its named index, so
    /// the writer's baked offsets and the VM's table stay one spelling.
    #[test]
    fn a_shim_round_trips_at_its_index() {
        unsafe extern "C" fn probe(_ctx: *const Ctx, _out: *mut u64, _a: u64, _b: u64) -> u64 {
            0
        }
        let shim: Shim = probe;
        let built = Ctx::zeroed().with_shim(ctx::EQ_STR, shim);
        assert_eq!(built.word(ctx::EQ_STR), probe as usize as u64);
        assert_eq!(
            built.word(ctx::INTERN_BORROW),
            0,
            "unwritten words stay zero"
        );
        let word_ctx = built.with_word(ctx::CURRENT, 7);
        assert_eq!(word_ctx.word(ctx::CURRENT), 7);
        assert_eq!(word_ctx.word(ctx::EQ_STR), probe as usize as u64);
    }
}
