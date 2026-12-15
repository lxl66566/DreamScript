//! The lowering from the dsmod v6 function record into the SSA.
//!
//! One [`ds_mod::Function`] lowers to one [`SsaFunction`]. The record is
//! already validated (canonical encodings, in-body jumps, pool kinds — the
//! loader's checks), so the lowering re-derives only structure: it decodes
//! the word stream once, cuts blocks at the jump targets and the
//! post-terminator leaders, and walks each block keeping the frame slots'
//! current registers. A slot write rebinds the register; `MOV` is nothing
//! but a rebinding and emits no instruction. A block that reaches its
//! successor without a jump falls through — the implicit edge is the
//! terminator.
//!
//! Word kinds follow the tier-1 contract exactly: a read demands its
//! operation's kind but accepts a `Raw` register (the staging word whose
//! kind the runtime checks), and a write admits per the slot's own rule —
//! the declared kind, `Raw` admitting everything, or the `Fn` slot's
//! callable-defaulted `Ref` pairing. A call's answer registers take the
//! callee's answer word kinds: the callee's own overlay slot kinds for a
//! module function, the builtin row's result shape for a native. Where a
//! row's width is a call-site fact the table only floors (`TaglessTotal`,
//! `Borrowed`, `FallibleByResultType`), the pool entry carries the span the
//! producer's call site sized, and an entry without one refuses rather than
//! guessing.
//!
//! `CALLT` lowers onto the same call instruction as `CALL`, carrying the
//! tail flag: the tail contract is a stack discipline, invisible in
//! answers, and a compiled transfer reuses the caller's own scratch array
//! instead of nesting a page. `CALLTG` lowers onto the generic call
//! instruction, which no compiled page covers. `CALLS` joins them when
//! the callable word names its mint: the word's defining load is the
//! target resolution, the answer kinds read off the resolved function's
//! plan. A `CALLS_SPAN` site whose word no mint names lowers onto the
//! dynamic call instruction, the answer kinds read off the site's span
//! entry; a plain `CALLS` site with no mint and no span refuses — the
//! honest face the spanned form exists to close.

use ds_abi::{
    ConstIdx, FrameLayout, SlotType,
    native::{GENERIC_NATIVES, NATIVES, NativeModule, NativeShape, STD_PLATFORM_NAME},
    uop::{Inst, Uop},
};
use ds_mod::{Constant, FuncRefKey, Function, Module};

use crate::{
    defs::OverlayMustDefs,
    ssa::{AnswerShape, Bin, Block, BlockId, Callee, Cvt, Ins, PoolConst, SsaFunction, Term, Vreg},
};

/// The builtin native surface's reserved name, the one module key whose
/// rows this slice lowers.
const BUILTIN: &str = "builtin";

/// Why a function record cannot lower into the SSA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LowerError {
    /// A body word does not decode.
    Decode {
        /// The word's pc.
        pc: u32,
    },
    /// The body never opens with the frame declaration.
    MissingFuncf,
    /// The frame declaration stands past the body's first word: `FUNCF` is
    /// the entry's own.
    FuncfNotAtEntry {
        /// The instruction's pc.
        pc: u32,
    },
    /// `FUNCF` declares a slot count the layout disagrees with.
    FuncfSlotMismatch {
        /// The layout's slot count.
        declared: usize,
        /// `FUNCF`'s count.
        frame_slots: u16,
    },
    /// A pool operand addresses past the function's pool.
    PoolIndexOutOfRange {
        /// The instruction's pc.
        pc: u32,
        /// The out-of-range index.
        kidx: u16,
    },
    /// A string load's operand rebased onto the version-wide pool no u16
    /// word carries: the module's merged pool grew past the operand
    /// space, so the function stays interpreted and the rest of the
    /// module lowers on.
    PoolRebaseOverflow {
        /// The instruction's pc.
        pc: u32,
        /// The function-local pool index.
        kidx: u16,
        /// The function's base in the merged pool.
        base: usize,
    },
    /// A pool entry's callee index addresses past the module's function table.
    CalleeIndexOutOfRange {
        /// The pool index.
        kidx: u16,
        /// The addressed function index.
        func: u32,
    },
    /// A pool operand addresses an entry of the wrong kind (the loader's
    /// pool-kind validation, restated for the lowering's own reads).
    PoolKindMismatch {
        /// The instruction's pc.
        pc: u32,
        /// The pool index.
        kidx: u16,
        /// The kind the instruction needs.
        expected: PoolKind,
        /// The kind the entry carries.
        found: PoolKind,
    },
    /// A pool callee this slice does not lower: a cross-module dependency, a
    /// native surface other than the builtin core, or a bound extern. The pool
    /// is a function-level fact, so the refusal names the entry rather than an
    /// instruction.
    PoolCalleeUnsupported {
        /// The pool index.
        kidx: u16,
        /// The callee's class.
        callee: UnsupportedCallee,
    },
    /// A `KCONST` over a pool entry no constant word carries: a string
    /// materializes through `KSTR` and a callee through the call form.
    ConstantNotConst {
        /// The instruction's pc.
        pc: u32,
        /// The pool index.
        kidx: u16,
        /// The entry's kind.
        found: PoolKind,
    },
    /// A builtin row used as a value word: this slice mints callable words over
    /// the module's function table alone.
    CallableWordUnsupported {
        /// The instruction's pc.
        pc: u32,
        /// The row's table index.
        index: u32,
    },
    /// A builtin row no table names at the addressed index.
    UnknownBuiltinRow {
        /// The instruction's pc.
        pc: u32,
        /// The addressed table index.
        index: u32,
    },
    /// A platform op no row names at the addressed index, or a platform
    /// op a generic site named: the platform surface rides the plain
    /// dispatch alone, so the pool entry's index names no row the call
    /// form serves.
    UnknownPlatformRow {
        /// The instruction's pc.
        pc: u32,
        /// The addressed platform-table index.
        index: u32,
    },
    /// A builtin row whose answer width is a call-site fact the table only
    /// floors and whose pool entry carries no such span: the lowering
    /// refuses instead of guessing a width.
    IndeterminateAnswerWidth {
        /// The instruction's pc.
        pc: u32,
        /// The row's table index.
        index: u32,
    },
    /// A uop outside this slice's boundary: the arena pair, the arena
    /// strcat, the closure capture store — and a `CALLS` whose callable
    /// word no mint names while its site carries no answer span, the
    /// plain form's honest refusal.
    Unsupported {
        /// The instruction's pc.
        pc: u32,
        /// The uop's name.
        op: &'static str,
    },
    /// A read of a frame slot no value reaches on the current path: a call
    /// overlay word past the answer span (tier 1 leaves stale staging
    /// there), or an unwritten reference-typed local (tier 1 leaves the
    /// zero word, which is no valid reference).
    UndefSlotRead {
        /// The instruction's pc.
        pc: u32,
        /// The slot read.
        slot: u8,
    },
    /// A word's kind disagrees with its slot or its operation — the static
    /// counterpart of the slot-type mismatch tier 1 traps at the read or
    /// the write.
    SlotTypeMismatch {
        /// The instruction's pc.
        pc: u32,
        /// The expected kind.
        expected: SlotType,
        /// The found kind.
        found: SlotType,
    },
    /// A callable-word call's argument count disagrees with the minted
    /// callee's parameter count — the static counterpart of the arity
    /// demand tier 1 answers when it resolves the word.
    ArityMismatch {
        /// The instruction's pc.
        pc: u32,
        /// The callee's parameter count.
        expected: usize,
        /// The call's argument count.
        given: u8,
    },
    /// CALLG stages more evidence words than the callee's parameter count
    /// can absorb behind the real arguments.
    EvidenceUnderflow {
        /// The instruction's pc.
        pc: u32,
        /// The call's real argument count.
        nargs: u8,
        /// The callee's parameter count.
        params_len: usize,
    },
    /// The staged span (arguments, evidence, the solved instance word a
    /// user dispatch validates, or the answer words a call site's span
    /// writes) does not fit the frame's outgoing-argument area.
    StagingOverflow {
        /// The instruction's pc.
        pc: u32,
        /// The overlay words the call needs.
        needed: usize,
        /// The area's width.
        arg_area_len: usize,
    },
    /// A block no edge reaches (a follower of a terminator no jump names).
    UnreachableBlock {
        /// The unreachable block.
        block: BlockId,
    },
    /// The body's last block runs past its end without a terminator.
    MissingTerminator {
        /// The block's first pc.
        pc: u32,
    },
    /// A conditional branch's fallthrough runs past the body's end.
    FallthroughEscapes {
        /// The branch's pc.
        pc: u32,
    },
    /// The function's return paths disagree about the answer width.
    AnswerShapeConflict {
        /// The function's name.
        name: String,
        /// The first path's width.
        first: AnswerShape,
        /// The conflicting path's width.
        second: AnswerShape,
    },
    /// No return path exists: the body ends without a terminator.
    NoAnswerPath {
        /// The function's name.
        name: String,
    },
    /// A call site names a callee whose own record refused the lowering:
    /// the call's answer kinds have no source, so the caller refuses too.
    /// The cascade keeps every transitive caller of a refused body
    /// interpreted, and a partial install never links a lowered caller
    /// over an unlowered callee.
    CalleeUnlowered {
        /// The call's pc.
        pc: u32,
        /// The callee's table index.
        index: u32,
    },
}

/// The pool callee classes this slice does not lower.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnsupportedCallee {
    /// A callee in another module of the header's dependency list, at that
    /// position.
    ForeignModule(u32),
    /// A native surface other than the builtin core, named.
    ForeignNative(String),
    /// A bound extern's artifact, named.
    Bound(String),
}

/// A pool entry's kind, the lowering's own view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoolKind {
    /// An i64 entry.
    I64,
    /// An f64 entry.
    F64,
    /// A bool entry.
    Bool,
    /// A string entry.
    Str,
    /// A callee entry.
    FuncRef,
    /// A callable-call site's shape entry (`CALLS_SPAN`'s operand).
    CallsSpan,
}

impl PoolKind {
    fn of(entry: &PoolConst) -> Self {
        match entry {
            PoolConst::I64(_) => Self::I64,
            PoolConst::F64(_) => Self::F64,
            PoolConst::Bool(_) => Self::Bool,
            PoolConst::Str(_) => Self::Str,
            PoolConst::UopFunc(_)
            | PoolConst::Builtin(_)
            | PoolConst::Platform(_)
            | PoolConst::NativeCall { .. } => Self::FuncRef,
            PoolConst::CallsSpan { .. } => Self::CallsSpan,
        }
    }
}

