//! The word-1 writer: the first x86-64 compiled-code producer behind the
//! tier switch.
//!
//! The writer consumes one function of the tier-2 SSA lowering the load
//! path built and answers an executable code page plus the facts a call
//! site needs to enter it. The machine code is copy-and-patch: every
//! covered instruction form has one stencil, a small C function compiled
//! and shape-verified at build time; the writer pastes the stencil bytes
//! into a private page and patches each hole with the operand's scratch
//! slot, the constant's word, or an absolute block address. No machine
//! code is written by hand: a compiler that disagrees with the stencil
//! contract once fails the build-time verification, the build ships the
//! empty table, the writer refuses every function, and execution stays
//! interpreted.
//!
//! # The heap words
//!
//! A page is built once per module version and entered by every fiber that
//! runs it, so the page bakes no fiber id, object id, or heap address:
//! every heap word routes through the context pointer at the record's
//! seventh word. The entering call seam stamps it with the running
//! fiber's intern face and the entered function's pool, the entry stencil
//! leaves it standing like the caller record words, and the call stencil
//! forwards it into the callee region beside the staged arguments, so a
//! chain of pages rides one entry's context. The heap stencils (the
//! string load, the two string comparisons, the placed RC pair, and the
//! concatenation) call the one shim their op names through the context's
//! per-op table, each joining the call stencil's calling class: one
//! indirect call, the persistent registers restored around it, the paste
//! stack-neutral. Both intern shapes ride the one load row, the SHIM
//! hole naming the op: the borrow intern's pinned canonical word for a
//! borrowed load, the claiming intern's counted word for a claiming one
//! — the claim enters the running fiber's ledger row exactly as the
//! interpreter's claiming arm does, and releases through the page's own
//! placed decs or the receiver's drops past the boundary, so no boundary
//! operation touches a count. The RC pair moves counts the same routed
//! way inside the body; the concatenation interns the joined bytes and
//! spends the fresh row's claim on the running fiber's ledger, so the
//! produced row's count is the producer's own — held past the body's
//! return and released at the owner's death door, the ledger drain.
//!
//! # The covered subset
//!
//! A function compiles when its body uses only the forms with stencils:
//! i64/f64/bool constants and the frame-entry zero, wrapping i64
//! arithmetic and the bitwise trio, f64 arithmetic, the typed comparisons,
//! the i64-to-f64 conversion, the checked i64 arithmetic with its trap
//! edges (add/sub/mul overflow, divide and remainder over zero and
//! `MIN / -1`, the shifts past the bit width) and the f64-to-i64
//! conversion's range trap, branches, the one-word return and the uniform span return (every return
//! path one span of one width, the words answering the boundary raw), the tag discriminant word's
//! construction and its two tests, the placed RC pair over a `Ref`-kind operand register (the count
//! move rides the context's RC shims), the string concatenation over `Ref`-kind operands
//! (the fresh row's claim rides the context's concat shim), intra-module
//! calls whose callee compiled, and the builtin rows the context's
//! covered list names: a plain call reaches the callee's page
//! through the pasted call stencil, its staged arguments riding the
//! caller's own scratch array, and a tail call transfers into the callee's
//! body with the caller's array, keeping this page's frame (see the tail
//! transfer below), and a covered native call rides a call-out stencil
//! through the context's per-row shim slot — the shim runs the same body
//! fn the interpreted CALL arm runs, the answer words landing in the
//! destination overlay slots (one word, or a discriminant-free span).
//! The covered span rows — the list store's hooked pushes — stage one
//! element's whole inline span beside the receiver through the span
//! calling stencil: the staged words park into consecutive scratch
//! words with a trailing kinds word the writer packs from the staged
//! vregs' kinds, the stencil passes the window's base address and the
//! span's word count, and the shim mints the element's hook fact
//! against the context's version and module faces, exactly the calling
//! frame's own context the interpreted store arm mints from. The covered
//! generic rows — the pure CALLG bodies — stage their real arguments and
//! evidence words into the same kind of parked window (the kinds word
//! trailing, one nibble per staged word) and re-enter the one body
//! through the context's per-row generic slot: the shim runs the body the
//! interpreted CALLG arm runs whole, the dispatch's own staging and kind
//! checks included, the answer words marshaling back over the site's
//! overlay under its width bound. A call whose callee refused, a plain
//! call cycle of distinct functions, a tail cycle of distinct functions,
//! a native tail
//! transfer, a CALLTG-shaped generic site (its boundary-return answer
//! lands on the original caller's overlay), an uncovered generic row (the
//! callable combinators reenter the dispatcher, the fork pair parks the
//! site), callable words, and the error mark refuse: the
//! function stays interpreted, its entry descriptor never flips, and the
//! refusal is invisible except as speed. Frame slots hold i64, f64, bool,
//! tag, or `Ref` words — any other slot kind refuses the whole function,
//! since the scratch words would carry values a leaf with such slots could
//! observe; the outgoing-argument area past the body span is the one
//! carve-out, the call ABI's own raw staging no slot-anchored read names.
//!
//! # The trap report path
//!
//! A covered body can trap where tier 1 traps it, and the report must
//! answer the same positions. Every page's scratch array holds a seven-word
//! record at its base: the trapping position's kind, stream pc, and owning
//! function's index, the calling page's function index and call-site
//! stream pc, the offset of the callee base a trapped take propagated
//! from, and the per-entry heap context (see the heap words above). The
//! entry clears the kind and the link; a checked stencil's trap
//! arm writes the trapping position and jumps to the page's own trap exit;
//! a caller page's pasted take copies a trapped callee's position verbatim,
//! records the callee base's offset, and exits in turn, so the innermost
//! position stands through any chain of pages. The interpreter's call seam
//! reads the trap words and walks the links: one report row per compiled hop,
//! in the order and at the positions tier 1's pushed frames would render,
//! with the rows' call sites the callee bases' caller records.
//!
//! # The entry contract
//!
//! The compiled code is a leaf entered by the interpreter's call seam
//! under the SysV argument registers: `rdi` the scratch word array,
//! `rsi` the answer word's address, and `r8` the frame's elision counter
//! (the fifth argument; the registers between stay the pasted code's own
//! scratch, since the transfers need them). The array's first words hold
//! the trap record, the seam having stamped the context word before the
//! call; the function's parameters occupy the scratch words past
//! it (every block's parameters are slot-anchored), so the seam stages the
//! arguments there before the call and reads the answer word back after it.
//! A caller page stages its own function index and call-site stream pc into
//! the callee region's record, the pc word's high half carrying the
//! caller's elision count, and the take records the callee base's offset,
//! so a trap under a chain of pages keeps every page's row and the tail
//! hops the frame it reused.
//!
//! Non-parameter vregs take fresh scratch words past the frame's body
//! span, and an edge's move sequence transfers the predecessor's exit
//! versions into the target block's anchored positions before its body
//! runs.
//!
//! The compiled leaf answers its caller without growing the interpreter's
//! value stack: a call into compiled code pushes no frame, so a chain of
//! them rides the host's native stack and the per-entry stack-limit
//! compare never fires inside one. A caller over a compiled callee holds
//! one call window past its own slots — the answer word, its neighbor
//! spill, and the callee's scratch region — and the pasted call enters
//! the callee's page exactly like the seam enters one, then undoes the
//! entry through the register pair the callee leaves standing. A call
//! cycle of plain calls between distinct functions refuses the whole
//! cycle: it would need each other's page before either exists. The one
//! cycle that compiles beside the self transfer is the plain self loop:
//! its recursion rides the guarded hop, each level's scratch a fresh
//! frame below the host stack pointer, the depth gate tripping to the
//! interpreted drive past [`ds_abi::word1::REC_DEPTH_BOUND`] hops. The
//! trip's hosted drives nest, and the seam's reentry bound — not tier
//! 1's value-stack limit, which the compiled prefix never spends — is
//! what bounds the chain: a run deep enough to trip the bound answers
//! the reentry trap where the interpreted drive answers the value-stack
//! overflow, the divergence the compiled-chain ruling accepts. The hops
//! a trip nests spend the calling thread's host stack (about the bound's
//! width of hop frames per nesting), so the honest bound asks a host
//! stack the nesting fits; a thread too narrow for it meets the guard
//! page first, the environment's own face. The cycle walk admits the
//! len-1 plain self loop and refuses every wider one; the trip runs the
//! callee interpreted through the context's `REC_TRIP` shim, the
//! hosted-trap face rendering the mixed chain a trap there leaves.
//!
//! # The tail transfer
//!
//! A `CALLT` in a compiled body keeps tier 1's contract: the callee takes
//! this frame's place. The page stages the arguments into its own
//! parameter slots (for a callee of another function that is the same
//! array position: every page addresses its slots as the array base plus
//! the slot index, and the trap record sits at that base), counts the hop
//! into the frame's elision counter, and jumps into the callee's body past
//! its entry stencil, leaving the entry pair standing: `r11` the shared
//! scratch base, `r10` this page's own answer address, and the counter
//! untouched. The callee's returns write that answer address and return to
//! this page's caller, so a tail chain keeps one native frame whatever its
//! hop count. The trap record words stay at the one shared base: a hop
//! moves no array, so the report's rows are one per plain hop — the frame
//! each one ended, its call site, and the tail hops the frame reused.
//!
//! Only the self transfer compiles a cycle: a hop between two pages would
//! need the other's page before either exists. A tail chain of distinct
//! functions still answers interpreted, where tier 1's reuse bounds it.

#[cfg(ds_jit_stencil_target)]
use std::collections::{BTreeSet, HashMap};

#[cfg(ds_jit_stencil_target)]
use crate::ssa::{Bin, Block, BlockId, Callee, Cvt, Ins, Term, Vreg};
use crate::{lower::LoweredModule, ssa::SsaFunction};

/// The scratch word budget one compiled leaf may demand: the trap record's
/// words at the array's base plus the page's own span
/// (`trap::PAGE_OWN_WORDS`, sized over the real kernel mains' measured
/// demand and spelled once in the build script for the C stencil unit and
/// this module together). The call seam stages one buffer of this size on
/// its own frame; a scratch map past it refuses. The record's width follows
/// the report shape, so it is charged on top and a wider record never
/// narrows the page's own span.
pub const SCRATCH_SLOTS: usize = TRAP_WORDS + trap::PAGE_OWN_WORDS;

#[cfg(ds_jit_stencil_target)]
mod page;

#[cfg(ds_jit_stencil_target)]
mod stencil {
    //! The build-generated stencil table: compiler-produced bytes plus the
    //! hole offsets the paste patches.

    /// One verified stencil.
    pub(super) struct Stencil {
        /// The pasted byte count, after any trailing cut.
        pub(super) len: usize,
        /// The compiled bytes.
        pub(super) bytes: &'static [u8],
        /// The holes, each naming the operand role the paste looks up.
        pub(super) holes: &'static [Hole],
    }

    pub(super) struct Hole {
        /// The hole's byte offset inside the stencil's pasted bytes.
        pub(super) at: u32,
        /// The operand role this hole patches.
        pub(super) role: Role,
        /// How the patch computes the value.
        pub(super) kind: HoleKind,
    }

    pub(super) enum HoleKind {
        /// A scratch slot index; `scaled` records the immediate holding
        /// the address `8 * index`.
        Slot { scaled: bool },
        /// A raw immediate word.
        Imm,
        /// An absolute paste address: the taken arm.
        Tgt,
        /// An absolute paste address: the not-taken arm.
        Alt,
    }

    include!(concat!(env!("OUT_DIR"), "/word1_stencils.rs"));
}

/// The trap record's shape and kind codes, generated beside the stencil
/// table so the C stencils, the writer, and the VM call seam share one
/// spelling. The record sits at the base of every compiled page's scratch
/// array: the trapping position's kind, stream pc, and function index, the
/// calling page's function index and call-site pc, the offset of the
/// callee base a trapped take propagated from, and the per-entry heap
/// context the seam stamps and the calls forward.
#[allow(dead_code)] // the C stencils read some record words the Rust side never names
mod trap {
    include!(concat!(env!("OUT_DIR"), "/word1_trap.rs"));
}

/// The build script's target gate, generated beside the stencil table. The
/// emitted cfg that compiles the writer's modules and this constant derive
/// from one expression in the build script.
mod gate {
    include!(concat!(env!("OUT_DIR"), "/word1_gate.rs"));
}

// the emitted cfg and the generated constant name one target class: a cfg
// the build script did not derive from its own gate fails here instead of
// compiling a writer whose table was never attempted
#[cfg(ds_jit_stencil_target)]
const _: () = assert!(gate::STENCIL_TARGET);
#[cfg(not(ds_jit_stencil_target))]
const _: () = assert!(!gate::STENCIL_TARGET);

#[cfg(test)]
mod gate_pin {
    use super::gate;

    /// The one target class the stencil build verifies. A new target lands
    /// with the stencil source it verifies and this row together.
    #[test]
    fn the_gate_names_exactly_the_verified_target() {
        assert_eq!(
            gate::STENCIL_TARGET,
            cfg!(target_arch = "x86_64") && cfg!(target_os = "linux")
        );
    }
}

#[cfg(ds_jit_stencil_target)]
use page::Page;
#[cfg(ds_jit_stencil_target)]
use stencil::{HoleKind, Role};
pub use trap::{
    TRAP_CALLER_FN_SLOT, TRAP_CALLER_PC_SLOT, TRAP_CTX_SLOT, TRAP_EDGES_SLOT, TRAP_FN_SLOT,
    TRAP_KIND_SLOT, TRAP_LINK_SLOT, TRAP_PC_SLOT, TRAP_WORDS, TrapKind,
};

/// Why a function refuses compilation. A refusal stores nothing and flips
/// no descriptor: the function stays interpreted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// This target verified no stencil build; no compiled code exists.
    NoStencils,
    /// The return paths disagree about the answer's shape — a word
    /// beside a span, span widths apart — the span exceeds the answer
    /// convention, or the body halts.
    AnswerShape,
    /// The return paths disagree about the answer's word kind.
    AnswerKindConflict,
    /// The answer register's kind is one the seam cannot decode: the
    /// `Raw` wildcard (a runtime-kind answer, e.g. a `TotalByInstance`
    /// row's) or a callable word. The boundary answers raw bits and one
    /// static kind spells them, so the function stays interpreted, where
    /// words carry their own kind.
    AnswerKindUnspelled,
    /// An instruction form outside the covered subset.
    Instruction,
    /// A call site names a callee with no compiled entry: the callee
    /// refused, sits in a cycle of distinct functions, or no module
    /// links the call. (A plain self call rides the guarded hop under
    /// `compile_module`; the single-function entry links no callees, so
    /// it refuses here.)
    Callee,
    /// A frame slot kind outside the covered subset. `Ref` slots compile
    /// for the borrow shape; a `Ref`-kind parameter slot stays out — the
    /// seam stages no `Ref` word past the record — and so do the rest. A
    /// placed RC word over a non-`Ref` operand slot refuses here too:
    /// tier 1's strict read traps the kind mismatch at runtime, and a
    /// compiled page carries no slot kinds to check the word against.
    SlotKind,
    /// The function needs more scratch words than the budget.
    ScratchOverflow,
    /// The page allocation or its read-execute seal refused.
    NoPage,
    /// A jump targets the entry block: its landing would have to sit
    /// before the page's first pasted byte, where only the entry lives.
    JumpToEntry,
}

/// The call-site facts of one compiled function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The scratch word count the entry reads (the seam's buffer width).
    pub scratch: usize,
    /// The answer word's kind: the one static spelling of the word
    /// boundary's raw answer word, derived once from the answer register
    /// and gated to the kinds the seam decodes. A span boundary answers
    /// raw words the seam copies whole, so the decode is unused there;
    /// the spelling stays the head word's kind for one row of facts.
    pub answer: ds_abi::SlotType,
    /// The answer's word count: `1` the word boundary (the seam decodes
    /// the one word by [`Facts::answer`]), past it the span boundary (the
    /// page writes the words through the answer address and the boundary
    /// moves them raw — the plain call seam into the caller's overlay, a
    /// page-to-page call through the window). The entry, tail, hosted,
    /// and debugger seams refuse past 1 and fall to the interpreted run.
    pub words: u8,
    /// The boundary mark word's scratch index when the page carries the
    /// frame boundary bracket (a frame-level designated concat), `None`
    /// otherwise. A hop that skips the callee's entry pastes ARENA_MARK
    /// into this word before the transfer — the mark the skipped entry
    /// would have pasted — so the callee's exit restores read its own
    /// entry cursor, never a stale word.
    pub boundary: Option<u16>,
    /// The span answer's per-position word kinds, packed one nibble per
    /// word in [`ds_abi::word1::span`]'s spelling: the ret words' own
    /// kinds, joined per position across the return paths and gated to
    /// the kinds the seam decodes. The span boundary's decode spells
    /// this row — the callee layout's overlay windows carry its own call
    /// sites' staging shapes, no fact about the answer. Positions past
    /// the width sit at zero; the word boundary decodes by [`Facts::answer`]
    /// alone.
    pub span_kinds: u64,
    /// Whether the body carries neither a guarded plain self-call (whose
    /// hop re-enters this page past its entry onto a fresh scratch frame
    /// forwarding this context) nor a self tail transfer (whose hop door
    /// fires mid-block, where the slot anchors hold the block-entry
    /// versions, not the live env). The entry seams' OSR arming reads it:
    /// an ineligible body's page keeps the plain stop-door shim, so the
    /// fair exit exists only where the standing entry frame is the door's
    /// own invocation's frame.
    pub osr_eligible: bool,
}

