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
//!
//! A sealed page bakes no fiber id, object id, or heap address: every heap
//! word a page touches routes through the context pointer at the record's
//! seventh word. This seam builds one [`ds_abi::word1::Ctx`] on its own
//! frame — the running fiber's intern and count faces, the cross-heap
//! routing table with its claim ledgers, and the entered function's pool
//! — stamps the pointer into the staged record, and enters; the entry
//! stencil leaves the word standing and a page-to-page call forwards it
//! beside the staged arguments, so a chain of pages rides one entry's
//! context and the context's frame (this seam's) outlives the whole chain.
//! A shim failure traps through the record as a kind code this seam maps
//! exhaustively, the payload riding the answer word.

use ds_abi::{
    native::{
        BUILTIN_ABS, BUILTIN_ATAN2, BUILTIN_BOX_EQ, BUILTIN_BOX_READ, BUILTIN_BYTE_AT,
        BUILTIN_BYTE_COMPARE, BUILTIN_BYTE_LIST, BUILTIN_BYTE_OF, BUILTIN_BYTES_COMPARE,
        BUILTIN_BYTES_CONCAT, BUILTIN_BYTES_HASH, BUILTIN_BYTES_INDEX_OF, BUILTIN_BYTES_JOIN,
        BUILTIN_BYTES_OF, BUILTIN_CELL_EQ, BUILTIN_CHAR_AT, BUILTIN_CHAR_COMPARE,
        BUILTIN_CHAR_HASH, BUILTIN_CHAR_OF, BUILTIN_CODE_OF, BUILTIN_COLLECT, BUILTIN_CONCAT,
        BUILTIN_CONS, BUILTIN_FILTER, BUILTIN_FIRST, BUILTIN_FLOAT_HASH, BUILTIN_FLOOR,
        BUILTIN_INDEX_OF, BUILTIN_INT_OF_BYTE, BUILTIN_INT_OF_U32, BUILTIN_LEN,
        BUILTIN_LIST_CONCAT, BUILTIN_LIST_COUNT, BUILTIN_LIST_EQ, BUILTIN_LIST_GET,
        BUILTIN_LIST_LEN, BUILTIN_LIST_NEW, BUILTIN_LIST_PUSH, BUILTIN_LIST_PUSH_UNIQUE,
        BUILTIN_MAP, BUILTIN_MAP_COUNT, BUILTIN_MAP_GET, BUILTIN_MAP_KEYS, BUILTIN_MAP_LEN,
        BUILTIN_MAP_NEW, BUILTIN_MAP_SET, BUILTIN_MAX, BUILTIN_MIN, BUILTIN_PARSE_INT,
        BUILTIN_PARTITION, BUILTIN_REDUCE, BUILTIN_REPLACE, BUILTIN_SORT, BUILTIN_SORT_BY,
        BUILTIN_SPLIT, BUILTIN_SQRT, BUILTIN_STR_BOOL, BUILTIN_STR_BYTE_LEN, BUILTIN_STR_CHAR,
        BUILTIN_STR_COMPARE, BUILTIN_STR_ENDS_WITH, BUILTIN_STR_FLOAT, BUILTIN_STR_HASH,
        BUILTIN_STR_INT, BUILTIN_STR_STARTS_WITH, BUILTIN_SUBSTRING, BUILTIN_TAIL,
        BUILTIN_TO_FLOAT, BUILTIN_TO_LOWER, BUILTIN_TOTAL_COMPARE, BUILTIN_TRAP, BUILTIN_TRIM,
        BUILTIN_U32_OF, BUILTIN_UTF8_DECODE, BUILTIN_UTF8_ENCODE, OP_CLOSE_RAW, OP_FS_SEP,
        OP_NET_CLOSE, OP_NET_LISTENER_CLOSE, OP_NET_LOCAL_ADDR, OP_PRINT, OP_PRINTLN,
        OP_PROC_CLOSE, OP_PROC_CLOSE_IN, OP_PROC_WRITE, OP_READ_RAW, OP_SEEK_RAW, OP_WRITE_RAW,
    },
    word1::{self, Ctx},
};
use ds_jit::word1::{
    TRAP_CALLER_FN_SLOT, TRAP_CALLER_PC_SLOT, TRAP_CTX_SLOT, TRAP_FN_SLOT, TRAP_KIND_SLOT,
    TRAP_LINK_SLOT, TRAP_PC_SLOT, TRAP_WORDS, TrapKind,
};
use ds_rt::{Arena, ArenaMisuse, Mark};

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
    /// The kept reentry rows a hosted trap's callable body left, in
    /// callinfo order (outermost first): one synthetic report frame per
    /// row, its own version row and function, a sentinel return pc. The
    /// plain page traps carry none — their chains ride the record's
    /// links alone.
    pub hosted: Vec<PageHostedRow>,
}

/// One kept reentry row of a hosted trap: the frame's own version and
/// function, the tail transfers it reused.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PageHostedRow {
    /// The reentry frame's version row.
    pub version: VersionIdx,
    /// The reentry frame's function-table index.
    pub func: u32,
    /// The tail transfers the frame reused.
    pub elided: u32,
}

/// The stash a callable body's hosted trap leaves on the driving VM: the
/// full trap plus the kept reentry rows. The shim pops the frames and
/// answers the record's `HostedTrap` kind; the seam reads the stash,
/// clears it, and raises the trap through the page report.
#[derive(Debug)]
pub(crate) struct PageHostedTrap {
    /// The trap itself, spelled whole — the shim carries no payload
    /// through the record for it.
    pub trap: Trap,
    /// The kept reentry rows, outermost first.
    pub rows: Vec<PageHostedRow>,
}

/// Why a compiled call refused at the seam: the trap plus where the
/// report belongs, or the stop discipline the page's back-edge stop door
/// observed. The page's own record names the trapping position and the
/// chain that led there; a staging refusal names no position, so the
/// caller's own call-site pc answers — the same position the interpreted
/// push's refusal would report. The stop disciplines cannot end here —
/// the cargo park and the cancel cut end rides and switch frames at the
/// dispatch's arms, which this seam is not inside — so they surface as
/// the arm's own door shape, the value stack exactly as the interpreted
/// edge would have found it (the page chain pushed nothing and unwound
/// through bare returns).
pub(super) enum SeamRefusal {
    /// A trap, or the staging refusal: the trap path, the page report
    /// riding it when the page named one.
    Trap {
        /// The refusal itself.
        trap: Trap,
        /// The page's trap report, present exactly when the page trapped.
        page: Option<PageTrap>,
    },
    /// The batch pump's stop door: the ride ends Preempted at the call
    /// site, the host re-executing the call against its own state — the
    /// shadow bounce's park shape.
    Cargo,
    /// The cancel cut: the adjudication the interpreted back edge runs,
    /// answered by the calling arm.
    Cancel,
    /// The dev host's suspension request the page's stop door observed:
    /// the same ride-end park the cargo door answers, the calling arm
    /// parking the fiber at its own site, the drive ending with the bare
    /// bounce tag the suspension outcome carries.
    Suspend,
    /// The eligibility-gated fair OSR exit: the entered page's own back
    /// edge handed the turn ceiling to the interpreted cadence. `live`
    /// is the edge transfer — the body slots' exit versions in slot
    /// order, copied out of the seam's buffer before it dies — and
    /// `func`/`at` name the record's own position (the back edge's
    /// stream pc). The entry seams' consumers spill `live` into the
    /// standing entry frame and park at the back edge; the resume is
    /// mid-body interpreted, never a whole-body restart (the level-based
    /// wait would re-bite one).
    Fair {
        /// The door's own function (the marked entered function).
        func: u32,
        /// The back edge's stream pc, the resume point.
        at: u32,
        /// The body slots' exit versions, slot order.
        live: Vec<u64>,
    },
}

/// The report frames a page trap renders, outermost first: one frame per
/// plain hop, each carrying the version the frame ended as (the
/// uniform-version chain's own, a hosted row its own), the function the
/// frame ended as, the return pc its row shows — the call site's word in
/// its own caller, `entry` for the seam's entered page, the sentinel for
/// a hosted row — and the tail hops it reused. Tier 1 pushes exactly
/// these frames for the same chain, so the report's frames agree: a
/// hosted trap's kept rows sit innermost with the sentinel metadata, so
/// the frames behind them render hosted, tier 1's own rendering of a
/// reentry chain.
pub(super) fn report_frames(
    version: VersionIdx,
    page: &PageTrap,
    entry: u32,
) -> Vec<(VersionIdx, u32, u32, u32)> {
    let mut frames = Vec::with_capacity(page.rows.len() + page.hosted.len() + 1);
    for (index, row) in page.rows.iter().enumerate() {
        let return_pc = if index == 0 { entry } else { page.rows[index - 1].pc + 1 };
        frames.push((version, row.func, return_pc, row.elided));
    }
    let return_pc = page.rows.last().map_or(entry, |row| row.pc + 1);
    frames.push((version, page.func, return_pc, page.elided));
    for row in &page.hosted {
        // the sentinel return pc: the metadata word tier 1's reentry
        // frames carry, rendering the frames behind them hosted
        frames.push((row.version, row.func, u32::MAX, row.elided));
    }
    frames
}

/// One compiled page's answer at the plain-call seam: the word answer
/// decoded by the facts row, or the raw span answer the page wrote at
/// the seam's own buffer — the calling arm copies the words into the
/// caller's overlay whole, the decode staying tier 1's own read of its
/// slots. The entry, tail, hosted, and debugger seams refuse the span
/// shape and fall to the interpreted run.
pub(super) enum SeamAnswer {
    /// The one word answer, decoded by the facts row's spelling.
    Word(Value),
    /// The span answer: `len` words decoded by the facts row's packed
    /// kinds — the ret words' own kinds the writer joined per position —
    /// the convention bounding the width.
    Span {
        words: [Value; word1::ret_span::MAX_WORDS],
        len: usize,
    },
}

/// Enters a resolved uop callee's compiled page when its descriptor
/// flipped, staging the arguments from the caller's outgoing-argument
/// area and answering the leaf's answer word. `None` means the caller
/// takes the ordinary push: the callee holds no compiled entry, or the
/// entry refuses to stage a word — a callable-defaulted closure staged
/// into a `Fn` parameter slot, a shape whose raw bits a page cannot
/// spell (the page's internal `Fn` words are scalar mints by this
/// gate, the word-1 callable-call trip's own decode fact). `ctx`
/// is the heap context the caller built on its own frame; the stamp
/// copies only its pointer, so the context outlives every page the entry
/// starts.
///
/// The facts row and the descriptor flip together at load, before the
/// version publishes, so the row read here cannot race the flip. The
/// borrows stay field-split (the registry and the stack read-only) so
/// every call arm can run this beside its own outstanding borrows.
pub(super) fn call(
    registry: &ModuleRegistry,
    stack: &Segment,
    ctx: &Ctx,
    version: VersionIdx,
    func: u32,
    caller: &FrameLayout,
    fp: usize,
    extra: &[Value],
) -> Result<Option<SeamAnswer>, SeamRefusal> {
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
    // the buffer's own end rides the context: the call-out shims bound
    // their answer writes against it, the leaf-local analogue of the
    // overlay write's bounds check
    let ctx = ctx.with_word(
        word1::ctx::SCRATCH_END,
        scratch.as_ptr() as u64 + (ds_jit::word1::SCRATCH_SLOTS * 8) as u64,
    );
    scratch[TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
    let body_len = caller.body_len();
    let kinds = target.layout.slots();
    let start = caller.arg_area().start;
    for index in 0..target.layout.params_len() {
        let slot = u8::try_from(start + index).expect("slot index fits u8");
        let word = read_value(stack, fp, slot, caller.slots(), body_len)
            .map_err(|trap| seam(trap, None))?;
        // a callable-defaulted closure staged into a `Fn` slot: the raw
        // word cannot carry the shape (a page's internal `Fn` words are
        // scalar mints by the raw_of gate below), so the entry refuses
        // and the caller runs the ordinary push — the interpreted run
        // answers the call tier 1's own way
        if matches!(word, Value::Ref(_)) && kinds[index] == SlotType::Fn {
            return Ok(None);
        }
        scratch[TRAP_WORDS + index] =
            raw_of(index, word, kinds[index]).map_err(|trap| seam(trap, None))?;
    }
    // the staged words past the parameters: a closure call's capture block
    // and the reserved closure word, the same slots the interpreted push's
    // copy-in writes. Each checks against the callee slot's declared kind,
    // the same discipline the parameter loop runs
    for (at, word) in extra.iter().enumerate() {
        let index = target.layout.params_len() + at;
        let Some(want) = kinds.get(index).copied() else {
            return Err(seam(
                Trap::SlotOutOfRange {
                    slot: u8::try_from(index).unwrap_or(u8::MAX),
                    frame_slots: kinds.len(),
                },
                None,
            ));
        };
        scratch[TRAP_WORDS + index] =
            raw_of(index, *word, want).map_err(|trap| seam(trap, None))?;
    }
    let code: unsafe extern "C" fn(*mut u64, *mut u64, u64, u64, *mut u64) =
        unsafe { std::mem::transmute(target.entry.tier2_code()) };
    // the span answer's buffer: the page writes the words through the
    // answer address, the convention bounding the width, so the buffer
    // lives on the seam's frame — stable under the value stack's own
    // growth, which a hosted reentry inside the page may drive
    let mut span = [0u64; word1::ret_span::MAX_WORDS];
    let mut answer: u64 = 0;
    let span_boundary = facts.words > 1;
    if span_boundary {
        run_page(
            registry,
            version,
            &mut scratch,
            &ctx,
            code,
            span.as_mut_ptr(),
        )?;
    } else {
        run_page(
            registry,
            version,
            &mut scratch,
            &ctx,
            code,
            std::ptr::from_mut(&mut answer),
        )?;
    }
    // the clean exit's boundary drain: the page's epilogue deaths queue
    // their fires past the page's last call door
    // SAFETY: the context is the stamping this call built
    unsafe { drain_boundary_fires(&ctx)? };
    Ok(Some(if span_boundary {
        // the words decode by the facts row's packed kinds — the ret
        // words' own kinds, joined per position across the return paths
        // and gated to the decodable set at the writer; the overlay
        // windows name the callee's own call sites' staging shapes, no
        // fact about the answer. The width the writer refused past the
        // convention, so the run fits the buffer
        let mut words = [Value::I64(0); word1::ret_span::MAX_WORDS];
        for (at, word) in span.iter().enumerate().take(usize::from(facts.words)) {
            let want = facts
                .span_kind(at)
                .expect("the facts row spells the span width's kinds");
            words[at] = value_of(*word, want);
        }
        SeamAnswer::Span {
            words,
            len: usize::from(facts.words),
        }
    } else {
        SeamAnswer::Word(value_of(answer, facts.answer))
    }))
}

/// The staged page's invocation: enters the code and maps the trap
/// record — the exhaustive kind table, the chain rows, the hosted
/// stash — into the seam refusal the calling arm answers, the raw
/// answer word (the span answer's head, the trap payloads riding the
/// same address) for the caller's own decode. Shared by the plain-call
/// seam and the entry seam.
fn run_page(
    registry: &ModuleRegistry,
    version: VersionIdx,
    scratch: &mut [u64; ds_jit::word1::SCRATCH_SLOTS],
    ctx: &Ctx,
    code: unsafe extern "C" fn(*mut u64, *mut u64, u64, u64, *mut u64),
    answer: *mut u64,
) -> Result<(), SeamRefusal> {
    // the entered frame's elision count: the page clears it at its entry, a
    // tail transfer counts into it, and a plain call's boundary stamps the
    // frame's count into the callee region's row before the callee's entry
    // clears it for the frame that call pushes
    let mut elided: u64 = 0;
    unsafe {
        code(
            scratch.as_mut_ptr(),
            answer,
            0,
            0,
            std::ptr::from_mut(&mut elided),
        );
    }
    // the answer word after the run: the clean answer, or the trap
    // payload a shim's trap arm forwarded through the same address
    let answer: u64 = unsafe { *answer };
    if scratch[TRAP_KIND_SLOT] != 0 {
        // the page trapped: the trap record names the kind, the trapping
        // word's pc, and the trapping function, all same-build facts the
        // writer's own stencils wrote
        let kind = TrapKind::from_code(scratch[TRAP_KIND_SLOT])
            .expect("the trap record's kind comes from this build's own stencils");
        let func =
            u32::try_from(scratch[TRAP_FN_SLOT]).expect("the writer's own table index fits u32");
        let at =
            u32::try_from(scratch[TRAP_PC_SLOT]).expect("the writer's own word index fits u32");
        let rows = chain_rows(registry, version, scratch);
        // exhaustive over the generated kinds: a manifest row added without
        // its trap here fails this seam's build. A shim kind's payload
        // rides the answer word the trap arm forwarded; the narrowing is
        // the payload's own spelling. The stop codes the back-edge door
        // answers surface through the same record: the trap class rides
        // the ordinary trap path, the ride-end class returns the arm's
        // own door shape.
        #[allow(clippy::cast_possible_truncation)]
        let trap = match kind {
            TrapKind::IntegerOverflow => Trap::IntegerOverflow,
            TrapKind::DivideByZero => Trap::DivideByZero,
            TrapKind::OversizedShift => Trap::OversizedShift,
            TrapKind::CvtOutOfRange => Trap::CvtOutOfRange,
            TrapKind::PoolKind => Trap::PoolKind {
                kidx: (answer & 0xffff) as u16,
                expected: ConstKind::Str,
                found: ConstKind::from_code((answer >> 16) as u8)
                    .expect("the shim's payload spells a pool kind"),
            },
            TrapKind::UnknownObject => Trap::UnknownObject { obj: answer as u32 },
            // the generic call-out's honest surfaces: a claimed container
            // refusing the copy its producer body makes, and a corrupted
            // evidence word — each payload one word, the narrowing the
            // payload's own spelling
            TrapKind::ClaimCopy => Trap::ClaimCopy { obj: answer as u32 },
            // the capture block's corrupted-stamp tripwire: the strip
            // answered none, so no payload rides
            TrapKind::MalformedHookStamp => Trap::MalformedHookStamp,
            TrapKind::UnknownInstance => Trap::UnknownInstance {
                evidence: answer.cast_signed(),
            },
            // the callable rows' hosted trap: the shim stashed the whole
            // trap plus the kept reentry rows and popped the frames, so
            // the report can rebuild the chain below them. An empty stash
            // behind the kind is the corrupted-record class, answered
            // loud — the bogus-object arm names no live object.
            TrapKind::HostedTrap => {
                // SAFETY: the context is the stamping this call built; the
                // VM pointer is its last face
                let vm = unsafe { &mut *(ctx.word(word1::ctx::VM) as *mut Vm) };
                let Some(hosted) = vm.page_hosted.take() else {
                    return Err(seam(
                        Trap::UnknownObject { obj: 0 },
                        Some(PageTrap {
                            func,
                            at,
                            elided: 0,
                            rows,
                            hosted: Vec::new(),
                        }),
                    ));
                };
                let elided = u32::try_from(elided).unwrap_or(u32::MAX);
                return Err(seam(
                    hosted.trap,
                    Some(PageTrap {
                        func,
                        at,
                        elided,
                        rows,
                        hosted: hosted.rows,
                    }),
                ));
            },
            // the fires door's refused boundary drain: the drain's own
            // trap stashed whole, the report naming the door's position.
            // An empty stash behind the kind is the corrupted-record
            // class, answered loud — the bogus-object arm names no live
            // object.
            TrapKind::FiresTrap => {
                // SAFETY: the context is the stamping this call built; the
                // VM pointer is its last face
                let vm = unsafe { &mut *(ctx.word(word1::ctx::VM) as *mut Vm) };
                let Some(trap) = vm.page_fires_trap.take() else {
                    return Err(seam(
                        Trap::UnknownObject { obj: 0 },
                        Some(PageTrap {
                            func,
                            at,
                            elided: 0,
                            rows,
                            hosted: Vec::new(),
                        }),
                    ));
                };
                let elided = u32::try_from(elided).unwrap_or(u32::MAX);
                return Err(seam(
                    trap,
                    Some(PageTrap {
                        func,
                        at,
                        elided,
                        rows,
                        hosted: Vec::new(),
                    }),
                ));
            },
            // the stop door's trap class rides the ordinary trap path, the
            // report naming the door's own position
            TrapKind::StopInterrupt => Trap::Interrupt,
            TrapKind::StopOutOfFuel => Trap::OutOfFuel,
            TrapKind::StopOutOfHeap => {
                // the observation charged the window past the cap: the
                // same fact the dispatch's charge reports, re-read whole —
                // nothing ran between the shim's answer and this seam but
                // the record write and the chain of bare returns
                //
                // # Safety
                //
                // the context is the stamping this call built; the VM
                // pointer is its last face
                let vm = unsafe { &mut *(ctx.word(word1::ctx::VM) as *mut Vm) };
                let words = vm.objects.materialized_words().saturating_sub(vm.heap_base);
                Trap::OutOfHeap {
                    words,
                    cap: vm.heap_cap,
                }
            },
            TrapKind::StopTeardownRefused => Trap::ReentrancyRefused {
                door: ReentrancyDoor::TeardownCancel,
            },
            // the arena bracket trio's honest surfaces: the packed-field
            // code and the misuse class code, each payload one word
            TrapKind::ArenaExhausted => Trap::ArenaExhausted {
                field: arena_field_of(answer),
            },
            TrapKind::ArenaHandle => Trap::ArenaHandle {
                class: arena_misuse_of(answer),
            },
            TrapKind::Utf8Content => Trap::Utf8Content,
            // the covered platform rows' sink failure: the variant crosses,
            // the io error's own kind rides no word (the record's one-word
            // payload cannot spell it), so the class reads the generic
            TrapKind::OutputWrite => Trap::OutputWrite {
                kind: std::io::ErrorKind::Other,
            },
            // the ride-end class returns the arm's own door shape
            TrapKind::StopCargoPark => return Err(SeamRefusal::Cargo),
            TrapKind::StopCancelCut => return Err(SeamRefusal::Cancel),
            TrapKind::StopSuspendPark => return Err(SeamRefusal::Suspend),
            // the eligibility-gated fair OSR exit: the live set is the
            // edge transfer, the body slots' exit versions sitting at
            // the spill run's anchors — copied out here, the seam's
            // buffer dying with this frame
            TrapKind::StopFairOsr => {
                let body_len = registry.pinned(version).functions()[func as usize]
                    .layout
                    .body_len();
                let live = scratch[TRAP_WORDS..TRAP_WORDS + body_len].to_vec();
                return Err(SeamRefusal::Fair { func, at, live });
            },
        };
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
                hosted: Vec::new(),
            }),
        ));
    }
    Ok(())
}

