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
    /// The count-increment shim (`RCINC`'s op).
    pub const RC_INC: usize = 3;
    /// The count-decrement shim (`RCDEC`'s op).
    pub const RC_DEC: usize = 4;
    /// The string-concatenation shim (`STRCAT`'s op): it interns the
    /// operands' joined bytes and spends the produced row's claim through
    /// the claims face, so the answer's count is the producer's own.
    pub const STR_CAT: usize = 5;
    /// The entered function's constant pool base: the `Const` slice the
    /// string loads index, carried here because the lowering's module
    /// carries no pool and the writer stays pool-agnostic.
    pub const POOL: usize = 6;
    /// The entered function's constant pool length.
    pub const POOL_LEN: usize = 7;
    /// The fiber pool base, the cross-heap routing table a word's owner
    /// half indexes.
    pub const FIBERS: usize = 8;
    /// The fiber pool length; the claim ledgers run parallel to it, so it
    /// sizes the claim slice too.
    pub const FIBERS_LEN: usize = 9;
    /// The running fiber's object store, the intern face's receiver.
    pub const OBJECTS: usize = 10;
    /// The running fiber's id.
    pub const CURRENT: usize = 11;
    /// Whether the store face is live (the seam runs only while it is).
    pub const CTX_LIVE: usize = 12;
    /// The claim ledgers' base, parallel to the fiber pool: the count
    /// moves' bookkeeping — the row an inc enters, the row a dec leaves,
    /// the gated foreign-dec check's reading, and the concatenation's
    /// spent claim.
    pub const CLAIMS: usize = 13;
    /// The context's word count.
    pub const WORDS: usize = 14;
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

    /// The RC pair appends past the string table: indices 0-2 are the
    /// spellings every earlier page baked (the writer patches byte
    /// offsets `index * 8` as stencil immediates), the two count shims
    /// take 3 and 4, and the faces follow.
    #[test]
    fn the_rc_shims_append_past_the_string_table() {
        assert_eq!(ctx::INTERN_BORROW, 0);
        assert_eq!(ctx::EQ_STR, 1);
        assert_eq!(ctx::NEQ_STR, 2);
        assert_eq!(ctx::RC_INC, 3, "the increment shim rides index 3");
        assert_eq!(ctx::RC_DEC, 4, "the decrement shim rides index 4");
        assert_eq!(
            ctx::POOL,
            ctx::STR_CAT + 1,
            "the faces follow the table's tail"
        );
        assert_eq!(ctx::CLAIMS, ctx::WORDS - 1);
    }

    /// The concatenation shim appends past the RC pair: indices 0-4 are
    /// the spellings every earlier page baked, the concat shim takes 5,
    /// and the faces follow — the table only ever appends, so a baked
    /// offset never moves.
    #[test]
    fn the_str_cat_shim_appends_past_the_rc_pair() {
        assert_eq!(ctx::INTERN_BORROW, 0);
        assert_eq!(ctx::EQ_STR, 1);
        assert_eq!(ctx::NEQ_STR, 2);
        assert_eq!(ctx::RC_INC, 3);
        assert_eq!(ctx::RC_DEC, 4, "the five spellings the pages baked stay");
        assert_eq!(ctx::STR_CAT, 5, "the concat shim rides index 5");
        assert_eq!(ctx::POOL, ctx::STR_CAT + 1, "the faces follow the table");
        assert_eq!(ctx::CLAIMS, ctx::WORDS - 1);
    }
}