/// One lowered module: the functions in table order, callees indexed
/// within. The lowering is per function — a slot holds the SSA of the
/// function that lowered, or `None` where the record refused, its face
/// recorded beside it. The module lowers whole only when every slot is
/// full.
#[derive(Clone, Debug, PartialEq)]
pub struct LoweredModule {
    /// The module's name.
    pub name: String,
    /// The functions, in the module's table order; `None` where the
    /// function record refused the lowering.
    pub functions: Vec<Option<SsaFunction>>,
    /// The refusal each slot's record answered, `None` where the function
    /// lowered. Callee-kind reads see unlowered callees through this map.
    pub refusals: Vec<Option<LowerError>>,
    /// The first pass-1 refusal (decode, answer width) in table order: the
    /// whole-module fold's error before any pass-2 refusal, the precedence
    /// the module-level `Result` has always answered with.
    first_pass1: Option<LowerError>,
    /// The first pass-2 refusal in table order: the whole-module fold's
    /// error when no pass-1 refusal stands.
    first_pass2: Option<LowerError>,
    /// The version-wide pool: every function's constants in table order,
    /// the table the string loads' rebased operands name and the entering
    /// seam stamps. A record the lowering refused contributes its run
    /// anyway — the index space is the records' own, independent of which
    /// functions lower.
    pub pool: Vec<PoolConst>,
}

impl LoweredModule {
    /// The function table index of a name, or `None`.
    #[must_use]
    pub fn index_of(&self, name: &str) -> Option<u32> {
        self.functions
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.name == name))
            .and_then(|i| u32::try_from(i).ok())
    }

    /// The lowered function at a table index, or `None` where the record
    /// refused or the index escapes the table.
    #[must_use]
    pub fn function(&self, index: usize) -> Option<&SsaFunction> {
        self.functions.get(index).and_then(|f| f.as_ref())
    }
}

/// Lowers a whole module: every function record into SSA form, callees
/// resolved within the module.
///
/// # Errors
///
/// [`LowerError`] names the pc and the fact the lowering cannot honor. The
/// module lowers whole or not at all: one refused function fails the
/// module, the fold the per-function engine answers with the same
/// precedence the direct walk always had (a pass-1 refusal anywhere fails
/// the module before any pass-2 refusal does, each in table order).
pub fn lower(module: &Module) -> Result<LoweredModule, LowerError> {
    let lowered = lower_partial(module);
    match lowered.first_pass1.clone().or(lowered.first_pass2.clone()) {
        Some(error) => Err(error),
        None => Ok(lowered),
    }
}

/// Lowers a module per function: each record lowers on its own, a refusal
/// records that function's face and leaves its slot empty, and the callers
/// that name an unlowered callee refuse with it. The functions that lower
/// ride the module's table order, so a callee's index answers the same
/// position a whole-module lowering would have given it; a refused
/// function stays interpreted and its refusal is invisible except as
/// speed, the degradation the tier-2 install is built on.
#[must_use]
pub fn lower_partial(module: &Module) -> LoweredModule {
    let records = module.functions();
    let len = records.len();
    let mut refusals: Vec<Option<LowerError>> = vec![None; len];
    // pass 1: decode every body once, fix each function's answer width, and
    // stage the layouts (callers read a callee's width and answer kinds
    // while lowering their own bodies). A refusal here is the function's
    // own: its slot stays empty and its callers refuse at the call site.
    let mut decoded: Vec<Option<Vec<Inst>>> = Vec::with_capacity(len);
    let mut answers: Vec<Option<AnswerFacts>> = Vec::with_capacity(len);
    let mut layouts = Vec::with_capacity(len);
    let mut first_pass1: Option<LowerError> = None;
    for (index, record) in records.iter().enumerate() {
        layouts.push(record.layout());
        // decode first, then the answer facts: the precedence the direct
        // walk answers, per record
        match decode_body(record).and_then(|body| {
            answer_facts(record.name(), record, &body, layouts[index]).map(|facts| (body, facts))
        }) {
            Ok((body, facts)) => {
                decoded.push(Some(body));
                answers.push(Some(facts));
            },
            Err(error) => {
                refusals[index] = Some(error.clone());
                first_pass1.get_or_insert(error);
                decoded.push(None);
                answers.push(None);
            },
        }
    }
    // pass 2: lower each body whose pass 1 stood; a body's own refusal
    // (an uncovered form, a call naming an unlowered callee) is the face
    // the slot records, and the fold's first pass-2 error is the earliest
    // in table order. The construction sites' capture facts ride in: a
    // named body binds its capture block as incoming words
    let captures = capture_facts(records);
    // the version-wide pool bases: each function's constants occupy one
    // run of the merged pool the entering seam stamps, the runs in table
    // order, refused records included — the index space is the records'
    // own, independent of which functions lower, and the loader builds
    // the merged pool with the same walk
    let mut pool_bases = Vec::with_capacity(len);
    let mut pool_base = 0usize;
    for record in records {
        pool_bases.push(pool_base);
        pool_base += record.constants().len();
    }
    let mut functions: Vec<Option<SsaFunction>> = Vec::with_capacity(len);
    let mut first_pass2: Option<LowerError> = None;
    for (index, record) in records.iter().enumerate() {
        let lowered = decoded[index].as_ref().map(|body| {
            let own = answers[index]
                .as_ref()
                .expect("a decoded record staged its facts");
            lower_function(
                record,
                body,
                own,
                &answers,
                &layouts,
                captures[index],
                pool_bases[index],
            )
        });
        match lowered {
            Some(Ok(func)) => functions.push(Some(func)),
            Some(Err(error)) => {
                refusals[index] = Some(error.clone());
                first_pass2.get_or_insert(error);
                functions.push(None);
            },
            // the pass-1 refusal already recorded the face
            None => functions.push(None),
        }
    }
    // the version-wide pool: one walk over the records' constants, the
    // runs the string-load rebase prefixes over
    let pool = records
        .iter()
        .flat_map(Function::constants)
        .map(pool_const)
        .collect();
    LoweredModule {
        name: module.name().to_owned(),
        functions,
        refusals,
        first_pass1,
        first_pass2,
        pool,
    }
}

/// One record constant's pool value: the merged pool's entry. The same
/// value mapping `lower_pool` validates per function, without the
/// refusal checks — the merged pool is the version's value table whose
/// `Str` runs the string loads read, and a callee entry here is inert
/// (the per-function lowering refuses the unsupported classes itself, so
/// no lowered page reads one).
fn pool_const(constant: &Constant) -> PoolConst {
    match constant {
        Constant::I64(v) => PoolConst::I64(*v),
        Constant::F64(v) => PoolConst::F64(*v),
        Constant::Bool(v) => PoolConst::Bool(*v),
        Constant::Str(text) => PoolConst::Str(text.clone()),
        Constant::FuncRef { key, func } => match key {
            // position 0: the enclosing module, callees resolved within
            FuncRefKey::Dep(0) => PoolConst::UopFunc(*func),
            FuncRefKey::Native(name) if name == BUILTIN => PoolConst::Builtin(*func),
            FuncRefKey::Native(name) if name == STD_PLATFORM_NAME => PoolConst::Platform(*func),
            // the classes the per-function lowering refuses ride inert
            _ => PoolConst::UopFunc(u32::MAX),
        },
        Constant::NativeCall { key, func, answer } => match key {
            FuncRefKey::Dep(0) => PoolConst::UopFunc(*func),
            FuncRefKey::Native(name) if name == BUILTIN => PoolConst::NativeCall {
                index: *func,
                answer: answer.clone(),
            },
            _ => PoolConst::UopFunc(u32::MAX),
        },
        Constant::Bound { .. } => PoolConst::UopFunc(u32::MAX),
        Constant::CallsSpan { nargs, answer } => PoolConst::CallsSpan {
            nargs: *nargs,
            answer: answer.clone(),
        },
    }
}

fn decode_body(record: &Function) -> Result<Vec<Inst>, LowerError> {
    let mut body = Vec::with_capacity(record.code().len());
    for (pc, &word) in record.code().iter().enumerate() {
        let pc = u32::try_from(pc).expect("pc fits u32");
        body.push(Inst::decode(pc, word).map_err(|_| LowerError::Decode { pc })?);
    }
    Ok(body)
}

/// The answer crossing's static facts: the shape every return path
/// agrees on, and the answer words' kinds — the ret words' slot kinds
/// from the record's own layout, joined per position across the paths
/// (every path one kind, that kind; any disagreement, `Raw`). The call
/// sites read the kinds for the answer registers' static typing: the
/// word crossing the boundary is the callee's ret slot's own, so the
/// caller's strict reads and the staged windows' kinds words spell the
/// fact instead of the mixed overlay proxy. A genuinely-dynamic answer
/// (`Raw`) stays refusing loud.
#[derive(Clone, Debug)]
pub(crate) struct AnswerFacts {
    pub(crate) shape: AnswerShape,
    pub(crate) kinds: Vec<SlotType>,
}

/// The answer facts a function's return paths agree on. The opcode
/// byte's major is free to read: RC words (0xE) carry no terminator, and
/// the body is already decoded.
///
/// A body whose exit rides a trailing tail call — the last instruction
/// word a CALLT/CALLTG — answers the kinds the callee's own record
/// declares: a native row's shape, or the span a `NativeCall` entry
/// carries. A module callee's own answer is the callee's own scan, so a
/// trailing tail naming one derives nothing and keeps the no-answer
/// refusal. The derived kinds fold into the same agreement every
/// explicit return path carries.
fn answer_facts(
    name: &str,
    record: &Function,
    body: &[Inst],
    layout: &FrameLayout,
) -> Result<AnswerFacts, LowerError> {
    let mut kinds: Option<Vec<SlotType>> = None;
    for inst in body {
        let Inst::Uop(uop) = inst else {
            continue;
        };
        let found = match uop {
            Uop::Ret { src } => vec![ret_word_kind(layout, *src)],
            Uop::Halt { slot } => vec![ret_word_kind(layout, *slot)],
            Uop::RetSpan { src, n } => (0..*n)
                .map(|offset| ret_word_kind(layout, src.saturating_add(offset)))
                .collect(),
            _ => continue,
        };
        join_answer_kinds(name, &mut kinds, found)?;
    }
    if let Some((pc, callee, generic)) = tail_call_exit(body)
        && let Some(found) = tail_answer_kinds(record, pc, callee, generic)?
    {
        join_answer_kinds(name, &mut kinds, found)?;
    }
    let kinds = kinds.ok_or_else(|| LowerError::NoAnswerPath {
        name: name.to_owned(),
    })?;
    let shape = shape_of_width(&kinds);
    Ok(AnswerFacts { shape, kinds })
}

/// One ret word's slot kind off the record's own layout: the word the
/// boundary answers is the ret slot's own. A slot past the layout answers
/// `Raw` — the staging wildcard keeps the caller's gates exact instead of
/// guessing a fact the stream does not state.
fn ret_word_kind(layout: &FrameLayout, slot: u8) -> SlotType {
    layout
        .slots()
        .get(usize::from(slot))
        .copied()
        .unwrap_or(SlotType::Raw)
}