/// Enters a fiber's entry function's compiled page at the frame's first
/// dispatch: the staging reads the entry arguments from the frame's own
/// parameter slots (slot i at fp+1+i — the words the entry push wrote,
/// never an outgoing-argument tail, which is the frame's own call sites'
/// area) and the spawn's capture block past them, `captures` wide. `None`
/// means the interpreted dispatch runs: the entry holds no compiled page,
/// a staged word refuses the page's spelling — the callable-defaulted
/// closure in a `Fn` slot, the same gate [`call`]'s parameter loop runs —
/// or the staged words exceed the scratch array (a corrupted spawn, the
/// honest fall-through). The answer is the fiber's completion value: the
/// entry frame's return is the fiber's Root outcome, so the caller hands
/// it to the completion door instead of overlaying a caller's answer
/// slot. The borrows stay field-split (the registry and the stack
/// read-only) so the dispatch hook can run this beside its own frame
/// context.
pub(super) fn entry(
    registry: &ModuleRegistry,
    stack: &mut Segment,
    ctx: &Ctx,
    version: VersionIdx,
    func: u32,
    fp: usize,
    captures: usize,
    sites: &[HookSite],
) -> Result<Option<Value>, SeamRefusal> {
    let Some(facts) = registry.pinned(version).word1(func) else {
        return Ok(None);
    };
    // the span answer rides a caller's overlay; an entry answers the
    // completion word alone, so a span-answer entry runs interpreted
    if facts.words > 1 {
        return Ok(None);
    }
    let target = &registry.pinned(version).functions()[func as usize];
    let kinds = target.layout.slots();
    let body_len = target.layout.body_len();
    let staged = target.layout.params_len() + captures;
    // the page's staging area is the scratch array past the trap record;
    // a spawn whose staged words outrun it names no page this seam can
    // fill, so the interpreted dispatch answers
    if TRAP_WORDS + staged > ds_jit::word1::SCRATCH_SLOTS {
        return Ok(None);
    }
    let mut scratch = [0u64; ds_jit::word1::SCRATCH_SLOTS];
    // the buffer's own end rides the context: the call-out shims bound
    // their answer writes against it, the leaf-local analogue of the
    // overlay write's bounds check
    let ctx = ctx.with_word(
        word1::ctx::SCRATCH_END,
        scratch.as_ptr() as u64 + (ds_jit::word1::SCRATCH_SLOTS * 8) as u64,
    );
    scratch[TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
    for index in 0..staged {
        let slot = u8::try_from(index).expect("the layout bounds the staged slots");
        let word = read_value(stack, fp, slot, kinds, body_len).map_err(|trap| seam(trap, None))?;
        let want = kinds
            .get(index)
            .copied()
            .expect("the spawn's range check bounds the capture block");
        // a callable-defaulted closure staged into a `Fn` slot: the raw
        // word cannot carry the shape (a page's internal `Fn` words are
        // scalar mints by the raw_of gate below), so the entry refuses
        // and the fiber runs the interpreted dispatch
        if matches!(word, Value::Ref(_)) && want == SlotType::Fn {
            return Ok(None);
        }
        scratch[TRAP_WORDS + index] = raw_of(index, word, want).map_err(|trap| seam(trap, None))?;
    }
    let code: unsafe extern "C" fn(*mut u64, *mut u64, u64, u64, *mut u64) =
        unsafe { std::mem::transmute(target.entry.tier2_code()) };
    let mut answer: u64 = 0;
    let outcome = run_page(
        registry,
        version,
        &mut scratch,
        &ctx,
        code,
        std::ptr::from_mut(&mut answer),
    );
    match outcome {
        Ok(()) => {
            // the clean exit's boundary drain: the page's epilogue deaths
            // queue their fires past the page's last call door
            // SAFETY: the context is the stamping this entry built
            unsafe { drain_boundary_fires(&ctx)? };
            Ok(Some(value_of(answer, facts.answer)))
        },
        // the ride ends before the body does: the kept entry frame's
        // claim witness mirrors out of the dying scratch, the teardown
        // walk's own slots either tier reads
        Err(refusal) => {
            mirror_entry_claims(stack, fp, sites, kinds, &scratch);
            Err(refusal)
        },
    }
}

/// The kept entry frame's claim witness: the page's claim spans and
/// establishment bands live in the seam's scratch array, which dies with
/// this frame, so a ride that ends before the body does mirrors them
/// into the kept frame's own slots — the words and bands tier 1's frame
/// carries at the same program point, either tier's teardown walk
/// reading the same witness and firing the same hooks in the same
/// order. Every site mirrors wholesale (the claim slots are the sites'
/// own, stable for the body), so a body that resumes after a park
/// overwrites the parked run's witness and a teardown between parks
/// reads the run that parked. The decoded kinds are the five the writer
/// covers (a `Fn` or `Raw` slot refuses the function), the answer
/// decode's own set.
fn mirror_entry_claims(
    stack: &mut Segment,
    fp: usize,
    sites: &[HookSite],
    kinds: &[SlotType],
    scratch: &[u64; ds_jit::word1::SCRATCH_SLOTS],
) {
    for site in sites.iter().copied() {
        let width = usize::from(site.width);
        for at in usize::from(site.base)..usize::from(site.base) + width {
            let Some(kind) = kinds.get(at) else { break };
            let word = Word::Slot(value_of(scratch[TRAP_WORDS + at], *kind));
            let slot = fp + 1 + at;
            if slot < stack.len() {
                stack[slot] = word;
            }
        }
        if let Some(band) = site.band {
            let raw = scratch[TRAP_WORDS + usize::from(band)];
            let slot = fp + 1 + usize::from(band);
            if slot < stack.len() {
                // the band word is the reserved tag's own spelling, the
                // tag decode's face
                stack[slot] = Word::Slot(value_of(raw, SlotType::Tag));
            }
        }
    }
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
    SeamRefusal::Trap { trap, page }
}

/// The answer boundary's fires drain: the interpreted return boundary
/// drains the queued hook fires before the answer lands, and a page's
/// last call door can sit behind its own epilogue's deaths, so both
/// seams run the same drain on their clean exit — the fires the page's
/// final decs queued firing before the caller continues. A refusing
/// hook answers the refusal instead of the answer, the trap crossing
/// with no page report (the calling arm names its own position, the
/// staging refusal's own spelling).
///
/// # Safety
///
/// the context is the stamping the calling seam built; the VM face is
/// its last word, and the seam's live field borrows name fields the
/// drain's drive never writes.
unsafe fn drain_boundary_fires(ctx: &Ctx) -> Result<(), SeamRefusal> {
    // SAFETY: the caller's contract
    let vm = unsafe { &mut *(ctx.word(word1::ctx::VM) as *mut Vm) };
    // the return boundary's own discipline: the dispatch's drain skips
    // under the teardown drive flag, the hook's deaths waiting for the
    // drive's caller
    if vm.teardown_drive || !vm.chan_fires_pending() {
        return Ok(());
    }
    vm.objects.clear_fire_stamp();
    vm.drain_chan_fires().map_err(|trap| seam(trap, None))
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
        // a `Ref` parameter crosses as the owner-stamped raw word tier 1's
        // `Ref` slots carry: the count discipline stays the placed RC
        // words', the same face the call-out shims route
        (Value::Ref(id), SlotType::Ref) => Ok(ref_word(id.fiber(), id.id())),
        // the callable word's raw spelling: the baked mint the writer's
        // `LoadFunc` paste answers, module id in the high half and table
        // index in the low — the word the callable-call trip resolves
        // as the scalar half of its kind dispatch
        (Value::Fn(funcref), SlotType::Fn) => {
            Ok((u64::from(funcref.module()) << 32) | u64::from(funcref.func()))
        },
        _ => Err(Trap::CallLayout(SlideError::TypeMismatch {
            index,
            staged: found,
            expected: want,
        })),
    }
}

/// The answer word's value spelling by its kind — the one decode of the
/// boundary's raw answer word, gated to the same kinds the writer's
/// answer derivation admits ([`SlotType::is_word1_answer`], pinned below):
/// a kind outside the set never reaches here, the writer refusing the
/// function. A `Ref` answer is the owner-stamped word tier 1's `Ref`
/// slots carry: the intern map's pinned canonical object for a borrowing
/// load, a fresh owned row for a native call's answer — both decode
/// through [`RefId`] with no translation.
#[allow(clippy::cast_possible_truncation)]
pub(in crate::vm) fn value_of(word: u64, kind: SlotType) -> Value {
    match kind {
        SlotType::I64 => Value::I64(word.cast_signed()),
        SlotType::F64 => Value::F64(f64::from_bits(word)),
        SlotType::Bool => Value::Bool(word != 0),
        SlotType::Tag => Value::Tag(word as u8),
        SlotType::Ref => Value::Ref(RefId::new(FiberId((word >> 32) as u32), word as u32)),
        // the writer compiles functions whose slots hold only these five
        // kinds, so a flipped descriptor's answer kind cannot escape them
        _ => unreachable!("a compiled entry's answer stays a scalar kind"),
    }
}

/// The word-1 crossing's raw `Ref` spelling: the owner in the high half,
/// the object id in the low half — the same owner-stamped word tier 1's
/// `Ref` slots carry, so a word the compiled path answers reads back
/// through [`RefId`] with no translation.
#[must_use]
pub(super) fn ref_word(fiber: FiberId, id: u32) -> u64 {
    (u64::from(fiber.0) << 32) | u64::from(id)
}

/// A shim trap's payload spellings, shim side and this seam's mapping
/// sharing them. `PoolKind` packs the offending pool index low and the
/// found kind's code high (`expected` is always `Str`: the borrowing load
/// is the only shim that raises it). `UnknownObject` carries the bogus
/// object id.
const POOL_KIND_FOUND_SHIFT: u64 = 16;

fn pool_kind_payload(kidx: u16, found: ConstKind) -> u64 {
    (u64::from(found.code()) << POOL_KIND_FOUND_SHIFT) | u64::from(kidx)
}

/// The arena shims' payload spellings, shim side and this seam's mapping
/// sharing them: the packed-handle field's code, and the misuse class's.
/// The codes are the variants' own order, spelled through matches so an
/// enum reorder cannot drift the two sides silently.
fn arena_field_payload(field: ArenaPackError) -> u64 {
    match field {
        ArenaPackError::Length => 0,
        ArenaPackError::Offset => 1,
        ArenaPackError::Chunk => 2,
    }
}

#[allow(clippy::cast_possible_truncation)]
fn arena_field_of(code: u64) -> ArenaPackError {
    match code {
        0 => ArenaPackError::Length,
        1 => ArenaPackError::Offset,
        2 => ArenaPackError::Chunk,
        _ => unreachable!("the shim's payload spells a pack field"),
    }
}

fn arena_misuse_payload(class: ArenaMisuse) -> u64 {
    match class {
        ArenaMisuse::Chunk => 0,
        ArenaMisuse::Range => 1,
        ArenaMisuse::BelowFrame => 2,
    }
}

#[allow(clippy::cast_possible_truncation)]
fn arena_misuse_of(code: u64) -> ArenaMisuse {
    match code {
        0 => ArenaMisuse::Chunk,
        1 => ArenaMisuse::Range,
        2 => ArenaMisuse::BelowFrame,
        _ => unreachable!("the shim's payload spells a misuse class"),
    }
}

/// The faces one context carries, read back out of the word array. Every
/// slice answers with an unbounded lifetime: the context is built on the
/// seam's frame, the version is pinned for the call, and the fiber pool
/// and store live past it, so the borrow cannot outlive what it names.
struct Faces(*const Ctx);

impl Faces {
    /// Reads the faces back off a stamped context.
    ///
    /// # Safety
    ///
    /// `ctx` is the pointer this module's ctx builder stamped, still
    /// alive, its words exactly the seam's spelling.
    unsafe fn of(ctx: *const Ctx) -> Self {
        Self(ctx)
    }

