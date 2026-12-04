//! The word-1 call seam: the interpreter's entry into a compiled function.
//!
//! A flipped descriptor's word 1 names a compiled leaf entered with the
//! SysV argument registers — the scratch word array, the answer word's
//! address, and (in the fifth register) the frame's elision counter — and
//! the call site's job is threefold: stage the arguments into the scratch
//! words the leaf expects (its parameters sit past the trap record at the
//! array's base), invoke the page, and answer the leaf's word for the
//! caller to place where a pushed frame's return would have gone. The
//! staging mirrors the tier-1 push exactly: `Raw`-staged words carry no
//! static kind, so the per-call check runs here just as `StackState::call`
//! runs it before a frame push, and every trap the push would raise at a
//! bad staged word rises here instead.
//!
//! A covered body can trap where tier 1 traps it, so the page answers a
//! second door: the trap record at the scratch array's base. A page that
//! trapped reports through it, and the seam raises the trap naming the
//! position the interpreted dispatch's report would; the drive's caller
//! sites then render a frame per compiled hop exactly where tier 1's
//! pushes would have put them. The chain rides the trap words themselves:
//! each page records its function index and call-site word in the callee
//! base, and a trapped take records the callee base's offset, so the seam
//! walks the links between the entered page and the trapping one. A row's
//! call-site word also carries the tail hops its frame reused, and the
//! entry counter answers the trapping frame's own.
//!
//! The compiled leaf answers without growing the value stack: a chain of
//! compiled calls rides the host's native stack, so the per-entry
//! stack-limit compare never fires inside one and a drive that would
//! overflow tier-1 frames answers from the compiled leaf instead of
//! trapping.

use ds_jit::word1::{
    TRAP_CALLER_FN_SLOT, TRAP_CALLER_PC_SLOT, TRAP_FN_SLOT, TRAP_K_CVT_OUT_OF_RANGE,
    TRAP_K_DIVIDE_BY_ZERO, TRAP_K_INTEGER_OVERFLOW, TRAP_K_OVERSIZED_SHIFT, TRAP_KIND_SLOT,
    TRAP_LINK_SLOT, TRAP_PC_SLOT, TRAP_WORDS,
};

use super::*;

/// One page's row in a trap report: the page's function index, the word of
/// its call site in its own caller, and the tail hops that ended in it.
#[derive(Clone, Copy)]
pub(super) struct CallRow {
    /// The calling page's function-table index.
    pub func: u32,
    /// The call instruction's stream pc in the calling page.
    pub pc: u32,
    /// The tail transfers the page's frame reused: the frame's elision
    /// count, which the call boundary stamped beside the call site.
    pub elided: u32,
}

/// A page's trap report: the trapping position plus the chain of compiled
/// hops below the seam's entered page.
pub(super) struct PageTrap {
    /// The trapping function's table index.
    pub func: u32,
    /// The trapping word's stream pc.
    pub at: u32,
    /// The tail transfers the trapping page's frame reused.
    pub elided: u32,
    /// The compiled hops between the entered page and the trapping one,
    /// outermost first: one row per page, its own function index, call
    /// site, and reused tail hops.
    pub rows: Vec<CallRow>,
}

/// Why a compiled call refused at the seam: the trap plus where the
/// report belongs. The page's own record names the trapping position and
/// the chain that led there; a staging refusal names no position, so the
/// caller's own call-site pc answers — the same position the interpreted
/// push's refusal would report.
pub(super) struct SeamRefusal {
    /// The refusal itself.
    pub trap: Trap,
    /// The page's trap report, present exactly when the page trapped.
    pub page: Option<PageTrap>,
}