/// Folds one return path's kinds into the join: the paths' widths must
/// agree (the shape conflict), and a position whose kinds disagree
/// across paths answers `Raw` — the one kind no static gate can vouch.
fn join_answer_kinds(
    name: &str,
    kinds: &mut Option<Vec<SlotType>>,
    found: Vec<SlotType>,
) -> Result<(), LowerError> {
    match kinds {
        None => *kinds = Some(found),
        Some(have) if have.len() == found.len() => {
            for (word, new) in have.iter_mut().zip(found) {
                if *word != new {
                    *word = SlotType::Raw;
                }
            }
        },
        Some(first) => {
            return Err(LowerError::AnswerShapeConflict {
                name: name.to_owned(),
                first: shape_of_width(first),
                second: shape_of_width(&found),
            });
        },
    }
    Ok(())
}

/// The body's trailing tail call: the last instruction word when it is a
/// CALLT/CALLTG — the frame's exit rides the callee's answer. The dead RC
/// words a producer may park past a transfer never run (tier 1 returns at
/// the transfer), so they do not count as instructions after it.
fn tail_call_exit(body: &[Inst]) -> Option<(u32, ConstIdx, bool)> {
    let (at, inst) = body
        .iter()
        .enumerate()
        .rev()
        .find(|(_, inst)| !matches!(inst, Inst::Rc { .. }))?;
    let pc = u32::try_from(at).expect("pc fits u32");
    let Inst::Uop(uop) = inst else {
        return None;
    };
    match *uop {
        Uop::Callt { callee, .. } => Some((pc, callee, false)),
        Uop::Calltg { callee, .. } => Some((pc, callee, true)),
        _ => None,
    }
}

/// The answer kinds a trailing tail call's callee declares by itself:
/// the row's own shape through the same fold a call site reads, or the
/// span a `NativeCall` entry carries. A module callee's own answer is
/// the callee's own scan — nothing derivable here — so it answers
/// `None`.
fn tail_answer_kinds(
    record: &Function,
    pc: u32,
    callee: ConstIdx,
    generic: bool,
) -> Result<Option<Vec<SlotType>>, LowerError> {
    let Some(constant) = record.constants().get(usize::from(callee.0)) else {
        return Err(LowerError::PoolIndexOutOfRange { pc, kidx: callee.0 });
    };
    match constant {
        Constant::FuncRef {
            key: FuncRefKey::Native(name),
            func,
        } if *name == BUILTIN => {
            let shape = if generic {
                GENERIC_NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *func)
                    .map(|row| row.shape)
                    .ok_or(LowerError::UnknownBuiltinRow { pc, index: *func })?
            } else {
                NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *func)
                    .map(|row| row.shape)
                    .ok_or(LowerError::UnknownBuiltinRow { pc, index: *func })?
            };
            Ok(Some(answer_width(pc, *func, shape, None, generic)?))
        },
        Constant::FuncRef {
            key: FuncRefKey::Native(name),
            func,
        } if *name == STD_PLATFORM_NAME => {
            let row = NATIVES
                .iter()
                .find(|row| row.module == NativeModule::Platform && row.index == *func)
                .ok_or(LowerError::UnknownPlatformRow { pc, index: *func })?;
            Ok(Some(answer_width(pc, *func, row.shape, None, false)?))
        },
        Constant::NativeCall {
            key: FuncRefKey::Native(name),
            func,
            answer,
        } if *name == BUILTIN => {
            let shape = if generic {
                GENERIC_NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *func)
                    .map(|row| row.shape)
                    .ok_or(LowerError::UnknownBuiltinRow { pc, index: *func })?
            } else {
                NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *func)
                    .map(|row| row.shape)
                    .ok_or(LowerError::UnknownBuiltinRow { pc, index: *func })?
            };
            Ok(Some(answer_width(pc, *func, shape, Some(answer), generic)?))
        },
        _ => Ok(None),
    }
}

/// The answer shape of one width fold: one word answers `One`, a wider
/// span its own width.
fn shape_of_width(kinds: &[SlotType]) -> AnswerShape {
    if kinds.len() == 1 {
        AnswerShape::One
    } else {
        AnswerShape::Span(u8::try_from(kinds.len()).expect("the overlay width fits u8"))
    }
}

/// A call site's staged shape: the argument words, the evidence words past
/// them, and whether it is CALLT's tail transfer.
#[derive(Clone, Copy)]
struct SiteShape {
    nargs: u8,
    evidence: usize,
    tail: bool,
}

impl SiteShape {
    /// A plain or tail call over `nargs` arguments.
    const fn plain(nargs: u8, tail: bool) -> Self {
        Self {
            nargs,
            evidence: 0,
            tail,
        }
    }

    /// A CALLG/CALLTG site: the real arguments plus the staged evidence.
    /// `tail` marks the CALLTG form — the boundary-return answer shape no
    /// compiled page covers.
    const fn generic(nargs: u8, evidence: usize, tail: bool) -> Self {
        Self {
            nargs,
            evidence,
            tail,
        }
    }
}

/// The frame's static facts the lowering reads per instruction.
struct FuncFacts {
    slots: usize,
    params_len: usize,
    body_len: usize,
    arg_area_len: usize,
    slot_tys: Vec<SlotType>,
}

fn facts_of(record: &Function) -> FuncFacts {
    let layout = record.layout();
    FuncFacts {
        slots: layout.slots().len(),
        params_len: layout.params_len(),
        body_len: layout.body_len(),
        arg_area_len: layout.arg_area_len(),
        slot_tys: layout.slots().to_vec(),
    }
}

/// The slot write rule tier 1 enforces at every write: the declared kind,
/// `Raw` admitting everything, or the callable-defaulted pairing.
fn write_admits(declared: SlotType, actual: SlotType) -> bool {
    declared == actual
        || declared == SlotType::Raw
        // a `Raw` register's word kind is the runtime's own check (the
        // differential still guards it: tier 1 traps where the static
        // view could not)
        || actual == SlotType::Raw
        || (declared == SlotType::Fn && actual == SlotType::Ref)
}

/// A fallible call site's payload fact: the overlay slot the payload
/// word lands in, the register that holds it, and the fail side's own
/// kind — the row's `fail_payload`, or the delivered member's tag
/// for the nursery boundary. `ok` names the tag that marks the ok side:
/// `Some` for the fallible rows' ok discriminant, `None` for the
/// boundary, whose ERR tag alone names its fail side.
#[derive(Clone, Copy)]
struct FallibleTag {
    slot: u8,
    payload: Vreg,
    fail: SlotType,
    ok: Option<u8>,
}

/// Which split's edges a tag dispatch marks with the payload position's
/// honest kind.
#[derive(Clone, Copy)]
enum Mark {
    /// The tested tag names the ok side: the taken arm keeps the natural
    /// kind, the other edge marks (the fallible rows' ok dispatch).
    OtherArm,
    /// The tested tag names the fail side: only the taken arm marks, the
    /// ok side's payload keeping its natural kind — the nursery
    /// boundary's ERR dispatch, whose delivered member's flat span heads
    /// with the member's tag.
    TakenArm,
    /// Both arms are fail-side (a class chain's two arms alike).
    BothArms,
}

/// A tag dispatch's mark: a TagTest over a fallible site's (or the
/// nursery boundary's) tag register, the split's edges typing the
/// payload position by the site's own fail-side fact.
#[derive(Clone, Copy)]
struct Dispatch {
    slot: u8,
    fail: SlotType,
    mark: Mark,
    not: bool,
}

struct Lowerer<'a> {
    facts: FuncFacts,
    /// Every function's staged answer facts, the callees' answer kinds
    /// the call sites read for their answer registers' static typing.
    answers: &'a [Option<AnswerFacts>],
    layouts: &'a [&'a FrameLayout],
    pool: Vec<PoolConst>,
    /// This function's base in the version-wide pool the entering seam
    /// stamps: the string loads' operands rebase by it, so a page hop
    /// forwarding the context unchanged reads the right entry from every
    /// page of the chain.
    pool_base: usize,
    vregs: Vec<SlotType>,
    /// The mint each register carries: the module function's table index
    /// for a minted callable word (`LoadFunc`), `None` for everything
    /// else. The CALLS seam resolves a word's target through it; a block
    /// parameter starts a fresh register, so a mint is flow-local to a
    /// block.
    mints: Vec<Option<u32>>,
    /// The fallible sites' payload facts, keyed by the tag word's
    /// register: the TagTest over one marks its split's edges.
    fallible_tags: Vec<Option<FallibleTag>>,
    /// The tag dispatches' marks, keyed by the test's answer register:
    /// the Jmpif consuming it marks the two edges' payload positions.
    dispatches: Vec<Option<Dispatch>>,
    /// The payload-position marks per edge, keyed by (predecessor,
    /// successor): the successor's parameter join reads them.
    edge_marks: std::collections::HashMap<(u32, u32), (u8, SlotType)>,
    /// The block the walk sits in: the marks key the edges it emits.
    block: BlockId,
    /// The open mark/restore brackets at the walk's current stream
    /// position. The blocks sit in stream order and the walk follows
    /// them, so the depth carries across block boundaries exactly as the
    /// stream nests; an arena concat reads it as the site's bracket fact.
    brackets: u32,
    /// The pc of the body's trailing tail call, when the last instruction
    /// word is one: the frame's exit rides the callee's answer, so the
    /// site emits the return the answer words name.
    tail_exit_pc: Option<u32>,
}