    fn word(&self, at: usize) -> u64 {
        // the context is the seam's stamping, alive for the whole call
        unsafe { (*self.0).word(at) }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn current(&self) -> FiberId {
        FiberId(self.word(word1::ctx::CURRENT) as u32)
    }

    fn ctx_live(&self) -> bool {
        self.word(word1::ctx::CTX_LIVE) != 0
    }

    /// The fibers table's length; the claims ledger runs parallel to it.
    fn fibers_len(&self) -> usize {
        usize::try_from(self.word(word1::ctx::FIBERS_LEN)).unwrap_or(0)
    }

    /// The entered function's constant pool.
    ///
    /// # Safety
    ///
    /// The context is the seam's stamping and the entered version is
    /// pinned for the call.
    unsafe fn pool(&self) -> &[Const] {
        let len = usize::try_from(self.word(word1::ctx::POOL_LEN)).unwrap_or(0);
        unsafe { std::slice::from_raw_parts(self.word(word1::ctx::POOL) as *const Const, len) }
    }

    /// The fiber pool, the cross-heap routing table.
    ///
    /// # Safety
    ///
    /// The context is the seam's stamping and the pool outlives the call.
    unsafe fn fibers(&self) -> &[Fiber] {
        let len = usize::try_from(self.word(word1::ctx::FIBERS_LEN)).unwrap_or(0);
        unsafe { std::slice::from_raw_parts(self.word(word1::ctx::FIBERS) as *const Fiber, len) }
    }

    /// The object store a heap word routes to: the running fiber's own
    /// while its context is live, the owner's pool slot otherwise — the
    /// same routing the interpreter's string-content face runs.
    ///
    /// # Safety
    ///
    /// The context is the seam's stamping and the faces outlive the call.
    unsafe fn store_of(&self, fiber: FiberId) -> Result<&Objects, u32> {
        if self.ctx_live() && fiber == self.current() {
            // the store face is the running fiber's own
            unsafe { Ok(&*(self.word(word1::ctx::OBJECTS) as *const Objects)) }
        } else {
            unsafe { self.fibers() }
                .get(fiber.index())
                .map(|slot| &slot.objects)
                .ok_or(fiber.0)
        }
    }

    /// The running fiber's frame arena, the bracket trio's receiver: the
    /// same `Arena` the interpreted arena ops run, so a cursor taken on
    /// either tier restores on the other with no translation.
    ///
    /// # Safety
    ///
    /// The context is the seam's stamping and the faces outlive the call.
    unsafe fn arena(&self) -> &Arena {
        unsafe { &*(self.word(word1::ctx::ARENA) as *const Arena) }
    }

    /// The string bytes behind one operand word by its domain bit: a set
    /// bit reads the running fiber's frame arena at the packed handle, a
    /// clear bit routes the counted word by owner. The failure carries
    /// the payload and the kind the calling stencil writes into the
    /// record, never a trap.
    ///
    /// # Safety
    ///
    /// The context is the seam's stamping and the faces outlive the call.
    /// The bytes are live until a restore reclaims their range; the claim
    /// ledger owns that discipline for arena words.
    #[allow(clippy::cast_possible_truncation)]
    unsafe fn operand_bytes(&self, word: u64, arena_domain: u64) -> Result<&[u8], (TrapKind, u64)> {
        if arena_domain != 0 {
            let (chunk, offset, len) = ArenaStr::unpack_raw(word);
            let bytes = unsafe { self.arena() }
                .bytes_at(Mark::at(chunk, offset), len)
                .map_err(|class| (TrapKind::ArenaHandle, arena_misuse_payload(class)))?;
            // SAFETY: the raw slice is live (the handle names granted
            // bytes) and no restore runs inside this read
            return Ok(unsafe { &*bytes });
        }
        unsafe { self.str_bytes(word) }.map_err(|obj| (TrapKind::UnknownObject, u64::from(obj)))
    }

    /// The string bytes behind one raw `Ref` word, routed. The failure
    /// carries the `UnknownObject` payload (the bogus id), never a trap:
    /// the stencil's record write names the kind.
    ///
    /// # Safety
    ///
    /// The context is the seam's stamping and the faces outlive the call.
    #[allow(clippy::cast_possible_truncation)]
    unsafe fn str_bytes(&self, word: u64) -> Result<&[u8], u32> {
        let fiber = FiberId((word >> 32) as u32);
        let id = word as u32;
        // a fiber the pool never held routes the same face the
        // interpreter's string-content read does: the object id names
        // the refusal
        let Ok(store) = (unsafe { self.store_of(fiber) }) else {
            return Err(id);
        };
        store.str_at(id).map(str::as_bytes).map_err(|_| id)
    }
}

/// The intern face's shim body: the pool text at the baked constant
/// index, interned for a borrow into the running fiber's store — the map
/// pin owns the canonical count, the page claims none. Answers the
/// owner-stamped canonical word; a corrupted pool index or kind traps as
/// `PoolKind` (the lowering proves both for every body it lowers, so the
/// arm is the corrupted-module tripwire).
///
/// # Safety
///
/// `ctx` carries the faces the seam stamped; `out` is the answer word the
/// calling stencil owns for the call's duration.
#[inline(never)]
unsafe extern "C" fn intern_borrow_body(ctx: *const Ctx, out: *mut u64, a: u64, _b: u64) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    #[allow(clippy::cast_possible_truncation)]
    let kidx = a as u16;
    let pool = unsafe { faces.pool() };
    let found = pool
        .get(usize::from(kidx))
        .map_or(ConstKind::I64, Const::kind);
    if found != ConstKind::Str {
        unsafe { *out = pool_kind_payload(kidx, found) };
        return TrapKind::PoolKind as u64;
    }
    let Const::Str(text) = &pool[usize::from(kidx)] else {
        unreachable!("the kind was checked above")
    };
    // the intern face is the running fiber's own store; the fiber
    // confinement makes this call the only mutator of the shared borrow's
    // object for the shim's duration
    let objects = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
    let id = objects.intern_borrow(text);
    unsafe { *out = ref_word(faces.current(), id) };
    0
}

/// The claiming-intern face's shim body: the pool text at the baked
/// constant index, interned for a claim into the running fiber's store —
/// the produced word's claim entered on the running fiber's ledger row,
/// the interpreter's own claiming load arm whole (its per-(pool, fiber)
/// cache excepted as the speed face it is). The claim releases through
/// the page's placed decs or the receiver's drops past the boundary, so
/// the ledger arithmetic is the stream's, not the boundary's; a corrupted
/// pool index or kind traps as `PoolKind` (the lowering proves both for
/// every body it lowers, so the arm is the corrupted-module tripwire).
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn intern_body(ctx: *const Ctx, out: *mut u64, a: u64, _b: u64) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    #[allow(clippy::cast_possible_truncation)]
    let kidx = a as u16;
    let pool = unsafe { faces.pool() };
    let found = pool
        .get(usize::from(kidx))
        .map_or(ConstKind::I64, Const::kind);
    if found != ConstKind::Str {
        unsafe { *out = pool_kind_payload(kidx, found) };
        return TrapKind::PoolKind as u64;
    }
    let Const::Str(text) = &pool[usize::from(kidx)] else {
        unreachable!("the kind was checked above")
    };
    // the intern face is the running fiber's own store; the fiber
    // confinement makes this call the only mutator of the shared borrow's
    // object for the shim's duration
    let objects = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
    let id = objects.intern(text);
    let word = ref_word(faces.current(), id);
    let claims = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
            faces.fibers_len(),
        )
    };
    claims[faces.current().index()].acquire(RefId::new(faces.current(), id));
    unsafe { *out = word };
    0
}

/// `KSTR`'s shim pointer: the guarded wrapper over [`intern_body`], one
/// call at the SysV alignment.
///
/// # Safety
///
/// [`intern_body`]'s contract, reached with the paste's persistent
/// registers saved on the host stack.
unsafe extern "C" fn shim_intern(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        // three pushes keep the inner call at the SysV alignment the
        // frame-free stencil's call rides; nothing below unwinds (the body
        // answers codes, never panics into the page)
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym intern_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    // the pushes preserve the paste's persistent registers, a need only
    // the verified stencil class has; off that class no compiled page
    // calls the shim, so a plain call serves
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        intern_body(ctx, out, a, b)
    }
}

/// # Safety
///
/// [`intern_borrow_body`]'s contract, reached with the paste's persistent
/// registers saved on the host stack.
unsafe extern "C" fn shim_intern_borrow(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        // three pushes keep the inner call at the SysV alignment the
        // frame-free stencil's call rides; nothing below unwinds (the body
        // answers codes, never panics into the page)
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym intern_borrow_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    // the pushes preserve the paste's persistent registers, a need only
    // the verified stencil class has; off that class no compiled page
    // calls the shim, so a plain call serves
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        intern_borrow_body(ctx, out, a, b)
    }
}

/// The string-equality shim body behind the pair's pointers: equal words
/// hold equal content (interning makes equal constants one object and a
/// word names one slice), the rest compare byte-wise across both stores.
/// The negate word rides the fifth operand register, the one persistent
/// register it must never sit in.
///
/// # Safety
///
/// `ctx` carries the faces the seam stamped; `out` is the answer word the
/// calling stencil owns for the call's duration.
#[inline(never)]
unsafe extern "C" fn str_eq_body(
    ctx: *const Ctx,
    out: *mut u64,
    a: u64,
    b: u64,
    // the fifth register stays the paste's elisions pointer (the wrapper
    // preserves it), so the negate word rides the sixth: the word's only
    // free operand register past the four the convention carries
    _r8: u64,
    negate: u64,
) -> u64 {
    if a == b {
        unsafe { *out = u64::from(negate == 0) };
        return 0;
    }
    let faces = unsafe { Faces::of(ctx) };
    let (x, y) = unsafe { (faces.str_bytes(a), faces.str_bytes(b)) };
    match (x, y) {
        (Ok(x), Ok(y)) => {
            let mut word = u64::from(x == y);
            if negate != 0 {
                word ^= 1;
            }
            unsafe { *out = word };
            0
        },
        (Err(code), _) | (_, Err(code)) => {
            unsafe { *out = u64::from(code) };
            TrapKind::UnknownObject as u64
        },
    }
}

/// The negate word's inner calls: the core takes the negate as its fifth
/// argument, so the plain call lands it in r8 — the paste's elisions
/// register — and the core's own r8 preservation would hand the page the
/// negate word back. The thunks keep the word inside the inner call's own
/// frame contract; the wrapper's guard saves the paste's three persistent
/// registers around them.
#[inline(never)]
/// # Safety
///
/// [`str_eq_body`]'s contract, reached with the paste's persistent registers
/// saved on the host stack.
unsafe extern "C" fn str_eq_inner(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    unsafe { str_eq_body(ctx, out, a, b, 0, 0) }
}

#[inline(never)]
/// # Safety
///
/// [`str_eq_body`]'s contract, reached with the paste's persistent registers
/// saved on the host stack.
unsafe extern "C" fn str_neq_inner(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    unsafe { str_eq_body(ctx, out, a, b, 0, 1) }
}

/// `EQSTR`'s shim pointer: the guarded wrapper over [`str_eq_inner`], one
/// call at the SysV alignment.
///
/// # Safety
///
/// [`str_eq_body`]'s contract, reached with the paste's persistent
/// registers saved on the host stack.
unsafe extern "C" fn shim_str_eq(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym str_eq_inner,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        str_eq_inner(ctx, out, a, b)
    }
}

/// `NEQSTR`'s shim pointer: the guarded wrapper over [`str_neq_inner`].
///
/// # Safety
///
/// [`str_eq_body`]'s contract, reached with the paste's persistent
/// registers saved on the host stack.
unsafe extern "C" fn shim_str_neq(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym str_neq_inner,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        str_neq_inner(ctx, out, a, b)
    }
}

/// The count-move body behind the pair's pointers: the operand decodes to
/// the counted slot's own `RefId` (the owner in the high half, the id in
/// the low half — the slot kind gate proves a counted operand holds one),
/// and the router moves the count exactly as the interpreter's routed
/// inc/dec does: the running fiber's ledger row, the owner store, the
/// cross-heap queues settled to quiescence. The mode word rides the sixth
/// operand register — the one persistent register past the four the
/// convention carries is r9, so the pair's mode joins the string pair's
/// negate word there (zero incs, nonzero decs). A refusal answers the
/// bogus-id kind with the object id — the payload the calling stencil
/// forwards through the trap record.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn rc_move_body(
    ctx: *const Ctx,
    out: *mut u64,
    a: u64,
    _b: u64,
    _r8: u64,
    dec: u64,
) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    #[allow(clippy::cast_possible_truncation)]
    let word = RefId::new(FiberId((a >> 32) as u32), a as u32);
    // the faces are the seam's stamping, read back through raw casts: the
    // fiber confinement makes this router the only mutator of the stores
    // it names for the shim's duration, and the ledgers run parallel to
    // the fibers and claims tables (the fibers length sizes them)
    let current = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
    let fibers = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::FIBERS) as *mut Fiber,
            faces.fibers_len(),
        )
    };
    let claims = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
            faces.fibers_len(),
        )
    };
    let mut heaps = Heaps::new(faces.current(), current, fibers, claims, faces.ctx_live());
    let moved = if dec == 0 { heaps.inc(word) } else { heaps.dec(word) };
    match moved {
        Ok(()) => 0,
        Err(Trap::UnknownObject { obj }) => {
            unsafe { *out = u64::from(obj) };
            TrapKind::UnknownObject as u64
        },
        // the router's count face refuses only with the bogus-id arm
        // today; any future variant still traps here (named by the word it
        // refused) rather than skipping the count move silently
        Err(_) => {
            unsafe { *out = u64::from(word.id()) };
            TrapKind::UnknownObject as u64
        },
    }
}

/// The mode word's inner calls: the core takes the mode as its fifth
/// argument, so the plain call lands it in r8 — the paste's elisions
/// register — and the core's own r8 preservation would hand the page the
/// mode back (a dec's 1 crashed the next tail count's elision tick). The
/// thunks keep the word inside the inner call's own frame contract; the
/// wrappers' guard saves the paste's three persistent registers around
/// them.
#[inline(never)]
/// # Safety
///
/// [`rc_move_body`]'s contract, reached with the paste's persistent registers
/// saved on the host stack.
unsafe extern "C" fn rc_inc_inner(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    unsafe { rc_move_body(ctx, out, a, b, 0, 0) }
}

#[inline(never)]
/// # Safety
///
/// [`rc_move_body`]'s contract, reached with the paste's persistent registers
/// saved on the host stack.
unsafe extern "C" fn rc_dec_inner(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    unsafe { rc_move_body(ctx, out, a, b, 0, 1) }
}

/// `RCINC`'s shim pointer: the guarded wrapper over [`rc_inc_inner`].
///
/// # Safety
///
/// [`rc_move_body`]'s contract, reached with the paste's persistent
/// registers saved on the host stack.
unsafe extern "C" fn shim_rc_inc(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym rc_inc_inner,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        rc_inc_inner(ctx, out, a, b)
    }
}

/// `RCDEC`'s shim pointer: the guarded wrapper over [`rc_dec_inner`].
///
/// # Safety
///
/// [`rc_move_body`]'s contract, reached with the paste's persistent
/// registers saved on the host stack.
unsafe extern "C" fn shim_rc_dec(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym rc_dec_inner,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        rc_dec_inner(ctx, out, a, b)
    }
}

/// The concatenation's shim body: both operands decode to their own
/// counted words (the slot gate proves a concat operand holds a `Ref`
/// word), and the router concatenates exactly as the interpreter's
/// `STRCAT` arm runs it — each operand's content read from its own heap,
/// the fresh object born on the running fiber's store, the produced
/// row's claim entered on the running fiber's ledger. The answer is the
/// owner-stamped word of the fresh row; a refusal answers the bogus-id
/// kind with the object id — the payload the calling stencil forwards
/// through the trap record.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn str_cat_body(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    #[allow(clippy::cast_possible_truncation)]
    let (x, y) = (
        RefId::new(FiberId((a >> 32) as u32), a as u32),
        RefId::new(FiberId((b >> 32) as u32), b as u32),
    );
    // the faces are the seam's stamping, read back through raw casts: the
    // fiber confinement makes this router the only mutator of the stores
    // it names for the shim's duration, and the ledgers run parallel to
    // the fibers and claims tables (the fibers length sizes them)
    let current = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
    let fibers = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::FIBERS) as *mut Fiber,
            faces.fibers_len(),
        )
    };
    let claims = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
            faces.fibers_len(),
        )
    };
    let mut heaps = Heaps::new(faces.current(), current, fibers, claims, faces.ctx_live());
    match heaps.concat(x, y) {
        Ok(id) => {
            unsafe { *out = ref_word(faces.current(), id) };
            0
        },
        Err(Trap::UnknownObject { obj }) => {
            unsafe { *out = u64::from(obj) };
            TrapKind::UnknownObject as u64
        },
        // the router's concat face refuses only with the bogus-id arm
        // today; any future variant still traps here (named by the word it
        // refused) rather than answering a word no row owns
        Err(_) => {
            unsafe { *out = u64::from(x.id()) };
            TrapKind::UnknownObject as u64
        },
    }
}

/// `STRCAT`'s shim pointer: the wrapper preserving the paste's persistent
/// registers around [`str_cat_body`], one call at the SysV alignment.
///
/// # Safety
///
/// [`str_cat_body`]'s contract.
unsafe extern "C" fn shim_str_cat(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym str_cat_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        str_cat_body(ctx, out, a, b)
    }
}

/// The two domain-carrying concats' shared decode: the window's operand
/// words and the trailing domain byte, each operand routed to its string
/// bytes by its bit. The failure carries the kind and the payload the
/// calling stencil writes into the record.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract. `window` names three live words of
/// the calling page's own scratch array (the seam's buffer, bounded by
/// the facts the entry checked).
#[inline(never)]
unsafe fn window_operands(
    ctx: *const Ctx,
    window: u64,
) -> Result<(Vec<u8>, Vec<u8>), (TrapKind, u64)> {
    let words = window as *const u64;
    let (a, b, domains) = unsafe { (*words, *words.add(1), *words.add(2)) };
    let faces = unsafe { Faces::of(ctx) };
    let (x, y) = (unsafe { faces.operand_bytes(a, domains & 1) }, unsafe {
        faces.operand_bytes(b, (domains >> 1) & 1)
    });
    match (x, y) {
        (Ok(x), Ok(y)) => {
            let mut xb = Vec::with_capacity(x.len());
            xb.extend_from_slice(x);
            let mut yb = Vec::with_capacity(y.len());
            yb.extend_from_slice(y);
            Ok((xb, yb))
        },
        (Err(fail), _) | (_, Err(fail)) => Err(fail),
    }
}

/// `STRCAT_ARENA`'s shim body: the window's operand bytes joined into
/// the running fiber's frame arena, the packed handle the answer — no
/// store row, no claim, the count the placement proved away.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn strcat_arena_body(
    ctx: *const Ctx,
    out: *mut u64,
    window: u64,
    _b: u64,
) -> u64 {
    let (x, y) = match unsafe { window_operands(ctx, window) } {
        Ok(pair) => pair,
        Err((kind, payload)) => {
            unsafe { *out = payload };
            return kind as u64;
        },
    };
    let faces = unsafe { Faces::of(ctx) };
    let total = x.len() + y.len();
    if total >= ARENA_LEN_LIMIT {
        unsafe { *out = arena_field_payload(ArenaPackError::Length) };
        return TrapKind::ArenaExhausted as u64;
    }
    let at = unsafe { faces.arena() }.alloc_concat(&x, &y);
    match ArenaStr::pack(at.chunk(), at.offset(), total) {
        Ok(handle) => {
            unsafe { *out = handle.raw() };
            0
        },
        Err(field) => {
            unsafe { *out = arena_field_payload(field) };
            TrapKind::ArenaExhausted as u64
        },
    }
}

