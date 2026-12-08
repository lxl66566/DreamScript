//! The fixture native library the bind e2e compiles with the host's own
//! rustc (`--crate-type cdylib`): a real C-ABI shared object whose
//! exported symbols the loading layer binds and the export reader
//! enumerates, no C toolchain involved. The borrowed-pair parameters and
//! the pair answers ride the one marshaling vocabulary, both dispatch
//! tiers included.

use std::{
    cell::UnsafeCell,
    sync::atomic::{AtomicUsize, Ordering},
};

#[unsafe(no_mangle)]
pub extern "C" fn ds_add(left: i64, right: i64) -> i64 {
    left.wrapping_add(right)
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_scale(value: f64, by: f64) -> f64 {
    value * by
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_answer() -> i64 {
    42
}

/// The borrowed-buffer legs' observable state: the unit-returning calls
/// write it, the word-returning calls read it back.
static RECORDED: AtomicUsize = AtomicUsize::new(0);

/// A data export beside the callables: the ELF table records the
/// global's `STT_OBJECT` kind for the reader to carry, while the loader
/// answers the data address exactly like a function — the blind seam the
/// bound tier's recorded-kind refusal closes.
#[unsafe(no_mangle)]
pub static DS_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Sums one borrowed buffer's bytes — the marshaling pair's pointer is
/// dereferenced, so a mis-staged word answers garbage, never a pass.
#[unsafe(no_mangle)]
pub extern "C" fn ds_tally(data: *const u8, len: usize) -> i64 {
    // SAFETY: the marshaling caller stages the borrow for the call's duration.
    unsafe { read_buffer(data, len) }
        .iter()
        .map(|&byte| i64::from(byte))
        .sum()
}

/// Sums one borrowed buffer's bytes weighed by a float word — the pair
/// followed by an FP word, the marshaling face's mixed placement.
#[unsafe(no_mangle)]
pub extern "C" fn ds_weighed(data: *const u8, len: usize, scale: f64) -> f64 {
    // SAFETY: the marshaling caller stages the borrow for the call's duration.
    let tally: f64 = unsafe { read_buffer(data, len) }
        .iter()
        .map(|&byte| f64::from(byte))
        .sum();
    tally * scale
}

/// Sums two borrowed buffers — two pairs, the four-GP-word envelope.
#[unsafe(no_mangle)]
pub extern "C" fn ds_total(
    first: *const u8,
    first_len: usize,
    second: *const u8,
    second_len: usize,
) -> i64 {
    ds_tally(first, first_len).wrapping_add(ds_tally(second, second_len))
}

/// Records one borrowed buffer's length and answers nothing — the unit
/// return over a pair.
#[unsafe(no_mangle)]
pub extern "C" fn ds_record(data: *const u8, len: usize) {
    let _ = data;
    RECORDED.store(len, Ordering::SeqCst);
}

/// Answers the last recorded length — the unit calls' observable
/// readback.
#[unsafe(no_mangle)]
pub extern "C" fn ds_recorded() -> i64 {
    RECORDED.load(Ordering::SeqCst) as i64
}

/// Clears the recorded length and answers nothing — the unit return
/// over no words at all.
#[unsafe(no_mangle)]
pub extern "C" fn ds_clear() {
    RECORDED.store(0, Ordering::SeqCst);
}

/// The one buffer the pair-answering calls borrow: each answer fills it,
/// so a repeated answer reuses the same bytes — the callee's ownership
/// story the marshaling face documents.
struct Scratch(UnsafeCell<[u8; 32]>);

// SAFETY: a bound call pins its fiber, and the interpreter copies each
// answer out before the library is called again.
unsafe impl Sync for Scratch {}

static SCRATCH: Scratch = Scratch(UnsafeCell::new([0; 32]));

/// One answered (pointer, length) pair as the C ABI spells it: a struct
/// of two integer words, the pointer first.
#[repr(C)]
pub struct DsPair {
    ptr: *const u8,
    len: usize,
}

/// Fills the shared buffer with `bytes` and answers it: no allocation
/// crosses the boundary, the callee keeping the buffer.
fn fill(bytes: &[u8]) -> DsPair {
    // SAFETY: see SCRATCH
    let scratch = unsafe { &mut *SCRATCH.0.get() };
    scratch[..bytes.len()].copy_from_slice(bytes);
    DsPair {
        ptr: scratch.as_ptr(),
        len: bytes.len(),
    }
}

/// Answers a string: the pair return over no staged words, the
/// enumerated transmute's shape.
#[unsafe(no_mangle)]
pub extern "C" fn ds_answer_text() -> DsPair {
    fill(b"dream")
}

/// Answers a two-byte buffer keyed by `kind`: the pair return beside one
/// staged word.
#[unsafe(no_mangle)]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub extern "C" fn ds_answer_bytes(kind: i64) -> DsPair {
    fill(&[kind as u8, 0xFF])
}

/// Answers the five staged words sum as decimal UTF-8: the pair return
/// past the fast-path envelope, five C words riding the libffi CIF path.
#[unsafe(no_mangle)]
pub extern "C" fn ds_answer_sum(a: i64, b: i64, c: i64, d: i64, e: i64) -> DsPair {
    fill(a.wrapping_add(b).wrapping_add(c).wrapping_add(d).wrapping_add(e).to_string().as_bytes())
}

/// Answers a null pointer beside a length: a malformed pair the face
/// refuses.
#[unsafe(no_mangle)]
pub extern "C" fn ds_answer_null() -> DsPair {
    DsPair {
        ptr: std::ptr::null(),
        len: 4,
    }
}

/// Answers the shared buffer under a length past the copy-out cap: the
/// face refuses rather than reading past the callee's buffer.
#[unsafe(no_mangle)]
pub extern "C" fn ds_answer_long() -> DsPair {
    DsPair {
        ptr: SCRATCH.0.get() as *const u8,
        len: 1024 * 1024 + 1,
    }
}

/// Answers bytes that are not UTF-8: a `string` answer refuses them.
#[unsafe(no_mangle)]
pub extern "C" fn ds_answer_invalid() -> DsPair {
    fill(&[0xFF, 0xFE])
}

/// One answered two-integer aggregate as the C ABI spells it: the wide
/// envelope's field pair, declaration order.
#[repr(C)]
pub struct DsFields {
    left: i64,
    right: i64,
}

/// Answers a two-int aggregate off one staged word: the wide return over
/// the enumerated transmute.
#[unsafe(no_mangle)]
pub extern "C" fn ds_fields(seed: i64) -> DsFields {
    DsFields {
        left: seed.wrapping_mul(3),
        right: seed.wrapping_sub(7),
    }
}

/// Answers a two-int aggregate off five staged words: the wide return
/// past the fast-path envelope, through the libffi CIF path.
#[unsafe(no_mangle)]
pub extern "C" fn ds_fields_wide(a: i64, b: i64, c: i64, d: i64, e: i64) -> DsFields {
    DsFields {
        left: a.wrapping_add(b).wrapping_sub(c),
        right: d.wrapping_mul(e),
    }
}

/// Answers the low byte's truth as the bool word: a `u8` parameter and
/// answer, the one-byte class both dispatch tiers stage.
#[unsafe(no_mangle)]
pub extern "C" fn ds_flag(flag: u8) -> u8 {
    u8::from(flag != 0)
}

/// Six bool parameters: the CIF path's byte storage for the bool word.
#[unsafe(no_mangle)]
pub extern "C" fn ds_flags(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8) -> u8 {
    u8::from(a + b + c + d + e + f != 0)
}

/// Eight staged words with two pairs and the mixed placement around
/// them: the CIF path's register placement over both files.
#[unsafe(no_mangle)]
#[allow(clippy::cast_precision_loss)]
pub extern "C" fn ds_mixed_eight(
    head: i64,
    data: *const u8,
    len: usize,
    scale: f64,
    tail: i64,
    more: *const u8,
    more_len: usize,
    factor: f64,
) -> f64 {
    // SAFETY: the marshaling caller stages the borrow for the call's duration.
    let tally: f64 = unsafe { read_buffer(data, len) }
        .iter()
        .map(|&byte| f64::from(byte))
        .sum();
    // SAFETY: see above
    let rest = unsafe { read_buffer(more, more_len) }
        .first()
        .copied()
        .map_or(0, i64::from);
    (head as f64 + tally) * scale * factor + (tail + rest) as f64
}

/// The borrowed bytes as a slice, an empty one for a null pointer (the
/// fixtures never stage one; the guard keeps the probe honest).
///
/// # SAFETY
///
/// The marshaling caller stages the borrow for the call's duration, so
/// the pointer and length describe a live buffer.
unsafe fn read_buffer<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if data.is_null() {
        return &[];
    }
    unsafe { std::slice::from_raw_parts(data, len) }
}