impl Facts {
    /// One span answer word's kind at `at`: the facts row's own nibble,
    /// `None` past the width. The writer gated every packed position to
    /// the decodable set, so a position inside the width always names a
    /// kind; the zero nibble outside one is the unset word, never a
    /// spelling the decode reads (the width bounds the read).
    #[must_use]
    pub fn span_kind(&self, at: usize) -> Option<ds_abi::SlotType> {
        if at >= usize::from(self.words) {
            return None;
        }
        ds_abi::word1::span::kind_of((self.span_kinds >> ds_abi::word1::span::nibble(at)) & 0xf)
    }
}

/// One compiled function: the executable page plus its entry pointer.
/// The owning module version keeps the body alive exactly as long as the
/// descriptors that name it; dropping it unmaps the page.
pub struct CompiledBody {
    #[cfg(ds_jit_stencil_target)]
    page: Page,
}

impl std::fmt::Debug for CompiledBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompiledBody")
            .field("code_ptr", &self.code_ptr())
            .finish()
    }
}

impl CompiledBody {
    /// The entry pointer, the value the descriptor's second word holds.
    /// `0` names no page: no stencil build exists off the verified
    /// target, so no body is ever built there.
    #[must_use]
    pub fn code_ptr(&self) -> usize {
        #[cfg(ds_jit_stencil_target)]
        {
            self.page.as_usize()
        }
        #[cfg(not(ds_jit_stencil_target))]
        {
            unreachable!("a body exists only where the gate compiled the page")
        }
    }
}

/// Whether this target holds a verified stencil build: the writer can
/// paste; without it every function refuses and execution stays
/// interpreted, which the degradation pins assert either way.
#[must_use]
pub fn available() -> bool {
    #[cfg(ds_jit_stencil_target)]
    {
        stencil::AVAILABLE
    }
    #[cfg(not(ds_jit_stencil_target))]
    {
        false
    }
}

/// Compiles one lowered function into an executable body, or names the
/// refusal. `func` is the function's table index, the identity a trap
/// report names; `module_id` is the owning module's install id, the
/// baked callable-word mint's module half. The single-function entry
/// links no callees: every call site naming another function refuses
/// with [`Refused::Callee`], and only `compile_module` reaches a
/// callee's page; a self tail call needs nothing but the page being laid
/// out, and a self plain call rides the depth guard only under
/// `compile_module`, whose cycle walk admits it. The caller flips the function's entry descriptor
/// from the answered pointer; a refusal answers no pointer, so the descriptor
/// stays null and the function stays interpreted.
///
/// # Errors
///
/// [`Refused`] names the fact that kept the function interpreted; the
/// refusal changes no observable state.
pub fn compile(
    f: &SsaFunction,
    func: u32,
    module_id: u32,
) -> Result<(CompiledBody, Facts), Refused> {
    #[cfg(ds_jit_stencil_target)]
    {
        // the single-function entry links no callees, and a self tail
        // call needs nothing but the page being laid out — so no OSR
        // eligibility can be proven here
        compile_x64(f, &[], func, module_id, false, false)
    }
    #[cfg(not(ds_jit_stencil_target))]
    {
        let _ = (f, func, module_id);
        Err(Refused::NoStencils)
    }
}

/// Compiles a whole lowered module's functions, one slot per table entry:
/// the compiled body and facts, or `None` where the function stays
/// interpreted. A caller over a compiled callee compiles to a page that
/// reaches the callee's page directly; a function refuses when its own
/// body refuses, when a call site names a callee that refused, or when
/// its calls close a cycle — a cycle between distinct functions would
/// ride the host stack without the interpreter's stack limit, and a tail
/// cycle of distinct functions would need each other's page before
/// either exists, so such a cycle stays interpreted, where the limit
/// still traps. The cycles that compile are the self cycles: a self tail
/// call shares the one frame and names no other page; a plain self call
/// rides the depth gate and hop, the guard tripping past the bound to
/// the interpreted drive. Mutual recursion stays refused in this
/// slice.
///
/// The order is deterministic: callees compile before their callers and
/// the traversal walks the function table in order, so the same module
/// compiles the same set whatever the load order.
#[must_use]
pub fn compile_module(m: &LoweredModule, module_id: u32) -> Vec<Option<(CompiledBody, Facts)>> {
    #[cfg(ds_jit_stencil_target)]
    {
        compile_module_x64(m, module_id)
    }
    #[cfg(not(ds_jit_stencil_target))]
    {
        let _ = module_id;
        m.functions.iter().map(|_| None).collect()
    }
}

/// The link one call site needs from its callee: the page entry and the
/// scratch window the caller stages for it.
#[cfg(ds_jit_stencil_target)]
#[derive(Clone, Copy)]
struct Link {
    code: usize,
    scratch: usize,
    /// The link's answer word count: the span sites read it, the window
    /// sizing to a span past the answer word.
    words: u8,
    /// The callee's boundary mark word when its page carries the frame
    /// boundary bracket: a tail hop pastes ARENA_MARK into it before the
    /// transfer, the mark the skipped entry would have pasted.
    boundary: Option<u16>,
}