/// `STRCAT_ARENA`'s shim pointer.
///
/// # Safety
///
/// [`strcat_arena_body`]'s contract.
unsafe extern "C" fn shim_strcat_arena(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym strcat_arena_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        strcat_arena_body(ctx, out, a, b)
    }
}

/// `STRCAT_DOMAIN`'s shim body: the interpreter's mixed concatenation
/// whole — the contents read through both string domains, the joined
/// bytes validated as text, the fresh row born on the running fiber's
/// store, the claim entered on its ledger. The joined bytes are owned
/// before the store mutates, the slices' last uses the extends.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn strcat_domain_body(
    ctx: *const Ctx,
    out: *mut u64,
    window: u64,
    _b: u64,
) -> u64 {
    let (x, y) = match unsafe { window_operands(ctx, window) } {
        Ok(pair) => pair,
        Err((kind, payload)) => {
            unsafe { *out = payload };
            return kind as u64;
        },
    };
    let faces = unsafe { Faces::of(ctx) };
    let mut joined = Vec::with_capacity(x.len() + y.len());
    joined.extend_from_slice(&x);
    joined.extend_from_slice(&y);
    let Ok(text) = String::from_utf8(joined) else {
        unsafe { *out = 0 };
        return TrapKind::Utf8Content as u64;
    };
    // the faces are the seam's stamping, read back through raw casts: the
    // fiber confinement makes this router the only mutator of the store
    // and ledger it names for the shim's duration
    let current = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
    let claims = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
            faces.fibers_len(),
        )
    };
    let id = current.alloc_str(text);
    claims[faces.current().index()].acquire(RefId::new(faces.current(), id));
    unsafe { *out = ref_word(faces.current(), id) };
    0
}

/// `STRCAT_DOMAIN`'s shim pointer.
///
/// # Safety
///
/// [`strcat_domain_body`]'s contract.
unsafe extern "C" fn shim_strcat_domain(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym strcat_domain_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        strcat_domain_body(ctx, out, a, b)
    }
}

/// The closure construction's shim body: the fresh closure object off the
/// parked window — the header word, the capture block, the trailing kinds
/// word naming each capture's domain. The object adopts the block with
/// one edge count per `Ref` capture (the store-acquires rule: the staged
/// sources keep their own counts and die their ordinary deaths), the
/// walk rolling back when an adopt refuses, and the fresh `Ref` answers
/// with its birth claim on the running fiber's ledger — the interpreted
/// op's whole shape, the stamp strip and the refusal queue included. A
/// corrupted capture word traps `UnknownObject` (its id the payload); a
/// capture whose trailing stamp the strip cannot decode traps
/// `MalformedHookStamp`, no payload.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn closure_new_body(
    ctx: *const Ctx,
    out: *mut u64,
    window: u64,
    count: u64,
) -> u64 {
    let Ok(count) = usize::try_from(count) else {
        // SAFETY: the calling stencil owns the window
        return unsafe { native_tripwire(out) };
    };
    if count + 2 > word1::span::MAX_WORDS {
        // SAFETY: the calling stencil owns the window
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the window is the page's own scratch, bounded by the
    // writer's budget check
    let words: &[u64] = unsafe { std::slice::from_raw_parts(window as *const u64, count + 2) };
    let packed = words[count + 1];
    // an empty capture block builds a bare wrapper: the header alone
    // rides, the block adopts nothing
    let mut captures = Vec::with_capacity(count);
    for (at, &raw) in words[1..=count].iter().enumerate() {
        let code = (packed >> word1::span::nibble(at)) & 0xf;
        match word1::span::kind_of(code) {
            Some(kind) => captures.push(native_staged_word(kind, raw)),
            None => {
                // SAFETY: the calling stencil owns the window
                return unsafe { native_tripwire(out) };
            },
        }
    }
    let faces = unsafe { Faces::of(ctx) };
    let Ok(version) = u32::try_from(faces.word(word1::ctx::VERSION)) else {
        // SAFETY: the calling stencil owns the window
        return unsafe { native_tripwire(out) };
    };
    #[allow(clippy::cast_possible_truncation)]
    let module = faces.word(word1::ctx::MODULE) as u32;
    // the header: the minted callable word's own spelling, the bits the
    // `LoadFunc` paste baked
    #[allow(clippy::cast_possible_truncation)]
    let funcref = FuncRef::new((words[0] >> 32) as u32, words[0] as u32);
    // the stamp strip and the refusal queue run over the driving VM's
    // faces, the same helpers the interpreted construction calls; the
    // seam's live field borrows across this call (the registry, the
    // stack) name fields the store family never writes
    let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
    let Ok(hooks) =
        cell::take_hook_stamps(&vm.registry, &mut captures, VersionIdx(version), module)
    else {
        return TrapKind::MalformedHookStamp as u64;
    };
    {
        // the adopt walk over the reconstructed routing faces, the
        // rollback releasing every earlier edge the walk took
        let current = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
        let fibers = unsafe {
            std::slice::from_raw_parts_mut(
                faces.word(word1::ctx::FIBERS) as *mut Fiber,
                faces.fibers_len(),
            )
        };
        let claims = unsafe {
            std::slice::from_raw_parts_mut(
                faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
                faces.fibers_len(),
            )
        };
        let mut heaps = Heaps::new(faces.current(), current, fibers, claims, faces.ctx_live());
        for (at, word) in captures.iter().enumerate() {
            let Value::Ref(obj) = *word else { continue };
            if let Err(trap) = heaps.inc_edge(obj) {
                for hook in &hooks {
                    vm.queue_refused_fire(Some(hook), &captures);
                }
                for earlier in captures[..at].iter().rev() {
                    let Value::Ref(obj) = *earlier else { continue };
                    if heaps.dec_edge(obj).is_err() {
                        break;
                    }
                }
                let Trap::UnknownObject { obj } = trap else {
                    // SAFETY: the calling stencil owns the window
                    return unsafe { native_tripwire(out) };
                };
                // SAFETY: the calling stencil owns the answer word
                unsafe { *out = u64::from(obj) };
                return TrapKind::UnknownObject as u64;
            }
        }
    }
    // the allocation and the birth claim, the count faces free of the
    // adopt walk's borrows
    let current = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
    let claims = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
            faces.fibers_len(),
        )
    };
    let id = current.alloc_closure_hooked(funcref, captures, hooks);
    claims[faces.current().index()].acquire(RefId::new(faces.current(), id));
    // SAFETY: the calling stencil owns the answer word
    unsafe { *out = ref_word(faces.current(), id) };
    0
}

/// `CLOSURE_NEW`'s shim pointer: the wrapper preserving the paste's
/// persistent registers around [`closure_new_body`], one call at the SysV
/// alignment.
///
/// # Safety
///
/// [`closure_new_body`]'s contract.
unsafe extern "C" fn shim_closure_new(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym closure_new_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        closure_new_body(ctx, out, a, b)
    }
}

/// `ARENA_MARK`'s shim body: the running fiber's arena cursor packed into
/// the mark word's i64 spelling — the bits the paired restore reads, on
/// either tier. A packed field at its limit answers the field's code.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn arena_mark_body(ctx: *const Ctx, out: *mut u64, _a: u64, _b: u64) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    let at = unsafe { faces.arena() }.mark();
    match ArenaStr::pack(at.chunk(), at.offset(), 0) {
        Ok(handle) => {
            unsafe { *out = handle.raw() };
            0
        },
        Err(field) => {
            unsafe { *out = arena_field_payload(field) };
            TrapKind::ArenaExhausted as u64
        },
    }
}

/// `ARENA_MARK`'s shim pointer.
///
/// # Safety
///
/// [`arena_mark_body`]'s contract.
unsafe extern "C" fn shim_arena_mark(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym arena_mark_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        arena_mark_body(ctx, out, a, b)
    }
}

/// `ARENA_RESTORE`'s shim body: the arena rewinds to the cursor word the
/// paired mark answered and answers no result word — the reclamation is
/// the whole op. A negative cursor names the Range class, the same face
/// tier 1's own `try_from` answers; a cursor the arena cannot serve
/// names its misuse class.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn arena_restore_body(ctx: *const Ctx, out: *mut u64, a: u64, _b: u64) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    let Ok(raw) = u64::try_from(a.cast_signed()) else {
        unsafe { *out = arena_misuse_payload(ArenaMisuse::Range) };
        return TrapKind::ArenaHandle as u64;
    };
    let (chunk, offset, _len) = ArenaStr::unpack_raw(raw);
    match unsafe { faces.arena() }.try_restore(Mark::at(chunk, offset)) {
        Ok(()) => 0,
        Err(class) => {
            unsafe { *out = arena_misuse_payload(class) };
            TrapKind::ArenaHandle as u64
        },
    }
}

/// `ARENA_RESTORE`'s shim pointer.
///
/// # Safety
///
/// [`arena_restore_body`]'s contract.
unsafe extern "C" fn shim_arena_restore(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym arena_restore_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        arena_restore_body(ctx, out, a, b)
    }
}

/// Stamps the covered builtin rows' call-out pointers into the context's
/// slots. The rows spell the same list `ds_abi::word1::native_call::ROWS`
/// names: a row the abi list gains without its instantiation here answers
/// a zero slot at the audit pin, and a row instantiated here without its
/// abi slot fails the lookup's expect — both drifts loud, never a page
/// calling a null pointer.
macro_rules! stamp_native_shims {
    ($ctx:ident $(, $row:ident)+) => {
        $(
            $ctx = $ctx.with_shim(
                ds_abi::word1::native_call::slot($row)
                    .expect("the stamped row is on the covered list"),
                // the row's calling class: the window rows ride the
                // window stencil's shim, the register rows the
                // two-register one (the class folds at compile time, the
                // stamp runs once per entry)
                if ds_abi::word1::native_call::window_row($row) {
                    shim_native_call_span::<{ $row }>
                } else {
                    shim_native_call::<{ $row }>
                },
            );
        )+
    };
}

macro_rules! stamp_platform_shims {
    ($ctx:ident $(, $row:ident)+) => {
        $(
            $ctx = $ctx.with_shim(
                ds_abi::word1::platform_call::slot($row)
                    .expect("the stamped platform row is on the covered list"),
                shim_platform_call::<{ $row }>,
            );
        )+
    };
}

macro_rules! stamp_generic_shims {
    ($ctx:ident $(, $row:ident)+) => {
        $(
            $ctx = $ctx.with_shim(
                ds_abi::word1::generic_call::slot($row)
                    .expect("the stamped row is on the covered generic list"),
                shim_generic_call::<{ $row }>,
            );
        )+
    };
}

/// Builds the per-entry heap context a compiled page reaches through the
/// record's context word: the running fiber's intern and count faces, the
/// cross-heap routing faces with their claim ledgers, and the version's
/// merged pool. The parts come in field-split, so a call site holding
/// an unrelated staging borrow can still stamp one; the caller keeps the
/// answer on its own frame for the call — the pages it starts never
/// outlive that frame.
#[must_use]
// the parts come field-split (the signature's own doc): a call site
// holding an unrelated staging borrow still stamps one
#[allow(clippy::too_many_arguments)]
pub(super) fn word1_ctx(
    registry: &ModuleRegistry,
    objects: &Objects,
    fibers: &[Fiber],
    claims: &[ClaimTable],
    current: FiberId,
    ctx_live: bool,
    version: VersionIdx,
    vm: *const Vm,
    out: &mut OutputSink,
) -> Ctx {
    // the version-wide pool the string loads' rebased operands name: one
    // pool per version, so a page-to-page hop forwarding this context
    // unchanged reads the right entry from every page of the chain
    let pool = registry.pinned(version).word1_pool();
    // the running fiber's frame arena, the bracket trio's receiver: the
    // slot lives in the pool and the pool outlives the call, the same
    // confinement every pool-routed face rides
    let arena: *const Arena = fibers
        .get(current.index())
        .map_or(std::ptr::null(), |slot| std::ptr::from_ref(&slot.arena));
    // the intern face is the running fiber's own store; the cast is the
    // confinement's spelling — the store is never concurrently touched
    // while a shim holds it
    let objects: *const Objects = objects;
    let ctx = Ctx::zeroed()
        .with_shim(word1::ctx::INTERN_BORROW, shim_intern_borrow)
        .with_shim(word1::ctx::EQ_STR, shim_str_eq)
        .with_shim(word1::ctx::NEQ_STR, shim_str_neq)
        .with_shim(word1::ctx::RC_INC, shim_rc_inc)
        .with_shim(word1::ctx::RC_DEC, shim_rc_dec)
        .with_shim(word1::ctx::STR_CAT, shim_str_cat)
        .with_shim(word1::ctx::STOP_DOOR, shim_stop_door)
        .with_shim(word1::ctx::ARENA_MARK, shim_arena_mark)
        .with_shim(word1::ctx::ARENA_RESTORE, shim_arena_restore)
        .with_shim(word1::ctx::STRCAT_ARENA, shim_strcat_arena)
        .with_shim(word1::ctx::STRCAT_DOMAIN, shim_strcat_domain)
        .with_shim(word1::ctx::REC_TRIP, shim_rec_trip)
        .with_shim(word1::ctx::CLOSURE_NEW, shim_closure_new)
        .with_shim(word1::ctx::CALLS_TRIP, shim_calls_trip)
        .with_shim(word1::ctx::INTERN, shim_intern)
        .with_word(word1::ctx::POOL, pool.as_ptr() as u64)
        .with_word(word1::ctx::POOL_LEN, pool.len() as u64)
        .with_word(word1::ctx::FIBERS, fibers.as_ptr() as u64)
        .with_word(word1::ctx::FIBERS_LEN, fibers.len() as u64)
        .with_word(word1::ctx::CLAIMS, claims.as_ptr() as u64)
        .with_word(word1::ctx::OBJECTS, objects as u64)
        .with_word(word1::ctx::CURRENT, u64::from(current.0))
        .with_word(word1::ctx::CTX_LIVE, u64::from(ctx_live))
        // the driving VM rides the objects face's spelling: stamped as a
        // word, the observation shim reconstructs the machine behind it
        .with_word(word1::ctx::VM, vm as u64)
        // the sink rides the same confinement spelling: a call-out body
        // receives the exact `&mut` the interpreted CALL arm hands its
        // bodies, its frame outrunning every page the entry starts
        .with_word(word1::ctx::OUT, std::ptr::from_mut(out) as u64)
        // the mint faces: the entered function's version row and module
        // install id, the calling frame's own context the span rows'
        // hook-fact mint names — the same words the interpreted store arm
        // reads off its active frame
        .with_word(word1::ctx::VERSION, u64::from(version.0))
        .with_word(
            word1::ctx::MODULE,
            u64::from(
                registry
                    .module_id(registry.pinned(version).name())
                    .unwrap_or(u32::MAX),
            ),
        )
        .with_word(word1::ctx::ARENA, arena as u64)
        // the fires face: the store's stamp word the doors test, the
        // drain shim the door call runs — the boundary drain's own body
        .with_word(
            word1::ctx::FIRES_STAMP,
            // SAFETY: the store face's own spelling — the pointer the
            // stamping's caller passes, the field's address stable while
            // the store lives
            unsafe { std::ptr::from_ref(&(*objects).fires_stamp) } as u64,
        )
        .with_shim(word1::ctx::FIRES_DRAIN, shim_fires_drain);
    // the installed platform's table, the covered rows' serving face: the
    // routing shims read their row's entry through it. Zero names a host
    // that installed no platform — the loader then refused a std callee
    // at install, so a page reading the zero is the corrupted-module class
    let platform_table = registry
        .native_table(crate::platform::STD_NAME)
        .map_or(0, |table| {
            std::ptr::from_ref(table.as_slice()).addr() as u64
        });
    let mut ctx = ctx.with_word(word1::ctx::PLATFORM_TABLE, platform_table);
    stamp_native_shims!(
        ctx,
        BUILTIN_CONCAT,
        BUILTIN_LIST_NEW,
        BUILTIN_LIST_EQ,
        BUILTIN_SQRT,
        BUILTIN_ATAN2,
        BUILTIN_FLOOR,
        BUILTIN_BOX_EQ,
        BUILTIN_BOX_READ,
        BUILTIN_TO_FLOAT,
        BUILTIN_CELL_EQ,
        BUILTIN_STR_STARTS_WITH,
        BUILTIN_STR_ENDS_WITH,
        BUILTIN_STR_BYTE_LEN,
        BUILTIN_LIST_PUSH,
        BUILTIN_LIST_PUSH_UNIQUE,
        BUILTIN_PARSE_INT,
        BUILTIN_CHAR_AT,
        BUILTIN_INDEX_OF,
        BUILTIN_MAP_NEW,
        BUILTIN_SUBSTRING,
        BUILTIN_REPLACE,
        BUILTIN_SPLIT,
        BUILTIN_MAP_SET,
        BUILTIN_STR_INT,
        BUILTIN_STR_FLOAT,
        BUILTIN_STR_BOOL,
        BUILTIN_STR_CHAR,
        BUILTIN_TO_LOWER,
        BUILTIN_TRIM,
        BUILTIN_TOTAL_COMPARE,
        BUILTIN_STR_COMPARE,
        BUILTIN_CHAR_COMPARE,
        BUILTIN_BYTE_COMPARE,
        BUILTIN_STR_HASH,
        BUILTIN_FLOAT_HASH,
        BUILTIN_CHAR_HASH,
        BUILTIN_CHAR_OF,
        BUILTIN_CODE_OF,
        BUILTIN_BYTES_OF,
        BUILTIN_BYTE_LIST,
        BUILTIN_BYTE_AT,
        BUILTIN_BYTES_COMPARE,
        BUILTIN_BYTES_HASH,
        BUILTIN_TRAP,
        BUILTIN_BYTE_OF,
        BUILTIN_INT_OF_BYTE,
        BUILTIN_U32_OF,
        BUILTIN_INT_OF_U32,
        BUILTIN_BYTES_CONCAT,
        BUILTIN_UTF8_ENCODE,
        BUILTIN_BYTES_INDEX_OF,
        BUILTIN_UTF8_DECODE,
        BUILTIN_BYTES_JOIN
    );
    stamp_generic_shims!(
        ctx,
        BUILTIN_LEN,
        BUILTIN_LIST_LEN,
        BUILTIN_MAP_LEN,
        BUILTIN_LIST_CONCAT,
        BUILTIN_TAIL,
        BUILTIN_COLLECT,
        BUILTIN_MAP_KEYS,
        BUILTIN_CONS,
        BUILTIN_ABS,
        BUILTIN_LIST_GET,
        BUILTIN_FIRST,
        BUILTIN_MAP_GET,
        BUILTIN_MAX,
        BUILTIN_MIN,
        BUILTIN_MAP,
        BUILTIN_FILTER,
        BUILTIN_LIST_COUNT,
        BUILTIN_MAP_COUNT,
        BUILTIN_PARTITION,
        BUILTIN_SORT,
        BUILTIN_SORT_BY,
        BUILTIN_REDUCE
    );
    stamp_platform_shims!(
        ctx,
        OP_PRINTLN,
        OP_PRINT,
        OP_NET_CLOSE,
        OP_READ_RAW,
        OP_CLOSE_RAW,
        OP_NET_LISTENER_CLOSE,
        OP_PROC_WRITE,
        OP_PROC_CLOSE,
        OP_PROC_CLOSE_IN,
        OP_NET_LOCAL_ADDR,
        OP_WRITE_RAW,
        OP_SEEK_RAW,
        OP_FS_SEP
    );
    ctx
}