impl Lowerer<'_> {
    fn vreg(&mut self, ty: SlotType) -> Vreg {
        let v = Vreg(u32::try_from(self.vregs.len()).expect("vreg table fits u32"));
        self.vregs.push(ty);
        self.mints.push(None);
        self.fallible_tags.push(None);
        self.dispatches.push(None);
        v
    }

    /// Defines a minted callable word register: the pool's function word,
    /// the target the CALLS seam resolves.
    fn vreg_fn(&mut self, func: u32) -> Vreg {
        let v = self.vreg(SlotType::Fn);
        self.mints[v.index()] = Some(func);
        v
    }

    fn pool_entry(&self, pc: u32, kidx: ConstIdx) -> Result<&PoolConst, LowerError> {
        self.pool
            .get(usize::from(kidx.0))
            .ok_or(LowerError::PoolIndexOutOfRange { pc, kidx: kidx.0 })
    }

    /// Reads a slot's current register. The demand mirrors the tier-1 read:
    /// the operation's kind, with a `Raw` register admitted as the word the
    /// runtime itself checks.
    fn read(
        &self,
        env: &[Option<Vreg>],
        pc: u32,
        slot: u8,
        want: Option<SlotType>,
    ) -> Result<Vreg, LowerError> {
        let v = env
            .get(usize::from(slot))
            .copied()
            .flatten()
            .ok_or(LowerError::UndefSlotRead { pc, slot })?;
        if let Some(want) = want {
            let found = self.vregs[v.index()];
            if found != want && found != SlotType::Raw {
                return Err(LowerError::SlotTypeMismatch {
                    pc,
                    expected: want,
                    found,
                });
            }
        }
        Ok(v)
    }

    /// Writes a slot, enforcing the tier-1 write rule statically.
    fn write(
        &self,
        env: &mut [Option<Vreg>],
        pc: u32,
        slot: u8,
        v: Vreg,
    ) -> Result<(), LowerError> {
        let declared = self
            .facts
            .slot_tys
            .get(usize::from(slot))
            .copied()
            .ok_or(LowerError::UndefSlotRead { pc, slot })?;
        let actual = self.vregs[v.index()];
        if !write_admits(declared, actual) {
            return Err(LowerError::SlotTypeMismatch {
                pc,
                expected: declared,
                found: actual,
            });
        }
        env[usize::from(slot)] = Some(v);
        Ok(())
    }

    /// The edge args a terminator carries: the current version of every
    /// frame slot — body and overlay alike — in slot order. The overlay
    /// words the block never bound transfer their own parameter register:
    /// the slot's anchor word, which keeps whatever the run last wrote
    /// there, exactly the frame word tier 1 reads. No successor reads such
    /// a transfer (the overlay must-def admission gates the reads), so the
    /// anchor's carried value never observes a stale word.
    fn exit_env(env: &[Option<Vreg>], params: &[Vreg]) -> Vec<Vreg> {
        env.iter()
            .zip(params)
            .map(|(bound, &param)| bound.unwrap_or(param))
            .collect()
    }

    /// The payload-position marks a fallible dispatch's two edges carry.
    /// The ok split's ok edge needs none — the site's answer register
    /// already types the payload by `answer_width`; every other edge is
    /// fail-side (a class-chain test's two arms alike), and the row's own
    /// `fail_payload` names the word the edge transfers.
    fn mark_dispatch_edges(&mut self, cond: Vreg, holds: BlockId, not_holds: BlockId) {
        let Some(d) = self.dispatches[cond.index()] else {
            return;
        };
        let matched = if d.not { not_holds } else { holds };
        let other = if d.not { holds } else { not_holds };
        let from = self.block;
        let mark = |marks: &mut std::collections::HashMap<(u32, u32), (u8, SlotType)>,
                    to: BlockId| {
            marks.insert((from.0, to.0), (d.slot, d.fail));
        };
        match d.mark {
            Mark::OtherArm => mark(&mut self.edge_marks, other),
            Mark::TakenArm => mark(&mut self.edge_marks, matched),
            Mark::BothArms => {
                mark(&mut self.edge_marks, matched);
                mark(&mut self.edge_marks, other);
            },
        }
    }

    fn block_of_pc(block_at: &[Option<BlockId>], pc: u32) -> Result<BlockId, LowerError> {
        block_at
            .get(pc as usize)
            .copied()
            .flatten()
            .ok_or(LowerError::FallthroughEscapes { pc })
    }

    /// Resolves a plain CALL/CALLT callee and its answer word kinds.
    fn resolve_plain(
        &self,
        pc: u32,
        callee: ConstIdx,
    ) -> Result<(Callee, Vec<SlotType>, Option<SlotType>), LowerError> {
        match self.pool_entry(pc, callee)? {
            PoolConst::UopFunc(index) => {
                let at = usize::try_from(*index)
                    .ok()
                    .filter(|&i| i < self.answers.len())
                    .ok_or(LowerError::PoolIndexOutOfRange { pc, kidx: callee.0 })?;
                let kinds = self.answer_facts(pc, at, *index)?.kinds.clone();
                Ok((Callee::Uop(*index), kinds, None))
            },
            PoolConst::Builtin(index) => {
                let row = NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *index)
                    .ok_or(LowerError::UnknownBuiltinRow { pc, index: *index })?;
                Ok((
                    Callee::Native(*index),
                    answer_width(pc, *index, row.shape, None, false)?,
                    fail_payload_of(row.shape),
                ))
            },
            PoolConst::NativeCall { index, answer } => {
                let row = NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *index)
                    .ok_or(LowerError::UnknownBuiltinRow { pc, index: *index })?;
                Ok((
                    Callee::Native(*index),
                    answer_width(pc, *index, row.shape, Some(answer), false)?,
                    fail_payload_of(row.shape),
                ))
            },
            PoolConst::Platform(index) => {
                let row = NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Platform && row.index == *index)
                    .ok_or(LowerError::UnknownPlatformRow { pc, index: *index })?;
                Ok((
                    Callee::Platform(*index),
                    answer_width(pc, *index, row.shape, None, false)?,
                    fail_payload_of(row.shape),
                ))
            },
            entry => Err(LowerError::PoolKindMismatch {
                pc,
                kidx: callee.0,
                expected: PoolKind::FuncRef,
                found: PoolKind::of(entry),
            }),
        }
    }

    /// Resolves a CALLG/CALLTG callee, its evidence word count, and its
    /// answer word kinds. A user body's evidence words are the callee's
    /// trailing parameters plus one validated instance word past them; a
    /// generic row declares its own count.
    fn resolve_generic(
        &self,
        pc: u32,
        callee: ConstIdx,
        nargs: u8,
    ) -> Result<(Callee, usize, Vec<SlotType>, Option<SlotType>), LowerError> {
        match self.pool_entry(pc, callee)? {
            PoolConst::UopFunc(index) => {
                let at = usize::try_from(*index)
                    .ok()
                    .filter(|&i| i < self.layouts.len())
                    .ok_or(LowerError::PoolIndexOutOfRange { pc, kidx: callee.0 })?;
                let layout = self.layouts[at];
                let params_len = layout.params_len();
                if usize::from(nargs) > params_len {
                    return Err(LowerError::EvidenceUnderflow {
                        pc,
                        nargs,
                        params_len,
                    });
                }
                let ev_count = params_len - usize::from(nargs);
                let staged = usize::from(nargs) + ev_count + 1;
                if staged > self.facts.arg_area_len {
                    return Err(LowerError::StagingOverflow {
                        pc,
                        needed: staged,
                        arg_area_len: self.facts.arg_area_len,
                    });
                }
                let kinds = self.answer_facts(pc, at, *index)?.kinds.clone();
                Ok((Callee::Uop(*index), ev_count, kinds, None))
            },
            PoolConst::Builtin(index) => {
                let row = GENERIC_NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *index)
                    .ok_or(LowerError::UnknownBuiltinRow { pc, index: *index })?;
                let staged = usize::from(nargs) + usize::from(row.evidence);
                if staged > self.facts.arg_area_len {
                    return Err(LowerError::StagingOverflow {
                        pc,
                        needed: staged,
                        arg_area_len: self.facts.arg_area_len,
                    });
                }
                Ok((
                    Callee::GenericNative(*index),
                    usize::from(row.evidence),
                    answer_width(pc, *index, row.shape, None, true)?,
                    fail_payload_of(row.shape),
                ))
            },
            PoolConst::NativeCall { index, answer } => {
                let row = GENERIC_NATIVES
                    .iter()
                    .find(|row| row.module == NativeModule::Builtin && row.index == *index)
                    .ok_or(LowerError::UnknownBuiltinRow { pc, index: *index })?;
                let staged = usize::from(nargs) + usize::from(row.evidence);
                if staged > self.facts.arg_area_len {
                    return Err(LowerError::StagingOverflow {
                        pc,
                        needed: staged,
                        arg_area_len: self.facts.arg_area_len,
                    });
                }
                Ok((
                    Callee::GenericNative(*index),
                    usize::from(row.evidence),
                    answer_width(pc, *index, row.shape, Some(answer), true)?,
                    fail_payload_of(row.shape),
                ))
            },
            // the platform surface rides the plain dispatch alone: no
            // generic row names a platform op
            PoolConst::Platform(index) => Err(LowerError::UnknownPlatformRow { pc, index: *index }),
            entry => Err(LowerError::PoolKindMismatch {
                pc,
                kidx: callee.0,
                expected: PoolKind::FuncRef,
                found: PoolKind::of(entry),
            }),
        }
    }

    /// A module function's answer word kinds: its own overlay slots carry
    /// them (the same rule this lowering applies transitively).
    /// The callee's answer width, or the refusal a missing one answers:
    /// the callee's own record refused the lowering, so the caller's call
    /// site has no kinds to stage and refuses too.
    /// The staged answer facts of the callee at `at`: its shape and the
    /// ret words' slot kinds its own record carries — the fact the
    /// boundary answers. A callee whose record refused refuses the site.
    fn answer_facts(&self, pc: u32, at: usize, index: u32) -> Result<&AnswerFacts, LowerError> {
        self.answers[at]
            .as_ref()
            .ok_or(LowerError::CalleeUnlowered { pc, index })
    }

    /// Emits a call: the staged arguments (and evidence words) off the
    /// overlay, the answer registers typed by the callee's answer kinds and
    /// written through the caller's own slot rule.
    fn emit_call(
        &mut self,
        pc: u32,
        callee: Callee,
        shape: SiteShape,
        kinds: &[SlotType],
        fail: Option<SlotType>,
        env: &mut [Option<Vreg>],
        insts: &mut Vec<Ins>,
    ) -> Result<Vec<Vreg>, LowerError> {
        let SiteShape {
            nargs,
            evidence: ev_count,
            tail,
        } = shape;
        let base = self.facts.body_len;
        let staged = usize::from(nargs) + ev_count;
        // the arguments and the answer share the overlay: whichever span is
        // wider sizes it
        let needed = staged.max(kinds.len());
        if needed > self.facts.arg_area_len {
            return Err(LowerError::StagingOverflow {
                pc,
                needed,
                arg_area_len: self.facts.arg_area_len,
            });
        }
        let mut args = Vec::with_capacity(usize::from(nargs));
        for slot in base..base + usize::from(nargs) {
            let slot = u8::try_from(slot).expect("slot fits u8");
            args.push(self.read(env, pc, slot, None)?);
        }
        let mut evidence = Vec::with_capacity(ev_count);
        for offset in 0..ev_count {
            let slot = u8::try_from(base + usize::from(nargs) + offset).expect("slot fits u8");
            // the dispatch reads i64 evidence words, the VM's own check
            evidence.push(self.read(env, pc, slot, Some(SlotType::I64))?);
        }
        let dsts: Vec<Vreg> = kinds.iter().map(|&ty| self.vreg(ty)).collect();
        let ins = match (kinds.len(), evidence.is_empty()) {
            (1, true) => {
                let dst = dsts[0];
                Ins::Call {
                    dst,
                    callee,
                    args,
                    pc,
                    tail,
                }
            },
            (_, true) => Ins::CallSpan {
                dsts: dsts.clone(),
                callee,
                args,
                pc,
            },
            (_, false) => Ins::CallGeneric {
                dsts: dsts.clone(),
                callee,
                args,
                evidence,
                pc,
                tail,
            },
        };
        insts.push(ins);
        for (offset, &dst) in dsts.iter().enumerate() {
            let slot = u8::try_from(base + offset).expect("slot fits u8");
            self.write(env, pc, slot, dst)?;
        }
        // the fallible site's payload fact: the TagTest over the
        // discriminant marks the split's edges, the fail side typing the
        // payload word by the row's own failure kind
        if let Some(fail) = fail
            && kinds.len() >= 2
            && kinds[0] == SlotType::Tag
            && let Some(&payload) = dsts.get(1)
        {
            let slot = u8::try_from(base + 1).expect("slot fits u8");
            self.fallible_tags[dsts[0].index()] = Some(FallibleTag {
                slot,
                payload,
                fail,
                ok: Some(ds_abi::native::PLATFORM_IO_OK),
            });
        }
        // the nursery boundary's ERR fact: the fail side's delivered
        // member flat span heads with the member's tag — the drive's
        // containment check reads that word a tag — so the ERR
        // edge's payload position types Tag while the ok side's
        // collected list keeps the site span's own Ref kind
        if kinds.len() >= 2
            && kinds[0] == SlotType::Tag
            && matches!(
                callee,
                Callee::Native(index) if index == ds_abi::native::BUILTIN_NURSERY_BOUNDARY
            )
            && let Some(&payload) = dsts.get(1)
        {
            let slot = u8::try_from(base + 1).expect("slot fits u8");
            self.fallible_tags[dsts[0].index()] = Some(FallibleTag {
                slot,
                payload,
                fail: SlotType::Tag,
                ok: None,
            });
        }
        Ok(dsts)
    }

    /// Lowers one instruction, appending SSA instructions and possibly a
    /// terminator. Returns the terminator when the block ends here. The
    /// body is the uop set's own arms, one to one — the size is the
    /// instruction set's, not a refactor smell.
    #[allow(clippy::too_many_lines)]
    #[allow(clippy::too_many_arguments)]
    fn lower_inst(
        &mut self,
        block_at: &[Option<BlockId>],
        pc: u32,
        inst: Inst,
        env: &mut [Option<Vreg>],
        insts: &mut Vec<Ins>,
        params: &[Vreg],
    ) -> Result<Option<Term>, LowerError> {
        let uop = match inst {
            Inst::Uop(uop) => uop,
            // an RC word: count effect, no dataflow, order kept. The
            // operand reads like every other one (the slot's current
            // register), no kind want — a `Raw` slot's runtime fact stays
            // the reader's, and the writer refuses the frame kinds it
            // does not compile
            Inst::Rc(op) => {
                let src = match op {
                    ds_abi::RcOp::Inc { src } | ds_abi::RcOp::Dec { src } => src,
                };
                let src = self.read(env, pc, src, None)?;
                insts.push(Ins::Rc { op, src, pc });
                return Ok(None);
            },
        };
        match uop {
            Uop::Funcf { frame_slots } => {
                if pc != 0 {
                    return Err(LowerError::FuncfNotAtEntry { pc });
                }
                if usize::from(frame_slots) != self.facts.slots {
                    return Err(LowerError::FuncfSlotMismatch {
                        declared: self.facts.slots,
                        frame_slots,
                    });
                }
                Ok(None)
            },
            Uop::Kimm { dst, kidx } => {
                let imm = match self.pool_entry(pc, kidx)? {
                    PoolConst::I64(imm) => *imm,
                    entry => {
                        return Err(LowerError::ConstantNotConst {
                            pc,
                            kidx: kidx.0,
                            found: PoolKind::of(entry),
                        });
                    },
                };
                let v = self.vreg(SlotType::I64);
                insts.push(Ins::LoadI64 { dst: v, imm });
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            Uop::Kconst { dst, kidx } => {
                let entry = self.pool_entry(pc, kidx)?.clone();
                let v = match entry {
                    PoolConst::F64(imm) => {
                        let v = self.vreg(SlotType::F64);
                        insts.push(Ins::LoadF64 { dst: v, imm });
                        v
                    },
                    PoolConst::Bool(imm) => {
                        let v = self.vreg(SlotType::Bool);
                        insts.push(Ins::LoadBool { dst: v, imm });
                        v
                    },
                    PoolConst::UopFunc(func) => {
                        // the mint is the word's identity: tier 1 mints the
                        // same scalar word per load (a current-row ref
                        // verbatim), and the pool bound the index already
                        usize::try_from(func)
                            .ok()
                            .filter(|&i| i < self.answers.len())
                            .ok_or(LowerError::CalleeIndexOutOfRange { kidx: kidx.0, func })?;
                        let v = self.vreg_fn(func);
                        insts.push(Ins::LoadFunc { dst: v, func });
                        v
                    },
                    // a callable word names a function table index; a native
                    // row has no SSA word of its own
                    PoolConst::Builtin(index)
                    | PoolConst::Platform(index)
                    | PoolConst::NativeCall { index, .. } => {
                        return Err(LowerError::CallableWordUnsupported { pc, index });
                    },
                    entry => {
                        return Err(LowerError::ConstantNotConst {
                            pc,
                            kidx: kidx.0,
                            found: PoolKind::of(&entry),
                        });
                    },
                };
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            // KSTR_BORROW is KSTR without the count claim: no dataflow
            // difference, so one SSA spelling serves both and the claim
            // rides the instruction
            Uop::Kstr { dst, kidx } | Uop::KstrBorrow { dst, kidx } => {
                let entry = self.pool_entry(pc, kidx)?;
                if PoolKind::of(entry) != PoolKind::Str {
                    return Err(LowerError::PoolKindMismatch {
                        pc,
                        kidx: kidx.0,
                        expected: PoolKind::Str,
                        found: PoolKind::of(entry),
                    });
                }
                let v = self.vreg(SlotType::Ref);
                let pool = u16::try_from(self.pool_base + usize::from(kidx.0)).map_err(|_| {
                    LowerError::PoolRebaseOverflow {
                        pc,
                        kidx: kidx.0,
                        base: self.pool_base,
                    }
                })?;
                insts.push(Ins::LoadStr {
                    dst: v,
                    pool,
                    claim: matches!(uop, Uop::Kstr { .. }),
                    pc,
                });
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            Uop::AddI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::AddI64, dst, lhs, rhs, env, insts)
            },
            Uop::SubI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::SubI64, dst, lhs, rhs, env, insts)
            },
            Uop::MulI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::MulI64, dst, lhs, rhs, env, insts)
            },
            Uop::DivI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::DivI64, dst, lhs, rhs, env, insts)
            },
            Uop::ModI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::ModI64, dst, lhs, rhs, env, insts)
            },
            Uop::WrapAddI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::WrapAddI64, dst, lhs, rhs, env, insts)
            },
            Uop::WrapSubI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::WrapSubI64, dst, lhs, rhs, env, insts)
            },
            Uop::WrapMulI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::WrapMulI64, dst, lhs, rhs, env, insts)
            },
            Uop::ShlI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::ShlI64, dst, lhs, rhs, env, insts)
            },
            Uop::ShrI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::ShrI64, dst, lhs, rhs, env, insts)
            },
            Uop::BitAndI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::BitAndI64, dst, lhs, rhs, env, insts)
            },
            Uop::BitXorI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::BitXorI64, dst, lhs, rhs, env, insts)
            },
            Uop::BitOrI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::BitOrI64, dst, lhs, rhs, env, insts)
            },
            Uop::AddF64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::AddF64, dst, lhs, rhs, env, insts)
            },
            Uop::SubF64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::SubF64, dst, lhs, rhs, env, insts)
            },
            Uop::MulF64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::MulF64, dst, lhs, rhs, env, insts)
            },
            Uop::DivF64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::DivF64, dst, lhs, rhs, env, insts)
            },
            // no stencil yet: the body refuses and stays interpreted (the
            // honest degradation), tier 1 answers the op
            Uop::NegF64 { .. } | Uop::CaptureStore { .. } => Err(LowerError::Unsupported {
                pc,
                op: uop_name(uop),
            }),
            Uop::EqI64 { dst, lhs, rhs } => self.binary(pc, Bin::EqI64, dst, lhs, rhs, env, insts),
            Uop::NeqI64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::NeqI64, dst, lhs, rhs, env, insts)
            },
            Uop::LtI64 { dst, lhs, rhs } => self.binary(pc, Bin::LtI64, dst, lhs, rhs, env, insts),
            Uop::GeI64 { dst, lhs, rhs } => self.binary(pc, Bin::GeI64, dst, lhs, rhs, env, insts),
            Uop::LeI64 { dst, lhs, rhs } => self.binary(pc, Bin::LeI64, dst, lhs, rhs, env, insts),
            Uop::GtI64 { dst, lhs, rhs } => self.binary(pc, Bin::GtI64, dst, lhs, rhs, env, insts),
            Uop::EqF64 { dst, lhs, rhs } => self.binary(pc, Bin::EqF64, dst, lhs, rhs, env, insts),
            Uop::NeqF64 { dst, lhs, rhs } => {
                self.binary(pc, Bin::NeqF64, dst, lhs, rhs, env, insts)
            },
            Uop::LtF64 { dst, lhs, rhs } => self.binary(pc, Bin::LtF64, dst, lhs, rhs, env, insts),
            Uop::GeF64 { dst, lhs, rhs } => self.binary(pc, Bin::GeF64, dst, lhs, rhs, env, insts),
            Uop::LeF64 { dst, lhs, rhs } => self.binary(pc, Bin::LeF64, dst, lhs, rhs, env, insts),
            Uop::GtF64 { dst, lhs, rhs } => self.binary(pc, Bin::GtF64, dst, lhs, rhs, env, insts),
            Uop::EqBool { dst, lhs, rhs } => {
                self.binary(pc, Bin::EqBool, dst, lhs, rhs, env, insts)
            },
            Uop::NeqBool { dst, lhs, rhs } => {
                self.binary(pc, Bin::NeqBool, dst, lhs, rhs, env, insts)
            },
            Uop::EqStr { dst, lhs, rhs } => self.binary(pc, Bin::EqStr, dst, lhs, rhs, env, insts),
            Uop::NeqStr { dst, lhs, rhs } => {
                self.binary(pc, Bin::NeqStr, dst, lhs, rhs, env, insts)
            },
            Uop::StrCat { dst, lhs, rhs } => {
                self.binary(pc, Bin::StrCat, dst, lhs, rhs, env, insts)
            },
            Uop::CvtI2F { dst, src } => {
                let src = self.read(env, pc, src, Some(SlotType::I64))?;
                let v = self.vreg(SlotType::F64);
                insts.push(Ins::Cvt {
                    dst: v,
                    op: Cvt::I2F,
                    src,
                    pc,
                });
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            Uop::CvtF2I { dst, src } => {
                let src = self.read(env, pc, src, Some(SlotType::F64))?;
                let v = self.vreg(SlotType::I64);
                insts.push(Ins::Cvt {
                    dst: v,
                    op: Cvt::F2I,
                    src,
                    pc,
                });
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            Uop::TagTest { dst, src, tag } | Uop::TagTestNot { dst, src, tag } => {
                let src = self.read(env, pc, src, Some(SlotType::Tag))?;
                let v = self.vreg(SlotType::Bool);
                // the fallible dispatch: the test over the site's tag
                // register marks its split, the fail side typing the
                // payload position by the row's own failure kind — only
                // while the payload slot still holds the site's own
                // register, a stream that rewrote the word keeping the
                // unmarked join
                if let Some(fact) = self.fallible_tags[src.index()]
                    && env.get(usize::from(fact.slot)).copied().flatten() == Some(fact.payload)
                    && let Some(mark) = match fact.ok {
                        Some(ok_tag) if tag == ok_tag => Some(Mark::OtherArm),
                        Some(_) => Some(Mark::BothArms),
                        None if tag == ds_abi::native::NURSERY_BOUNDARY_ERR => Some(Mark::TakenArm),
                        // a non-ERR tag on the boundary's discriminant
                        // names no arm: the runtime word is always the
                        // ok or the err code
                        None => None,
                    }
                {
                    self.dispatches[v.index()] = Some(Dispatch {
                        slot: fact.slot,
                        fail: fact.fail,
                        mark,
                        not: matches!(uop, Uop::TagTestNot { .. }),
                    });
                }
                insts.push(if matches!(uop, Uop::TagTestNot { .. }) {
                    Ins::TagTestNot { dst: v, src, tag }
                } else {
                    Ins::TagTest { dst: v, src, tag }
                });
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            Uop::TagNew { dst, tag } => {
                let v = self.vreg(SlotType::Tag);
                insts.push(Ins::TagNew { dst: v, tag });
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            // a MOV is a rebinding: the value's register is the slot's now
            Uop::Mov { dst, src } => {
                let v = self.read(env, pc, src, None)?;
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            Uop::Jmp { target } => Ok(Some(Term::Jmp {
                target: Self::block_of_pc(block_at, target)?,
                args: Self::exit_env(env, params),
                pc,
            })),
            // JMPIF jumps on true; JMPIF_NOT on false — the same predicate,
            // its arms swapped
            Uop::Jmpif { cond, target } => {
                let cond = self.read(env, pc, cond, Some(SlotType::Bool))?;
                let target = Self::block_of_pc(block_at, target)?;
                let otherwise = Self::block_of_pc(block_at, pc + 1)?;
                let targs = Self::exit_env(env, params);
                let oargs = targs.clone();
                self.mark_dispatch_edges(cond, target, otherwise);
                Ok(Some(Term::Jmpif {
                    cond,
                    target,
                    targs,
                    otherwise,
                    oargs,
                    pc,
                }))
            },
            Uop::JmpifNot { cond, target } => {
                let cond = self.read(env, pc, cond, Some(SlotType::Bool))?;
                let otherwise = Self::block_of_pc(block_at, target)?;
                let target = Self::block_of_pc(block_at, pc + 1)?;
                let targs = Self::exit_env(env, params);
                let oargs = targs.clone();
                self.mark_dispatch_edges(cond, target, otherwise);
                Ok(Some(Term::Jmpif {
                    cond,
                    target,
                    targs,
                    otherwise,
                    oargs,
                    pc,
                }))
            },
            Uop::Ret { src } => {
                let word = self.read(env, pc, src, None)?;
                Ok(Some(Term::Ret { word }))
            },
            Uop::RetSpan { src, n } => {
                let mut words = Vec::with_capacity(usize::from(n));
                for offset in 0..u16::from(n) {
                    let slot = u8::try_from(u16::from(src) + offset)
                        .map_err(|_| LowerError::UndefSlotRead { pc, slot: u8::MAX })?;
                    words.push(self.read(env, pc, slot, None)?);
                }
                Ok(Some(Term::RetSpan { words }))
            },
            Uop::Halt { slot } => {
                let word = self.read(env, pc, slot, None)?;
                Ok(Some(Term::Halt { word }))
            },
            Uop::Call { callee, nargs } => {
                self.lower_plain_call(pc, callee, nargs, false, env, insts)
            },
            Uop::Callt { callee, nargs } => {
                self.lower_plain_call(pc, callee, nargs, true, env, insts)
            },
            Uop::Callg { callee, nargs } => {
                self.lower_generic_call(pc, callee, nargs, false, env, insts)
            },
            Uop::Calltg { callee, nargs } => {
                self.lower_generic_call(pc, callee, nargs, true, env, insts)
            },
            Uop::Calls { callee_slot, nargs } => {
                self.lower_calls(pc, callee_slot, nargs, None, env, insts)
            },
            Uop::CallsSpan { callee_slot, span } => {
                self.lower_calls_span(pc, callee_slot, span, env, insts)
            },
            // the error trace mark: an ordered effect, no result and no
            // dataflow — the ring record stays tier-1 state, the SSA keeps
            // only the order
            Uop::ErrMark => {
                insts.push(Ins::ErrMark);
                Ok(None)
            },
            // the loop-head mark: the packed cursor lands in the frame's
            // mark word (an i64 spelling), the paired restore reading the
            // same bits. The bracket depth the walk keeps (the blocks sit
            // in stream order) stamps each arena concat between the pair
            Uop::ArenaMark { dst } => {
                let v = self.vreg(SlotType::I64);
                insts.push(Ins::ArenaMark { dst: v, pc });
                self.write(env, pc, dst, v)?;
                self.brackets += 1;
                Ok(None)
            },
            Uop::ArenaRestore { src } => {
                let v = self.read(env, pc, src, Some(SlotType::I64))?;
                insts.push(Ins::ArenaRestore { src: v, pc });
                self.brackets = self.brackets.saturating_sub(1);
                Ok(None)
            },
            // the designated temporary: the same byte join as STRCAT over
            // both string domains, the bytes landing in the running
            // fiber's frame arena. The bracket fact rides the
            // instruction: a site no mark/restore pair encloses keeps the
            // frame-close face interpreter-only, and the writer refuses it
            Uop::StrCatArena { dst, lhs, rhs } => {
                let lhs = self.read(env, pc, lhs, Some(SlotType::Ref))?;
                let rhs = self.read(env, pc, rhs, Some(SlotType::Ref))?;
                let v = self.vreg(SlotType::Ref);
                insts.push(Ins::ArenaConcat {
                    dst: v,
                    lhs,
                    rhs,
                    pc,
                    bracketed: self.brackets > 0,
                });
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
            // the closure construction: the header is the minted callable
            // word (tier 1 demands the Fn word and traps the mismatch, the
            // read's own kind demand), the capture block the overlay words
            // 0..n. The object acquires one count per Ref capture as it
            // adopts the block — the acquire lives in the op, the shim
            // runs it, and the staged sources keep their own counts
            Uop::ClosureNew { dst, func, n } => {
                let func = self.read(env, pc, func, Some(SlotType::Fn))?;
                let mut caps = Vec::with_capacity(usize::from(n));
                for offset in 0..usize::from(n) {
                    let slot =
                        u8::try_from(self.facts.body_len + offset).expect("overlay words fit u8");
                    caps.push(self.read(env, pc, slot, None)?);
                }
                let v = self.vreg(SlotType::Ref);
                insts.push(Ins::ClosureNew {
                    dst: v,
                    func,
                    caps,
                    pc,
                });
                self.write(env, pc, dst, v)?;
                Ok(None)
            },
        }
    }

    /// A plain CALL/CALLT: resolve the callee, emit the call carrying the
    /// tail fact. The body's trailing tail call is the frame's exit —
    /// the callee's answer rides the frame back — so the site also emits
    /// the return its answer words name.
    fn lower_plain_call(
        &mut self,
        pc: u32,
        callee: ConstIdx,
        nargs: u8,
        tail: bool,
        env: &mut [Option<Vreg>],
        insts: &mut Vec<Ins>,
    ) -> Result<Option<Term>, LowerError> {
        let (callee, kinds, fail) = self.resolve_plain(pc, callee)?;
        let dsts = self.emit_call(
            pc,
            callee,
            SiteShape::plain(nargs, tail),
            &kinds,
            fail,
            env,
            insts,
        )?;
        Ok(self.tail_exit_term(pc, tail, &kinds, dsts))
    }

    /// A CALLG/CALLTG: resolve the callee and its evidence count, emit
    /// the generic call. The trailing CALLTG carries the same exit rule
    /// the plain tail call does.
    fn lower_generic_call(
        &mut self,
        pc: u32,
        callee: ConstIdx,
        nargs: u8,
        tail: bool,
        env: &mut [Option<Vreg>],
        insts: &mut Vec<Ins>,
    ) -> Result<Option<Term>, LowerError> {
        let (callee, ev_count, kinds, fail) = self.resolve_generic(pc, callee, nargs)?;
        let dsts = self.emit_call(
            pc,
            callee,
            SiteShape::generic(nargs, ev_count, tail),
            &kinds,
            fail,
            env,
            insts,
        )?;
        Ok(self.tail_exit_term(pc, tail, &kinds, dsts))
    }

    /// The return a trailing tail call emits: the answer words the call
    /// defined name the frame's own answer, exactly the value tier 1
    /// returns from the transfer. A tail call the body continues past
    /// (its own block holds whatever follows) emits nothing.
    fn tail_exit_term(
        &self,
        pc: u32,
        tail: bool,
        kinds: &[SlotType],
        dsts: Vec<Vreg>,
    ) -> Option<Term> {
        if !tail || self.tail_exit_pc != Some(pc) {
            return None;
        }
        Some(if kinds.len() == 1 {
            Term::Ret { word: dsts[0] }
        } else {
            Term::RetSpan { words: dsts }
        })
    }

    /// A CALLS: the callable-word call form, the ISA's one dynamic
    /// dispatch point. Tier 1 resolves the callee word at runtime and
    /// demands the slot's Fn/Ref classification and the word's callable
    /// kind; the lowering mirrors those demands statically. A word a
    /// mint names resolves statically — the word's defining load is the
    /// target resolution — and lowers onto the plain call instruction,
    /// the answer kinds read off the resolved function's plan, exactly
    /// `CALL`'s rule. A word no mint names (a callable parameter, a
    /// closure word, a word across a block edge, a call answer) carries
    /// its target as runtime data the lowered words do not state: a
    /// spanned site (whose pool entry carries the answer kinds the
    /// callee's fn type solved at the site — the frame's overlay slot
    /// kinds are a cross-site union and cannot spell one site's answer)
    /// lowers onto the dynamic call instruction, and a plain site
    /// carrying no span refuses, honestly, instead of guessing a width.
    fn lower_calls(
        &mut self,
        pc: u32,
        callee_slot: u8,
        nargs: u8,
        span: Option<&[SlotType]>,
        env: &mut [Option<Vreg>],
        insts: &mut Vec<Ins>,
    ) -> Result<Option<Term>, LowerError> {
        // the slot's static classification selects the read, never a
        // runtime value test — tier 1's own boundary
        match self.facts.slot_tys.get(usize::from(callee_slot)).copied() {
            Some(SlotType::Fn | SlotType::Ref) => {},
            Some(found) => {
                return Err(LowerError::SlotTypeMismatch {
                    pc,
                    expected: SlotType::Fn,
                    found,
                });
            },
            None => {
                return Err(LowerError::UndefSlotRead {
                    pc,
                    slot: callee_slot,
                });
            },
        }
        let word = self.read(env, pc, callee_slot, None)?;
        match self.vregs[word.index()] {
            // a scalar mint's register, or a value-site closure word: tier 1
            // reads the Ref's header through the object, and no mint can
            // name it — only a spanned site covers it
            SlotType::Fn | SlotType::Ref => {},
            found => {
                return Err(LowerError::SlotTypeMismatch {
                    pc,
                    expected: SlotType::Fn,
                    found,
                });
            },
        }
        if let Some(func) = self.mints[word.index()] {
            return self.lower_minted_calls(pc, func, nargs, env, insts);
        }
        let Some(kinds) = span else {
            return Err(LowerError::Unsupported { pc, op: "CALLS" });
        };
        let base = self.facts.body_len;
        // the arguments and the answer share the overlay: whichever
        // span is wider sizes it
        let needed = usize::from(nargs).max(kinds.len());
        if needed > self.facts.arg_area_len {
            return Err(LowerError::StagingOverflow {
                pc,
                needed,
                arg_area_len: self.facts.arg_area_len,
            });
        }
        let mut args = Vec::with_capacity(usize::from(nargs));
        for slot in base..base + usize::from(nargs) {
            let slot = u8::try_from(slot).expect("slot fits u8");
            args.push(self.read(env, pc, slot, None)?);
        }
        let dsts: Vec<Vreg> = kinds.iter().map(|&ty| self.vreg(ty)).collect();
        insts.push(Ins::Calls {
            callee: word,
            args,
            dsts: dsts.clone(),
            pc,
        });
        for (offset, &dst) in dsts.iter().enumerate() {
            let slot = u8::try_from(base + offset).expect("slot fits u8");
            self.write(env, pc, slot, dst)?;
        }
        Ok(None)
    }

    /// A minted CALLS word's static half: the mint names the target, so
    /// the site lowers onto the plain call instruction, the callee's
    /// arity demanded where tier 1 resolves the word and the answer
    /// kinds read off its own plan.
    fn lower_minted_calls(
        &mut self,
        pc: u32,
        func: u32,
        nargs: u8,
        env: &mut [Option<Vreg>],
        insts: &mut Vec<Ins>,
    ) -> Result<Option<Term>, LowerError> {
        let at = usize::try_from(func)
            .ok()
            .filter(|&i| i < self.answers.len())
            .ok_or(LowerError::PoolIndexOutOfRange {
                pc,
                kidx: u16::try_from(func).unwrap_or(u16::MAX),
            })?;
        // tier 1 demands the arity where it resolves the word, per call
        let params_len = self.layouts[at].params_len();
        if usize::from(nargs) != params_len {
            return Err(LowerError::ArityMismatch {
                pc,
                expected: params_len,
                given: nargs,
            });
        }
        let kinds = self.answer_facts(pc, at, func)?.kinds.clone();
        self.emit_call(
            pc,
            Callee::Uop(func),
            SiteShape::plain(nargs, false),
            &kinds,
            None,
            env,
            insts,
        )?;
        Ok(None)
    }

    /// A `CALLS_SPAN` site: the pool entry carries the site's staged
    /// argument count and answer span — the same demands the plain form
    /// states as operands — and the shared CALLS walk takes them from
    /// there.
    fn lower_calls_span(
        &mut self,
        pc: u32,
        callee_slot: u8,
        span: ConstIdx,
        env: &mut [Option<Vreg>],
        insts: &mut Vec<Ins>,
    ) -> Result<Option<Term>, LowerError> {
        let (nargs, kinds) = match self.pool_entry(pc, span)? {
            PoolConst::CallsSpan { nargs, answer } => (*nargs, answer.clone()),
            entry => {
                return Err(LowerError::PoolKindMismatch {
                    pc,
                    kidx: span.0,
                    expected: PoolKind::CallsSpan,
                    found: PoolKind::of(entry),
                });
            },
        };
        self.lower_calls(pc, callee_slot, nargs, Some(&kinds), env, insts)
    }

    fn binary(
        &mut self,
        pc: u32,
        op: Bin,
        dst: u8,
        lhs: u8,
        rhs: u8,
        env: &mut [Option<Vreg>],
        insts: &mut Vec<Ins>,
    ) -> Result<Option<Term>, LowerError> {
        let want = op.operand_ty();
        let lhs = self.read(env, pc, lhs, Some(want))?;
        let rhs = self.read(env, pc, rhs, Some(want))?;
        let v = self.vreg(op.result_ty());
        insts.push(Ins::Binary {
            dst: v,
            op,
            lhs,
            rhs,
            pc,
        });
        self.write(env, pc, dst, v)?;
        Ok(None)
    }
}

fn uop_name(uop: Uop) -> &'static str {
    match uop {
        Uop::NegF64 { .. } => "NEG_F64",
        Uop::ErrMark => "ERR_MARK",
        Uop::ArenaMark { .. } => "ARENA_MARK",
        Uop::ArenaRestore { .. } => "ARENA_RESTORE",
        Uop::StrCatArena { .. } => "STRCAT_ARENA",
        Uop::ClosureNew { .. } => "CLOSURE_NEW",
        Uop::CaptureStore { .. } => "CAPTURE_STORE",
        _ => "unreachable uop naming",
    }
}

/// The answer word kinds a builtin row's call site answers. The table floors a
/// tag-less, a borrowed, a keyed fallible, and a checked read's width, so those
/// read the span their pool entry carries (the checked read's ok payload is the
/// element's own span, a site fact); an entry without one refuses instead of
/// describing a span the call's own result type sizes. A generic row keyed by
/// its result type (the fold's answer is the folded type's own span) reads the
/// same pool record on the generic path — the plain rows of the shape keep the
/// raw floor, their honest sites the plain `FuncRef` spelling.
/// The failure payload kind a fallible row declares, `None` for every
/// other shape: the fact the fail side's dispatch marks carry.
fn fail_payload_of(shape: NativeShape) -> Option<SlotType> {
    match shape {
        NativeShape::Fallible { fail_payload, .. }
        | NativeShape::FallibleByResultType { fail_payload, .. } => Some(fail_payload),
        _ => None,
    }
}

pub(crate) fn answer_width(
    pc: u32,
    index: u32,
    shape: NativeShape,
    answer: Option<&[SlotType]>,
    generic: bool,
) -> Result<Vec<SlotType>, LowerError> {
    match shape {
        NativeShape::Total(kind) => Ok(vec![kind]),
        NativeShape::Fallible { payload, .. } => Ok(vec![SlotType::Tag, payload]),
        NativeShape::TotalByResultType if generic => answer
            .map(<[SlotType]>::to_vec)
            .ok_or(LowerError::IndeterminateAnswerWidth { pc, index }),
        // one word: its kind the receiver's instance, or the call's result
        // type where only the plain path reads the row (the honest plain
        // site spells no pool record)
        NativeShape::TotalByInstance | NativeShape::TotalByResultType => Ok(vec![SlotType::Raw]),
        NativeShape::TaglessTotal
        | NativeShape::Borrowed
        | NativeShape::FallibleByResultType { .. }
        | NativeShape::Checked => answer
            .map(<[SlotType]>::to_vec)
            .ok_or(LowerError::IndeterminateAnswerWidth { pc, index }),
    }
}

/// The frame-entry zero word a slot kind admits, or `None` for the kinds
/// whose zero is a lie (a reference or callable word).
fn zeroable(ty: SlotType) -> bool {
    matches!(
        ty,
        SlotType::I64
            | SlotType::I32
            | SlotType::F64
            | SlotType::Bool
            | SlotType::Tag
            | SlotType::Raw
    )
}

/// The capture-block fact the module's construction sites prove about a
/// body: the record carries no capture count, but every `CLOSURE_NEW`
/// names its callee body through the minted callable word it stages and
/// blocks exactly the words the body's frame receives past its parameters
/// (the CALLS copy-in writes the block, then the reserved closure word
/// the mut window reads). The entry model reads the same fact statically:
/// a named body binds those slots as incoming words, never as the
/// frame-entry zero word a plain local starts at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Captures {
    /// No construction site names the body: a plain function, its locals
    /// starting at the frame-entry zero word.
    Unnamed,
    /// Every naming site stages this many capture words.
    Counted(usize),
    /// The naming sites disagree: the body's incoming shape is ambiguous,
    /// and the body stays interpreted.
    Contested,
}

/// Walks every record's body — the refused ones included, their
/// construction sites still proving their callees' capture facts —
/// tracking each slot's minted callable word the way the SSA walk carries
/// its mints, and records every construction site's block width against
/// the body it names. A site whose mint the linear walk lost attributes
/// nothing: honest constructors mint the word immediately before the
/// site.
fn capture_facts(records: &[Function]) -> Vec<Captures> {
    let mut facts: Vec<Captures> = records.iter().map(|_| Captures::Unnamed).collect();
    for record in records {
        let mut mint_of: Vec<Option<u32>> = vec![None; record.layout().slots().len()];
        for (pc, &word) in record.code().iter().enumerate() {
            let Ok(Inst::Uop(uop)) = Inst::decode(u32::try_from(pc).unwrap_or(u32::MAX), word)
            else {
                continue;
            };
            match uop {
                Uop::Kconst { dst, kidx } => {
                    mint_of[usize::from(dst)] = match record.constants().get(usize::from(kidx.0)) {
                        Some(Constant::FuncRef {
                            key: FuncRefKey::Dep(0),
                            func,
                        }) => Some(*func),
                        _ => None,
                    };
                },
                Uop::Mov { dst, src } => {
                    let src = usize::from(src);
                    let dst = usize::from(dst);
                    if dst < mint_of.len() {
                        mint_of[dst] = mint_of.get(src).copied().flatten();
                    }
                },
                Uop::ClosureNew { func, n, .. } => {
                    let Some(at) = mint_of.get(usize::from(func)).copied().flatten() else {
                        continue;
                    };
                    let Some(slot) = facts.get_mut(usize::try_from(at).unwrap_or(usize::MAX))
                    else {
                        continue;
                    };
                    let width = usize::from(n);
                    *slot = match *slot {
                        Captures::Unnamed => Captures::Counted(width),
                        Captures::Counted(same) if same == width => Captures::Counted(same),
                        _ => Captures::Contested,
                    };
                },
                _ => {},
            }
        }
    }
    facts
}

fn lower_function(
    record: &Function,
    body: &[Inst],
    own: &AnswerFacts,
    answers: &[Option<AnswerFacts>],
    layouts: &[&FrameLayout],
    captures: Captures,
    pool_base: usize,
) -> Result<SsaFunction, LowerError> {
    let facts = facts_of(record);
    let slot_tys = facts.slot_tys.clone();
    let body_len = facts.body_len;
    let pool = lower_pool(record, answers.len())?;
    // an ambiguous incoming shape keeps the body interpreted: the
    // construction sites prove one block width, never two
    if matches!(captures, Captures::Contested) {
        return Err(LowerError::Unsupported {
            pc: 0,
            op: "CAPTURES",
        });
    }
    let block_width = match captures {
        Captures::Counted(width) => Some(width),
        _ => None,
    };

    // leaders: the body's first word, every jump target, every word after a
    // terminator
    let mut leader = vec![false; body.len()];
    leader[0] = true;
    for (pc, inst) in body.iter().enumerate() {
        let jumps = match *inst {
            Inst::Uop(
                Uop::Jmp { target } | Uop::Jmpif { target, .. } | Uop::JmpifNot { target, .. },
            ) => Some(target as usize),
            _ => None,
        };
        let ends = matches!(
            *inst,
            Inst::Uop(
                Uop::Jmp { .. }
                    | Uop::Jmpif { .. }
                    | Uop::JmpifNot { .. }
                    | Uop::Ret { .. }
                    | Uop::RetSpan { .. }
                    | Uop::Halt { .. }
            )
        );
        if let Some(target) = jumps {
            leader[target] = true;
        }
        if ends {
            let next = pc + 1;
            if next < body.len() {
                leader[next] = true;
            }
        }
    }
    let mut block_at: Vec<Option<BlockId>> = vec![None; body.len()];
    let mut leaders = Vec::new();
    for (pc, &is_leader) in leader.iter().enumerate() {
        if is_leader {
            let id = BlockId(u32::try_from(leaders.len()).expect("block count fits u32"));
            block_at[pc] = Some(id);
            leaders.push(pc);
        }
    }

    let mut lowerer = Lowerer {
        facts,
        answers,
        layouts,
        pool,
        pool_base,
        vregs: Vec::new(),
        mints: Vec::new(),
        fallible_tags: Vec::new(),
        dispatches: Vec::new(),
        edge_marks: std::collections::HashMap::new(),
        block: BlockId(0),
        brackets: 0,
        tail_exit_pc: tail_call_exit(body).map(|(pc, ..)| pc),
    };
    let overlay_defs = OverlayMustDefs::analyze(
        body,
        body_len,
        lowerer.facts.slots,
        &leaders,
        &lowerer.pool,
        answers,
    );
    let mut blocks: Vec<Block> = Vec::with_capacity(leaders.len());
    let mut preds: Vec<Vec<BlockId>> = vec![Vec::new(); leaders.len()];

    for (index, &start) in leaders.iter().enumerate() {
        let id = BlockId(u32::try_from(index).expect("block count fits u32"));
        lowerer.block = id;
        let mut params = Vec::new();
        let mut env: Vec<Option<Vreg>> = vec![None; lowerer.facts.slots];
        let mut insts = Vec::new();
        if index == 0 {
            // the entry: the parameters are the frame's slots, one per
            // body slot and overlay word alike so the exit environment
            // transfers uniformly; the locals start at the frame-entry
            // zero word (the value stack's grow default — its own
            // LoadZero word), and a never-written reference local plus
            // every overlay word keep their parameter unbound — reads
            // refuse statically, edges transfer the anchor. A body a
            // construction site names receives its capture block past the
            // parameters (and the reserved closure word past the block,
            // the mut window's address): those slots are incoming words
            // the copy-in stages before the body runs, never zero words —
            // binding them as locals would zero the staged captures
            let incoming = lowerer
                .facts
                .params_len
                .saturating_add(block_width.unwrap_or(0))
                .saturating_add(usize::from(block_width.is_some_and(|w| w > 0)));
            for slot in 0..lowerer.facts.slots {
                let ty = slot_tys[slot];
                let v = lowerer.vreg(ty);
                params.push(v);
                if slot < lowerer.facts.params_len || slot < incoming.min(body_len) {
                    env[slot] = Some(v);
                } else if slot < body_len && zeroable(ty) {
                    insts.push(Ins::LoadZero { dst: v });
                    env[slot] = Some(v);
                }
            }
        } else {
            // the overlay parameters bind only where every path holds a
            // write (the must-def admission); the rest stay unbound — a
            // read refuses and the edge transfers the anchor word, whose
            // value no successor observes
            let vouched = overlay_defs.at(id);
            for slot in 0..lowerer.facts.slots {
                let v = lowerer.vreg(slot_tys[slot]);
                params.push(v);
                if slot < body_len || vouched.contains(&u8::try_from(slot).expect("slot fits u8")) {
                    env[slot] = Some(v);
                }
            }
        }
        // walk the block's words; a block that reaches its successor
        // without a jump falls through, and the implicit edge is the
        // terminator
        let mut term: Option<Term> = None;
        let mut pc = start;
        while pc < body.len() {
            let inst = body[pc];
            let pc_u32 = u32::try_from(pc).expect("pc fits u32");
            if let Some(ended) =
                lowerer.lower_inst(&block_at, pc_u32, inst, &mut env, &mut insts, &params)?
            {
                term = Some(ended);
                break;
            }
            pc += 1;
            if pc < body.len() && leader[pc] {
                // the implicit fallthrough edge is the terminator
                let fallthrough_pc = u32::try_from(pc).expect("pc fits u32");
                term = Some(Term::Jmp {
                    target: block_at[pc].expect("a leader carries its block id"),
                    args: Lowerer::exit_env(&env, &params),
                    // the fallthrough carries no stream word of its own:
                    // its pc names the landing, and no door ever rides it
                    pc: fallthrough_pc,
                });
                break;
            }
        }
        let Some(term) = term else {
            return Err(LowerError::MissingTerminator {
                pc: u32::try_from(start).expect("pc fits u32"),
            });
        };
        match &term {
            Term::Jmp { target, .. } => preds[target.index()].push(id),
            Term::Jmpif {
                target, otherwise, ..
            } => {
                preds[target.index()].push(id);
                preds[otherwise.index()].push(id);
            },
            _ => {},
        }
        blocks.push(Block {
            params,
            insts,
            term,
        });
    }

    // every block except the entry needs at least one edge
    for (id, block_preds) in preds.iter().enumerate().skip(1) {
        if block_preds.is_empty() {
            return Err(LowerError::UnreachableBlock {
                block: BlockId(u32::try_from(id).expect("block count fits u32")),
            });
        }
    }

    // the parameters' static kinds: the join of the words the incoming
    // edges transfer, the marks' fail-side fact where a fallible dispatch
    // named it. The refinement is one-sided — only a `Raw` parameter
    // moves, a real kind never does — so a function today's typing
    // compiles the join cannot refuse: the strict gate's `Raw` refusals
    // release, the boundary Facts' `Raw` refusals release, nothing else
    // reads the parameter kinds. The entry keeps the layout's own kinds:
    // the seam stages the frame by the record's own spelling.
    for (index, block) in blocks.iter().enumerate().skip(1) {
        let target = BlockId(u32::try_from(index).expect("block count fits u32"));
        let vouched = overlay_defs.at(target);
        for (slot, &param) in block.params.iter().enumerate() {
            let slot = u8::try_from(slot).expect("slot fits u8");
            if usize::from(slot) >= body_len && !vouched.contains(&slot) {
                continue;
            }
            if slot_tys[usize::from(slot)] != SlotType::Raw {
                continue;
            }
            let mut joined: Option<SlotType> = None;
            let mut agreed = true;
            for &pred in &preds[index] {
                let args = match &blocks[pred.index()].term {
                    Term::Jmp { args, .. } => args,
                    Term::Jmpif {
                        target: dest,
                        targs,
                        oargs,
                        ..
                    } => {
                        if *dest == target {
                            targs
                        } else {
                            oargs
                        }
                    },
                    Term::Ret { .. } | Term::RetSpan { .. } | Term::Halt { .. } => continue,
                };
                let Some(&arg) = args.get(usize::from(slot)) else {
                    agreed = false;
                    break;
                };
                let kind = match lowerer.edge_marks.get(&(pred.0, target.0)) {
                    Some(&(marked_slot, kind)) if marked_slot == slot => kind,
                    _ => lowerer.vregs[arg.index()],
                };
                match joined {
                    None => joined = Some(kind),
                    Some(have) if have == kind => {},
                    _ => {
                        agreed = false;
                        break;
                    },
                }
            }
            if agreed
                && let Some(kind) = joined
                && kind != SlotType::Raw
            {
                lowerer.vregs[param.index()] = kind;
            }
        }
    }

    let answer = own.shape;
    Ok(SsaFunction {
        name: record.name().to_owned(),
        slot_tys,
        params_len: lowerer.facts.params_len,
        body_len,
        pool: lowerer.pool,
        vregs: lowerer.vregs,
        blocks,
        answer,
    })
}

fn lower_pool(record: &Function, func_count: usize) -> Result<Vec<PoolConst>, LowerError> {
    record
        .constants()
        .iter()
        .enumerate()
        .map(|(at, constant)| {
            let kidx = u16::try_from(at).expect("the pool fits u16");
            match constant {
                Constant::I64(v) => Ok(PoolConst::I64(*v)),
                Constant::F64(v) => Ok(PoolConst::F64(*v)),
                Constant::Bool(v) => Ok(PoolConst::Bool(*v)),
                Constant::Str(text) => Ok(PoolConst::Str(text.clone())),
                Constant::FuncRef { key, func } => match key {
                    // position 0: the enclosing module, callees resolved within
                    FuncRefKey::Dep(0) => {
                        if usize::try_from(*func).is_ok_and(|f| f < func_count) {
                            Ok(PoolConst::UopFunc(*func))
                        } else {
                            Err(LowerError::CalleeIndexOutOfRange { kidx, func: *func })
                        }
                    },
                    FuncRefKey::Dep(position) => Err(LowerError::PoolCalleeUnsupported {
                        kidx,
                        callee: UnsupportedCallee::ForeignModule(*position),
                    }),
                    FuncRefKey::Native(name) if name == BUILTIN => Ok(PoolConst::Builtin(*func)),
                    // the reserved platform surface: the row table owns
                    // the signature, the installed platform the body —
                    // index-addressed exactly as the loader resolves it
                    FuncRefKey::Native(name) if name == STD_PLATFORM_NAME => {
                        Ok(PoolConst::Platform(*func))
                    },
                    FuncRefKey::Native(name) => Err(LowerError::PoolCalleeUnsupported {
                        kidx,
                        callee: UnsupportedCallee::ForeignNative(name.clone()),
                    }),
                },
                // a tag naming the enclosing module still resolves through
                // the function table, whose own record sizes its answer
                Constant::NativeCall { key, func, answer } => match key {
                    FuncRefKey::Dep(0) => {
                        if usize::try_from(*func).is_ok_and(|f| f < func_count) {
                            Ok(PoolConst::UopFunc(*func))
                        } else {
                            Err(LowerError::CalleeIndexOutOfRange { kidx, func: *func })
                        }
                    },
                    FuncRefKey::Dep(position) => Err(LowerError::PoolCalleeUnsupported {
                        kidx,
                        callee: UnsupportedCallee::ForeignModule(*position),
                    }),
                    FuncRefKey::Native(name) if name == BUILTIN => Ok(PoolConst::NativeCall {
                        index: *func,
                        answer: answer.clone(),
                    }),
                    FuncRefKey::Native(name) => Err(LowerError::PoolCalleeUnsupported {
                        kidx,
                        callee: UnsupportedCallee::ForeignNative(name.clone()),
                    }),
                },
                Constant::Bound { module, .. } => Err(LowerError::PoolCalleeUnsupported {
                    kidx,
                    callee: UnsupportedCallee::Bound(module.clone()),
                }),
                Constant::CallsSpan { nargs, answer } => Ok(PoolConst::CallsSpan {
                    nargs: *nargs,
                    answer: answer.clone(),
                }),
            }
        })
        .collect()
}