#[cfg(ds_jit_stencil_target)]
fn compile_module_x64(m: &LoweredModule, module_id: u32) -> Vec<Option<(CompiledBody, Facts)>> {
    use stencil::AVAILABLE;

    let n = m.functions.len();
    let mut out: Vec<Option<(CompiledBody, Facts)>> = m.functions.iter().map(|_| None).collect();
    if n == 0 || !AVAILABLE {
        return out;
    }
    // the static call edges: only the module's own functions link, so a
    // native or out-of-range callee is no edge — the writer refuses the
    // caller when it meets the call. The tail flag rides the edge: the
    // order needs it for the transfer's target address, the cycle rule
    // for whether one frame carries the whole loop.
    let callees: Vec<Vec<(u32, bool)>> = m
        .functions
        .iter()
        .map(|f| {
            // a refused function holds no body, so it names no edge; a
            // caller over it still walks the table and refuses at the
            // missing link
            f.as_ref()
                .map(|f| {
                    f.blocks
                        .iter()
                        .flat_map(|b| b.insts.iter())
                        .filter_map(|ins| match ins {
                            Ins::Call {
                                callee: Callee::Uop(at),
                                tail,
                                ..
                            } => Some((*at, *tail)),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    // depth-first over the edges: a back edge closes a cycle and every
    // function on the closed path refuses, unless the whole cycle is one
    // self transfer — its hop shares the one frame and names no other
    // page. The black pop order is the compile order, a callee before
    // every caller that names it.
    // the guarded set: the functions a len-1 plain self cycle admitted,
    // whose plain self sites ride the depth gate and hop
    let mut guarded = vec![false; n];
    let mut color = vec![0u8; n];
    let mut path: Vec<usize> = Vec::new();
    let mut path_at: Vec<usize> = vec![usize::MAX; n];
    // whether the edge that entered each path entry was a tail call
    let mut path_tail: Vec<bool> = Vec::new();
    let mut order: Vec<usize> = Vec::new();
    for root in 0..n {
        if color[root] != 0 {
            continue;
        }
        color[root] = 1;
        path_at[root] = path.len();
        path.push(root);
        path_tail.push(false);
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(frame) = stack.last_mut() {
            let (f, next) = *frame;
            if next < callees[f].len() {
                frame.1 += 1;
                let (c, tail) = callees[f][next];
                let c = c as usize;
                if c >= n {
                    continue;
                }
                match color[c] {
                    // the edge closes a cycle: every gray function from
                    // the target's path position rides it. The one
                    // exception is the self loop: a cycle of one member
                    // compiles, its tail shape reusing the frame as ever,
                    // its plain shape riding the depth gate and hop — the
                    // guard bounds the frames the recursion grows
                    1 => {
                        let at = path_at[c];
                        let members = &path[at..];
                        // the edge into the cycle's first member comes
                        // from outside it
                        let one_frame = tail
                            && path_tail[at + 1..].iter().all(|edge| *edge)
                            && members.len() == 1;
                        if members.len() == 1 {
                            if !tail {
                                guarded[c] = true;
                            }
                        } else if !one_frame {
                            for &member in members {
                                color[member] = 3;
                            }
                        }
                    },
                    0 => {
                        color[c] = 1;
                        path_at[c] = path.len();
                        path.push(c);
                        path_tail.push(tail);
                        stack.push((c, 0));
                    },
                    _ => {},
                }
            } else {
                stack.pop();
                path.pop();
                path_tail.pop();
                if color[f] == 1 {
                    color[f] = 2;
                    order.push(f);
                }
            }
        }
    }
    let mut links: Vec<Option<Link>> = vec![None; n];
    for f in order {
        let index = u32::try_from(f).expect("the function table fits u32");
        // a slot the lowering refused holds no body and no page: the
        // refusal rides the load's own map, this walk compiles what
        // lowered
        let Some(func) = m.functions[f].as_ref() else {
            continue;
        };
        // the OSR eligibility: no guarded self-call (whose hop would
        // re-enter this page onto a child frame this context cannot
        // distinguish) and no self tail transfer (whose hop door fires
        // mid-block, where the anchors hold the block-entry env)
        let self_tail = callees[f].iter().any(|(at, tail)| *at == index && *tail);
        let osr_eligible = !guarded[f] && !self_tail;
        if let Ok((body, facts)) =
            compile_x64(func, &links, index, module_id, guarded[f], osr_eligible)
        {
            links[f] = Some(Link {
                code: body.code_ptr(),
                scratch: facts.scratch,
                words: facts.words,
                boundary: facts.boundary,
            });
            out[f] = Some((body, facts));
        }
    }
    out
}

/// The call-site facts the page layout sizes from.
#[cfg(ds_jit_stencil_target)]
struct CallSites {
    /// The widest plain callee's scratch region, the window the plain
    /// calls share.
    region_width: usize,
    /// Whether any plain call site exists.
    plain: bool,
    /// The widest tail site's argument count: every tail site copies
    /// its arguments down into the parameter slots, so it stages them
    /// first through a window that wide, past every vreg word.
    tail_args: usize,
    /// Whether any concat site carries an arena operand: the parked
    /// window's own scratch words ride the budget only then.
    domain_sites: bool,
    /// The widest span site's parked window: the staged words plus the
    /// kinds word trailing them, past every vreg word.
    span_words: usize,
    /// The span sites' packed kinds words, in site order; the emitter
    /// consumes one per span call-out paste.
    span_kinds: Vec<u64>,
    /// The widest generic site's parked window: the staged words (the real
    /// arguments, then the evidence words) plus the kinds word trailing
    /// them, past every vreg word.
    generic_words: usize,
    /// The widest span answer a page-to-page site receives, the run the
    /// window reserves past the answer word: the callee's span writes
    /// through the answer address, so the spill and the callee region
    /// shift past it and the restore's spill read stays intact. Zero
    /// names no span site (the word answer's one-word window).
    span_answers: usize,
    /// The widest guarded self-call site's staged arguments, past every
    /// vreg word. Zero names no guarded site.
    rec_args: usize,
    /// The generic sites' packed kinds words, in site order; the emitter
    /// consumes one per generic call-out paste.
    generic_kinds: Vec<u64>,
    /// The widest closure site's parked window: the header word, the
    /// capture words, and the kinds word trailing them, past every vreg
    /// word.
    closure_words: usize,
    /// The closure sites' packed capture kinds words, in site order; the
    /// emitter consumes one per construction paste.
    closure_kinds: Vec<u64>,
    /// The widest dynamic callable-call site's parked window: the callee
    /// word, the staged argument words, and the kinds word trailing
    /// them, past every vreg word.
    calls_words: usize,
    /// The dynamic callable-call sites' packed kinds words, in site
    /// order; the emitter consumes one per call-site paste. The callee
    /// word's kind rides nibble 0, the staged arguments' past it.
    calls_kinds: Vec<u64>,
}

/// The register call-out's static face of the call boundary's staging
/// checks: the shim decodes its two pasted words by the row's own
/// parameter list, so a site staging fewer words than the row names
/// (tier 1's staged-count floor), or a known static kind the row does
/// not admit, is the corrupted module tier 1 traps at the same boundary
/// — the refusal keeps the tiers identical. A `Raw`-typed staged word
/// keeps the seat to the boundary's runtime check: its kind is the
/// join's own fact (the carried payload both arms leave), the same
/// static-face limit every named check over overlay words carries. The
/// covered lists' audits admit fixed rows of at most two parameters; a
/// wider covered row would tripwire at every served site while tier 1
/// answers.
#[cfg(ds_jit_stencil_target)]
fn check_register_staging(
    f: &SsaFunction,
    params: &[ds_abi::SlotType],
    args: &[Vreg],
) -> Result<(), Refused> {
    if params.len() > 2 || args.len() < params.len() {
        return Err(Refused::Instruction);
    }
    for (at, &want) in params.iter().enumerate() {
        let found = f.ty(args[at]);
        if found != want
            && found != ds_abi::SlotType::Raw
            && want != ds_abi::SlotType::Raw
            && !(found == ds_abi::SlotType::Ref && want == ds_abi::SlotType::Fn)
        {
            return Err(Refused::SlotKind);
        }
    }
    Ok(())
}

/// Walks the call sites: a plain call demands a compiled callee and its
/// scratch region, the window sizing to the widest one the sites share,
/// one call completing before the next; a tail call stages into this
/// page's own array, so it demands only an entry to jump into, and the
/// self transfer already stands in this page.
#[cfg(ds_jit_stencil_target)]
fn call_sites(
    f: &SsaFunction,
    links: &[Option<Link>],
    func: u32,
    guarded: bool,
) -> Result<CallSites, Refused> {
    let mut sites = CallSites {
        domain_sites: false,
        region_width: 0,
        plain: false,
        span_answers: 0,
        tail_args: 0,
        span_words: 0,
        span_kinds: Vec::new(),
        generic_words: 0,
        generic_kinds: Vec::new(),
        rec_args: 0,
        closure_words: 0,
        closure_kinds: Vec::new(),
        calls_words: 0,
        calls_kinds: Vec::new(),
    };
    // the callable words this body mints (`LoadFunc`), the staged
    // callable word's one honest spelling: a staged `Fn`-kind word the
    // body did not mint — a callable-defaulted parameter's word, whose
    // runtime shape may be a closure `Ref` the kinds word cannot spell —
    // keeps the site the interpreter's. A mint flows whole blocks only
    // through a block parameter, a fresh register the walk never marks,
    // so the gate is conservative by the emission order (a use always
    // follows its def in it).
    let mut minted = vec![false; f.vregs.len()];
    for block in &f.blocks {
        for ins in &block.insts {
            if let Ins::LoadFunc { dst, .. } = ins {
                minted[dst.0 as usize] = true;
            }
            let (callee, tail, args, evidence) = match ins {
                Ins::Call {
                    callee, tail, args, ..
                } => (*callee, *tail, &args[..], &[][..]),
                // the span answer's page-to-page site: the head word
                // rides the call restore's copy into the site's first
                // overlay register, words 1.. move from the window's
                // answer run, so the site needs the callee's link and a
                // window holding the span past the answer word. A width
                // drift between the overlay registers and the callee's
                // answer is the corrupted module (the lowering types the
                // registers from the callee's own record)
                Ins::CallSpan {
                    dsts,
                    callee: Callee::Uop(at),
                    ..
                } => {
                    let Some(link) = links.get(*at as usize).and_then(|l| l.as_ref()) else {
                        return Err(Refused::Callee);
                    };
                    if usize::from(link.words) != dsts.len() {
                        return Err(Refused::AnswerShape);
                    }
                    sites.plain = true;
                    sites.region_width = sites.region_width.max(link.scratch);
                    sites.span_answers = sites.span_answers.max(dsts.len());
                    continue;
                },
                // the span-answer site stages no tail transfer (its
                // callee answers whole) and stages no evidence words
                Ins::CallSpan { callee, args, .. } => (*callee, false, &args[..], &[][..]),
                Ins::CallGeneric {
                    callee,
                    tail,
                    args,
                    evidence,
                    ..
                } => (*callee, *tail, &args[..], &evidence[..]),
                // the dynamic callable-call site (a CALLS whose word no
                // mint names): the callee word and the staged arguments
                // park into the window with a trailing kinds word, the
                // trip shim resolving the word by its kind and driving
                // the callee through the hosted seam. The callee
                // register's own kind must be the callable pair — a Fn
                // word (a scalar mint: the entry seam stages only mint
                // words into a Fn slot) or a closure Ref — a Raw
                // wildcard keeps the site the interpreter's. The staged
                // words must spell kinds the generic convention
                // carries, and a callable answer word (the marshal
                // cannot spell a mint back into the page) refuses the
                // function. The static kind alone cannot spell a Fn
                // slot's runtime word: the entry checks admit a closure
                // Ref staged against a Fn parameter (the
                // callable-defaulted slot), and the window's nibble
                // would decode the Ref's raw bits as a module-and-index
                // mint — the wrong-callee class. Only a word this body
                // minted proves the Fn spelling, so a Fn-kind callee or
                // argument no mint names keeps the function the
                // interpreter's
                Ins::Calls {
                    callee, args, dsts, ..
                } => {
                    let callee_kind = f.ty(*callee);
                    if !matches!(callee_kind, ds_abi::SlotType::Fn | ds_abi::SlotType::Ref) {
                        return Err(Refused::SlotKind);
                    }
                    if callee_kind == ds_abi::SlotType::Fn && !minted[callee.0 as usize] {
                        return Err(Refused::SlotKind);
                    }
                    for &v in args {
                        if f.ty(v) == ds_abi::SlotType::Fn && !minted[v.0 as usize] {
                            return Err(Refused::SlotKind);
                        }
                    }
                    let staged_len = args.len() + 1;
                    if staged_len + 1 > ds_abi::word1::span::MAX_WORDS {
                        return Err(Refused::Instruction);
                    }
                    let mut kinds = 0u64;
                    for (at, v) in std::iter::once(*callee)
                        .chain(args.iter().copied())
                        .enumerate()
                    {
                        let Some(code) = ds_abi::word1::generic_call::kind_code(f.ty(v)) else {
                            return Err(Refused::SlotKind);
                        };
                        kinds |= code << ds_abi::word1::span::nibble(at);
                    }
                    for &dst in dsts {
                        if f.ty(dst) == ds_abi::SlotType::Fn {
                            return Err(Refused::SlotKind);
                        }
                    }
                    sites.calls_words = sites.calls_words.max(staged_len + 1);
                    sites.calls_kinds.push(kinds);
                    continue;
                },
                // the construction site parks its whole block: the
                // header word, the capture words, and the trailing kinds
                // word the shim decodes the Ref captures by. A capture
                // word whose static kind the convention does not spell
                // (the Raw wildcard — the runtime kind is the object's
                // own check) refuses; the site carries no dispatch
                Ins::ClosureNew { func, caps, .. } => {
                    // the header word rides the object verbatim, and a
                    // callable-defaulted word's runtime shape may be a
                    // closure `Ref` (tier 1 traps the read, a shape the
                    // raw bits cannot carry) — only a word the body
                    // minted proves the Fn spelling
                    if !minted[func.0 as usize] {
                        return Err(Refused::SlotKind);
                    }
                    let mut kinds = 0u64;
                    for (at, v) in caps.iter().enumerate() {
                        let Some(code) = ds_abi::word1::span::kind_code(f.ty(*v)) else {
                            return Err(Refused::SlotKind);
                        };
                        kinds |= code << ds_abi::word1::span::nibble(at);
                    }
                    // the header word rides the window's first word, the
                    // kinds word packs the captures alone
                    sites.closure_words = sites.closure_words.max(caps.len() + 2);
                    sites.closure_kinds.push(kinds);
                    continue;
                },
                _ => continue,
            };
            match callee {
                Callee::Uop(at) => {
                    if tail {
                        sites.tail_args = sites.tail_args.max(args.len());
                        // the self transfer already stands in this page
                        if at == func {
                            continue;
                        }
                    }
                    // the guarded self-call: the cycle walk admitted the
                    // len-1 plain self loop, so the site needs no link —
                    // the gate and hop take it, the window staging its
                    // arguments. A staged callable word keeps the
                    // body's mint alone (a callable-defaulted
                    // parameter's runtime shape is a closure the trip
                    // shim cannot resolve), and an argument list wider
                    // than the trip shim's fixed row stays interpreted
                    if !tail && guarded && at == func {
                        if args.len() > ds_abi::word1::rec_call::MAX_ARGS {
                            return Err(Refused::Instruction);
                        }
                        for &v in args {
                            if f.ty(v) == ds_abi::SlotType::Fn && !minted[v.0 as usize] {
                                return Err(Refused::Instruction);
                            }
                        }
                        sites.rec_args = sites.rec_args.max(args.len());
                        // the hop reads the child's answer through the
                        // answer word the pair reserves, so the answer
                        // never overlaps the child's own parameter slots
                        sites.plain = true;
                        continue;
                    }
                    let Some(link) = links.get(at as usize).and_then(|l| l.as_ref()) else {
                        return Err(Refused::Callee);
                    };
                    if !tail {
                        sites.plain = true;
                        sites.region_width = sites.region_width.max(link.scratch);
                    }
                },
                // a covered builtin row rides the context's per-row
                // call-out slot: the stencil calls the row's shim like
                // every heap op, staging nothing past the page's own
                // scratch. A tail transfer admits exactly the register
                // rows — the tail contract returns the callee's one
                // word, and a window row would park its staging past the
                // page's own array — and every uncovered row stays the
                // interpreter's. A window row stages its whole
                // argument list: its parked window carries the staged
                // words plus the kinds word trailing them, a staged kind
                // the span convention does not carry or a fixed row
                // whose operand kinds disagree with the row table keeps
                // the function interpreted
                Callee::Native(index) => {
                    let window = ds_abi::word1::native_call::window_row(index);
                    if ds_abi::word1::native_call::slot(index).is_none() || (tail && window) {
                        return Err(Refused::Instruction);
                    }
                    if window {
                        let row = ds_abi::native::NATIVES
                            .iter()
                            .find(|r| r.module == ds_abi::NativeModule::Builtin && r.index == index)
                            .ok_or(Refused::Instruction)?;
                        if args.is_empty() || args.len() > ds_abi::word1::span::MAX_WORDS {
                            return Err(Refused::Instruction);
                        }
                        // the fixed window rows stage exactly the row's
                        // own operand list: a count drift or a staged
                        // word whose static kind disagrees with the
                        // row's named kind (`Raw` admits every kind) is
                        // the corrupted module tier 1 traps at runtime,
                        // so the refusal keeps the tiers identical. The
                        // variadic stores stage one whole span: the
                        // kinds word carries whatever the site staged.
                        if !row.variadic && args.len() != row.params.len() {
                            return Err(Refused::Instruction);
                        }
                        let mut kinds = 0u64;
                        for (at, v) in args.iter().enumerate() {
                            let found = f.ty(*v);
                            if !row.variadic {
                                let want = row.params[at];
                                if found != want && want != ds_abi::SlotType::Raw {
                                    return Err(Refused::SlotKind);
                                }
                            }
                            let Some(code) = ds_abi::word1::span::kind_code(found) else {
                                return Err(Refused::SlotKind);
                            };
                            kinds |= code << ds_abi::word1::span::nibble(at);
                        }
                        sites.span_words = sites.span_words.max(args.len() + 1);
                        sites.span_kinds.push(kinds);
                    } else {
                        let row = ds_abi::native::NATIVES
                            .iter()
                            .find(|r| r.module == ds_abi::NativeModule::Builtin && r.index == index)
                            .ok_or(Refused::Instruction)?;
                        check_register_staging(f, row.params, args)?;
                    }
                },
                // a covered generic row re-enters its one body through the
                // context's per-row call-out slot: the page stages the real
                // arguments and the evidence words (the overlay order the
                // CALLG site stages) into the window with a trailing kinds
                // word, and the shim drives the pure body the interpreted
                // CALLG arm drives. A CALLTG site answers through a
                // boundary return, a callable row reenters the dispatcher
                // through the hosted seam a page cannot carry, a fork row
                // parks the site, a staged run wider than the kinds word
                // carries or stages a kind the word does not name — all
                // stay the interpreter's
                Callee::GenericNative(index) => {
                    if tail || ds_abi::word1::generic_call::slot(index).is_none() {
                        return Err(Refused::Instruction);
                    }
                    let Some(row) = ds_abi::native::GENERIC_NATIVES
                        .iter()
                        .find(|r| r.module == ds_abi::NativeModule::Builtin && r.index == index)
                    else {
                        return Err(Refused::Instruction);
                    };
                    // the staging contract's Interior mirror: the fold's
                    // staged span rides between the leading named words and
                    // the final named word, so the site stages strictly more
                    // than the named words — a site staging fewer is the
                    // corrupted module tier 1 traps at runtime
                    if matches!(row.staging, ds_abi::Staging::Interior)
                        && args.len() <= row.params.len()
                    {
                        return Err(Refused::Instruction);
                    }
                    let staged: Vec<Vreg> = args.iter().chain(evidence.iter()).copied().collect();
                    if staged.len() + 1 > ds_abi::word1::span::MAX_WORDS {
                        return Err(Refused::Instruction);
                    }
                    // the named words' static kinds, the writer's face of
                    // the dispatch's own kind check: the fixed form checks
                    // every named word, the leading form its trailing ones
                    // (the head span is the call site's own fact), the
                    // interior form its leading words from the front plus
                    // the final named word at the staged span's end — and a
                    // mismatched name is the corrupted module tier 1 traps
                    // at runtime, so the refusal keeps the tiers identical.
                    // The named words ride the real arguments; the span
                    // words between and the evidence past them are the
                    // dispatch's own facts
                    if row.staging == ds_abi::Staging::Interior {
                        let lead = row.params.len() - 1;
                        for (at, &want) in row.params[..lead].iter().enumerate() {
                            let found = f.ty(args[at]);
                            if found != want && want != ds_abi::SlotType::Raw {
                                return Err(Refused::SlotKind);
                            }
                        }
                        let want = row.params[lead];
                        let found = f.ty(args[args.len() - 1]);
                        if found != want && want != ds_abi::SlotType::Raw {
                            return Err(Refused::SlotKind);
                        }
                    } else {
                        let named = if row.staging == ds_abi::Staging::Fixed {
                            args.len().min(row.params.len())
                        } else {
                            row.params.len()
                        };
                        let base = args.len() - named;
                        for (at, &want) in row.params.iter().enumerate() {
                            let found = f.ty(args[base + at]);
                            if found != want && want != ds_abi::SlotType::Raw {
                                return Err(Refused::SlotKind);
                            }
                        }
                    }
                    let mut kinds = 0u64;
                    for (at, v) in staged.iter().enumerate() {
                        // a callable word stages by the mint alone: a
                        // parameter's word may be a closure `Ref` at
                        // runtime, a shape the kinds word cannot spell
                        if f.ty(*v) == ds_abi::SlotType::Fn && !minted[v.0 as usize] {
                            return Err(Refused::Instruction);
                        }
                        let Some(code) = ds_abi::word1::generic_call::kind_code(f.ty(*v)) else {
                            return Err(Refused::SlotKind);
                        };
                        kinds |= code << ds_abi::word1::span::nibble(at);
                    }
                    sites.generic_words = sites.generic_words.max(staged.len() + 1);
                    sites.generic_kinds.push(kinds);
                },
                // a covered platform row rides the context's per-row
                // routing slot, the register class alone: the row's
                // body is the installed platform's, and the covered
                // list's audit (the console pair) admits the two-word
                // staging and the one-word answer both tail and plain
                // sites need. Every uncovered platform op stays the
                // interpreter's, the span- and park-shaped world rows
                // with it
                Callee::Platform(index) => {
                    if ds_abi::word1::platform_call::slot(index).is_none() {
                        return Err(Refused::Instruction);
                    }
                    let row = ds_abi::native::NATIVES
                        .iter()
                        .find(|r| r.module == ds_abi::NativeModule::Platform && r.index == index)
                        .ok_or(Refused::Instruction)?;
                    check_register_staging(f, row.params, args)?;
                },
            }
        }
    }
    Ok(sites)
}

#[cfg(ds_jit_stencil_target)]
/// The stop door's edge rule: the door rides a real back edge only — a
/// taken transfer whose target word sits at or before the branch, which
/// for the laid-out stream is exactly a target block at or before this
/// one. Either arm's backward edge gates the conditional, the tick
/// counting the branch's own executions whether the taken arm went back
/// or exited forward. A straight-line page answers `None` everywhere.
fn stop_door_pc(term: &Term, block_id: u32) -> Option<u32> {
    match term {
        Term::Jmp { target, pc, .. } if target.0 <= block_id => Some(*pc),
        Term::Jmpif {
            target,
            otherwise,
            pc,
            ..
        } if target.0 <= block_id || otherwise.0 <= block_id => Some(*pc),
        _ => None,
    }
}

#[cfg(ds_jit_stencil_target)]
/// The arena words: the registers the arena concat defines, one flag per
/// vreg.
fn arena_vregs(f: &SsaFunction) -> Vec<bool> {
    let mut arena = vec![false; f.vregs.len()];
    for block in &f.blocks {
        for ins in &block.insts {
            if let Ins::ArenaConcat { dst, .. } = ins {
                arena[dst.0 as usize] = true;
            }
        }
    }
    arena
}

#[cfg(ds_jit_stencil_target)]
/// The arena vreg closure gate: the placement proves a designated word
/// dies inside its own loop iteration or frame and never transits a
/// count. The whole-frame edge transfer may carry the word: the restore
/// reclaims the range before the terminator on both tiers, so the
/// landing move stub moves the same dead raw slot word tier 1's frame
/// already holds across the back edge. What stays refused is every
/// admitted read of a stale word past its defining block — the walk
/// decodes a carried slot as a store word (the domain bits name only
/// the concat-defined registers) where tier 1 traps on the truncated
/// range — so the gate computes the stale-word reach over the edges
/// (the concat-defined words seeding, each edge's argument absorbing
/// into the target block's same-slot parameter until a fresh definition
/// replaces the slot) and refuses every read of a reached register, the
/// count moves and string comparisons and call stagings over a stale
/// word, and the answer exits carrying one. The two concat forms'
/// operand reads over a concat-defined word keep the placement's own
/// admission.
fn arena_closure_gate(f: &SsaFunction, arena: &[bool]) -> Result<(), Refused> {
    let mut stale: Vec<bool> = arena.to_vec();
    loop {
        let mut changed = false;
        for block in &f.blocks {
            match &block.term {
                Term::Jmp { target, args, .. } => {
                    absorb(&mut stale, &f.blocks, *target, args, &mut changed);
                },
                Term::Jmpif {
                    target,
                    targs,
                    otherwise,
                    oargs,
                    ..
                } => {
                    absorb(&mut stale, &f.blocks, *target, targs, &mut changed);
                    absorb(&mut stale, &f.blocks, *otherwise, oargs, &mut changed);
                },
                _ => {},
            }
        }
        if !changed {
            break;
        }
    }
    // a merely-carried word: the walk would paste the store domain over
    // a truncated range, so only a concat-defined register reads as one
    let carried = |v: &Vreg| stale[v.0 as usize] && !arena[v.0 as usize];
    for block in &f.blocks {
        for ins in &block.insts {
            match ins {
                Ins::Rc { src, .. } if stale[src.0 as usize] => return Err(Refused::Instruction),
                Ins::Binary {
                    op: Bin::StrCat,
                    lhs,
                    rhs,
                    ..
                } if carried(lhs) || carried(rhs) => return Err(Refused::Instruction),
                Ins::ArenaConcat { lhs, rhs, .. } if carried(lhs) || carried(rhs) => {
                    return Err(Refused::Instruction)
                },
                Ins::Binary {
                    op: Bin::EqStr | Bin::NeqStr,
                    lhs,
                    rhs,
                    ..
                } if stale[lhs.0 as usize] || stale[rhs.0 as usize] => {
                    return Err(Refused::Instruction)
                },
                Ins::Call { args, .. } | Ins::CallSpan { args, .. }
                    if args.iter().any(|v| stale[v.0 as usize]) =>
                {
                    return Err(Refused::Instruction)
                },
                Ins::CallGeneric { args, evidence, .. }
                    if args
                        .iter()
                        .chain(evidence.iter())
                        .any(|v| stale[v.0 as usize]) =>
                {
                    return Err(Refused::Instruction)
                },
                // the reads no concat-defined word can reach (the uop
                // contract's typed operands keep the lowerer from
                // generating them), refused where a carried one does
                Ins::Cvt { src, .. } | Ins::TagTest { src, .. } | Ins::TagTestNot { src, .. }
                    if stale[src.0 as usize] =>
                {
                    return Err(Refused::Instruction)
                },
                Ins::Calls { callee, args, .. }
                    if stale[callee.0 as usize] || args.iter().any(|v| stale[v.0 as usize]) =>
                {
                    return Err(Refused::Instruction)
                },
                Ins::ClosureNew { func, caps, .. }
                    if stale[func.0 as usize] || caps.iter().any(|v| stale[v.0 as usize]) =>
                {
                    return Err(Refused::Instruction)
                },
                _ => {},
            }
        }
        match &block.term {
            Term::Jmpif { cond, .. } if stale[cond.0 as usize] => return Err(Refused::Instruction),
            Term::Ret { word } | Term::Halt { word } if stale[word.0 as usize] => {
                return Err(Refused::Instruction)
            },
            Term::RetSpan { words } if words.iter().any(|v| stale[v.0 as usize]) => {
                return Err(Refused::Instruction)
            },
            _ => {},
        }
    }
    Ok(())
}

#[cfg(ds_jit_stencil_target)]
/// One edge's stale-word transfer: each argument the reach already named
/// absorbs into the target block's parameter at the same slot — the
/// landing move stub's dead raw word, the frame slot's own memory.
fn absorb(
    stale: &mut [bool],
    blocks: &[Block],
    target: BlockId,
    args: &[Vreg],
    changed: &mut bool,
) {
    let Some(tb) = blocks.get(target.index()) else {
        return;
    };
    for (slot, v) in args.iter().enumerate() {
        let Some(p) = tb.params.get(slot) else {
            continue;
        };
        if stale[v.index()] && !stale[p.index()] {
            stale[p.index()] = true;
            *changed = true;
        }
    }
}

#[cfg(ds_jit_stencil_target)]
/// The strict-word gate: tier 1's strict reads — a count move and a
/// concatenation — serve `Ref`-kind registers, and a compiled page carries
/// no slot kinds to check the words against (a `Raw` vreg slips the
/// lowering's read — it admits every kind — so the writer re-checks, the
/// same face the runtime runs).
fn strict_word_gate(f: &SsaFunction) -> Result<(), Refused> {
    use ds_abi::SlotType;

    for block in &f.blocks {
        for ins in &block.insts {
            let strict: &[Vreg] = match ins {
                Ins::Rc { src, .. } => std::slice::from_ref(src),
                Ins::Binary {
                    op: Bin::StrCat,
                    lhs,
                    rhs,
                    ..
                }
                | Ins::ArenaConcat { lhs, rhs, .. } => &[*lhs, *rhs],
                _ => continue,
            };
            if strict.iter().any(|v| f.ty(*v) != SlotType::Ref) {
                return Err(Refused::SlotKind);
            }
        }
    }
    Ok(())
}

#[cfg(ds_jit_stencil_target)]
/// The registers one instruction defines.
fn ins_defs(ins: &Ins) -> Vec<Vreg> {
    match ins {
        Ins::LoadI64 { dst, .. }
        | Ins::LoadF64 { dst, .. }
        | Ins::LoadBool { dst, .. }
        | Ins::LoadStr { dst, .. }
        | Ins::LoadFunc { dst, .. }
        | Ins::Binary { dst, .. }
        | Ins::Cvt { dst, .. }
        | Ins::TagTest { dst, .. }
        | Ins::TagTestNot { dst, .. }
        | Ins::TagNew { dst, .. }
        | Ins::Call { dst, .. }
        | Ins::LoadZero { dst }
        | Ins::ArenaMark { dst, .. }
        | Ins::ArenaConcat { dst, .. }
        | Ins::ClosureNew { dst, .. } => vec![*dst],
        Ins::CallSpan { dsts, .. } | Ins::CallGeneric { dsts, .. } | Ins::Calls { dsts, .. } => {
            dsts.clone()
        },
        Ins::Rc { .. } | Ins::ErrMark | Ins::ArenaRestore { .. } => vec![],
    }
}

#[cfg(ds_jit_stencil_target)]
/// The registers one instruction reads.
fn ins_uses(ins: &Ins) -> Vec<Vreg> {
    match ins {
        Ins::LoadI64 { .. }
        | Ins::LoadF64 { .. }
        | Ins::LoadBool { .. }
        | Ins::LoadStr { .. }
        | Ins::LoadFunc { .. }
        | Ins::LoadZero { .. }
        | Ins::TagNew { .. }
        | Ins::ErrMark
        | Ins::ArenaMark { .. } => vec![],
        Ins::Binary { lhs, rhs, .. } | Ins::ArenaConcat { lhs, rhs, .. } => vec![*lhs, *rhs],
        Ins::Cvt { src, .. }
        | Ins::TagTest { src, .. }
        | Ins::TagTestNot { src, .. }
        | Ins::Rc { src, .. }
        | Ins::ArenaRestore { src, .. } => vec![*src],
        Ins::Call { args, .. } | Ins::CallSpan { args, .. } => args.clone(),
        Ins::CallGeneric { args, evidence, .. } => {
            let mut uses = args.clone();
            uses.extend(evidence.iter().copied());
            uses
        },
        Ins::Calls { callee, args, .. } => {
            let mut uses = vec![*callee];
            uses.extend(args.iter().copied());
            uses
        },
        Ins::ClosureNew { func, caps, .. } => {
            let mut uses = vec![*func];
            uses.extend(caps.iter().copied());
            uses
        },
    }
}

#[cfg(ds_jit_stencil_target)]
/// The registers a terminator reads: the tested condition, the answered
/// words, and the edge arguments the landing move stub carries into the
/// target's parameter slots.
fn term_uses(term: &Term) -> Vec<Vreg> {
    match term {
        Term::Jmp { args, .. } => args.clone(),
        Term::Jmpif {
            cond, targs, oargs, ..
        } => {
            let mut uses = vec![*cond];
            uses.extend(targs.iter().copied());
            uses.extend(oargs.iter().copied());
            uses
        },
        Term::Ret { word } | Term::Halt { word } => vec![*word],
        Term::RetSpan { words } => words.clone(),
    }
}

#[cfg(ds_jit_stencil_target)]
/// One contiguous run out of the pool: the span-answer sites write their
/// answer words from the run's base, so a multi-definition site takes one
/// run, never two words another live register holds.
fn take_run(width: usize, free: &mut BTreeSet<usize>, top: &mut usize) -> usize {
    if width == 1 {
        if let Some(&w) = free.iter().next() {
            free.remove(&w);
            return w;
        }
    } else {
        let starts: Vec<usize> = free.iter().copied().collect();
        for start in starts {
            if (start..start + width).all(|w| free.contains(&w)) {
                for w in start..start + width {
                    free.remove(&w);
                }
                return start;
            }
        }
    }
    let at = *top;
    *top += width;
    at
}

/// The parked windows past every vreg word, laid out in the function's
/// own order: each site family parks into its own run, one call
/// completing before the next, so one window per family serves every
/// site at its widest. A family without sites takes no words.
#[cfg(ds_jit_stencil_target)]
struct Windows {
    /// The domain sites' window: the operand words and the trailing
    /// domain byte.
    win: usize,
    /// The tail sites' staging window: a tail copy's destination words
    /// anchor the block parameters, so an argument source can sit at a
    /// destination word and the copy parks each argument before moving
    /// it down.
    staging: usize,
    /// The plain call's answer word, its neighbor spill (the paste
    /// reaches it through the answer word's address, so it stands one
    /// slot past it — past the span answer's run where span sites
    /// exist), and the callee's region.
    answer: usize,
    spill: usize,
    region: usize,
    /// The span sites' window: the widest staged span plus its kinds
    /// word.
    span: usize,
    /// The generic sites' window: the widest staged run plus its kinds
    /// word.
    generic: usize,
    /// The closure sites' window: the header, the capture block, the
    /// trailing kinds word.
    closure: usize,
    /// The dynamic callable-call sites' window: the callee word, the
    /// staged arguments, the trailing kinds word.
    calls: usize,
    /// The guarded self-call's window: the widest site's arguments.
    rec: usize,
}

#[cfg(ds_jit_stencil_target)]
impl Windows {
    fn layout(sites: &CallSites, scratch: &mut usize) -> Self {
        let take = |width: usize, scratch: &mut usize| {
            let at = *scratch;
            *scratch += width;
            at
        };
        let win = if sites.domain_sites { take(3, scratch) } else { 0 };
        let staging = if sites.tail_args > 0 { take(sites.tail_args, scratch) } else { 0 };
        let (answer, spill, region) = if sites.plain {
            // the span answer's run sits past the answer word: a span
            // site's callee writes the words through the answer address,
            // so the spill (the restore's r10 read) and the callee
            // region (the trap take's record read) shift past the widest
            // span, and a word-answer site in the same page rides the
            // shifted window unchanged
            let answer = take(2 + sites.span_answers + sites.region_width, scratch);
            (
                answer,
                answer + 1 + sites.span_answers,
                answer + 2 + sites.span_answers,
            )
        } else {
            (0, 0, 0)
        };
        let span = if sites.span_words > 0 { take(sites.span_words, scratch) } else { 0 };
        let generic = if sites.generic_words > 0 { take(sites.generic_words, scratch) } else { 0 };
        let closure = if sites.closure_words > 0 { take(sites.closure_words, scratch) } else { 0 };
        let calls = if sites.calls_words > 0 { take(sites.calls_words, scratch) } else { 0 };
        let rec = if sites.rec_args > 0 { take(sites.rec_args, scratch) } else { 0 };
        Self {
            win,
            staging,
            answer,
            spill,
            region,
            span,
            generic,
            closure,
            calls,
            rec,
        }
    }
}

#[cfg(ds_jit_stencil_target)]
/// The answer kind and width: every return path agrees, or the function
/// refuses; and the seam spells a compiled answer by this one derivation,
/// so a register whose kind the seam cannot decode refuses here — the
/// page boundary answers raw bits, the interpreter answers words that
/// carry their own kind, and a runtime-kind answer (a `TotalByInstance`
/// row's) lives only inside a page, in the `Raw` wildcard register.
/// The span answer joins the word answer: every return path one
/// `RetSpan` of one width — a word beside a span, widths apart, a width
/// past the convention, or a `Halt` refuses. The span's words gate the
/// same way the word answer does: the ret words' own kinds join per
/// position across the paths (a disagreement refuses), every position
/// must spell a kind the seam decodes, and the packed kinds ride the
/// facts row — the boundary moves the words raw, and the decode spells
/// the row, never the callee layout's overlay windows (those carry the
/// callee's own call sites' staging shapes, no fact about the answer).
fn answer_kind(f: &SsaFunction) -> Result<(ds_abi::SlotType, u8, u64), Refused> {
    let mut answer: Option<ds_abi::SlotType> = None;
    let mut span: Option<u8> = None;
    let mut span_kinds: Option<Vec<ds_abi::SlotType>> = None;
    for block in &f.blocks {
        match &block.term {
            Term::Ret { word } => {
                if span.is_some() {
                    return Err(Refused::AnswerShape);
                }
                let kind = f.ty(*word);
                if !kind.is_word1_answer() {
                    return Err(Refused::AnswerKindUnspelled);
                }
                match answer {
                    None => answer = Some(kind),
                    Some(same) if same == kind => {},
                    Some(_) => return Err(Refused::AnswerKindConflict),
                }
            },
            Term::RetSpan { words } => {
                if answer.is_some()
                    || words.is_empty()
                    || words.len() > ds_abi::word1::ret_span::MAX_WORDS
                {
                    return Err(Refused::AnswerShape);
                }
                let width =
                    u8::try_from(words.len()).expect("the width answered the convention's cap");
                match span {
                    None => span = Some(width),
                    Some(same) if same == width => {},
                    Some(_) => return Err(Refused::AnswerShape),
                }
                // the path's own kinds joined into the per-position facts:
                // a position whose paths disagree names no kind the seam
                // can decode, the same face the word answer's conflict runs
                let found: Vec<ds_abi::SlotType> = words.iter().map(|v| f.ty(*v)).collect();
                match span_kinds.as_mut() {
                    None => span_kinds = Some(found),
                    Some(joined) => {
                        for (word, new) in joined.iter_mut().zip(found) {
                            if *word != new {
                                return Err(Refused::AnswerKindConflict);
                            }
                        }
                    },
                }
            },
            // a halting body keeps the interpreter's exit shape: the
            // page's exits answer, they never halt mid-frame
            Term::Halt { .. } => return Err(Refused::AnswerShape),
            _ => {},
        }
    }
    match (answer, span_kinds) {
        (Some(kind), None) => Ok((kind, 1, pack_span_kinds(&[kind]))),
        (None, Some(kinds)) => {
            for kind in &kinds {
                if !kind.is_word1_answer() {
                    return Err(Refused::AnswerKindUnspelled);
                }
            }
            let width = u8::try_from(kinds.len()).expect("the width answered the convention's cap");
            let head = kinds[0];
            Ok((head, width, pack_span_kinds(&kinds)))
        },
        _ => Err(Refused::AnswerShape),
    }
}

/// The span answer's kinds packed one nibble per word, the crossing's
/// own spelling (`word1::span`): every kind answered the gate above, so
/// the code stands.
fn pack_span_kinds(kinds: &[ds_abi::SlotType]) -> u64 {
    kinds.iter().enumerate().fold(0u64, |packed, (at, kind)| {
        packed
            | (ds_abi::word1::span::kind_code(*kind).expect("the kinds answered the decode gate")
                << ds_abi::word1::span::nibble(at))
    })
}

#[cfg(ds_jit_stencil_target)]
/// The scratch map and the fresh region's top word: block parameters
/// anchor at their slot positions (the frame's overlay words included),
/// every other register takes a word from a block-scoped pool — a word
/// whose last use ends inside its own defining block returns to the pool
/// at the landing, and a register read past its defining block keeps its
/// word for the frame's whole life. Multi-definition sites take one
/// contiguous run, so the answer-shape run checks hold. The windows lay
/// out past the returned top.
fn scratch_map(f: &SsaFunction) -> (Vec<usize>, usize) {
    let mut scratch_of = vec![usize::MAX; f.vregs.len()];
    for block in &f.blocks {
        for (slot, &vreg) in block.params.iter().enumerate() {
            scratch_of[vreg.0 as usize] = slot;
        }
    }
    // a fresh register's word scope: every use ending inside its own
    // defining block frees the word at the landing; a read past the
    // block pins the word for the frame's whole life
    let mut pinned = vec![false; f.vregs.len()];
    {
        let mut def_block = vec![usize::MAX; f.vregs.len()];
        for (bi, block) in f.blocks.iter().enumerate() {
            for ins in &block.insts {
                for d in ins_defs(ins) {
                    def_block[d.0 as usize] = bi;
                }
            }
        }
        let outside = |bi: usize, v: Vreg, pinned: &mut [bool]| {
            let i = v.0 as usize;
            if def_block[i] != usize::MAX && def_block[i] != bi {
                pinned[i] = true;
            }
        };
        for (bi, block) in f.blocks.iter().enumerate() {
            for ins in &block.insts {
                for u in ins_uses(ins) {
                    outside(bi, u, &mut pinned);
                }
            }
            for u in term_uses(&block.term) {
                outside(bi, u, &mut pinned);
            }
        }
    }
    // fresh words start past every slot position: each block's parameters
    // anchor one word per slot (the overlay positions included — answer
    // spans and staged arguments ride there), so a pooled word at a slot
    // position would alias a carried frame word the landing moves and
    // edge transfers keep reading
    let mut scratch = f.slot_tys.len();
    let mut free: BTreeSet<usize> = BTreeSet::new();
    for block in &f.blocks {
        let n = block.insts.len();
        let mut last_use: HashMap<usize, usize> = HashMap::new();
        for (i, ins) in block.insts.iter().enumerate() {
            for u in ins_uses(ins) {
                if !pinned[u.0 as usize] {
                    last_use.insert(u.0 as usize, i);
                }
            }
        }
        for u in term_uses(&block.term) {
            if !pinned[u.0 as usize] {
                last_use.insert(u.0 as usize, n);
            }
        }
        let mut loc: HashMap<usize, usize> = HashMap::new();
        for i in 0..=n {
            // the defs take their runs before the same position's kills
            // return words: a pasted operand or a parked window word is
            // read before the dst's write, and the run allocator never
            // hands out a word a live register holds. An anchored
            // register (any block's parameter, the entry block's zero
            // words included) lives at its slot; only a vreg no
            // parameter ever names takes a pooled word
            if let Some(ins) = block.insts.get(i) {
                let defs: Vec<usize> = ins_defs(ins)
                    .into_iter()
                    .map(|d| d.0 as usize)
                    .filter(|d| !pinned[*d] && scratch_of[*d] == usize::MAX)
                    .collect();
                if !defs.is_empty() {
                    let base = take_run(defs.len(), &mut free, &mut scratch);
                    for (at, d) in defs.iter().enumerate() {
                        loc.insert(*d, base + at);
                        scratch_of[*d] = base + at;
                    }
                }
            }
            let killed: Vec<usize> = last_use
                .iter()
                .filter(|&(_, &lu)| lu == i)
                .map(|(&k, _)| k)
                .collect();
            for v in killed {
                if let Some(w) = loc.remove(&v) {
                    free.insert(w);
                }
            }
        }
        // the landing frees every scoped word: no admitted read observes
        // the register past its defining block
        for w in loc.into_values() {
            free.insert(w);
        }
    }
    // the pinned registers and any unplaced one keep words for the
    // frame's whole life, past every reused word
    for slot in &mut scratch_of {
        if *slot == usize::MAX {
            *slot = scratch;
            scratch += 1;
        }
    }
    (scratch_of, scratch)
}

#[cfg(ds_jit_stencil_target)]
fn compile_x64(
    f: &SsaFunction,
    links: &[Option<Link>],
    func: u32,
    module_id: u32,
    guarded: bool,
    osr_eligible: bool,
) -> Result<(CompiledBody, Facts), Refused> {
    use ds_abi::SlotType;
    use stencil::AVAILABLE;

    if !AVAILABLE {
        return Err(Refused::NoStencils);
    }
    // the frame's slot kinds: the body span admits the compiled kinds,
    // the outgoing-argument area past it gating on nothing (the call ABI's
    // own staging, raw by the lowering's discipline). The callable slot
    // joins the set beside the `Ref` pairing: a minted word transits the
    // page raw
    for &ty in f.slot_tys.iter().take(f.body_len) {
        if !matches!(
            ty,
            SlotType::I64
                | SlotType::F64
                | SlotType::Bool
                | SlotType::Tag
                | SlotType::Ref
                | SlotType::Fn
        ) {
            return Err(Refused::SlotKind);
        }
    }
    // a `Ref`-kind parameter slot compiles now: the seam stages the
    // owner-stamped raw word tier 1's `Ref` slots carry, so a reference
    // parameter crosses like a scalar and the count discipline stays the
    // placed RC words' (a slot death's dec runs through the shims inside
    // the page)
    // the placed RC words: a count move serves a `Ref`-kind register —
    // tier 1's strict read — resolved through the lowering's environment
    // like every operand. A scalar or `Raw` operand kind refuses with the
    // slot kinds (tier 1 traps the mismatch at runtime; a `Raw` slot
    // refuses in the gate above), and a body with no RC word compiles on
    // unchanged
    // the strict-word gate: tier 1's strict reads — a count move and a
    // concatenation — serve `Ref`-kind registers, and a compiled page
    // carries no slot kinds to check the words against (a `Raw` vreg
    // slips the lowering's read — it admits every kind — so the writer
    // re-checks, the same face the runtime runs)
    // the arena words: the registers the arena concat defines. The
    // placement proves a designated word dies inside its own loop
    // iteration or frame and never transits a count, so the set stays
    // closed over the single definitions: an edge may transfer the dead
    // raw word the restore already reclaimed, and any read of a stale
    // word past its defining block — call, return, RC word, string
    // comparison, or the carried slot's own re-read — names the face
    // that keeps the function interpreted
    let arena = arena_vregs(f);
    arena_closure_gate(f, &arena)?;
    strict_word_gate(f)?;
    let (answer, answer_words, span_kinds) = answer_kind(f)?;

    // the call sites: the plain window sizes to the widest callee the
    // sites share, one call completing before the next; a tail call
    // stages into this page's own array, so it demands only an entry to
    // jump into, and the self transfer already stands in this page. The
    // domain sites' window rides the budget only where a concat carries
    // an arena operand.
    let mut sites = call_sites(f, links, func, guarded)?;
    sites.domain_sites = f.blocks.iter().any(|b| {
        b.insts.iter().any(|ins| match ins {
            Ins::ArenaConcat { .. } => true,
            Ins::Binary {
                op: Bin::StrCat,
                lhs,
                rhs,
                ..
            } => arena[lhs.0 as usize] || arena[rhs.0 as usize],
            _ => false,
        })
    });

    let (scratch_of, mut scratch) = scratch_map(f);
    // the frame boundary bracket: a frame-level designated concat (one no
    // mark/restore pair encloses) allocates on the arena past its loop
    // brackets, and the page serves the frame close tier 1's lazy mark
    // rides — the entry mark answers the frame-entry cursor into one
    // reserved word, every clean exit restores it, and every page-to-page
    // tail hop restores before the transfer. Without it the shim's
    // allocation would leak the cursor past the frame entry and the
    // interpreted caller's later restores would read a stale floor.
    let boundary_pc = f
        .blocks
        .iter()
        .flat_map(|b| b.insts.iter())
        .find_map(|ins| match ins {
            Ins::ArenaConcat {
                pc,
                bracketed: false,
                ..
            } => Some(*pc),
            _ => None,
        });
    let boundary_word = boundary_pc.is_some().then(|| {
        scratch += 1;
        scratch - 1
    });
    let windows = Windows::layout(&sites, &mut scratch);
    if TRAP_WORDS + scratch > SCRATCH_SLOTS {
        return Err(Refused::ScratchOverflow);
    }
    // the trap record words sit at the array base, before the params,
    // so every slot hole the page pastes carries its index plus the
    // record width — the shift lives in one place, the hole patch
    let mut e = Emitter {
        scratch_of: &scratch_of,
        func,
        module_id,
        links,
        answer: windows.answer,
        spill: windows.spill,
        region: windows.region,
        staging: windows.staging,
        span: windows.span,
        span_kinds: sites.span_kinds,
        span_kinds_at: 0,
        generic: windows.generic,
        generic_kinds: sites.generic_kinds,
        generic_kinds_at: 0,
        guarded,
        rec: windows.rec,
        closure: windows.closure,
        closure_kinds: sites.closure_kinds,
        closure_kinds_at: 0,
        calls: windows.calls,
        calls_kinds: sites.calls_kinds,
        calls_kinds_at: 0,
        boundary: boundary_word
            .zip(boundary_pc)
            .map(|(word, pc)| (word, u64::from(pc))),
        arena: &arena,
        win: windows.win,
        out: Vec::new(),
        values: Vec::new(),
        targets: Vec::new(),
        landings: Vec::new(),
        stub_jumps: Vec::new(),
        tail_jumps: Vec::new(),
        pending_overs: Vec::new(),
        overs: Vec::new(),
        exits: Vec::new(),
        door_spills: Vec::new(),
        door_exits: Vec::new(),
        nexts: Vec::new(),
        trap_exit_at: 0,
        body_at: vec![0; f.blocks.len()],
    };
    // the edges: one landing per (predecessor, target, arm)
    let mut edges: Vec<Vec<(u32, bool)>> = vec![Vec::new(); f.blocks.len()];
    for (index, block) in f.blocks.iter().enumerate() {
        let from = u32::try_from(index).expect("a block table fits u32");
        match block.term {
            Term::Jmp { target, .. } => edges[target.0 as usize].push((from, true)),
            Term::Jmpif {
                target, otherwise, ..
            } => {
                edges[target.0 as usize].push((from, true));
                edges[otherwise.0 as usize].push((from, false));
            },
            _ => {},
        }
    }
    // the entry block's landing would sit before the page's first pasted
    // byte, where only the entry paste lives, so an edge into it keeps
    // the whole function interpreted
    if !edges[0].is_empty() {
        return Err(Refused::JumpToEntry);
    }
    for (index, block) in f.blocks.iter().enumerate() {
        let block_id = u32::try_from(index).expect("a block table fits u32");
        if index == 0 {
            // the page's first byte is the entry: the descriptor's
            // code pointer names the paste start
            e.paste_simple(stencil::ENTRY);
            // the boundary mark: the cursor here is the frame's entry
            // cursor (no allocation runs between the frame push and the
            // page entry), the position tier 1's lazy mark names by
            // construction — every clean exit restores it, the frame
            // close the shim's allocation has no other door for
            if e.boundary.is_some() {
                e.paste_boundary_mark();
            }
        } else {
            // the incoming edges' move stubs, in predecessor order; an
            // identity transfer lands on the body itself
            let mut incoming = edges[index].clone();
            incoming.sort_unstable();
            let mut identity = Vec::new();
            for (from, taken) in incoming {
                let args = match &f.blocks[from as usize].term {
                    Term::Jmp { args, .. } => args,
                    Term::Jmpif { targs, oargs, .. } => {
                        if taken {
                            targs
                        } else {
                            oargs
                        }
                    },
                    _ => unreachable!("an edge's source carries a branch"),
                };
                let start = e.out.len();
                let mut moved = false;
                for (slot, &v) in args.iter().enumerate() {
                    let src = scratch_of[v.0 as usize];
                    if src != slot {
                        e.paste_slots(stencil::MOVE, &[(Role::Dst, slot), (Role::Lhs, src)]);
                        moved = true;
                    }
                }
                if moved {
                    // the move sequence ends in an explicit jump to the
                    // block's body: one edge's stub must never fall into
                    // the next edge's, whose moves belong to a different
                    // predecessor's environment
                    let at = e.paste_simple(stencil::JMP);
                    for hole in stencil::TABLE[stencil::JMP].holes {
                        e.stub_jumps.push((at + hole.at as usize, block_id));
                    }
                    e.landings.push(((from, block_id, taken), start));
                } else {
                    identity.push((from, taken));
                }
            }
            let body_start = e.out.len();
            e.body_at[index] = body_start;
            for (from, taken) in identity {
                e.landings.push(((from, block_id, taken), body_start));
            }
        }
        for ins in &block.insts {
            e.ins(ins)?;
        }
        match &block.term {
            Term::Jmp { target, args, .. } => {
                if let Some(pc) = stop_door_pc(&block.term, block_id) {
                    // the spill list is the edge transfer: the body
                    // slots' exit versions in slot order, the anchors
                    // the landing moves keep and the consumer's frame
                    // slots name
                    let spill: Vec<usize> = args
                        .iter()
                        .take(f.body_len)
                        .map(|v| e.scratch_of[v.0 as usize])
                        .collect();
                    e.paste_stop_door(pc, Some(&spill));
                }
                let at = e.paste_simple(stencil::JMP);
                for hole in stencil::TABLE[stencil::JMP].holes {
                    match hole.kind {
                        HoleKind::Tgt => e
                            .targets
                            .push((at + hole.at as usize, (block_id, target.0, true))),
                        _ => unreachable!("the transfer stencil holds one target hole"),
                    }
                }
            },
            Term::Jmpif {
                cond,
                target,
                otherwise,
                targs,
                ..
            } => {
                if let Some(pc) = stop_door_pc(&block.term, block_id) {
                    // both arms share one env (the lowering clones the
                    // taken arm's args into the other), so the taken
                    // arm's transfer spells the spill list
                    let spill: Vec<usize> = targs
                        .iter()
                        .take(f.body_len)
                        .map(|v| e.scratch_of[v.0 as usize])
                        .collect();
                    e.paste_stop_door(pc, Some(&spill));
                }
                let cond = scratch_of[cond.0 as usize];
                let at = e.paste_simple(stencil::JMPIF);
                for hole in stencil::TABLE[stencil::JMPIF].holes {
                    let at = at + hole.at as usize;
                    match hole.kind {
                        HoleKind::Slot { scaled } => {
                            e.values.push((at, slot_word(cond, scaled)));
                        },
                        HoleKind::Tgt => {
                            e.targets.push((at, (block_id, target.0, true)));
                        },
                        HoleKind::Alt => {
                            e.targets.push((at, (block_id, otherwise.0, false)));
                        },
                        HoleKind::Imm => {
                            unreachable!("the conditional stencil holds no immediate")
                        },
                    }
                }
            },
            Term::Ret { word } => {
                // the frame close: the boundary restore sits at the ret
                // door where tier 1 pops the lazy mark, after the answer
                // left (the restore moves only the arena cursor)
                e.paste_boundary_restore();
                let word = scratch_of[word.0 as usize];
                e.paste_slots(stencil::RET_ONE, &[(Role::Lhs, word)]);
            },
            Term::RetSpan { words } => {
                // the span answer: the words ride the answer address the
                // entry pair leaves standing — the fall-through stores
                // carry words 1.. at their own byte offsets (the store's
                // addressing rides the raw hole), RET_ONE the head word
                // and the page's exit, the caller (seam or window)
                // reading the run through r10. The words need no run of
                // their own: each store names its own source slot.
                for (at, v) in words.iter().enumerate().skip(1) {
                    e.paste_trap(
                        stencil::ANS_STORE,
                        &[(Role::Src, scratch_of[v.0 as usize])],
                        &[(Role::Idx, (at as u64) * 8)],
                    );
                }
                // the same ret-door close: the stores move raw scratch
                // bits, so the restore ahead of the kept return reads
                // the same page state tier 1's close runs on
                e.paste_boundary_restore();
                let head = scratch_of[words[0].0 as usize];
                e.paste_slots(stencil::RET_ONE, &[(Role::Lhs, head)]);
            },
            Term::Halt { .. } => return Err(Refused::AnswerShape),
        }
    }

    // the page's own trap exit: one bare return every gate and take names
    e.paste_door_spill_runs();
    e.trap_exit_at = e.out.len();
    e.paste_simple(stencil::TRAP_EXIT);
    let page = Page::alloc(e.out.len()).map_err(|()| Refused::NoPage)?;
    let body = e.resolve(page)?;
    Ok((body, Facts {
        scratch: TRAP_WORDS + scratch,
        answer,
        words: answer_words,
        boundary: boundary_word.map(|word| u16::try_from(word).expect("a scratch index fits u16")),
        span_kinds,
        osr_eligible,
    }))
}

/// One paste: where each emitted stencil sits, which holes take values
/// now, and which take block addresses after the layout.
#[cfg(ds_jit_stencil_target)]
struct Emitter<'a> {
    scratch_of: &'a [usize],
    /// The function's table index, the identity a trap report names.
    func: u32,
    /// The module's install id, the mint's module half: a callable word
    /// the page bakes (`LoadFunc`) packs it beside the table index, the
    /// word tier 1's own mint answers while this row stands current. A
    /// registry identity, not a fiber, object, or heap address — the
    /// sealed-page invariant stays intact.
    module_id: u32,
    /// The compiled callees, indexed by the module's function table; a
    /// call site names a callee through this table or refuses.
    links: &'a [Option<Link>],
    /// The call window's words, dead without a call site: the answer
    /// word's slot, its neighbor spill's, and the callee region's base.
    answer: usize,
    spill: usize,
    region: usize,
    /// The tail sites' staging window base, past every vreg word.
    staging: usize,
    /// The span sites' parked window base, past every vreg word.
    span: usize,
    /// The span sites' packed kinds words, in site order, with the
    /// cursor the pastes consume them by.
    span_kinds: Vec<u64>,
    span_kinds_at: usize,
    /// The generic sites' parked window base, past every vreg word.
    generic: usize,
    /// The generic sites' packed kinds words, in site order, with the
    /// cursor the pastes consume them by.
    generic_kinds: Vec<u64>,
    generic_kinds_at: usize,
    /// The frame boundary bracket when the body carries a frame-level
    /// designated concat: the mark word's scratch index and the concat's
    /// stream pc (the position a bracket paste's trap edge reports — the
    /// allocation whose face the bracket serves).
    boundary: Option<(usize, u64)>,
    /// Whether the cycle walk admitted this function's plain self loop:
    /// the plain self sites ride the depth gate and hop, every other
    /// plain call still names a compiled callee's link.
    guarded: bool,
    /// The guarded sites' parked window base, past every vreg word,
    /// dead without a guarded site.
    rec: usize,
    /// The gate's OVER holes awaiting their hop's width: the trip arm
    /// skips the hop paste that the under-bound arm falls into.
    pending_overs: Vec<usize>,
    /// The resolved skips: `(hole offset, the pasted offset past the
    /// hop)`.
    overs: Vec<(usize, usize)>,
    /// The closure sites' parked window base, past every vreg word.
    closure: usize,
    /// The closure sites' packed capture kinds words, in site order, with
    /// the cursor the pastes consume them by.
    closure_kinds: Vec<u64>,
    closure_kinds_at: usize,
    /// The dynamic callable-call sites' parked window base, past every
    /// vreg word.
    calls: usize,
    /// The dynamic callable-call sites' packed kinds words, in site
    /// order, with the cursor the pastes consume them by.
    calls_kinds: Vec<u64>,
    calls_kinds_at: usize,
    /// The arena words: the registers the arena concat defines, the
    /// operand-domain bits' source. The writer's own pre-pass refused
    /// every use outside the two concats, so the paste reads the set as
    /// the exact domain face.
    arena: &'a [bool],
    /// The domain sites' parked window base, past every vreg word: the
    /// operand words and the trailing domain byte the window shims read.
    /// One window serves every site (one call completes before the
    /// next), dead without a domain site.
    win: usize,
    out: Vec<u8>,
    /// Value holes: `(byte offset, word)`.
    values: Vec<(usize, u64)>,
    /// Jump holes: `(imm offset, edge)`, resolved after the layout.
    targets: Vec<(usize, (u32, u32, bool))>,
    /// Each edge's landing offset: `((predecessor, target, taken), at)`.
    landings: Vec<((u32, u32, bool), usize)>,
    /// Each stub's closing jump: `(imm offset, target block)`, resolved
    /// against the block bodies' offsets after the layout.
    stub_jumps: Vec<(usize, u32)>,
    /// Each tail transfer's jump: `(imm offset, callee function)`,
    /// resolved to the callee's body entry after the layout.
    tail_jumps: Vec<(usize, u32)>,
    /// Each gate and take's exit hole: `(imm offset)`, resolved to the
    /// page's own trap exit.
    exits: Vec<usize>,
    /// Each back-edge door's exit hole with its spill run's srcs: the
    /// edge transfer's arg words, body slots in slot order. The runs
    /// paste past the blocks, and the hole resolves to the run.
    door_spills: Vec<(usize, Vec<usize>)>,
    /// Each back-edge door's exit hole with the run's offset: the
    /// resolution the plain exits take elsewhere.
    door_exits: Vec<(usize, usize)>,
    /// Each gate and take's fallthrough hole: `(imm offset, the next
    /// pasted byte's offset)`, resolved to the paste base plus that byte.
    nexts: Vec<(usize, usize)>,
    /// The page's trap exit offset, filled once the layout pastes it.
    trap_exit_at: usize,
    /// Each block's body offset, filled as the layout emits it.
    body_at: Vec<usize>,
}

#[cfg(ds_jit_stencil_target)]
impl Emitter<'_> {
    /// The holes of one pasted stencil, keyed by operand role.
    fn paste_slots(&mut self, id: usize, slots: &[(Role, usize)]) {
        let start = self.paste_simple(id);
        self.fill(id, start, slots, &[]);
    }

    /// The constant stencil: one slot hole plus one immediate hole.
    fn paste_imm(&mut self, id: usize, dst: usize, imm: u64) {
        let start = self.paste_simple(id);
        self.fill(id, start, &[(Role::Dst, dst)], &[(Role::Imm, imm)]);
    }

    /// One trap stencil's paste: the value holes by role, the exit hole
    /// naming the page's own trap exit and the fallthrough hole the next
    /// pasted byte.
    fn paste_trap(&mut self, id: usize, slots: &[(Role, usize)], imms: &[(Role, u64)]) {
        let start = self.paste_simple(id);
        self.fill(id, start, slots, imms);
    }

    /// The back edge's stop door: ticks the frame's edge counter and, at
    /// the threshold, calls the observation shim the context's table
    /// names, the edge's own stream pc and the function riding the
    /// shim's argument pair (the clean observation's sampling record
    /// names the position the record arm would). A continue falls
    /// through into the pasted transfer that follows (both the door's
    /// arms jump there); a stop code writes the record with the edge's
    /// own stream pc and takes the page's trap exit, the propagation a
    /// shim trap rides.
    /// `spill` names the edge transfer's arg words for the body slots, in
    /// slot order: `Some` marks a block-term back edge, whose exit lands
    /// in a per-edge spill run (the moves into the slot anchors, then the
    /// page's trap exit), `None` marks the self-tail hop's door, whose
    /// exit keeps the plain trap exit — its pc names a mid-block position
    /// the anchors do not spell, and an OSR-eligible body carries no such
    /// site, so the fair arm can never meet it.
    fn paste_stop_door(&mut self, pc: u32, spill: Option<&[usize]>) {
        let start = self.paste_simple(stencil::STOP_DOOR);
        let st = &stencil::TABLE[stencil::STOP_DOOR];
        let imms = &[
            (Role::Imm, ds_abi::word1::STOP_DOOR_QUANTA),
            (
                Role::Shim,
                u64::try_from(ds_abi::word1::ctx::STOP_DOOR * 8).expect("a byte offset fits u64"),
            ),
            (Role::Pc, u64::from(pc)),
            (Role::Fn, u64::from(self.func)),
            (Role::SamplePc, u64::from(pc)),
            (Role::SampleFn, u64::from(self.func)),
        ];
        for hole in st.holes {
            let at = start + hole.at as usize;
            match hole.kind {
                HoleKind::Imm => {
                    self.values
                        .push((at, operand(imms, hole.role, stencil::STOP_DOOR)));
                },
                HoleKind::Tgt => match spill {
                    Some(srcs) => self.door_spills.push((at, srcs.to_vec())),
                    None => self.exits.push(at),
                },
                HoleKind::Alt => self.nexts.push((at, start + st.len)),
                HoleKind::Slot { .. } => {
                    unreachable!("the stop-door stencil holds no slot hole")
                },
            }
        }
    }

    /// The back-edge doors' spill runs: one per door, the landing stub's
    /// move list into the slot anchors (the edge's arg words differ from
    /// the anchors exactly where the pooled temps hold the live env),
    /// then the page's own trap exit. The moves are scratch-internal, so
    /// every stop kind rides them harmlessly: the trap classes read the
    /// record alone, and the whole-body restart classes re-stage from the
    /// frame slots, which only the fair consumer writes.
    fn paste_door_spill_runs(&mut self) {
        let spills = std::mem::take(&mut self.door_spills);
        for (hole, srcs) in spills {
            let run = self.out.len();
            let mut moved = false;
            for (slot, &src) in srcs.iter().enumerate() {
                if src != slot {
                    self.paste_slots(stencil::MOVE, &[(Role::Dst, slot), (Role::Lhs, src)]);
                    moved = true;
                }
            }
            if moved {
                let at = self.paste_simple(stencil::JMP);
                for hole in stencil::TABLE[stencil::JMP].holes {
                    self.exits.push(at + hole.at as usize);
                }
                self.door_exits.push((hole, run));
            } else {
                // the args all sit at their anchors: the plain trap exit
                // already holds the words the consumer reads
                self.exits.push(hole);
            }
        }
    }

    /// The call boundary's fires door: the interpreter's OP_CALL boundary
    /// drains the queued hook fires before the call enters, and a page's
    /// covered call sites paste this door for the same contract — the
    /// context's stamp word gates it, the drain shim's refusal rides the
    /// record with the site's own pc, and the clean arm falls through
    /// into the paste that follows.
    fn paste_fires_door(&mut self, pc: u32) {
        self.paste_trap(stencil::FIRES_DOOR, &[], &[
            (
                Role::Imm,
                u64::try_from(ds_abi::word1::ctx::FIRES_STAMP * 8).expect("a byte offset fits u64"),
            ),
            (
                Role::Shim,
                u64::try_from(ds_abi::word1::ctx::FIRES_DRAIN * 8).expect("a byte offset fits u64"),
            ),
            (Role::Pc, u64::from(pc)),
            (Role::Fn, u64::from(self.func)),
        ]);
    }

    /// The laid page's hole resolution: the pasted bytes take their slot
    /// and immediate values now, while every recorded jump, exit, and
    /// next takes the landing or page address the layout names. Consumes
    /// the emitter's records and writes the page in place.
    fn resolve(self, page: Page) -> Result<CompiledBody, Refused> {
        let base = page.as_usize() as u64;
        let mut out = self.out;
        for (at, value) in &self.values {
            out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
        }
        for (at, (from, to, taken)) in &self.targets {
            let landing = self
                .landings
                .iter()
                .find(|((f, t, k), _)| (*f, *t, *k) == (*from, *to, *taken))
                .expect("every jump names an emitted landing")
                .1;
            let value = base + landing as u64;
            out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
        }
        for (at, block) in &self.stub_jumps {
            let value = base + self.body_at[*block as usize] as u64;
            out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
        }
        // the tail transfers: the body past the callee's entry stencil, whose
        // contract is that the entry is the page's first pasted bytes. A self
        // transfer names this page, the only callee whose page is still being
        // laid out.
        let entry_len = stencil::TABLE[stencil::ENTRY].len as u64;
        for (at, callee) in &self.tail_jumps {
            let page = if *callee == self.func {
                base
            } else {
                u64::try_from(
                    self.links[*callee as usize]
                        .expect("the resolution checked every tail callee")
                        .code,
                )
                .expect("a page address fits u64")
            };
            out[*at..*at + 8].copy_from_slice(&(page + entry_len).to_le_bytes());
        }
        for (at, to) in &self.overs {
            let value = base + *to as u64;
            out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
        }
        for at in &self.exits {
            let value = base + self.trap_exit_at as u64;
            out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
        }
        for (at, run) in &self.door_exits {
            let value = base + *run as u64;
            out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
        }
        for (at, next) in &self.nexts {
            let value = base + *next as u64;
            out[*at..*at + 8].copy_from_slice(&value.to_le_bytes());
        }
        page.copy(&out).map_err(|()| Refused::NoPage)?;
        Ok(CompiledBody { page })
    }

    fn paste_simple(&mut self, id: usize) -> usize {
        let st = &stencil::TABLE[id];
        let start = self.out.len();
        self.out.extend_from_slice(&st.bytes[..st.len]);
        start
    }

    /// Patches one pasted stencil's holes: a value hole takes its role's
    /// operand, the exit hole names the page's own trap exit, and the
    /// fallthrough hole the next pasted byte.
    fn fill(&mut self, id: usize, start: usize, slots: &[(Role, usize)], imms: &[(Role, u64)]) {
        let st = &stencil::TABLE[id];
        let mut slot_used = 0;
        let mut imm_used = 0;
        for hole in st.holes {
            let at = start + hole.at as usize;
            match hole.kind {
                HoleKind::Slot { scaled } => {
                    let slot = operand(slots, hole.role, id);
                    self.values.push((at, slot_word(slot, scaled)));
                    slot_used += 1;
                },
                HoleKind::Imm => {
                    self.values.push((at, operand(imms, hole.role, id)));
                    imm_used += 1;
                },
                HoleKind::Tgt => self.exits.push(at),
                HoleKind::Alt => self.nexts.push((at, start + st.len)),
            }
        }
        assert_eq!(
            slot_used,
            slots.len(),
            "stencil {id}: the paste supplies an unused slot role"
        );
        assert_eq!(
            imm_used,
            imms.len(),
            "stencil {id}: the paste supplies an unused immediate role"
        );
    }

    /// One page-to-page plain call's paste: the staged arguments into
    /// the callee's parameter slots, the call (the entry pointer the
    /// immediate, the restores riding the answer word's address the
    /// callee leaves standing), and the trap take propagating a trapped
    /// callee's report. `dst_slot` names where the head answer word
    /// lands — the word answer's own register, or the span site's first
    /// overlay register (words 1.. the caller moves from the window).
    fn paste_uop_call(
        &mut self,
        at: u32,
        args: &[Vreg],
        dst_slot: usize,
        pc: u32,
    ) -> Result<(), Refused> {
        use stencil::{CALL, MOVE, TRAP_TAKE};
        let Some(&link) = self.links.get(at as usize).and_then(|l| l.as_ref()) else {
            return Err(Refused::Callee);
        };
        // the boundary's fires door runs first, the staging and the entry
        // following it clean: the same order the interpreted OP_CALL arm
        // drains in
        self.paste_fires_door(pc);
        // stage: each argument lands in the callee's parameter slot, past
        // the trap record's words at the callee array's base
        for (index, &arg) in args.iter().enumerate() {
            let src = self.scratch_of[arg.0 as usize];
            self.paste_slots(MOVE, &[
                (Role::Dst, self.region + TRAP_WORDS + index),
                (Role::Lhs, src),
            ]);
        }
        let dst = i64::try_from(dst_slot).expect("a slot index fits i64");
        let answer = i64::try_from(self.answer).expect("a slot index fits i64");
        let start = self.paste_simple(CALL);
        let dst_off = (dst - answer) * 8;
        // the base's reference frame is the page's entry base, so trap
        // record's shift counts; the dst offset rides the answer word's
        // address and cancels it
        let shifted = i64::try_from(TRAP_WORDS + self.answer).expect("a slot index fits i64");
        let base = -shifted * 8;
        self.fill(
            CALL,
            start,
            &[
                (Role::Spill, self.spill),
                (Role::Region, self.region),
                (Role::Answer, self.answer),
                (Role::CallerFn, self.region + TRAP_CALLER_FN_SLOT),
                (Role::CallerPc, self.region + TRAP_CALLER_PC_SLOT),
                // the callee region's ctx word; the source is the
                // caller's own record word, the C's plain define
                (Role::CtxDst, self.region + TRAP_CTX_SLOT),
            ],
            &[
                (Role::Entry, link.code as u64),
                (Role::Dstoff, dst_off.cast_unsigned()),
                (Role::Base, base.cast_unsigned()),
                // the spill's offset from the answer word, in bytes (the
                // restore's addressing rides the raw hole): one word past
                // it for the word answer, past the span answer's run
                // where the function's span sites reserve it
                (
                    Role::SpillOff,
                    u64::try_from((self.spill - self.answer) * 8)
                        .expect("the spill sits past the answer word"),
                ),
                (Role::Pc, u64::from(pc)),
                (Role::Fn, u64::from(self.func)),
            ],
        );
        // the trap take: a trapped callee's report propagates out of this
        // page verbatim, the callee's record words sitting at the region's
        // base, and the callee base's offset joins the chain the report
        // walks
        self.paste_trap(
            TRAP_TAKE,
            &[
                (Role::Dst, self.region),
                (Role::Lhs, self.region + 1),
                (Role::Rhs, self.region + 2),
                (Role::Payload, dst_slot),
            ],
            &[(
                Role::Link,
                u64::try_from(self.region + TRAP_WORDS).expect("a slot index fits u64"),
            )],
        );
        Ok(())
    }

    /// A guarded self-call's paste pair: the staged arguments park into
    /// the window (both arms read them), then the gate tests the frame's
    /// hop count against the bound and the hop takes the call onto a
    /// fresh frame. The hop's entry hole names this page's body past its
    /// entry — the callee skips its own entry, whose clears the hop
    /// performed into the child's record and whose counter clear would
    /// erase the depth the gate reads.
    fn paste_rec_call(&mut self, dst: Vreg, args: &[Vreg], pc: u32) {
        // the boundary's fires door runs before the site's staging, the
        // interpreted edge's own drain order
        self.paste_fires_door(pc);
        let dst_slot = self.scratch_of[dst.0 as usize];
        // the site's arguments park into the window: both arms read them
        // (the hop copies them into the child's parameter slots, the trip
        // shim builds the interpreted arguments from them)
        for (index, &arg) in args.iter().enumerate() {
            let src = self.scratch_of[arg.0 as usize];
            self.paste_slots(stencil::MOVE, &[
                (Role::Dst, self.rec + index),
                (Role::Lhs, src),
            ]);
        }
        let packed = ds_abi::word1::rec_call::pack(args.len(), self.func);
        let count = u64::try_from(args.len()).expect("the count fits");
        let answer_at = u64::try_from(TRAP_WORDS + self.answer).expect("a slot index fits u64");
        // the gate: under the bound the ALT falls into the hop that
        // follows; over it the trip shim answers the site interpreted and
        // the OVER jump skips the hop. The walks are manual: the gate's
        // OVER names no role the shared fill spell covers.
        let gate_start = self.paste_simple(stencil::REC_GATE);
        let gate_len = stencil::TABLE[stencil::REC_GATE].len;
        for hole in stencil::TABLE[stencil::REC_GATE].holes {
            let at = gate_start + hole.at as usize;
            match hole.kind {
                HoleKind::Slot { scaled } => {
                    let slot = operand(
                        // the trap arm's payload rides the destination
                        // slot again, the shim's payload word the record
                        // forwards
                        &[
                            (Role::Dst, dst_slot),
                            (Role::SpanBase, self.rec),
                            (Role::Payload, dst_slot),
                        ],
                        hole.role,
                        stencil::REC_GATE,
                    );
                    self.values.push((at, slot_word(slot, scaled)));
                },
                HoleKind::Imm => {
                    let value = operand(
                        &[
                            (Role::Bound, ds_abi::word1::REC_DEPTH_BOUND),
                            (Role::Shim, shim_offset(ds_abi::word1::ctx::REC_TRIP)),
                            (Role::Count, packed),
                            (Role::Pc, u64::from(pc)),
                            (Role::Fn, u64::from(self.func)),
                        ],
                        hole.role,
                        stencil::REC_GATE,
                    );
                    self.values.push((at, value));
                },
                HoleKind::Tgt => match hole.role {
                    Role::Exit => self.exits.push(at),
                    Role::Over => self.pending_overs.push(at),
                    _ => unreachable!("the gate holds one target hole per role"),
                },
                HoleKind::Alt => self.nexts.push((at, gate_start + gate_len)),
            }
        }
        let hop_start = self.paste_simple(stencil::REC_HOP);
        let hop_len = stencil::TABLE[stencil::REC_HOP].len;
        for hole in stencil::TABLE[stencil::REC_HOP].holes {
            let at = hop_start + hole.at as usize;
            match hole.kind {
                HoleKind::Slot { scaled } => {
                    let slot = operand(
                        &[(Role::Dst, dst_slot), (Role::SpanBase, self.rec)],
                        hole.role,
                        stencil::REC_HOP,
                    );
                    self.values.push((at, slot_word(slot, scaled)));
                },
                HoleKind::Imm if hole.role == Role::Entry => {
                    // the body past this page's own entry, resolved after
                    // the layout like the tail transfer's target: the
                    // callee skips its own entry, whose clears the hop
                    // performed into the child's record and whose counter
                    // clear would erase the depth the gate reads
                    self.tail_jumps.push((at, self.func));
                },
                HoleKind::Imm => {
                    // the child's boundary word: the slot index when this
                    // body carries the frame boundary bracket (the hop
                    // serves the mark the skipped entry pastes), the
                    // sentinel where it does not (the hop's guard skips
                    // the mark call)
                    let boundary = self.boundary.map_or(u64::MAX, |(word, _)| {
                        u64::try_from(word).expect("a scratch index fits u64")
                    });
                    let value = operand(
                        &[
                            (Role::Count, count),
                            (Role::AnswerAt, answer_at),
                            (Role::Pc, u64::from(pc)),
                            (Role::Fn, u64::from(self.func)),
                            (Role::Shim, shim_offset(ds_abi::word1::ctx::ARENA_MARK)),
                            (Role::Boundary, boundary),
                        ],
                        hole.role,
                        stencil::REC_HOP,
                    );
                    self.values.push((at, value));
                },
                HoleKind::Tgt => self.exits.push(at),
                HoleKind::Alt => self.nexts.push((at, hop_start + hop_len)),
            }
        }
        let over = self
            .pending_overs
            .pop()
            .expect("the gate holds one OVER hole");
        self.overs.push((over, gate_start + gate_len + hop_len));
    }

    /// A tail site's argument copy-down: the callee reads its parameters
    /// at the array's lowest words, this page's own slot indices (both
    /// pages address the array base plus the index). A source vreg can
    /// anchor at one of those words itself — the block parameters do — so
    /// the copy parks every argument in the staging window past every
    /// vreg first and only then moves them down.
    /// The boundary bracket's entry mark: the shim answers the packed
    /// frame-entry cursor into the reserved word, the bits every clean
    /// exit's restore reads and every hop into this body re-serves.
    fn paste_boundary_mark(&mut self) {
        let Some((word, pc)) = self.boundary else {
            return;
        };
        self.paste_trap(stencil::ARENA_MARK, &[(Role::Dst, word)], &[
            (Role::Shim, shim_offset(ds_abi::word1::ctx::ARENA_MARK)),
            (Role::Pc, pc),
            (Role::Fn, u64::from(self.func)),
        ]);
    }

    /// The boundary bracket's restore: the shim rewinds the arena to the
    /// entry cursor the mark holds — the frame close tier 1's lazy mark
    /// pops, moved to the ret door and the uop tail transfer. The trap
    /// arm is the corrupted-word class only: an honest page's cursor
    /// never sits below its own entry mark, and the enclosing marks the
    /// floor reads never rise above it.
    fn paste_boundary_restore(&mut self) {
        let Some((word, pc)) = self.boundary else {
            return;
        };
        self.paste_trap(stencil::ARENA_RESTORE, &[(Role::Lhs, word)], &[
            (Role::Shim, shim_offset(ds_abi::word1::ctx::ARENA_RESTORE)),
            (Role::Pc, pc),
            (Role::Fn, u64::from(self.func)),
        ]);
    }

    fn stage_tail_arguments(&mut self, args: &[Vreg]) {
        for (index, &arg) in args.iter().enumerate() {
            let src = self.scratch_of[arg.0 as usize];
            self.paste_slots(stencil::MOVE, &[
                (Role::Dst, self.staging + index),
                (Role::Lhs, src),
            ]);
        }
        for index in 0..args.len() {
            self.paste_slots(stencil::MOVE, &[
                (Role::Dst, index),
                (Role::Lhs, self.staging + index),
            ]);
        }
    }

    /// The covered row's call-out paste: the row's shim slot rides the
    /// context's per-row table, the operand words pass in the shim
    /// class's two registers, and the answer words land in the overlay
    /// the shim writes through. The payload word rides its own hole (the
    /// trap arm's spelling, the destination slot again), so no address
    /// constant lives across the shim call — a constant live across it
    /// would sit in a callee-saved register, whose save the terminal
    /// computed gotos drop.
    fn paste_callout(&mut self, slot: usize, base: usize, lhs: usize, rhs: usize, pc: u32) {
        self.paste_trap(
            stencil::NATIVE_CALL,
            &[
                (Role::Dst, base),
                (Role::Lhs, lhs),
                (Role::Rhs, rhs),
                (Role::Payload, base),
            ],
            &[
                (
                    Role::Shim,
                    u64::try_from(slot * 8).expect("a byte offset fits u64"),
                ),
                (Role::Pc, u64::from(pc)),
                (Role::Fn, u64::from(self.func)),
            ],
        );
    }

    /// The covered window row's call-out paste: the staged words park
    /// into the window's consecutive words first (the sources are vreg
    /// words, the window past every vreg word, so the copies cannot
    /// interfere), the kinds word the sites pass packed trails them, and
    /// the stencil passes the window's base address and the staged word
    /// count through the shim class's registers. The payload word rides
    /// its own hole (the destination slot again), so no address constant
    /// lives across the shim call — a constant live across it would sit
    /// in a callee-saved register, whose save the terminal computed
    /// gotos drop.
    fn paste_span_callout(&mut self, index: u32, args: &[Vreg], dst: usize, pc: u32) {
        for (at, v) in args.iter().enumerate() {
            let src = self.scratch_of[v.0 as usize];
            self.paste_slots(stencil::MOVE, &[
                (Role::Dst, self.span + at),
                (Role::Lhs, src),
            ]);
        }
        let kinds = self.span_kinds[self.span_kinds_at];
        self.span_kinds_at += 1;
        self.paste_imm(stencil::LOAD_I64, self.span + args.len(), kinds);
        let slot = ds_abi::word1::native_call::slot(index)
            .expect("the call sites checked the row's coverage");
        self.paste_trap(
            stencil::NATIVE_CALL_SPAN,
            &[
                (Role::Dst, dst),
                (Role::SpanBase, self.span),
                (Role::Payload, dst),
            ],
            &[
                (
                    Role::Shim,
                    u64::try_from(slot * 8).expect("a byte offset fits u64"),
                ),
                (Role::Imm, args.len() as u64),
                (Role::Pc, u64::from(pc)),
                (Role::Fn, u64::from(self.func)),
            ],
        );
    }

    /// The covered generic row's re-entry paste: the staged words (the
    /// real arguments, then the evidence words) park into the window's
    /// consecutive words first (the sources are vreg words, the window
    /// past every vreg word, so the copies cannot interfere), the kinds
    /// word the sites pass packed trails them, and the stencil passes the
    /// window's base address plus the packed site immediate — the staged
    /// word count in the low half, the answer's overlay width in the high
    /// half — through the shim class's registers. The payload word rides
    /// its own hole (the destination slot again), so no address constant
    /// lives across the shim call — a constant live across it would sit in
    /// a callee-saved register, whose save the terminal computed gotos
    /// drop.
    fn paste_generic_callout(
        &mut self,
        index: u32,
        staged: &[Vreg],
        dst: usize,
        width: usize,
        pc: u32,
    ) {
        for (at, v) in staged.iter().enumerate() {
            let src = self.scratch_of[v.0 as usize];
            self.paste_slots(stencil::MOVE, &[
                (Role::Dst, self.generic + at),
                (Role::Lhs, src),
            ]);
        }
        let kinds = self.generic_kinds[self.generic_kinds_at];
        self.generic_kinds_at += 1;
        self.paste_imm(stencil::LOAD_I64, self.generic + staged.len(), kinds);
        let slot = ds_abi::word1::generic_call::slot(index)
            .expect("the call sites checked the row's coverage");
        let packed = staged.len() as u64 | ((width as u64) << 32);
        self.paste_trap(
            stencil::GENERIC_CALL,
            &[
                (Role::Dst, dst),
                (Role::SpanBase, self.generic),
                (Role::Payload, dst),
            ],
            &[
                (
                    Role::Shim,
                    u64::try_from(slot * 8).expect("a byte offset fits u64"),
                ),
                (Role::Imm, packed),
                (Role::Pc, u64::from(pc)),
                (Role::Fn, u64::from(self.func)),
            ],
        );
    }

    /// A domain-carrying concat's paste: the two operand words and the
    /// site's domain byte park into the window's consecutive words (the
    /// sources are vreg words, the window past every vreg word, so the
    /// copies cannot interfere; the byte is the immediate the load paste
    /// writes), and the stencil passes the window's base address where
    /// the other shims take an operand word, the answer landing in the
    /// destination slot the shim writes through.
    fn domain_window(&mut self, lhs: Vreg, rhs: Vreg, dst: usize, pc: u32, shim_at: usize) {
        use stencil::{LOAD_I64, MOVE, STRCAT_DOMAIN};
        let lhs_slot = self.scratch_of[lhs.0 as usize];
        let rhs_slot = self.scratch_of[rhs.0 as usize];
        self.paste_slots(MOVE, &[(Role::Dst, self.win), (Role::Lhs, lhs_slot)]);
        self.paste_slots(MOVE, &[(Role::Dst, self.win + 1), (Role::Lhs, rhs_slot)]);
        let domains =
            u64::from(self.arena[lhs.0 as usize]) | (u64::from(self.arena[rhs.0 as usize]) << 1);
        self.paste_imm(LOAD_I64, self.win + 2, domains);
        self.paste_trap(
            STRCAT_DOMAIN,
            &[
                (Role::Dst, dst),
                (Role::SpanBase, self.win),
                (Role::Payload, dst),
            ],
            &[
                (
                    Role::Shim,
                    u64::try_from(shim_at * 8).expect("a byte offset fits u64"),
                ),
                (Role::Pc, u64::from(pc)),
                (Role::Fn, u64::from(self.func)),
            ],
        );
    }

    /// One covered generic call site: the answer overlay's words must sit
    /// in one run — the shim marshals the answer's words contiguously from
    /// the run's base, and the check names the drift instead of trusting
    /// it (the lowering defines the registers together, the scratch map
    /// assigns consecutive fresh words) — and the staged run (the real
    /// arguments, then the evidence words) parks before the paste.
    fn generic_call_site(
        &mut self,
        index: u32,
        dsts: &[Vreg],
        args: &[Vreg],
        evidence: &[Vreg],
        pc: u32,
    ) -> Result<(), Refused> {
        let base = self.scratch_of[dsts[0].0 as usize];
        for (at, v) in dsts.iter().enumerate() {
            if self.scratch_of[v.0 as usize] != base + at {
                return Err(Refused::AnswerShape);
            }
        }
        let mut staged = Vec::with_capacity(args.len() + evidence.len());
        staged.extend_from_slice(args);
        staged.extend_from_slice(evidence);
        self.paste_generic_callout(index, &staged, base, dsts.len(), pc);
        Ok(())
    }

    /// One dynamic callable-call site: the answer overlay's words must
    /// sit in one run (the shim marshals contiguously from the run's
    /// base, the same check the generic site runs), and the staged run —
    /// the callee word first, then the arguments — parks before the
    /// paste with the trailing kinds word (the callee word's kind at
    /// nibble 0). The packed immediate carries the staged word count in
    /// its low half and the answer width in its high half, the generic
    /// call-out's own shape.
    fn calls_site(
        &mut self,
        callee: Vreg,
        args: &[Vreg],
        dsts: &[Vreg],
        pc: u32,
    ) -> Result<(), Refused> {
        let base = self.scratch_of[dsts[0].0 as usize];
        for (at, v) in dsts.iter().enumerate() {
            if self.scratch_of[v.0 as usize] != base + at {
                return Err(Refused::AnswerShape);
            }
        }
        let staged: Vec<Vreg> = std::iter::once(callee)
            .chain(args.iter().copied())
            .collect();
        for (at, v) in staged.iter().enumerate() {
            let src = self.scratch_of[v.0 as usize];
            self.paste_slots(stencil::MOVE, &[
                (Role::Dst, self.calls + at),
                (Role::Lhs, src),
            ]);
        }
        let kinds = self.calls_kinds[self.calls_kinds_at];
        self.calls_kinds_at += 1;
        self.paste_imm(stencil::LOAD_I64, self.calls + staged.len(), kinds);
        let packed = staged.len() as u64 | ((dsts.len() as u64) << 32);
        self.paste_trap(
            stencil::GENERIC_CALL,
            &[
                (Role::Dst, base),
                (Role::SpanBase, self.calls),
                (Role::Payload, base),
            ],
            &[
                (
                    Role::Shim,
                    u64::try_from(ds_abi::word1::ctx::CALLS_TRIP * 8)
                        .expect("a byte offset fits u64"),
                ),
                (Role::Imm, packed),
                (Role::Pc, u64::from(pc)),
                (Role::Fn, u64::from(self.func)),
            ],
        );
        Ok(())
    }

    /// One covered native call site: the answer words land in the
    /// destination run the shim writes through; a window row parks its
    /// staged words first, a register row passes its two words directly.
    fn native_call_site(
        &mut self,
        index: u32,
        dst: Vreg,
        args: &[Vreg],
        pc: u32,
    ) -> Result<(), Refused> {
        let Some(slot) = ds_abi::word1::native_call::slot(index) else {
            return Err(Refused::Instruction);
        };
        let dst = self.scratch_of[dst.0 as usize];
        // the builtin call rides the interpreter's OP_CALL boundary, so
        // the boundary's fires door runs before the call-out pastes
        self.paste_fires_door(pc);
        if ds_abi::word1::native_call::window_row(index) {
            self.paste_span_callout(index, args, dst, pc);
        } else {
            self.paste_callout(
                slot,
                dst,
                args.first().map_or(0, |v| self.scratch_of[v.0 as usize]),
                args.get(1).map_or(0, |v| self.scratch_of[v.0 as usize]),
                pc,
            );
        }
        Ok(())
    }

    /// One covered platform call site: the register class alone (the
    /// covered list admits no window row), the routing shim reading the
    /// installed platform's table entry through the context's platform
    /// face.
    fn platform_call_site(
        &mut self,
        index: u32,
        dst: Vreg,
        args: &[Vreg],
        pc: u32,
    ) -> Result<(), Refused> {
        let Some(slot) = ds_abi::word1::platform_call::slot(index) else {
            return Err(Refused::Instruction);
        };
        let dst = self.scratch_of[dst.0 as usize];
        // the platform op rides the interpreter's OP_CALL boundary, so
        // the boundary's fires door runs before the call-out pastes
        self.paste_fires_door(pc);
        self.paste_callout(
            slot,
            dst,
            args.first().map_or(0, |v| self.scratch_of[v.0 as usize]),
            args.get(1).map_or(0, |v| self.scratch_of[v.0 as usize]),
            pc,
        );
        Ok(())
    }

    // the body is the instruction set's own arms, one to one — the size
    // is the set's, not a refactor smell
    #[allow(clippy::too_many_lines)]
    fn ins(&mut self, ins: &Ins) -> Result<(), Refused> {
        use stencil::*;
        match *ins {
            Ins::LoadI64 { dst, imm } => {
                self.paste_imm(
                    LOAD_I64,
                    self.scratch_of[dst.0 as usize],
                    imm.cast_unsigned(),
                );
            },
            Ins::LoadF64 { dst, imm } => {
                self.paste_imm(LOAD_F64, self.scratch_of[dst.0 as usize], imm.to_bits());
            },
            Ins::LoadBool { dst, imm } => {
                self.paste_imm(LOAD_BOOL, self.scratch_of[dst.0 as usize], u64::from(imm));
            },
            Ins::LoadZero { dst } => {
                self.paste_imm(LOAD_ZERO, self.scratch_of[dst.0 as usize], 0);
            },
            Ins::Binary {
                dst,
                op,
                lhs,
                rhs,
                pc,
            } => {
                // a mixed-domain concat parks its operands and the site's
                // domain byte into the window and rides the domain shim:
                // the lowered-proved counted pair keeps STRCAT's own paste
                if matches!(op, Bin::StrCat)
                    && (self.arena[lhs.0 as usize] || self.arena[rhs.0 as usize])
                {
                    let dst = self.scratch_of[dst.0 as usize];
                    self.domain_window(lhs, rhs, dst, pc, ds_abi::word1::ctx::STRCAT_DOMAIN);
                    return Ok(());
                }
                let (dst, lhs, rhs) = (
                    self.scratch_of[dst.0 as usize],
                    self.scratch_of[lhs.0 as usize],
                    self.scratch_of[rhs.0 as usize],
                );
                let id = stencil_of(op);
                if CHECKED[id] {
                    // the manifest's checked rows carry the trap report
                    // words — the trapping word's stream pc and the
                    // owning function's index — and exit the page through
                    // their own trap arms; the string trio also names the
                    // one shim its op reaches through the context's table
                    let mut imms =
                        Vec::from([(Role::Pc, u64::from(pc)), (Role::Fn, u64::from(self.func))]);
                    if matches!(op, Bin::EqStr | Bin::NeqStr | Bin::StrCat) {
                        let at = match op {
                            Bin::EqStr => ds_abi::word1::ctx::EQ_STR,
                            Bin::NeqStr => ds_abi::word1::ctx::NEQ_STR,
                            _ => ds_abi::word1::ctx::STR_CAT,
                        };
                        imms.push((
                            Role::Shim,
                            u64::try_from(at * 8).expect("a byte offset fits u64"),
                        ));
                    }
                    self.paste_trap(
                        id,
                        &[(Role::Dst, dst), (Role::Lhs, lhs), (Role::Rhs, rhs)],
                        &imms,
                    );
                } else {
                    self.paste_slots(id, &[(Role::Dst, dst), (Role::Lhs, lhs), (Role::Rhs, rhs)]);
                }
            },
            Ins::TagNew { dst, tag } => {
                self.paste_imm(TAG_NEW, self.scratch_of[dst.0 as usize], u64::from(tag));
            },
            Ins::TagTest { dst, src, tag } | Ins::TagTestNot { dst, src, tag } => {
                let id =
                    if matches!(ins, Ins::TagTestNot { .. }) { TAG_TEST_NOT } else { TAG_TEST };
                let (dst, src) = (
                    self.scratch_of[dst.0 as usize],
                    self.scratch_of[src.0 as usize],
                );
                let start = self.paste_simple(id);
                self.fill(id, start, &[(Role::Dst, dst), (Role::Lhs, src)], &[(
                    Role::Imm,
                    u64::from(tag),
                )]);
            },
            Ins::Cvt { dst, op, src, pc } => {
                let (dst, src) = (
                    self.scratch_of[dst.0 as usize],
                    self.scratch_of[src.0 as usize],
                );
                match op {
                    Cvt::I2F => {
                        self.paste_slots(I2F, &[(Role::Dst, dst), (Role::Lhs, src)]);
                    },
                    Cvt::F2I => {
                        self.paste_trap(F2I, &[(Role::Dst, dst), (Role::Lhs, src)], &[
                            (Role::Pc, u64::from(pc)),
                            (Role::Fn, u64::from(self.func)),
                        ]);
                    },
                }
            },
            Ins::Call {
                callee: Callee::Uop(at),
                ref args,
                pc,
                tail: true,
                ..
            } => {
                // a self transfer's hop is a taken edge of this frame: no
                // entry runs to reset the counter or serve the cadence, so
                // the door rides the hop, the same unconditional
                // observation the interpreted tail transfer runs. A
                // cross-page hop rides the callee's own entry and edges.
                if at == self.func {
                    self.paste_stop_door(pc, None);
                }
                // the pairing rule: tier 1 closes the frame at the uop
                // transfer door, before the callee enters, so the boundary
                // restore rides ahead of the staging and the callee's own
                // boundary word (when its page carries the bracket) takes
                // the mark the skipped entry would have pasted — the
                // cursor here is its entry cursor, no allocation between
                let callee_boundary = if at == self.func {
                    self.boundary.map(|(word, _)| word)
                } else {
                    self.links[at as usize]
                        .and_then(|link| link.boundary)
                        .map(usize::from)
                };
                if self.boundary.is_some() {
                    self.paste_boundary_restore();
                }
                if let Some(slot) = callee_boundary {
                    self.paste_trap(ARENA_MARK, &[(Role::Dst, slot)], &[
                        (Role::Shim, shim_offset(ds_abi::word1::ctx::ARENA_MARK)),
                        (Role::Pc, u64::from(pc)),
                        (Role::Fn, u64::from(self.func)),
                    ]);
                }
                // the hop counts into the frame it reuses
                self.paste_simple(TAIL_COUNT);
                self.stage_tail_arguments(args);
                // the transfer jumps into the callee's body past its
                // entry stencil: the entry pair is this page's own (the
                // shared scratch base and this page's answer address), so
                // the callee's returns answer this page's caller, and the
                // words the skipped entry clears cannot be stale at a live
                // transfer — the only writers exit the page
                let start = self.paste_simple(JMP);
                for hole in TABLE[JMP].holes {
                    match hole.kind {
                        HoleKind::Tgt => {
                            self.tail_jumps.push((start + hole.at as usize, at));
                        },
                        _ => unreachable!("the transfer stencil holds one target hole"),
                    }
                }
            },
            Ins::Call {
                dst,
                callee: Callee::Uop(at),
                ref args,
                pc,
                tail: false,
            } if self.guarded && at == self.func => {
                // the guarded self-call: the gate tests the frame's hop
                // count against the bound, the hop takes the call onto a
                // fresh frame below it, the trip arm answers interpreted
                self.paste_rec_call(dst, args, pc);
            },
            Ins::Call {
                dst,
                callee: Callee::Uop(at),
                ref args,
                pc,
                tail: false,
            } => {
                let dst_slot = self.scratch_of[dst.0 as usize];
                self.paste_uop_call(at, args, dst_slot, pc)?;
            },
            // the span answer's page-to-page call: the staged arguments
            // ride the same region, the head word rides the call
            // restore's copy into the site's first overlay register, and
            // words 1.. move from the window's answer run into theirs —
            // the callee's span answer writing through the answer address
            // the entry pair leaves standing
            Ins::CallSpan {
                ref dsts,
                callee: Callee::Uop(at),
                ref args,
                pc,
            } => {
                let base = self.scratch_of[dsts[0].0 as usize];
                self.paste_uop_call(at, args, base, pc)?;
                for (at, v) in dsts.iter().enumerate().skip(1) {
                    let src = self.scratch_of[v.0 as usize];
                    self.paste_slots(MOVE, &[(Role::Dst, src), (Role::Lhs, self.answer + at)]);
                }
            },
            Ins::Call {
                dst,
                callee: Callee::Native(index),
                ref args,
                pc,
                tail: false,
            } => {
                self.native_call_site(index, dst, args, pc)?;
            },
            // the tail transfer to a covered native row: the hop counts
            // into the frame it reuses, then the register call-out pastes.
            // The callee returns to this page — the native's body ends,
            // unlike the uop hop's jump — and the answer word sits in the
            // destination slot, the block's own return (the trailing-tail
            // term the lowering emitted) answering the page with it
            Ins::Call {
                dst,
                callee: Callee::Native(index),
                ref args,
                pc,
                tail: true,
            } => {
                self.paste_simple(TAIL_COUNT);
                self.native_call_site(index, dst, args, pc)?;
            },
            // the covered platform row's plain call: the same register
            // call-out the builtin rows ride, the shim reading the
            // installed platform's table entry
            Ins::Call {
                dst,
                callee: Callee::Platform(index),
                ref args,
                pc,
                tail: false,
            } => {
                self.platform_call_site(index, dst, args, pc)?;
            },
            // the tail transfer to a covered platform row: the kernel
            // mains' exit — the std println tail transfer — riding the
            // same hop count and register call-out the builtin tail
            // does, the block's own return answering the page
            Ins::Call {
                dst,
                callee: Callee::Platform(index),
                ref args,
                pc,
                tail: true,
            } => {
                self.paste_simple(TAIL_COUNT);
                self.platform_call_site(index, dst, args, pc)?;
            },
            Ins::CallSpan {
                ref dsts,
                callee: Callee::Native(index),
                ref args,
                pc,
            } => {
                // the span answer's call-out: the shim writes the
                // answer words contiguously from the run's base, so the
                // overlay registers must sit in one run — the lowering
                // defines them together and the scratch map assigns
                // consecutive words to consecutive fresh vregs; the
                // check names the drift instead of trusting it. A window
                // row parks its staged words first (the checked and
                // fallible rows whose operand lists the two registers
                // cannot carry), the register rows pass their two words
                // directly.
                if ds_abi::word1::native_call::slot(index).is_none() {
                    return Err(Refused::Instruction);
                }
                let base = self.scratch_of[dsts[0].0 as usize];
                for (at, v) in dsts.iter().enumerate() {
                    if self.scratch_of[v.0 as usize] != base + at {
                        return Err(Refused::AnswerShape);
                    }
                }
                if ds_abi::word1::native_call::window_row(index) {
                    self.paste_span_callout(index, args, base, pc);
                } else {
                    let slot = ds_abi::word1::native_call::slot(index)
                        .expect("the coverage check ran above");
                    self.paste_callout(
                        slot,
                        base,
                        args.first().map_or(0, |v| self.scratch_of[v.0 as usize]),
                        args.get(1).map_or(0, |v| self.scratch_of[v.0 as usize]),
                        pc,
                    );
                }
            },
            Ins::CallGeneric {
                ref dsts,
                callee: Callee::GenericNative(index),
                ref args,
                ref evidence,
                pc,
                tail: false,
            } => {
                self.generic_call_site(index, dsts, args, evidence, pc)?;
            },
            // an evidence-free generic row (the ord pair) answers one word,
            // so the lowering spells it `Ins::Call` — the same site shape,
            // the row's staging and kinds the pre-pass already checked
            Ins::Call {
                dst,
                callee: Callee::GenericNative(index),
                ref args,
                pc,
                tail: false,
            } => {
                self.generic_call_site(index, &[dst], args, &[], pc)?;
            },
            Ins::LoadStr {
                dst,
                pool,
                claim,
                pc,
            } => {
                // both intern shapes ride the one row: the SHIM hole
                // names the op — the borrow intern for a borrowed load,
                // the claiming intern (the claim entered on the running
                // fiber's ledger row) for a claiming one, whose count the
                // page's own placed decs release
                self.paste_trap(
                    KSTR_INTERN,
                    &[(Role::Dst, self.scratch_of[dst.0 as usize])],
                    &[
                        (Role::Kidx, u64::from(pool)),
                        (
                            Role::Shim,
                            shim_offset(if claim {
                                ds_abi::word1::ctx::INTERN
                            } else {
                                ds_abi::word1::ctx::INTERN_BORROW
                            }),
                        ),
                        (Role::Pc, u64::from(pc)),
                        (Role::Fn, u64::from(self.func)),
                    ],
                );
            },
            Ins::Rc { op, src, pc } => {
                // the count move: the operand register's kind is the
                // pre-pass's `Ref`, so its word is the counted word the
                // shim routes by owner — the same face tier 1's routed
                // inc/dec runs, and the same version the lowering handed
                // every other operand. The shim answers no result word:
                // the count effect is the whole op, the trap arm carrying
                // the payload the shim left in the answer word.
                let (slot, shim_at, id) = match op {
                    ds_abi::RcOp::Inc { .. } => (
                        self.scratch_of[src.0 as usize],
                        ds_abi::word1::ctx::RC_INC,
                        RC_INC,
                    ),
                    ds_abi::RcOp::Dec { .. } => (
                        self.scratch_of[src.0 as usize],
                        ds_abi::word1::ctx::RC_DEC,
                        RC_DEC,
                    ),
                };
                self.paste_trap(id, &[(Role::Lhs, slot)], &[
                    (Role::Shim, shim_offset(shim_at)),
                    (Role::Pc, u64::from(pc)),
                    (Role::Fn, u64::from(self.func)),
                ]);
            },
            // the loop-head mark: the shim answers the packed cursor and
            // the mark word keeps the bits the paired restore reads. The
            // cursor read and the pack ride the shim, so the paste is the
            // checked calling shape alone
            Ins::ArenaMark { dst, pc } => {
                self.paste_trap(
                    ARENA_MARK,
                    &[(Role::Dst, self.scratch_of[dst.0 as usize])],
                    &[
                        (Role::Shim, shim_offset(ds_abi::word1::ctx::ARENA_MARK)),
                        (Role::Pc, u64::from(pc)),
                        (Role::Fn, u64::from(self.func)),
                    ],
                );
            },
            // the back-edge restore: the cursor word rides the shim, the
            // reclamation the whole op, the trap arm carrying a misuse
            // class the shim left in the answer word
            Ins::ArenaRestore { src, pc } => {
                self.paste_trap(
                    ARENA_RESTORE,
                    &[(Role::Lhs, self.scratch_of[src.0 as usize])],
                    &[
                        (Role::Shim, shim_offset(ds_abi::word1::ctx::ARENA_RESTORE)),
                        (Role::Pc, u64::from(pc)),
                        (Role::Fn, u64::from(self.func)),
                    ],
                );
            },
            // the designated temporary: the shim joins the operands'
            // bytes into the running fiber's arena and answers the packed
            // handle. The domain bits name each operand's home, riding
            // the parked window's trailing word. A loop-bracketed site's
            // word dies at the back-edge restore; an unbracketed site
            // allocates frame-level, and the page's boundary bracket
            // (the entry mark and the exit restores) serves the frame
            // close tier 1's lazy mark rides
            Ins::ArenaConcat {
                dst,
                lhs,
                rhs,
                pc,
                bracketed: _,
            } => {
                let dst = self.scratch_of[dst.0 as usize];
                self.domain_window(lhs, rhs, dst, pc, ds_abi::word1::ctx::STRCAT_ARENA);
            },
            Ins::LoadFunc { dst, func } => {
                // the callable word's baked mint: the module install id in
                // the high half, the function-table index in the low half
                // — the word tier 1's own mint answers while this row
                // stands current, and the callable-word resolver's owner
                // path reads it in this row's table
                #[allow(clippy::cast_possible_truncation)]
                let word = (u64::from(self.module_id) << 32) | u64::from(func);
                self.paste_imm(LOAD_I64, self.scratch_of[dst.0 as usize], word);
            },
            // the construction: the header and the capture block park
            // into the window's consecutive words (the sources are vreg
            // words, the window past every vreg word, so the copies
            // cannot interfere), the kinds word the site passes packed
            // trails them, and the shim allocates the object off the
            // window — the answer word the fresh closure's Ref, the trap
            // arm carrying a payload the shim left in the destination
            // word
            Ins::ClosureNew {
                dst,
                func,
                ref caps,
                pc,
            } => {
                let dst = self.scratch_of[dst.0 as usize];
                self.paste_slots(MOVE, &[
                    (Role::Dst, self.closure),
                    (Role::Lhs, self.scratch_of[func.0 as usize]),
                ]);
                for (at, v) in caps.iter().enumerate() {
                    self.paste_slots(MOVE, &[
                        (Role::Dst, self.closure + 1 + at),
                        (Role::Lhs, self.scratch_of[v.0 as usize]),
                    ]);
                }
                let kinds = self.closure_kinds[self.closure_kinds_at];
                self.closure_kinds_at += 1;
                self.paste_imm(LOAD_I64, self.closure + 1 + caps.len(), kinds);
                self.paste_trap(
                    CLOSURE_NEW,
                    &[
                        (Role::Dst, dst),
                        (Role::SpanBase, self.closure),
                        (Role::Payload, dst),
                    ],
                    &[
                        (Role::Shim, shim_offset(ds_abi::word1::ctx::CLOSURE_NEW)),
                        (Role::Imm, caps.len() as u64),
                        (Role::Pc, u64::from(pc)),
                        (Role::Fn, u64::from(self.func)),
                    ],
                );
            },
            // the span-answer platform row's call-out: the fallible
            // world ops answer the honest two-word tag span, the shim
            // writing the words contiguously from the destination run's
            // base — the same one-run check the native span answers
            // keep, the register paste the two fixed operands ride
            Ins::CallSpan {
                ref dsts,
                callee: Callee::Platform(index),
                ref args,
                pc,
            } => {
                if ds_abi::word1::platform_call::slot(index).is_none() {
                    return Err(Refused::Instruction);
                }
                let base = self.scratch_of[dsts[0].0 as usize];
                for (at, v) in dsts.iter().enumerate() {
                    if self.scratch_of[v.0 as usize] != base + at {
                        return Err(Refused::AnswerShape);
                    }
                }
                let slot = ds_abi::word1::platform_call::slot(index)
                    .expect("the coverage check ran above");
                self.paste_callout(
                    slot,
                    base,
                    args.first().map_or(0, |v| self.scratch_of[v.0 as usize]),
                    args.get(1).map_or(0, |v| self.scratch_of[v.0 as usize]),
                    pc,
                );
            },
            // a CALLTG site answers through a boundary return, and a
            // callable-word callee (a user dispatch site) transfers like
            // a CALL — all other shapes stay the interpreter's
            Ins::Call {
                callee: Callee::GenericNative(_),
                ..
            }
            | Ins::CallGeneric { .. }
            | Ins::CallSpan { .. }
            | Ins::ErrMark => return Err(Refused::Instruction),
            // the dynamic callable-call site: the callee word and the
            // staged arguments park into the window with the trailing
            // kinds word, and the trip shim resolves the word by its
            // kind and drives the callee through the hosted seam, the
            // answer marshaling over the site's overlay run
            Ins::Calls {
                callee,
                ref args,
                ref dsts,
                pc,
            } => {
                self.calls_site(callee, args, dsts, pc)?;
            },
        }
        Ok(())
    }
}

/// One hole's operand, looked up by role: the paste names its operands,
/// so the manifest's declaration order carries no meaning at patch time.
#[cfg(ds_jit_stencil_target)]
fn operand<T: Copy>(values: &[(Role, T)], role: Role, id: usize) -> T {
    values
        .iter()
        .find_map(|(name, value)| (*name == role).then_some(*value))
        .unwrap_or_else(|| panic!("stencil {id}: the paste supplies no {role:?} hole"))
}

/// A context-table word's byte offset: the hole patches the addressing's
/// exact immediate.
#[cfg(ds_jit_stencil_target)]
fn shim_offset(at: usize) -> u64 {
    u64::try_from(at * 8).expect("a byte offset fits u64")
}

/// The scratch word a slot hole patches: the addressing carries the byte
/// scale when the stencil's immediate already holds `8 * index`. Every
/// index shifts past the trap record words at the array's base, the one
/// place the shift lives.
#[cfg(ds_jit_stencil_target)]
fn slot_word(slot: usize, scaled: bool) -> u64 {
    let at = (slot + TRAP_WORDS) as u64;
    if scaled { at * 8 } else { at }
}

/// The covered binary operations, one stencil each: the match names
/// every variant, so a new `Bin` lands only with its row.
#[cfg(ds_jit_stencil_target)]
fn stencil_of(op: Bin) -> usize {
    use stencil::*;
    match op {
        Bin::WrapAddI64 => WRAP_ADD,
        Bin::WrapSubI64 => WRAP_SUB,
        Bin::WrapMulI64 => WRAP_MUL,
        Bin::BitAndI64 => BIT_AND,
        Bin::BitXorI64 => BIT_XOR,
        Bin::BitOrI64 => BIT_OR,
        Bin::AddF64 => FADD,
        Bin::SubF64 => FSUB,
        Bin::MulF64 => FMUL,
        Bin::DivF64 => FDIV,
        Bin::EqI64 => EQ_I64,
        Bin::NeqI64 => NEQ_I64,
        Bin::LtI64 => LT_I64,
        Bin::LeI64 => LE_I64,
        Bin::GtI64 => GT_I64,
        Bin::GeI64 => GE_I64,
        Bin::EqF64 => EQ_F64_BITS,
        Bin::NeqF64 => NEQ_F64_BITS,
        Bin::LtF64 => LT_F64,
        Bin::LeF64 => LE_F64,
        Bin::GtF64 => GT_F64,
        Bin::GeF64 => GE_F64,
        Bin::EqBool => EQ_BOOL,
        Bin::NeqBool => NEQ_BOOL,
        Bin::AddI64 => ADD_I64,
        Bin::SubI64 => SUB_I64,
        Bin::MulI64 => MUL_I64,
        Bin::DivI64 => DIV_I64,
        Bin::ModI64 => MOD_I64,
        Bin::ShlI64 => SHL_I64,
        Bin::ShrI64 => SHR_I64,
        Bin::EqStr => EQ_STR,
        Bin::NeqStr => NEQ_STR,
        Bin::StrCat => STR_CAT,
    }
}

/// The manifest and the writer agree on every row, a pin over the
/// build-generated table: the build refuses a row it would misread, and
/// these refuse a row the writer would never paste or patch out of bounds.
#[cfg(all(test, ds_jit_stencil_target))]
mod pins {
    use super::*;

    /// Every binary operation the SSA carries. A new variant either joins
    /// the writer's set or refuses, and this list with it.
    const BIN_OPS: [Bin; 34] = [
        Bin::AddI64,
        Bin::SubI64,
        Bin::MulI64,
        Bin::DivI64,
        Bin::ModI64,
        Bin::WrapAddI64,
        Bin::WrapSubI64,
        Bin::WrapMulI64,
        Bin::ShlI64,
        Bin::ShrI64,
        Bin::BitAndI64,
        Bin::BitXorI64,
        Bin::BitOrI64,
        Bin::AddF64,
        Bin::SubF64,
        Bin::MulF64,
        Bin::DivF64,
        Bin::EqI64,
        Bin::NeqI64,
        Bin::LtI64,
        Bin::GeI64,
        Bin::LeI64,
        Bin::GtI64,
        Bin::EqF64,
        Bin::NeqF64,
        Bin::LtF64,
        Bin::GeF64,
        Bin::LeF64,
        Bin::GtF64,
        Bin::EqBool,
        Bin::NeqBool,
        Bin::EqStr,
        Bin::NeqStr,
        Bin::StrCat,
    ];

    /// Every row is one the writer pastes: the emitter's structural
    /// pastes, the conversion arms, and the operation table together name
    /// the whole manifest. A row outside that set is dead weight no test
    /// can reach, so the paste never exercises it.
    #[test]
    fn every_stencil_row_is_reached() {
        if stencil::TABLE.is_empty() {
            // a degraded build ships the empty table: the manifest that
            // would disagree with the writer never compiled
            return;
        }
        let mut reached = vec![false; stencil::TABLE.len()];
        for id in [
            stencil::ENTRY,
            stencil::TAIL_COUNT,
            stencil::MOVE,
            stencil::LOAD_I64,
            stencil::LOAD_F64,
            stencil::LOAD_BOOL,
            stencil::LOAD_ZERO,
            stencil::TAG_NEW,
            stencil::TAG_TEST,
            stencil::TAG_TEST_NOT,
            stencil::I2F,
            stencil::F2I,
            stencil::JMP,
            stencil::JMPIF,
            stencil::RET_ONE,
            stencil::ANS_STORE,
            stencil::CALL,
            stencil::KSTR_INTERN,
            stencil::RC_INC,
            stencil::RC_DEC,
            stencil::STOP_DOOR,
            stencil::FIRES_DOOR,
            stencil::NATIVE_CALL,
            stencil::NATIVE_CALL_SPAN,
            stencil::GENERIC_CALL,
            stencil::TRAP_TAKE,
            stencil::TRAP_EXIT,
            stencil::ARENA_MARK,
            stencil::ARENA_RESTORE,
            stencil::STRCAT_DOMAIN,
            stencil::REC_GATE,
            stencil::REC_HOP,
            stencil::CLOSURE_NEW,
        ] {
            reached[id] = true;
        }
        for op in BIN_OPS {
            reached[stencil_of(op)] = true;
        }
        let missed: Vec<usize> = reached
            .iter()
            .enumerate()
            .filter_map(|(id, hit)| (!hit).then_some(id))
            .collect();
        assert!(
            missed.is_empty(),
            "the writer never pastes the manifest rows {missed:?}"
        );
        assert_eq!(stencil::CHECKED.len(), stencil::TABLE.len());
    }

    /// Every hole lies inside the bytes the paste copies: the writer
    /// patches the same offsets, so a hole past the pasted length would
    /// overwrite the next pasted stencil.
    #[test]
    fn every_hole_sits_inside_the_pasted_bytes() {
        for stencil in stencil::TABLE {
            for hole in stencil.holes {
                assert!(
                    hole.at as usize + 8 <= stencil.len,
                    "a hole at {} escapes the {} pasted bytes",
                    hole.at,
                    stencil.len
                );
            }
        }
    }
}