/// Stamps the OSR-armed stop-door shim into the context the entry seam
/// built: the plain pages' contexts keep the plain shim, so the armed
/// body's fair arm exists only where the marking (the eligibility gate's
/// other half) stands. The context dies with the seam's own run — no
/// restore face, nothing to desync.
#[must_use]
#[allow(clippy::large_types_passed_by_value)] // the context is the seam's own by-value word record, moved once into the run
pub(super) fn arm_osr_shim(ctx: Ctx) -> Ctx {
    ctx.with_shim(word1::ctx::STOP_DOOR, shim_stop_door_osr)
}

/// The observation shim's body: the back-edge stop door's one call — the
/// full interpreted door family over the driving VM, the same fns the
/// dispatch's cadence runs. The calling stencil carries the door's own
/// position in the argument pair (the back edge's stream pc, then the
/// function's table index) and the context names the version: the
/// sampling cadence the window advances records that key, the same
/// spelling the interpreted tick writes. Zero answers a clean
/// observation (the page continues, its counter already reset); a stop
/// record kind code sends the calling stencil through the page's trap
/// exit, the stop surfacing at the seam like a trap.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract.
/// `OSR` arms the fair turn-ceiling arm: the entry seams stamp the armed
/// instantiation into their own contexts beside the marked function, so
/// the arm exists only where the standing entry frame is the door's own
/// invocation's frame; every other context keeps the plain body, whose
/// fair arm is compiled out.
#[inline(never)]
unsafe extern "C" fn stop_door_body<const OSR: bool>(
    ctx: *const Ctx,
    _out: *mut u64,
    a: u64,
    b: u64,
) -> u64 {
    // the VM face is the driving machine: the reconstruction is the
    // confinement's spelling, the same face the store and the routing
    // table ride — the drive holds no other mutator while the shim runs,
    // and the seam's field borrows that stay live across this call (the
    // registry, the stack) name fields the door family never writes
    let faces = unsafe { Faces::of(ctx) };
    let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
    let version = u32::try_from(faces.word(word1::ctx::VERSION))
        .expect("the context's version index fits u32");
    let at = u32::try_from(a).expect("the door's own stream pc fits u32");
    let func = u32::try_from(b).expect("the writer's own table index fits u32");
    vm.word1_stop_door::<OSR>(version, func, at)
        .unwrap_or_default()
}

/// The stop door's shim pointer: the wrapper preserving the paste's
/// persistent registers around [`stop_door_body`], one call at the SysV
/// alignment.
///
/// # Safety
///
/// [`stop_door_body`]'s contract.
unsafe extern "C" fn shim_stop_door(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym stop_door_body::<false>,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        stop_door_body::<false>(ctx, out, a, b)
    }
}

/// The armed instantiation's wrapper: the same persistent-register
/// bracket around [`stop_door_body`] with `OSR` armed.
///
/// # Safety
///
/// [`stop_door_body`]'s contract.
unsafe extern "C" fn shim_stop_door_osr(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym stop_door_body::<true>,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        stop_door_body::<true>(ctx, out, a, b)
    }
}

/// The fires door's shim body: the boundary drain the compiled call
/// sites serve through the context's table — the same body the
/// interpreted OP_CALL boundary runs, the stamp cleared before the
/// drain so the fires the drain itself queues re-arm it.
///
/// # Safety
///
/// [`stop_door_body`]'s contract.
#[inline(never)]
unsafe extern "C" fn fires_drain_body(ctx: *const Ctx, _out: *mut u64, _a: u64, _b: u64) -> u64 {
    // SAFETY: the observation shim's own reconstruction contract
    let vm = unsafe { &mut *(Faces::of(ctx).word(word1::ctx::VM) as *mut Vm) };
    vm.word1_fires_door()
}

/// The fires door's shim pointer: the wrapper preserving the paste's
/// persistent registers around [`fires_drain_body`], the stop door's
/// own spelling.
///
/// # Safety
///
/// [`fires_drain_body`]'s contract.
unsafe extern "C" fn shim_fires_drain(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym fires_drain_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        fires_drain_body(ctx, out, a, b)
    }
}

/// The guarded self-call's trip: the depth gate's one call past the
/// bound. The window holds the site's staged raw words, the packed word
/// the argument count in its low byte and the callee's table index above
/// it; the shim rebuilds the interpreted arguments by the callee's own
/// declared parameter kinds — the same staging the seam runs — and drives
/// the callee interpreted through the hosted call seam, so the subtree
/// below the trip runs tier 1 whole: its frames the value stack's own
/// limit bounds, its calls resolved per arm (a flipped callee re-enters
/// the compiled path at the next depth window). The answer marshals back
/// over the site's destination slot, bounded against the seam buffer's
/// end like every call-out's. A trapped drive rides the callable body's
/// hosted-trap face: the kept reentry rows stashed, the record kind
/// naming them, so the report renders the mixed chain.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract: the context is the seam's stamping,
/// alive, its faces the VM's own. The window is the page's own scratch —
/// the writer's budget check bounds the staged words inside the seam
/// buffer — so the reads stay inside by construction.
#[inline(never)]
unsafe extern "C" fn rec_trip_body(
    ctx: *const Ctx,
    out: *mut u64,
    window: u64,
    packed: u64,
) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    let count = word1::rec_call::count(packed);
    let func = word1::rec_call::func(packed);
    if count == 0 || count > word1::rec_call::MAX_ARGS {
        // SAFETY: the calling stencil owns the destination slot
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the window is the page's own scratch, bounded by the
    // writer's budget check
    let words: &[u64] = unsafe { std::slice::from_raw_parts(window as *const u64, count) };
    // the seam's own stamps: the version row and the module id, both
    // u32 the context word carries
    #[allow(clippy::cast_possible_truncation)]
    let version = VersionIdx(faces.word(word1::ctx::VERSION) as u32);
    #[allow(clippy::cast_possible_truncation)]
    let module = faces.word(word1::ctx::MODULE) as u32;
    // the callee's declared parameter kinds: the same facts the seam
    // stages by, read off the entered function's own row
    // SAFETY: the VM face is the driving machine, the confinement's
    // spelling the store and observation shims ride; the registry read
    // below borrows the row the entered page was built from, alive past
    // the call
    let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
    let pinned = vm.registry().pinned(version);
    let functions = pinned.functions();
    let Some(target) = functions.get(func as usize) else {
        // SAFETY: the calling stencil owns the destination slot
        return unsafe { native_tripwire(out) };
    };
    let kinds = target.layout.slots();
    if kinds.len() < count {
        // SAFETY: the calling stencil owns the destination slot
        return unsafe { native_tripwire(out) };
    }
    let mut args = [Value::I64(0); word1::rec_call::MAX_ARGS];
    for (at, &raw) in words.iter().enumerate() {
        args[at] = value_of(raw, kinds[at]);
    }
    let callee = Value::Fn(FuncRef::new(module, func));
    // the hosted-trap face: the snapshot the kept rows pop against, the
    // frames' counts staying with the trapped fiber's ledgers
    let (stack_floor, call_floor) = (vm.stack.len(), vm.callinfo.len());
    let driven = vm.call_hosted(callee, &args[..count]);
    let Ok(answer) = driven else {
        let trap = driven.expect_err("the drive refused");
        // the kept reentry frames' report rows, outermost first, each
        // carrying the tail transfers its frame reused; the frames pop so
        // the report can rebuild the chain below them
        let rows = vm.callinfo[call_floor..]
            .iter()
            .map(|ci| PageHostedRow {
                version: ci.module,
                func: ci.func,
                elided: match vm.stack[ci.fp] {
                    Word::Meta(meta) => meta.tail.elided,
                    Word::Slot(_) => 0,
                },
            })
            .collect();
        vm.stack.truncate(stack_floor);
        vm.callinfo.truncate(call_floor);
        vm.page_hosted = Some(PageHostedTrap { trap, rows });
        return TrapKind::HostedTrap as u64;
    };
    // the answer's words: a uop body answers one word, the same shape the
    // callable rows' marshal serves
    let marshal = answer.as_slice();
    if marshal.len() != 1 {
        // SAFETY: the calling stencil owns the destination slot
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the span base and end bound the seam's buffer
    unsafe {
        native_marshal(
            out,
            marshal,
            faces.word(word1::ctx::SCRATCH_END) as *mut u64,
        )
    }
}

/// The trip shim's pointer: the wrapper preserving the paste's persistent
/// registers around [`rec_trip_body`], one call at the SysV alignment.
///
/// # Safety
///
/// [`rec_trip_body`]'s contract.
unsafe extern "C" fn shim_rec_trip(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym rec_trip_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        rec_trip_body(ctx, out, a, b)
    }
}

/// The dynamic callable-call trip (`Ins::Calls`'s op, the CALLS
/// dynamic-dispatch point): the parked window holds the callee word,
/// then the staged arguments, with the trailing kinds word (the generic
/// rows' own convention, the callee word's kind at nibble 0), and the
/// packed word the generic call-out's own shape — the staged word count
/// in the low half, the site's answer width in the high half. The shim
/// resolves the callee word by its kind and drives the callee through
/// the hosted call seam, exactly tier 1's own CALLS arm: a scalar mint
/// word names the function directly, a `Ref` word names a closure
/// object whose capture block the drive stages, and the callee's frames
/// run whole under the value stack's own limit, its calls resolved per
/// arm (a flipped callee re-enters the compiled path at its own entry).
/// The answer marshals over the site's overlay run, the width bound
/// checked against the drive's answer (the entry and the callee's plan
/// agree in every honest record, so a drift is the corrupted-shape
/// class the zero-payload tripwire carries), each write bounds-checked
/// against the seam buffer's end. A trapped drive rides the hosted-trap
/// face, the guarded trip's own report shape.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract: the context is the seam's stamping,
/// alive, its faces the VM's own. The window is the page's own scratch —
/// the writer's budget check bounds the staged words inside the seam
/// buffer — so the reads stay inside by construction.
#[inline(never)]
unsafe extern "C" fn calls_trip_body(
    ctx: *const Ctx,
    out: *mut u64,
    window: u64,
    packed: u64,
) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    #[allow(clippy::cast_possible_truncation)]
    let count = (packed & 0xffff_ffff) as usize;
    #[allow(clippy::cast_possible_truncation)]
    let width = (packed >> 32) as usize;
    if count == 0 || count > word1::span::MAX_WORDS || width == 0 {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the window is the page's own scratch, bounded by the
    // writer's budget check
    let words: &[u64] = unsafe { std::slice::from_raw_parts(window as *const u64, count + 1) };
    let packed_kinds = words[count];
    // the callee word resolves by its nibble: a scalar mint names the
    // function directly, a `Ref` word the closure the drive stages
    let callee_code = (packed_kinds >> word1::span::nibble(0)) & 0xf;
    let callee = match word1::generic_call::kind_of(callee_code) {
        Some(kind @ (SlotType::Fn | SlotType::Ref)) => native_staged_word(kind, words[0]),
        _ => {
            // SAFETY: the calling stencil owns the span base
            return unsafe { native_tripwire(out) };
        },
    };
    let mut args = Vec::with_capacity(count - 1);
    for (at, &raw) in words[1..count].iter().enumerate() {
        let code = (packed_kinds >> word1::span::nibble(at + 1)) & 0xf;
        match word1::generic_call::kind_of(code) {
            Some(kind) => args.push(native_staged_word(kind, raw)),
            None => {
                // SAFETY: the calling stencil owns the span base
                return unsafe { native_tripwire(out) };
            },
        }
    }
    // SAFETY: the VM face is the driving machine, the confinement's
    // spelling the store and observation shims ride; the registry read
    // below borrows the row the entered page was built from, alive past
    // the call
    let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
    // the hosted-trap face: the snapshot the kept rows pop against, the
    // frames' counts staying with the trapped fiber's ledgers
    let (stack_floor, call_floor) = (vm.stack.len(), vm.callinfo.len());
    let driven = vm.call_hosted(callee, &args);
    let Ok(answer) = driven else {
        let trap = driven.expect_err("the drive refused");
        // the kept reentry frames' report rows, outermost first, each
        // carrying the tail transfers its frame reused; the frames pop so
        // the report can rebuild the chain below them
        let rows = vm.callinfo[call_floor..]
            .iter()
            .map(|ci| PageHostedRow {
                version: ci.module,
                func: ci.func,
                elided: match vm.stack[ci.fp] {
                    Word::Meta(meta) => meta.tail.elided,
                    Word::Slot(_) => 0,
                },
            })
            .collect();
        vm.stack.truncate(stack_floor);
        vm.callinfo.truncate(call_floor);
        vm.page_hosted = Some(PageHostedTrap { trap, rows });
        return TrapKind::HostedTrap as u64;
    };
    let marshal = answer.as_slice();
    if marshal.len() != width {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the span base and end bound the seam's buffer
    unsafe {
        native_marshal(
            out,
            marshal,
            faces.word(word1::ctx::SCRATCH_END) as *mut u64,
        )
    }
}

/// The callable-call trip shim's pointer: the wrapper preserving the
/// paste's persistent registers around [`calls_trip_body`], one call at
/// the SysV alignment.
///
/// # Safety
///
/// [`calls_trip_body`]'s contract.
unsafe extern "C" fn shim_calls_trip(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym calls_trip_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        calls_trip_body(ctx, out, a, b)
    }
}

/// One staged word's value spelling by the row's declared kind: the raw
/// word a `Ref` slot carries decodes to its owner-stamped spelling, the
/// scalars to their own words.
///
/// # Panics
///
/// A kind outside the covered row audit's set: the caller checked every
/// parameter kind before staging, so this names a covered-list drift.
#[allow(clippy::cast_possible_truncation)]
fn native_staged_word(kind: SlotType, word: u64) -> Value {
    match kind {
        SlotType::I64 => Value::I64(word.cast_signed()),
        SlotType::F64 => Value::F64(f64::from_bits(word)),
        SlotType::Bool => Value::Bool(word != 0),
        SlotType::Tag => Value::Tag(word as u8),
        SlotType::Ref => Value::Ref(RefId::new(FiberId((word >> 32) as u32), word as u32)),
        // the callable rows' staged mint: the module id in the high half,
        // the function-table index in the low half — the word the writer's
        // `LoadFunc` paste baked, the callable-word resolver's owner path
        // reading it in the owning row's table
        SlotType::Fn => Value::Fn(FuncRef::new((word >> 32) as u32, word as u32)),
        _ => unreachable!("the covered rows stage fixed scalar, Ref, or minted kinds alone"),
    }
}

/// One answer word's raw spelling by the value's own kind. The covered
/// rows answer no callable or arena word: a span channel, a park request,
/// or such a word is the corrupted-row class the tripwire names.
#[allow(clippy::cast_possible_truncation)]
fn native_answer_word(word: Value) -> Option<u64> {
    match word {
        Value::I64(x) => Some(x.cast_unsigned()),
        Value::F64(x) => Some(x.to_bits()),
        Value::Bool(b) => Some(u64::from(b)),
        Value::Tag(t) => Some(u64::from(t)),
        Value::Ref(id) => Some(ref_word(id.fiber(), id.id())),
        Value::Fn(_) | Value::Arena(_) => None,
    }
}

/// The zero-payload tripwire: the record's kind word names a corrupted
/// shape the covered list's audit excludes, and the seam raises it as the
/// bogus-object arm (object 0 names no live object). The calling stencil
/// forwards the payload through the record, so the word rides the span
/// base.
///
/// # Safety
///
/// The calling stencil owns the span base for the call's duration.
unsafe fn native_tripwire(out: *mut u64) -> u64 {
    // SAFETY: the contract above
    unsafe { *out = 0 };
    TrapKind::UnknownObject as u64
}

/// Writes the answer words contiguously from the span base, each checked
/// against the seam buffer's end. A write past the end — a runtime answer
/// wider than the solved span's buffer room, the corrupted-module class
/// the overlay write's bounds check answers interpreted-side — trips the
/// wire. Zero answers a clean marshaling.
///
/// # Safety
///
/// The span base and the end bound the seam's own buffer.
unsafe fn native_marshal(out: *mut u64, words: &[Value], end: *mut u64) -> u64 {
    for (at, word) in words.iter().enumerate() {
        let slot = out.wrapping_add(at);
        if slot >= end {
            // SAFETY: the contract above
            return unsafe { native_tripwire(out) };
        }
        let Some(raw) = native_answer_word(*word) else {
            // SAFETY: the contract above
            return unsafe { native_tripwire(out) };
        };
        // SAFETY: the slot is inside the seam buffer, checked above
        unsafe { *slot = raw };
    }
    0
}

