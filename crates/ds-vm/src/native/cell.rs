//! # The owning container's natives (indices 112-121)
//!
//! A `box[t]` value is one RC'd heap object — the held value's whole
//! word span inline in a single object-table entry (the shared payload
//! layout; see [`crate::object::Objects`]). The held words are plain
//! value words under one owned count per `Ref` word, the list edge
//! contract. The construction and the store are the dispatcher's hooked
//! seams (`box_new`/`box_set`, whose slot bodies refuse): a
//! deinit-carrying held value stages the hook fact's stamp after its
//! span, and the mint needs the calling frame's version row and module
//! id. The copy-out read hands the span out under fresh counts and
//! refuses a claimed held value (the claim cannot copy), the borrowed
//! read answers the span with no count moved, the take moves the span
//! out whole (the container freeing at the caller's dying share, its
//! fact dying with the emptied container), and the content compare
//! walks both held spans. The read, the borrowed read, the take, and
//! the compare are pure; the take reads the container's count first — a
//! shared-count receiver refuses a claimed held value and copies a
//! free one (the other holders keep the value), a unique one moves in
//! place.

use super::{sink::ref_arg, *};
use crate::object::ElementSpan;

/// The hooked seams' refusal stub: the dispatcher's cell step owns the
/// construction and the store (the hook fact's mint needs the calling
/// frame's context), so a body reaching either slot names a seam the
/// lowering never emits.
pub(super) fn box_seam_fn(
    _heaps: &mut Heaps,
    _out: &mut OutputSink,
    _args: &[Value],
) -> Result<NativeResult, Trap> {
    Err(Trap::UnknownCallee {
        module: BUILTIN_MODULE.to_owned(),
        func: u32::MAX,
    })
}

pub(super) fn box_get_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let cell = ref_arg(args, 0)?;
    // the held span hands out under one fresh count per `Ref` word, the
    // container keeping its own — the checked read-out's contract, the
    // seam's retain. The answer lands plain: the call's own result type's
    // words with no discriminant (the total-by-result-type row's kind)
    let words = heaps.cell_get(cell)?;
    Ok(match words {
        ElementSpan::One(word) => NativeResult::Word(word),
        ElementSpan::Span(words) => NativeResult::Total { words },
    })
}

/// The borrowed read over a claimed held value: the held span's words
/// answer with no count moved and no claim registered, the container's
/// hook fact owning the value's death. The member tier's `get` reroutes
/// here whenever the held type carries a deinit claim, where the
/// copy-out read would hand a claimed value's words out with no claim
/// to carry.
#[allow(clippy::unnecessary_wraps)]
pub(super) fn box_read_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let cell = ref_arg(args, 0)?;
    let words = heaps.cell_read(cell)?;
    Ok(match words {
        ElementSpan::One(word) => NativeResult::Word(word),
        ElementSpan::Span(words) => NativeResult::Total { words },
    })
}

pub(super) fn box_take_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let cell = ref_arg(args, 0)?;
    // the held span moves out: a unique count transfers the container's
    // own edge counts to the answer (the ledger rows adopted, no count
    // mutation), a shared one copies out under fresh counts so every
    // holder keeps the value. The receiver's dying share decs at the
    // call's window flush, freeing the emptied container on the take's
    // unique path.
    let words = heaps.cell_take(cell)?;
    Ok(match words {
        ElementSpan::One(word) => NativeResult::Word(word),
        ElementSpan::Span(words) => NativeResult::Total { words },
    })
}

pub(super) fn box_eq_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    // both operands stay borrowed: the walk only reads
    Ok(NativeResult::Word(Value::Bool(
        heaps.content_eq(ref_arg(args, 0)?, ref_arg(args, 1)?)?,
    )))
}

/// The shared cell's identity compare: the two words answer whether they
/// name the same object, the held values never read. Both operands stay
/// borrowed — no count moves — and the answer is total (a fiber-confined
/// word's identity is its own word, so no store consult rides).
#[allow(clippy::unnecessary_wraps)]
pub(super) fn cell_eq_fn(
    _heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let l = ref_arg(args, 0)?;
    let r = ref_arg(args, 1)?;
    Ok(NativeResult::Word(Value::Bool(l == r)))
}