/// The report frames a page trap renders, outermost first: one frame per
/// plain hop, each carrying the function the frame ended as, the return pc
/// its row shows — the call site's word in its own caller, `entry` for the
/// seam's entered page — and the tail hops it reused. Tier 1 pushes
/// exactly these frames for the same chain, so the report's frames agree.
pub(super) fn report_frames(page: &PageTrap, entry: u32) -> Vec<(u32, u32, u32)> {
    let mut frames = Vec::with_capacity(page.rows.len() + 1);
    for (index, row) in page.rows.iter().enumerate() {
        let return_pc = if index == 0 { entry } else { page.rows[index - 1].pc + 1 };
        frames.push((row.func, return_pc, row.elided));
    }
    let return_pc = page.rows.last().map_or(entry, |row| row.pc + 1);
    frames.push((page.func, return_pc, page.elided));
    frames
}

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
) -> Result<Option<Value>, SeamRefusal> {
    let Some(facts) = registry.pinned(version).word1(func) else {
        return Ok(None);
    };
    let target = &registry.pinned(version).functions()[func as usize];
    let raw = raw_staged_words(caller, &target.layout);
    StackState::check_raw_staged(stack, raw.as_deref().unwrap_or(&[]), caller, fp)
        .map_err(|trap| seam(trap, None))?;
    // stage: each argument word lands in the leaf's parameter slot, past
    // the trap record words at the array's base, the kind the callee's
    // own parameter declares
    let mut scratch = [0u64; ds_jit::word1::SCRATCH_SLOTS];
    let body_len = caller.body_len();
    let kinds = target.layout.slots();
    let start = caller.arg_area().start;
    for index in 0..target.layout.params_len() {
        let slot = u8::try_from(start + index).expect("slot index fits u8");
        let word = read_value(stack, fp, slot, caller.slots(), body_len)
            .map_err(|trap| seam(trap, None))?;
        scratch[TRAP_WORDS + index] =
            raw_of(index, word, kinds[index]).map_err(|trap| seam(trap, None))?;
    }
    let mut answer: u64 = 0;
    // the entered frame's elision count: the page clears it at its entry, a
    // tail transfer counts into it, and a plain call's boundary stamps the
    // frame's count into the callee region's row before the callee's entry
    // clears it for the frame that call pushes
    let mut elided: u64 = 0;
    let code: unsafe extern "C" fn(*mut u64, *mut u64, u64, u64, *mut u64) =
        unsafe { std::mem::transmute(target.entry.tier2_code()) };
    unsafe {
        code(
            scratch.as_mut_ptr(),
            std::ptr::from_mut(&mut answer),
            0,
            0,
            std::ptr::from_mut(&mut elided),
        );
    }
    if scratch[TRAP_KIND_SLOT] != 0 {
        // the page trapped: the trap record names the kind, the trapping
        // word's pc, and the trapping function, all same-build facts the
        // writer's own stencils wrote
        let kind =
            usize::try_from(scratch[TRAP_KIND_SLOT]).expect("the trap record's kind fits usize");
        let trap = match kind {
            TRAP_K_INTEGER_OVERFLOW => Trap::IntegerOverflow,
            TRAP_K_DIVIDE_BY_ZERO => Trap::DivideByZero,
            TRAP_K_OVERSIZED_SHIFT => Trap::OversizedShift,
            TRAP_K_CVT_OUT_OF_RANGE => Trap::CvtOutOfRange,
            _ => unreachable!("the trap record's kind comes from this build's own stencils"),
        };
        let func =
            u32::try_from(scratch[TRAP_FN_SLOT]).expect("the writer's own table index fits u32");
        let at =
            u32::try_from(scratch[TRAP_PC_SLOT]).expect("the writer's own word index fits u32");
        let rows = chain_rows(registry, version, &scratch);
        // tier 1's counter saturates, so an outgrown count answers the same
        // honest lower bound
        let elided = u32::try_from(elided).unwrap_or(u32::MAX);
        return Err(seam(
            trap,
            Some(PageTrap {
                func,
                at,
                elided,
                rows,
            }),
        ));
    }
    Ok(Some(value_of(answer, facts.answer)))
}

/// The chain rows a trapping page's record links together, outermost
/// first: each page's call boundary wrote its own function index and
/// call-site word into the callee base, so walking the links from the
/// entered page names every page between it and the trap. A page that
/// trapped itself left its link cleared, which ends the walk; the module's
/// function table bounds it, since no acyclic chain visits a function
/// twice. A link outside the seam's buffer degrades to the rows read so
/// far.
fn chain_rows(registry: &ModuleRegistry, version: VersionIdx, scratch: &[u64]) -> Vec<CallRow> {
    let limit = registry.pinned(version).functions().len();
    let mut rows = Vec::new();
    let mut at = 0usize;
    while rows.len() < limit {
        let link = match u32::try_from(scratch[at + TRAP_LINK_SLOT]) {
            Ok(0) | Err(_) => break,
            Ok(link) => usize::try_from(link).expect("a word offset fits usize"),
        };
        let child = at + link;
        if child + TRAP_WORDS > scratch.len() {
            break;
        }
        // the call-site word's high half is the frame's elision count
        let site = scratch[child + TRAP_CALLER_PC_SLOT];
        let (Ok(func), Ok(pc), Ok(elided)) = (
            u32::try_from(scratch[child + TRAP_CALLER_FN_SLOT]),
            u32::try_from(site & 0xffff_ffff),
            u32::try_from(site >> 32),
        ) else {
            break;
        };
        rows.push(CallRow { func, pc, elided });
        at = child;
    }
    rows
}

/// One seam refusal in flight.
fn seam(trap: Trap, page: Option<PageTrap>) -> SeamRefusal {
    SeamRefusal { trap, page }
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