/// The covered builtin rows' call-out body: one body per row, the row
/// baked into the instantiation. It rebuilds the same faces the
/// interpreted CALL arm hands a native body — the heaps over the running
/// fiber's store, the cross-heap routing pool, and the claim ledgers,
/// plus the VM's own output sink — decodes the two staged words by the
/// row's parameter kinds, and invokes the builtin table's own body fn.
/// The answer marshals back over the overlay words (one word, or the
/// discriminant-free span contiguously from the span base), every write
/// bounds-checked against the seam buffer's end. The trap surface is the
/// covered list's audit: these bodies raise at most `UnknownObject`,
/// whose payload rides the span base word; any other variant names the
/// same record kind with the zero payload, never a silent answer.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract: the context is the seam's stamping,
/// alive, its faces the VM's own.
#[inline(never)]
unsafe extern "C" fn native_call_body<const ROW: u32>(
    ctx: *const Ctx,
    out: *mut u64,
    a: u64,
    b: u64,
) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    let Some(row) = ds_abi::native::NATIVES
        .iter()
        .find(|r| r.module == ds_abi::NativeModule::Builtin && r.index == ROW)
    else {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    };
    // the staged words decode by the row's own parameter kinds: the
    // covered list admits fixed scalar or `Ref` kinds of at most two
    if row.params.len() > 2 {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    }
    let args: Vec<Value> = row
        .params
        .iter()
        .zip([a, b])
        .map(|(&kind, word)| native_staged_word(kind, word))
        .collect();
    // the faces are the seam's stamping, read back through raw casts: the
    // fiber confinement makes this body the only mutator of the stores it
    // names for the shim's duration
    //
    // SAFETY: the faces are the seam's stamping and outlive the call
    let current = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
    let fibers = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::FIBERS) as *mut Fiber,
            faces.fibers_len(),
        )
    };
    let claims = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
            faces.fibers_len(),
        )
    };
    let sink = unsafe { &mut *(faces.word(word1::ctx::OUT) as *mut OutputSink) };
    let end = faces.word(word1::ctx::SCRATCH_END) as *mut u64;
    let mut heaps = Heaps::new(faces.current(), current, fibers, claims, faces.ctx_live());
    let body = crate::native::builtin_body(ROW);
    match body(&mut heaps, sink, &args) {
        Ok(NativeResult::Word(word)) => {
            // SAFETY: the span base and end bound the seam's buffer
            unsafe { native_marshal(out, std::slice::from_ref(&word), end) }
        },
        Ok(NativeResult::Total { words }) => {
            // SAFETY: the span base and end bound the seam's buffer
            unsafe { native_marshal(out, &words, end) }
        },
        // the checked and fallible rows' honest answer: the ok or
        // `none`/`parse_err` discriminant beside the payload, the same
        // two-word span the interpreted overlay write answers
        Ok(NativeResult::Tag { tag, payload }) => {
            let words = [Value::Tag(tag), payload];
            // SAFETY: the span base and end bound the seam's buffer
            unsafe { native_marshal(out, &words, end) }
        },
        Err(Trap::UnknownObject { obj }) => {
            // SAFETY: the calling stencil owns the span base
            unsafe { *out = u64::from(obj) };
            TrapKind::UnknownObject as u64
        },
        // the die row's honest surface: the message rides the trap out
        // whole on the VM (the hosted-trap stash, no kept rows -- a
        // native body drives nothing), the record's HostedTrap kind
        // naming it; the seam raises the stashed trap with the page
        // report naming the call site, tier 1's die row for row
        Err(Trap::Die { message }) => {
            // SAFETY: the context is the seam's stamping, the VM face
            // alive for the shim's duration
            let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
            vm.page_hosted = Some(PageHostedTrap {
                trap: Trap::Die { message },
                rows: Vec::new(),
            });
            TrapKind::HostedTrap as u64
        },
        // the covered shapes ride one word, the discriminant-free span,
        // and the checked rows' honest tag span, and a covered row's
        // body refuses with `UnknownObject` alone: any other answer or
        // variant is the corrupted-row class the audit excludes, named
        // by the same record kind with the zero payload, never a silent
        // answer
        _ => {
            // SAFETY: the calling stencil owns the span base
            unsafe { native_tripwire(out) }
        },
    }
}

/// A covered row's shim pointer: the wrapper preserving the paste's
/// persistent registers around [`native_call_body`], one call at the SysV
/// alignment.
///
/// # Safety
///
/// [`native_call_body`]'s contract.
unsafe extern "C" fn shim_native_call<const ROW: u32>(
    ctx: *const Ctx,
    out: *mut u64,
    a: u64,
    b: u64,
) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym native_call_body::<ROW>,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        native_call_body::<ROW>(ctx, out, a, b)
    }
}

/// The covered platform rows' call-out body: one body per row, the row
/// baked into the routing instantiation. The platform's table is the
/// host's runtime choice, so the body reads the installed table's entry
/// at its own op index through the context's platform face — the same
/// entry the loader resolved the pool callee against, so the index is
/// in-bounds wherever the module legitimately reached the site; a null
/// face names a host that installed no platform and answers the
/// tripwire, the corrupted-module class. It rebuilds the same faces the
/// interpreted CALL arm hands a native body, decodes the two staged
/// words by the entry's parameter kinds, and invokes the entry's body
/// fn. The answer marshals back over the answer word, bounds-checked
/// against the seam buffer's end. The trap surface is the covered list's
/// audit: the corrupted receiver's `UnknownObject` with its payload
/// riding the answer word, the sink failure's `OutputWrite` with the
/// zero payload (the record's one word cannot spell an io error's own
/// kind), and any other variant or wider answer the tripwire names,
/// never a silent answer.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract: the context is the seam's stamping,
/// alive, its faces the VM's own.
#[inline(never)]
unsafe extern "C" fn platform_call_body<const ROW: u32>(
    ctx: *const Ctx,
    out: *mut u64,
    a: u64,
    b: u64,
) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    let table = faces.word(word1::ctx::PLATFORM_TABLE) as *const NativeFunction;
    if table.is_null() {
        // SAFETY: the calling stencil owns the answer word
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the loader resolved the pool callee against this same table,
    // so the covered row's index is inside it
    let nf = unsafe { &*table.add(ROW as usize) };
    if nf.params.len() > 2 {
        // SAFETY: the calling stencil owns the answer word
        return unsafe { native_tripwire(out) };
    }
    let args: Vec<Value> = nf
        .params
        .iter()
        .zip([a, b])
        .map(|(&kind, word)| native_staged_word(kind, word))
        .collect();
    let current = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
    let fibers = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::FIBERS) as *mut Fiber,
            faces.fibers_len(),
        )
    };
    let claims = unsafe {
        std::slice::from_raw_parts_mut(
            faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
            faces.fibers_len(),
        )
    };
    let sink = unsafe { &mut *(faces.word(word1::ctx::OUT) as *mut OutputSink) };
    let end = faces.word(word1::ctx::SCRATCH_END) as *mut u64;
    let mut heaps = Heaps::new(faces.current(), current, fibers, claims, faces.ctx_live());
    match (nf.func)(&mut heaps, sink, &args) {
        Ok(NativeResult::Word(word)) => {
            // SAFETY: the answer word and end bound the seam's buffer
            unsafe { native_marshal(out, std::slice::from_ref(&word), end) }
        },
        // the fallible world ops' honest answer: the ok-or-class
        // discriminant beside its one payload word, the same two-word
        // span the interpreted overlay write answers (the raw file
        // trio's bytes-or-io-class union, the process write's unit-or-
        // class one)
        Ok(NativeResult::Tag { tag, payload }) => {
            let words = [Value::Tag(tag), payload];
            // SAFETY: the span base and end bound the seam's buffer
            unsafe { native_marshal(out, &words, end) }
        },
        Err(Trap::UnknownObject { obj }) => {
            // SAFETY: the calling stencil owns the answer word
            unsafe { *out = u64::from(obj) };
            TrapKind::UnknownObject as u64
        },
        Err(Trap::OutputWrite { .. }) => {
            // SAFETY: the calling stencil owns the answer word
            unsafe { *out = 0 };
            TrapKind::OutputWrite as u64
        },
        _ => {
            // SAFETY: the calling stencil owns the answer word
            unsafe { native_tripwire(out) }
        },
    }
}

/// A covered platform row's routing shim: the wrapper preserving the
/// paste's persistent registers around [`platform_call_body`], one call
/// at the SysV alignment.
///
/// # Safety
///
/// [`platform_call_body`]'s contract.
unsafe extern "C" fn shim_platform_call<const ROW: u32>(
    ctx: *const Ctx,
    out: *mut u64,
    a: u64,
    b: u64,
) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym platform_call_body::<ROW>,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        platform_call_body::<ROW>(ctx, out, a, b)
    }
}

/// The covered window rows' call-out body: one body per row, the row
/// baked into the instantiation. The staged words arrive parked in the
/// page's own scratch window — the window's base address in the first
/// operand register, the staged word count in the second, and the kinds
/// word the writer packed from the staged words' kinds trailing them —
/// so the body decodes each word by its packed kind. The hooked stores
/// (the list pushes and the map store) run the same hooked store the
/// interpreted dispatch arm runs: the stored side's hook fact mints
/// against the context's version and module faces, the calling frame's
/// own context exactly, the receiver's copy-before-write door and the
/// refused fire included. The fixed str rows run the builtin table's own
/// body over the reconstructed faces, the staged words validated against
/// the row's named kinds first. The answer flattens to its words and
/// marshals back bounds-checked like every call-out's. The trap surface
/// is the window rows' audit: a corrupted receiver rides `UnknownObject`
/// with its payload, the claimed map's copy refusal `ClaimCopy` beside
/// it; the remaining arms (the stride, stamp, and arity facts being
/// lowering-proven, corrupted bytecode alone) name the zero-payload
/// tripwire, never a silent answer.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract: the context is the seam's stamping,
/// alive, its faces the VM's own. The parked window is the page's own
/// scratch — the writer's budget check bounds the staged words plus the
/// kinds word inside the seam buffer — so the reads stay inside by
/// construction and only the answer write bounds-checks.
#[inline(never)]
unsafe extern "C" fn native_call_span_body<const ROW: u32>(
    ctx: *const Ctx,
    out: *mut u64,
    span: u64,
    count: u64,
) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    let Ok(count) = usize::try_from(count) else {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    };
    if count == 0 || count > word1::span::MAX_WORDS {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the window is the page's own scratch, bounded by the
    // writer's budget check
    let words: &[u64] = unsafe { std::slice::from_raw_parts(span as *const u64, count + 1) };
    let packed = words[count];
    let mut staged = Vec::with_capacity(count);
    for (at, &raw) in words[..count].iter().enumerate() {
        let code = (packed >> word1::span::nibble(at)) & 0xf;
        match word1::span::kind_of(code) {
            Some(kind) => staged.push(native_staged_word(kind, raw)),
            None => {
                // SAFETY: the calling stencil owns the span base
                return unsafe { native_tripwire(out) };
            },
        }
    }
    let Ok(version) = u32::try_from(faces.word(word1::ctx::VERSION)) else {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    };
    #[allow(clippy::cast_possible_truncation)]
    let module = faces.word(word1::ctx::MODULE) as u32;
    let end = faces.word(word1::ctx::SCRATCH_END) as *mut u64;
    // the hooked stores drive the same hooked store the interpreted
    // dispatch arm runs over the driving VM's own `&mut` (the mint's
    // version and module faces the calling frame stamps); the seam's
    // live field borrows across this call (the registry, the stack) name
    // fields the store family never writes
    let answer = match ROW {
        BUILTIN_LIST_PUSH => {
            let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
            vm.list_store(
                crate::native::ListNative::Push,
                staged[0],
                None,
                staged[1..].to_vec(),
                VersionIdx(version),
                module,
            )
        },
        BUILTIN_LIST_PUSH_UNIQUE => {
            let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
            vm.list_store(
                crate::native::ListNative::PushUnique,
                staged[0],
                None,
                staged[1..].to_vec(),
                VersionIdx(version),
                module,
            )
        },
        BUILTIN_MAP_SET => {
            let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
            vm.map_store(
                crate::native::MapNative::Set,
                staged[0],
                staged[1],
                staged[2..].to_vec(),
                VersionIdx(version),
                module,
            )
        },
        // the fixed window rows (the str rows whose operand lists the two
        // registers cannot carry): the builtin table's own body over the
        // reconstructed faces, the staged words validated against the
        // row's named kinds first — the writer checked them statically,
        // so a mismatch names corrupted bytecode
        _ => {
            let Some(row) = ds_abi::native::NATIVES
                .iter()
                .find(|r| r.module == ds_abi::NativeModule::Builtin && r.index == ROW)
            else {
                // SAFETY: the calling stencil owns the span base
                return unsafe { native_tripwire(out) };
            };
            if row.variadic || staged.len() != row.params.len() {
                // SAFETY: the calling stencil owns the span base
                return unsafe { native_tripwire(out) };
            }
            if row
                .params
                .iter()
                .zip(staged.iter())
                .any(|(&want, word)| want != SlotType::Raw && want != word.slot_type())
            {
                // SAFETY: the calling stencil owns the span base
                return unsafe { native_tripwire(out) };
            }
            let current = unsafe { &mut *(faces.word(word1::ctx::OBJECTS) as *mut Objects) };
            let fibers = unsafe {
                std::slice::from_raw_parts_mut(
                    faces.word(word1::ctx::FIBERS) as *mut Fiber,
                    faces.fibers_len(),
                )
            };
            let claims = unsafe {
                std::slice::from_raw_parts_mut(
                    faces.word(word1::ctx::CLAIMS) as *mut ClaimTable,
                    faces.fibers_len(),
                )
            };
            let sink = unsafe { &mut *(faces.word(word1::ctx::OUT) as *mut OutputSink) };
            let mut heaps = Heaps::new(faces.current(), current, fibers, claims, faces.ctx_live());
            let body = crate::native::builtin_body(ROW);
            body(&mut heaps, sink, &staged)
        },
    };
    match answer {
        Ok(NativeResult::Word(word)) => {
            // SAFETY: the span base and end bound the seam's buffer
            unsafe { native_marshal(out, std::slice::from_ref(&word), end) }
        },
        Ok(NativeResult::Total { words }) => {
            // SAFETY: the span base and end bound the seam's buffer
            unsafe { native_marshal(out, &words, end) }
        },
        // the checked and fallible rows' honest answer: the ok or
        // `none`/`parse_err` discriminant beside the payload, the same
        // two-word span the interpreted overlay write answers
        Ok(NativeResult::Tag { tag, payload }) => {
            let words = [Value::Tag(tag), payload];
            // SAFETY: the span base and end bound the seam's buffer
            unsafe { native_marshal(out, &words, end) }
        },
        // the corrupted receiver rides the record with its payload; the
        // claimed map's copy-before-write refusal the claimed-copy kind
        // beside it; the remaining arms (the stride, the stamp, the
        // arity) name corrupted bytecode alone (the facts are
        // lowering-proven), so every other answer is the corrupted-row
        // class the audit excludes, named by the zero payload, never a
        // silent one
        Err(Trap::UnknownObject { obj }) => {
            // SAFETY: the calling stencil owns the span base
            unsafe { *out = u64::from(obj) };
            TrapKind::UnknownObject as u64
        },
        Err(Trap::ClaimCopy { obj }) => {
            // SAFETY: the calling stencil owns the span base
            unsafe { *out = u64::from(obj) };
            TrapKind::ClaimCopy as u64
        },
        Ok(_) | Err(_) => {
            // SAFETY: the calling stencil owns the span base
            unsafe { native_tripwire(out) }
        },
    }
}

/// A covered span row's shim pointer: the wrapper preserving the paste's
/// persistent registers around [`native_call_span_body`], one call at the
/// SysV alignment.
///
/// # Safety
///
/// [`native_call_span_body`]'s contract.
unsafe extern "C" fn shim_native_call_span<const ROW: u32>(
    ctx: *const Ctx,
    out: *mut u64,
    a: u64,
    b: u64,
) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym native_call_span_body::<ROW>,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        native_call_span_body::<ROW>(ctx, out, a, b)
    }
}

/// The generic body's honest trap surfaces, mapped onto the record: the
/// payloads are one word each (the object id, the evidence word), riding
/// the answer word the trap arm forwards, and the numeric family's own
/// `IntegerOverflow` rides its zero-payload record kind. Any other
/// variant is the corrupted-row class the covered list's audit excludes,
/// named by the zero-payload tripwire, never a silent answer.
///
/// # Safety
///
/// The calling stencil owns the span base for the call's duration.
#[allow(clippy::cast_possible_truncation)]
unsafe fn generic_trap(trap: &Trap, out: *mut u64) -> u64 {
    match trap {
        Trap::UnknownObject { obj } => {
            // SAFETY: the contract above
            unsafe { *out = u64::from(*obj) };
            TrapKind::UnknownObject as u64
        },
        Trap::ClaimCopy { obj } => {
            // SAFETY: the contract above
            unsafe { *out = u64::from(*obj) };
            TrapKind::ClaimCopy as u64
        },
        Trap::UnknownInstance { evidence } => {
            // SAFETY: the contract above
            unsafe { *out = evidence.cast_unsigned() };
            TrapKind::UnknownInstance as u64
        },
        // the numeric family's own overflow: `num_abs` at the word's
        // floor, zero payload, the record kind tier 1's arith traps ride
        Trap::IntegerOverflow => TrapKind::IntegerOverflow as u64,
        _ => unsafe { native_tripwire(out) },
    }
}

