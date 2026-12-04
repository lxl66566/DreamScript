//! The word-1 call seam: the interpreter's entry into a compiled function.
//!
//! A flipped descriptor's word 1 names a compiled leaf entered with the
//! SysV argument registers — the scratch word array and the answer word's
//! address — and the call site's job is threefold: stage the arguments
//! into the scratch slots the leaf expects (its parameters sit at scratch
//! slots `0..params_len`), invoke the page, and answer the leaf's word for
//! the caller to place where a pushed frame's return would have gone.
//! The staging mirrors the tier-1 push exactly: `Raw`-staged words carry no
//! static kind, so the per-call check runs here just as `StackState::call`
//! runs it before a frame push, and every trap the push would raise at a
//! bad staged word rises here instead.
//!
//! The compiled leaf answers without growing the value stack: a chain of
//! compiled calls rides the host's native stack, so the per-entry
//! stack-limit compare never fires inside one and a drive that would
//! overflow tier-1 frames answers from the compiled leaf instead of
//! trapping.

use super::*;

/// Enters a resolved uop callee's compiled page when its descriptor
/// flipped, staging the arguments from the caller's outgoing-argument
/// area and answering the leaf's answer word. `None` means the callee
/// holds no compiled entry and the caller takes the ordinary push.
///
/// The facts row and the descriptor flip together at load, before the
/// version publishes, so the row read here cannot race the flip. The
/// borrows stay field-split (the registry and the stack read-only) so
/// every call arm can run this beside its own outstanding borrows.
pub(super) fn call(
    registry: &ModuleRegistry,
    stack: &Segment,
    version: VersionIdx,
    func: u32,
    caller: &FrameLayout,
    fp: usize,
) -> Result<Option<Value>, Trap> {
    let Some(facts) = registry.pinned(version).word1(func) else {
        return Ok(None);
    };
    let target = &registry.pinned(version).functions()[func as usize];
    let raw = raw_staged_words(caller, &target.layout);
    StackState::check_raw_staged(stack, raw.as_deref().unwrap_or(&[]), caller, fp)?;
    // stage: each argument word lands in the leaf's parameter slot, the
    // kind the callee's own parameter declares
    let mut scratch = [0u64; ds_jit::word1::SCRATCH_SLOTS];
    let body_len = caller.body_len();
    let kinds = target.layout.slots();
    let start = caller.arg_area().start;
    for index in 0..target.layout.params_len() {
        let slot = u8::try_from(start + index).expect("slot index fits u8");
        let word = read_value(stack, fp, slot, caller.slots(), body_len)?;
        scratch[index] = raw_of(index, word, kinds[index])?;
    }
    let mut answer: u64 = 0;
    let code: unsafe extern "C" fn(*mut u64, *mut u64) =
        unsafe { std::mem::transmute(target.entry.tier2_code()) };
    unsafe { code(scratch.as_mut_ptr(), std::ptr::from_mut(&mut answer)) };
    Ok(Some(value_of(answer, facts.answer)))
}

/// One argument word's scratch spelling, checked against the callee's
/// declared parameter kind: the same trap the frame push's staged-word
/// check answers.
fn raw_of(index: usize, word: Value, want: SlotType) -> Result<u64, Trap> {
    let found = word.slot_type();
    match (word, want) {
        (Value::I64(x), SlotType::I64) => Ok(x.cast_unsigned()),
        (Value::F64(x), SlotType::F64) => Ok(x.to_bits()),
        (Value::Bool(b), SlotType::Bool) => Ok(u64::from(b)),
        (Value::Tag(t), SlotType::Tag) => Ok(u64::from(t)),
        _ => Err(Trap::CallLayout(SlideError::TypeMismatch {
            index,
            staged: found,
            expected: want,
        })),
    }
}

/// The answer word's value spelling by its kind.
#[allow(clippy::cast_possible_truncation)]
fn value_of(word: u64, kind: SlotType) -> Value {
    match kind {
        SlotType::I64 => Value::I64(word.cast_signed()),
        SlotType::F64 => Value::F64(f64::from_bits(word)),
        SlotType::Bool => Value::Bool(word != 0),
        SlotType::Tag => Value::Tag(word as u8),
        // the writer compiles functions whose slots hold only these four
        // kinds, so a flipped descriptor's answer kind cannot escape them
        _ => unreachable!("a compiled entry's answer stays a scalar kind"),
    }
}