/// The generic body's answer words, flattened for the overlay marshal:
/// the word total rides alone, the tag span carries its discriminant, the
/// tag-less total its words, and the span channel — the checked read's
/// wider hit — flattens as the discriminant plus the payload words, the
/// same spelling `overlay_native` answers interpreted-side (the miss side
/// rides the plain tag arm, the site's solved width bounding both). A
/// fork request or a world park is the corrupted-row class the covered
/// list's audit excludes — the tripwire names it, never a silent answer.
fn generic_answer_words(result: NativeResult) -> Option<Vec<Value>> {
    match result {
        NativeResult::Word(word) => Some(vec![word]),
        NativeResult::Tag { tag, payload } => Some(vec![Value::Tag(tag), payload]),
        NativeResult::Total { words } => Some(words),
        NativeResult::Span { tag, payload } => {
            let mut words = Vec::with_capacity(payload.len() + 1);
            words.push(Value::Tag(tag));
            words.extend(payload);
            Some(words)
        },
        NativeResult::Fork { .. } | NativeResult::Park(_) => None,
    }
}

/// The covered generic rows' re-entry body: one body per row, the row
/// baked into the instantiation. It runs the same pure body fn the
/// interpreted CALLG arm runs — the whole VM reconstructed off the
/// context's faces, the staged words (the real arguments, then the
/// evidence words, the overlay order the CALLG site stages) decoded by
/// their packed kinds, and the dispatch's own staging and kind checks
/// ahead of the call, the interpreted arm's order. The writer checked the
/// named words' static kinds, so a refusal in either check names the
/// corrupted-shape class the zero-payload tripwire carries. The answer's
/// words flatten and marshal back over the destination overlay — the
/// site's width bounds the marshal (a wider honest answer cannot exist
/// for the covered rows), each write bounds-checked against the seam
/// buffer's end.
///
/// # Safety
///
/// [`intern_borrow_body`]'s contract: the context is the seam's stamping,
/// alive, its faces the VM's own. The parked window is the page's own
/// scratch — the writer's budget check bounds the staged words plus the
/// kinds word inside the seam buffer — so the reads stay inside by
/// construction and only the answer writes bounds-check. The whole-VM
/// face rides the confinement's spelling: the covered bodies split the
/// heap and sink off the machine (`Vm::split`) and never touch the fields
/// the seam's live borrows across this call (the registry, the stack)
/// name, the same face the store and observation shims run.
#[inline(never)]
unsafe extern "C" fn generic_call_body<const ROW: u32>(
    ctx: *const Ctx,
    out: *mut u64,
    window: u64,
    packed: u64,
) -> u64 {
    let faces = unsafe { Faces::of(ctx) };
    #[allow(clippy::cast_possible_truncation)]
    let count = (packed & 0xffff_ffff) as usize;
    #[allow(clippy::cast_possible_truncation)]
    let width = (packed >> 32) as usize;
    if count == 0 || count > word1::span::MAX_WORDS || width == 0 {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the window is the page's own scratch, bounded by the
    // writer's budget check
    let words: &[u64] = unsafe { std::slice::from_raw_parts(window as *const u64, count + 1) };
    let packed_kinds = words[count];
    let mut staged = Vec::with_capacity(count);
    for (at, &raw) in words[..count].iter().enumerate() {
        let code = (packed_kinds >> word1::span::nibble(at)) & 0xf;
        match word1::generic_call::kind_of(code) {
            Some(kind) => staged.push(native_staged_word(kind, raw)),
            None => {
                // SAFETY: the calling stencil owns the span base
                return unsafe { native_tripwire(out) };
            },
        }
    }
    let Some(g) = crate::native::resolve_generic(crate::native::BUILTIN_MODULE, ROW) else {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    };
    let evidence_len = usize::from(g.evidence);
    let Some(arg_len) = count.checked_sub(evidence_len) else {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    };
    let Ok(nargs) = u8::try_from(arg_len) else {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    };
    if generic_staged_check(g, nargs).is_err() {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    }
    let (args, evidence) = staged.split_at(arg_len);
    if generic_kind_check(g, args).is_err() {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    }
    // the driving VM is the store faces' owner: the pure body splits the
    // heap and sink off itself, the same face the store and observation
    // shims run, and the seam's live field borrows across this call (the
    // registry, the stack) name fields the pure bodies never write. A
    // callable body drives the hosted seam over the same face — it
    // writes the value stack, the callinfo chain, and the resolution
    // caches exactly as the store family's hook drive does.
    let vm = unsafe { &mut *(faces.word(word1::ctx::VM) as *mut Vm) };
    let end = faces.word(word1::ctx::SCRATCH_END) as *mut u64;
    // the callable body's hosted-trap face: the snapshot the shim pops
    // the kept reentry frames against, the frames' counts staying with
    // the trapped fiber's claim ledgers
    let callable = g.takes_callable();
    let (stack_floor, call_floor) =
        if callable { (vm.stack.len(), vm.callinfo.len()) } else { (0, 0) };
    let driven = match (g.func)(vm, evidence, args) {
        Ok(result) => result,
        Err(trap) => {
            if callable {
                // the kept reentry frames' report rows, outermost first,
                // each carrying the tail transfers its frame reused; the
                // frames pop so the report can rebuild the chain below
                // them, the sentinel metadata riding the rebuilt rows
                let rows = vm.callinfo[call_floor..]
                    .iter()
                    .map(|ci| PageHostedRow {
                        version: ci.module,
                        func: ci.func,
                        elided: match vm.stack[ci.fp] {
                            Word::Meta(meta) => meta.tail.elided,
                            Word::Slot(_) => 0,
                        },
                    })
                    .collect();
                vm.stack.truncate(stack_floor);
                vm.callinfo.truncate(call_floor);
                vm.page_hosted = Some(PageHostedTrap { trap, rows });
                return TrapKind::HostedTrap as u64;
            }
            // SAFETY: the calling stencil owns the span base
            return unsafe { generic_trap(&trap, out) };
        },
    };
    let Some(answer) = generic_answer_words(driven) else {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    };
    if answer.len() > width {
        // SAFETY: the calling stencil owns the span base
        return unsafe { native_tripwire(out) };
    }
    // SAFETY: the span base and end bound the seam's buffer
    unsafe { native_marshal(out, &answer, end) }
}

/// A covered generic row's shim pointer: the wrapper preserving the
/// paste's persistent registers around [`generic_call_body`], one call at
/// the SysV alignment.
///
/// # Safety
///
/// [`generic_call_body`]'s contract.
unsafe extern "C" fn shim_generic_call<const ROW: u32>(
    ctx: *const Ctx,
    out: *mut u64,
    a: u64,
    b: u64,
) -> u64 {
    #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
    {
        let code;
        unsafe {
            std::arch::asm!(
                "push r11",
                "push r10",
                "push r8",
                "call {body}",
                "pop r8",
                "pop r10",
                "pop r11",
                body = sym generic_call_body::<ROW>,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }
    #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
    unsafe {
        generic_call_body::<ROW>(ctx, out, a, b)
    }
}

#[cfg(test)]
mod native_call_pins {
    use super::*;
    use crate::FunctionDef;

    /// The covered rows' shim stamping: every abi-list row rides a
    /// nonzero slot after the seam builds the context, its slot exactly
    /// its list position past the faces — a row the abi list gains
    /// without its instantiation reds here instead of a page calling a
    /// null pointer, and a row instantiated without its abi slot fails
    /// the stamping's own lookup.
    #[test]
    fn the_covered_rows_stamp_their_shim_slots() {
        let version = ModuleVersion::new("ncpins", vec![FunctionDef {
            name: "leaf".to_owned(),
            layout: FrameLayout::new(vec![SlotType::I64], 0, 0).expect("layout"),
            pool: Vec::new(),
            code: crate::assemble(&[
                ds_abi::uop::Uop::Funcf { frame_slots: 1 },
                ds_abi::uop::Uop::Ret { src: 0 },
            ])
            .expect("the pin body encodes"),
        }])
        .expect("the pin module builds");
        let mut registry = ModuleRegistry::new();
        let row = registry.install(version);
        let objects = Objects::new(FIBER_ROOT);
        let fibers = Vec::new();
        let claims = Vec::new();
        let mut sink = OutputSink::captured();
        let ctx = word1_ctx(
            &registry,
            &objects,
            &fibers,
            &claims,
            FIBER_ROOT,
            false,
            row,
            std::ptr::null::<Vm>(),
            &mut sink,
        );
        assert_ne!(ctx.word(word1::ctx::OUT), 0, "the sink face stamps");
        assert_eq!(
            ctx.word(word1::ctx::SCRATCH_END),
            0,
            "the scratch end rides the seam's buffer, not the build"
        );
        // the callable-call trip rides its own appended slot past the
        // closure construction, its offset baked by the writer's paste
        assert_eq!(
            word1::ctx::CALLS_TRIP,
            word1::ctx::CLOSURE_NEW + 1,
            "the trip appends past the closure construction"
        );
        assert_ne!(
            ctx.word(word1::ctx::CALLS_TRIP),
            0,
            "the callable-call trip's shim rides its slot"
        );
        for (at, &covered) in word1::native_call::ROWS.iter().enumerate() {
            let slot =
                word1::native_call::slot(covered).expect("the abi list's row answers its slot");
            assert_eq!(
                slot,
                word1::ctx::NATIVE_BASE + at,
                "row {covered}'s slot is its list position"
            );
            assert_ne!(ctx.word(slot), 0, "row {covered}'s shim rides slot {slot}");
        }
    }

    /// The covered generic rows' shim stamping: every abi-list row rides a
    /// nonzero slot past the mint faces, its slot exactly its list
    /// position — a row the abi list gains without its instantiation reds
    /// here instead of a page calling a null pointer, and the callable
    /// combinator (the hosted-drive face) stays unstamped beside them.
    #[test]
    fn the_generic_rows_stamp_their_shim_slots() {
        let version = ModuleVersion::new("gcpins", vec![FunctionDef {
            name: "leaf".to_owned(),
            layout: FrameLayout::new(vec![SlotType::I64], 0, 0).expect("layout"),
            pool: Vec::new(),
            code: crate::assemble(&[
                ds_abi::uop::Uop::Funcf { frame_slots: 1 },
                ds_abi::uop::Uop::Ret { src: 0 },
            ])
            .expect("the pin body encodes"),
        }])
        .expect("the pin module builds");
        let mut registry = ModuleRegistry::new();
        let row = registry.install(version);
        let objects = Objects::new(FIBER_ROOT);
        let fibers = Vec::new();
        let claims = Vec::new();
        let mut sink = OutputSink::captured();
        let ctx = word1_ctx(
            &registry,
            &objects,
            &fibers,
            &claims,
            FIBER_ROOT,
            false,
            row,
            std::ptr::null::<Vm>(),
            &mut sink,
        );
        for (at, &covered) in word1::generic_call::ROWS.iter().enumerate() {
            let slot =
                word1::generic_call::slot(covered).expect("the abi list's row answers its slot");
            assert_eq!(
                slot,
                word1::ctx::GENERIC_BASE + at,
                "generic row {covered}'s slot is its list position"
            );
            assert_ne!(ctx.word(slot), 0, "row {covered}'s shim rides slot {slot}");
        }
        assert_eq!(
            word1::generic_call::slot(BUILTIN_MAP),
            Some(word1::ctx::GENERIC_BASE + 14),
            "the callable combinator stamps past the ord pair"
        );
        assert_eq!(
            word1::generic_call::slot(BUILTIN_REDUCE),
            Some(word1::ctx::GENERIC_BASE + 21),
            "the interior fold stamps past the sorts, its body the hosted drive"
        );
        assert_eq!(
            word1::generic_call::slot(ds_abi::native::BUILTIN_PAR_MAP),
            None,
            "the fork-join pair stays unstamped"
        );
    }

    /// The covered platform rows' shim stamping: every abi-list row rides
    /// a nonzero slot past the platform face — a row the abi list gains
    /// without its routing instantiation reds here instead of a page
    /// calling a null pointer — and the platform face itself names the
    /// host's table where a platform is installed, zero where none is
    /// (the routing shim then tripwires, the corrupted-module class).
    #[test]
    fn the_platform_rows_stamp_their_shim_slots() {
        let version = ModuleVersion::new("pcpins", vec![FunctionDef {
            name: "leaf".to_owned(),
            layout: FrameLayout::new(vec![SlotType::I64], 0, 0).expect("layout"),
            pool: Vec::new(),
            code: crate::assemble(&[
                ds_abi::uop::Uop::Funcf { frame_slots: 1 },
                ds_abi::uop::Uop::Ret { src: 0 },
            ])
            .expect("the pin body encodes"),
        }])
        .expect("the pin module builds");
        let mut registry = ModuleRegistry::new();
        let row = registry.install(version);
        let objects = Objects::new(FIBER_ROOT);
        let fibers = Vec::new();
        let claims = Vec::new();
        let mut sink = OutputSink::captured();
        let ctx = word1_ctx(
            &registry,
            &objects,
            &fibers,
            &claims,
            FIBER_ROOT,
            false,
            row,
            std::ptr::null::<Vm>(),
            &mut sink,
        );
        assert_eq!(
            ctx.word(word1::ctx::PLATFORM_TABLE),
            0,
            "no platform installed: the face names the absence"
        );
        for (at, &covered) in word1::platform_call::ROWS.iter().enumerate() {
            let slot =
                word1::platform_call::slot(covered).expect("the abi list's row answers its slot");
            assert_eq!(
                slot,
                word1::ctx::PLATFORM_BASE + at,
                "platform row {covered}'s slot is its list position"
            );
            assert_ne!(
                ctx.word(slot),
                0,
                "platform row {covered}'s shim rides slot {slot}"
            );
        }
        registry.install_platform(crate::platform::Platform::std());
        let ctx = word1_ctx(
            &registry,
            &objects,
            &fibers,
            &claims,
            FIBER_ROOT,
            false,
            row,
            std::ptr::null::<Vm>(),
            &mut sink,
        );
        assert_ne!(
            ctx.word(word1::ctx::PLATFORM_TABLE),
            0,
            "the installed platform's table rides the face"
        );
    }

    /// The seam's answer decode and the writer's answer gate name one
    /// kind set: the gate admits exactly the kinds `value_of` decodes, so
    /// a new kind cannot grow one spelling without the other — the
    /// predicate is the writer's authority and this pin holds the decode
    /// to it (the decode of a gated-out kind is the seam's unreachable,
    /// so the refusals assert the gate, not the panic).
    #[test]
    fn the_answer_decode_names_exactly_the_gated_kinds() {
        assert_eq!(value_of(7, SlotType::I64), Value::I64(7));
        assert_eq!(
            value_of(f64::to_bits(2.5), SlotType::F64).slot_type(),
            SlotType::F64
        );
        assert_eq!(value_of(1, SlotType::Bool), Value::Bool(true));
        assert_eq!(value_of(5, SlotType::Tag), Value::Tag(5));
        let id = RefId::new(FiberId(3), 4);
        assert_eq!(
            value_of(ref_word(id.fiber(), id.id()), SlotType::Ref),
            Value::Ref(id)
        );
        for kind in [SlotType::I32, SlotType::Fn, SlotType::Raw] {
            assert!(
                !kind.is_word1_answer(),
                "{kind:?}: an undecodable kind gates in"
            );
        }
    }
}

#[cfg(test)]
mod entry_pins {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::{
        fiber::{FIBER_ROOT, FiberState},
        forkpool::BatchDoors,
    };

    /// `main()`: `r = 0; while j > 0 { r += 10; j -= 1 }` over `j = 20000` —
    /// the loop's back edges are the stop-door face, the answer 200000.
    fn loop_module() -> ds_mod::Module {
        let main = ds_mod::Function::new(
            "main",
            FrameLayout::new(
                // i t r k j one zero: the condition word's slot is Bool
                vec![
                    SlotType::I64,
                    SlotType::Bool,
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                    SlotType::I64,
                ],
                0,
                0,
            )
            .expect("layout"),
            vec![
                ds_mod::Constant::I64(10),    // k0
                ds_mod::Constant::I64(1),     // k1
                ds_mod::Constant::I64(0),     // k2
                ds_mod::Constant::I64(20000), // k3
            ],
            [
                ds_abi::uop::Uop::Funcf { frame_slots: 7 }, // 0
                ds_abi::uop::Uop::Kimm {
                    dst: 2,
                    kidx: ConstIdx(2),
                }, // 1: r = 0
                ds_abi::uop::Uop::Kimm {
                    dst: 3,
                    kidx: ConstIdx(0),
                }, // 2: k = 10
                ds_abi::uop::Uop::Kimm {
                    dst: 5,
                    kidx: ConstIdx(1),
                }, // 3: one = 1
                ds_abi::uop::Uop::Kimm {
                    dst: 6,
                    kidx: ConstIdx(2),
                }, // 4: zero = 0
                ds_abi::uop::Uop::Kimm {
                    dst: 4,
                    kidx: ConstIdx(3),
                }, // 5: j = 200
                ds_abi::uop::Uop::Jmp { target: 9 },        // 6
                ds_abi::uop::Uop::WrapAddI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 3,
                }, // 7
                ds_abi::uop::Uop::WrapSubI64 {
                    dst: 4,
                    lhs: 4,
                    rhs: 5,
                }, // 8
                ds_abi::uop::Uop::LtI64 {
                    dst: 1,
                    lhs: 6,
                    rhs: 4,
                }, // 9
                ds_abi::uop::Uop::JmpifNot {
                    cond: 1,
                    target: 12,
                }, // 10
                ds_abi::uop::Uop::Jmp { target: 7 },        // 11: the back edge
                ds_abi::uop::Uop::Ret { src: 2 },           // 12
            ],
        )
        .expect("the pin module builds");
        ds_mod::Module::new("m", ds_mod::TargetClass::Bytecode, ds_mod::Hash128::ZERO)
            .with_function(main)
    }

    /// The root's entry frame stands and its first dispatch is pending:
    /// the manual setup the debugger's own run performs before its drive.
    fn arm_root(vm: &mut Vm, module: &str, func: &str) -> (VersionIdx, u32) {
        vm.host_release();
        let (version, func_id) = vm
            .resolve_entry(module, func, &[])
            .expect("the entry resolves");
        let frame_size = vm.registry.pinned(version).functions()[func_id as usize]
            .layout
            .frame_size() as usize;
        let root = &mut vm.pool[FIBER_ROOT.index()];
        root.segment.clear();
        root.err_ring.clear();
        Vm::push_entry_frame(root, version, func_id, &[], frame_size);
        root.resume = Some(ResumePoint {
            version,
            func: func_id,
            pc: CodePc(0),
            park: CodePc(0),
        });
        root.resumer = None;
        root.state = FiberState::Running;
        let root_slot = &mut vm.pool[FIBER_ROOT.index()];
        std::mem::swap(&mut vm.stack, &mut root_slot.segment);
        std::mem::swap(&mut vm.callinfo, &mut root_slot.callinfo);
        std::mem::swap(&mut vm.objects, &mut root_slot.objects);
        vm.current = FIBER_ROOT;
        vm.ctx_live = true;
        vm.refresh_cancel_armed();
        (version, func_id)
    }

    /// The entry page's ride-end: the batch pump's raised stop door parks
    /// the fiber Preempted at the entry (the resume point is the body's
    /// first word and the first-dispatch guard re-arms), and the disarmed
    /// resume re-enters the page, running the body whole to its answer —
    /// the whole-body restart the interpreted ride's park takes for free.
    #[test]
    fn a_cargo_ride_end_parks_the_entry_and_the_resume_restarts_the_body_whole() {
        let mut vm = Vm::new(ModuleRegistry::new());
        vm.enable_tier2();
        let row = vm.install_dsmod(loop_module()).expect("module installs");
        let version_row = vm.registry().version(row).expect("the row is live");
        assert!(version_row.word1(0).is_some(), "the entry's page flips");
        let (version, func_id) = arm_root(&mut vm, "m", "main");
        // the door stands raised before the drive: the page's first
        // stop-door window answers the ride end
        let doors = Arc::new(BatchDoors::new(1));
        doors.raise_cancel_all();
        vm.cargo_door = Some((Arc::clone(&doors), 0));

        let (active, pc) = vm.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
        let outcome = vm
            .execute_host_step::<false>(active, pc, usize::MAX)
            .expect("the ride drives");
        assert!(
            matches!(outcome, DriveOutcome::Yielded(_)),
            "the ride ends at the door"
        );
        {
            let fiber = &vm.pool[FIBER_ROOT.index()];
            assert_eq!(fiber.state, FiberState::Preempted);
            let resume = fiber.resume.as_ref().expect("the park carries its point");
            assert_eq!(resume.pc, CodePc(0), "the whole body restarts");
            assert_eq!((resume.version, resume.func), (version, func_id));
            assert!(fiber.first_dispatch, "the guard re-arms for the restart");
        }
        // the door disarms: the resumed drive re-enters the page and runs
        // the body whole to its answer
        vm.cargo_door = None;
        let (active, pc) = vm.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
        let outcome = vm
            .execute_host_step::<false>(active, pc, usize::MAX)
            .expect("the restart drives");
        assert!(
            matches!(outcome, DriveOutcome::Died(ref a) if *a == FrameAnswer::one(Value::I64(200_000))),
            "the restart completes the body"
        );
    }

    /// A scalar entry page claims nothing: the whole body runs in the
    /// page and the answer rides the completion, so the ledger is
    /// exactly the spawn's. Today's writer refuses Ref/Raw slot kinds,
    /// so every compilable entry takes scalar args and carries zero
    /// claim faces — this pin holds that boundary while it stands.
    #[test]
    fn a_scalar_entry_page_leaves_the_claim_ledger_empty() {
        let mut vm = Vm::new(ModuleRegistry::new());
        vm.enable_tier2();
        let row = vm.install_dsmod(loop_module()).expect("module installs");
        let version_row = vm.registry().version(row).expect("the row is live");
        assert!(version_row.word1(0).is_some(), "the entry's page flips");
        let (_version, _func_id) = arm_root(&mut vm, "m", "main");
        let (active, pc) = vm.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
        let outcome = vm
            .execute_host_step::<false>(active, pc, usize::MAX)
            .expect("the drive completes");
        assert!(
            matches!(outcome, DriveOutcome::Died(ref a) if *a == FrameAnswer::one(Value::I64(200_000))),
            "the page answers the whole body"
        );
        assert!(
            vm.claims[FIBER_ROOT.index()].is_empty(),
            "the scalar entry page acquires no claim face"
        );
    }

    /// The entry page's suspension park: the dev host's armed request
    /// ends the ride at the first stop-door window, the fiber Preempted
    /// at the entry (the body's first word the resume point, the guard
    /// re-armed) with the request consumed — one request, one park —
    /// and the disarmed resume re-enters the page, running the body
    /// whole to its answer.
    #[test]
    fn a_suspension_request_parks_the_entry_and_the_resume_restarts_the_body_whole() {
        let mut vm = Vm::new(ModuleRegistry::new());
        vm.enable_tier2();
        let row = vm.install_dsmod(loop_module()).expect("module installs");
        let version_row = vm.registry().version(row).expect("the row is live");
        assert!(version_row.word1(0).is_some(), "the entry's page flips");
        let (version, func_id) = arm_root(&mut vm, "m", "main");
        vm.request_suspend(FIBER_ROOT);

        let (active, pc) = vm.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
        let outcome = vm
            .execute_host_step::<false>(active, pc, usize::MAX)
            .expect("the ride drives");
        assert!(
            matches!(outcome, DriveOutcome::Yielded(_)),
            "the ride ends at the suspension"
        );
        {
            let fiber = &vm.pool[FIBER_ROOT.index()];
            assert_eq!(fiber.state, FiberState::Preempted);
            let resume = fiber.resume.as_ref().expect("the park carries its point");
            assert_eq!(resume.pc, CodePc(0), "the whole body restarts");
            assert_eq!((resume.version, resume.func), (version, func_id));
            assert!(fiber.first_dispatch, "the guard re-arms for the restart");
        }
        assert!(
            vm.suspend_request.is_none(),
            "the request is consumed: one request, one park"
        );
        // the disarmed resume re-enters the page and runs the body whole
        let (active, pc) = vm.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
        let outcome = vm
            .execute_host_step::<false>(active, pc, usize::MAX)
            .expect("the restart drives");
        assert!(
            matches!(outcome, DriveOutcome::Died(ref a) if *a == FrameAnswer::one(Value::I64(200_000))),
            "the restart completes the body"
        );
        assert!(
            vm.suspend_request.is_none(),
            "the consumed request never re-bites the restart"
        );
    }

    /// The run door's suspension restart: an armed request over a
    /// page-resident root ends the page's first window, the run boundary
    /// re-drives from the entry frame (the hook re-consults the page,
    /// whose restart runs the body whole), and the run answers the full
    /// body — the same transparent re-drive the interpreted root's
    /// suspension park takes at this boundary.
    #[test]
    fn a_requested_root_run_restarts_the_page_whole_and_answers() {
        let mut vm = Vm::new(ModuleRegistry::new());
        vm.enable_tier2();
        let row = vm.install_dsmod(loop_module()).expect("module installs");
        let version_row = vm.registry().version(row).expect("the row is live");
        assert!(version_row.word1(0).is_some(), "the entry's page flips");
        vm.request_suspend(FIBER_ROOT);
        assert_eq!(
            vm.run("m", "main", &[]),
            Ok(FrameAnswer::one(Value::I64(200_000))),
            "the restart answers the whole body"
        );
        // the interpreted twin parks at its own first branch and answers
        // the same run
        let mut off = Vm::new(ModuleRegistry::new());
        off.install_dsmod(loop_module()).expect("module installs");
        off.request_suspend(FIBER_ROOT);
        assert_eq!(
            off.run("m", "main", &[]),
            Ok(FrameAnswer::one(Value::I64(200_000))),
            "the interpreted run answers the same body"
        );
    }

    /// The str-building looper the claim leg rides: the bounded
    /// `str_loop` shape — every iteration borrows the separator,
    /// converts the counter through the covered `str_int` row,
    /// concatenates, and folds the joined length — with the bound raised
    /// past several stop-door windows. The `Ref` slots live across the
    /// back edge, the claim rows the same words tier 1's frame carries.
    fn str_module() -> ds_mod::Module {
        let main = ds_mod::Function::new(
            "str_loop",
            FrameLayout::new(
                vec![
                    SlotType::I64,  // 0: i
                    SlotType::Bool, // 1: t
                    SlotType::I64,  // 2: zero
                    SlotType::I64,  // 3: one
                    SlotType::Ref,  // 4: lit
                    SlotType::Ref,  // 5: word
                    SlotType::Ref,  // 6: part
                    SlotType::I64,  // 7: acc
                    SlotType::I64,  // 8: bound
                    SlotType::Raw,  // 9: o0
                ],
                0,
                1,
            )
            .expect("layout"),
            vec![
                ds_mod::Constant::I64(1),              // k0
                ds_mod::Constant::I64(0),              // k1
                ds_mod::Constant::Str("#".to_owned()), // k2
                ds_mod::Constant::FuncRef {
                    key: ds_mod::FuncRefKey::Native("builtin".to_owned()),
                    func: BUILTIN_STR_INT,
                }, // k3
                ds_mod::Constant::FuncRef {
                    key: ds_mod::FuncRefKey::Native("builtin".to_owned()),
                    func: BUILTIN_STR_BYTE_LEN,
                }, // k4
                ds_mod::Constant::I64(20_000),         // k5: the bound
            ],
            [
                ds_abi::uop::Uop::Funcf { frame_slots: 10 }, // 0
                ds_abi::uop::Uop::Kimm {
                    dst: 2,
                    kidx: ConstIdx(1),
                }, // 1: zero
                ds_abi::uop::Uop::Kimm {
                    dst: 3,
                    kidx: ConstIdx(0),
                }, // 2: one
                ds_abi::uop::Uop::Kimm {
                    dst: 8,
                    kidx: ConstIdx(5),
                }, // 3: the bound
                ds_abi::uop::Uop::LeI64 {
                    dst: 1,
                    lhs: 8,
                    rhs: 0,
                }, /* 4: head: t = bound <= i (the
                                                              * exit test) */
                ds_abi::uop::Uop::Jmpif {
                    cond: 1,
                    target: 16,
                }, // 5: exit, the fold
                ds_abi::uop::Uop::KstrBorrow {
                    dst: 4,
                    kidx: ConstIdx(2),
                }, // 6
                ds_abi::uop::Uop::Mov { dst: 9, src: 0 }, // 7: stage the counter
                ds_abi::uop::Uop::Call {
                    callee: ConstIdx(3),
                    nargs: 1,
                }, // 8: str_int(i)
                ds_abi::uop::Uop::Mov { dst: 5, src: 9 }, // 9: the word
                ds_abi::uop::Uop::StrCat {
                    dst: 6,
                    lhs: 4,
                    rhs: 5,
                }, // 10: the join
                ds_abi::uop::Uop::Mov { dst: 9, src: 6 }, // 11: stage the join
                ds_abi::uop::Uop::Call {
                    callee: ConstIdx(4),
                    nargs: 1,
                }, // 12: byte_len
                ds_abi::uop::Uop::WrapAddI64 {
                    dst: 7,
                    lhs: 7,
                    rhs: 9,
                }, // 13: acc += len
                ds_abi::uop::Uop::WrapAddI64 {
                    dst: 0,
                    lhs: 0,
                    rhs: 3,
                }, // 14: i += 1
                ds_abi::uop::Uop::Jmp { target: 4 },      // 15: the back edge
                ds_abi::uop::Uop::Ret { src: 7 },         // 16
            ],
        )
        .expect("the pin module builds");
        ds_mod::Module::new("m", ds_mod::TargetClass::Bytecode, ds_mod::Hash128::ZERO)
            .with_function(main)
    }

    /// The fair OSR exit's park position, the deterministic observation
    /// the pins owe P6: the contained-drive face armed by hand (the
    /// drive's fairness flag, a far timer the standing wait), the entry
    /// seam's page ends its ride at the door's own back edge — pc 11,
    /// the `Jmp` word the interpreted back edge parks at, never the
    /// entry — with the guard NOT re-armed (the resume is mid-body;
    /// re-consulting the page would restart it) and the spill run's live
    /// set in the standing frame's slots. The disarmed resume continues
    /// interpreted from that pc and completes tier 1's answer: the
    /// spilled counter is the word the continuation reads, so the
    /// answer's value proves the spill faithful. The interpreted twin
    /// parks at the same pc under the same armed ceiling.
    #[test]
    fn the_fair_osr_exit_parks_at_the_back_edge_and_the_resume_continues_interpreted() {
        // the interpreted twin's park position: the ceiling's own arm
        let mut t1 = Vm::new(ModuleRegistry::new());
        t1.install_dsmod(loop_module()).expect("module installs");
        let (_v1, _f1) = arm_root(&mut t1, "m", "main");
        t1.fair_drive = true;
        t1.sched.timers.push(std::cmp::Reverse((
            Instant::now() + Duration::from_secs(600),
            0,
        )));
        let (active, pc) = t1.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
        let outcome = t1
            .execute_host_step::<false>(active, pc, usize::MAX)
            .expect("the ride drives");
        assert!(
            matches!(outcome, DriveOutcome::Yielded(_)),
            "the interpreted ceiling parks the loop"
        );
        let t1_pc = t1.pool[FIBER_ROOT.index()]
            .resume
            .as_ref()
            .expect("the park carries its point")
            .pc;
        assert_eq!(
            t1_pc,
            CodePc(11),
            "the interpreted back edge parks at the Jmp word"
        );

        let mut vm = Vm::new(ModuleRegistry::new());
        vm.enable_tier2();
        let row = vm.install_dsmod(loop_module()).expect("module installs");
        let version_row = vm.registry().version(row).expect("the row is live");
        let facts = version_row.word1(0).expect("the entry's page flips");
        assert!(facts.osr_eligible, "the loop body carries no self site");
        let (version, func_id) = arm_root(&mut vm, "m", "main");
        vm.fair_drive = true;
        vm.sched.timers.push(std::cmp::Reverse((
            Instant::now() + Duration::from_secs(600),
            0,
        )));

        let (active, pc) = vm.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
        let outcome = vm
            .execute_host_step::<false>(active, pc, usize::MAX)
            .expect("the ride drives");
        assert!(
            matches!(outcome, DriveOutcome::Yielded(_)),
            "the ride ends at the fair window"
        );
        {
            let fiber = &vm.pool[FIBER_ROOT.index()];
            assert_eq!(fiber.state, FiberState::Preempted);
            let resume = fiber.resume.as_ref().expect("the park carries its point");
            assert_eq!(resume.pc, t1_pc, "the OSR exit parks where tier 1 parks");
            assert_eq!(resume.pc, resume.park);
            assert_ne!(resume.pc, CodePc(0), "the resume is mid-body");
            assert_eq!((resume.version, resume.func), (version, func_id));
            assert!(
                !fiber.first_dispatch,
                "the guard stays disarmed: the resume re-consulting the page would restart the \
                 body"
            );
        }
        // the disarmed ceiling (the host drive's contract): the resumed
        // drive continues interpreted from the back edge to tier 1's
        // answer
        vm.fair_drive = false;
        vm.sched.timers.clear();
        let (active, pc) = vm.switch_in(FIBER_ROOT, Value::Tag(PLATFORM_NONE));
        assert_eq!(pc, t1_pc, "the resume dispatches at the back edge");
        let outcome = vm
            .execute_host_step::<false>(active, pc, usize::MAX)
            .expect("the continuation drives");
        assert!(
            matches!(outcome, DriveOutcome::Died(ref a) if *a == FrameAnswer::one(Value::I64(200_000))),
            "the spilled counter drives the continuation to tier 1's answer"
        );
    }

    /// P4, the claim leg: the str-building looper with `Ref` slots live
    /// across the back edge OSR-exits mid-loop (the same armed ceiling),
    /// completes tier 1's answer through the resumed interpreted
    /// continuation, and the death drain leaves the ledger exactly the
    /// spawn's — the exit crossed no claim boundary, the page's count
    /// discipline being tier 1's own.
    #[test]
    fn a_str_loop_osr_exit_completes_and_drains_the_claim_ledger() {
        let mut vm = Vm::new(ModuleRegistry::new());
        vm.enable_tier2();
        let row = vm.install_dsmod(str_module()).expect("module installs");
        let version_row = vm.registry().version(row).expect("the row is live");
        let facts = version_row.word1(0).expect("the entry's page flips");
        assert!(facts.osr_eligible, "the str body carries no self site");
        vm.fair_drive = true;
        vm.sched.timers.push(std::cmp::Reverse((
            Instant::now() + Duration::from_secs(600),
            0,
        )));
        let n = vm.open_root_nursery();
        let child = vm.spawn_fiber_in(n, "m", "str_loop", &[]).expect("spawn");
        let outcome = vm.join_nursery(n).expect("the join joins");
        let expected = FrameAnswer::one(Value::I64(108_890));
        assert_eq!(
            outcome,
            JoinOutcome::Joined(vec![expected]),
            "the OSR-exited str loop answers tier 1's fold"
        );
        // the interpreted twin under the same armed ceiling: the ledger
        // each tier leaves at the child's death reads identical — the
        // exit crossed no claim boundary, the page's count discipline
        // being tier 1's own (the rows the intern-borrow pins hold are
        // the fiber's own at-death face, either tier's drain reading the
        // same words)
        let mut t1 = Vm::new(ModuleRegistry::new());
        t1.install_dsmod(str_module()).expect("module installs");
        t1.fair_drive = true;
        t1.sched.timers.push(std::cmp::Reverse((
            Instant::now() + Duration::from_secs(600),
            0,
        )));
        let n1 = t1.open_root_nursery();
        let child1 = t1.spawn_fiber_in(n1, "m", "str_loop", &[]).expect("spawn");
        let o1 = t1.join_nursery(n1).expect("the join joins");
        assert_eq!(o1, outcome, "the interpreted twin folds the same");
        assert_eq!(
            vm.claims[child.index()].remaining(),
            t1.claims[child1.index()].remaining(),
            "the tiers leave the same ledger at the child's death"
        );
        assert!(
            !vm.claims[child.index()].remaining().is_empty(),
            "the str loop's borrow pins stand at the death face the pin reads"
        );
    }
}
