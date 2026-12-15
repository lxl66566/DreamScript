//! The lowering's coverage boundary, pinned construct by construct: every word
//! of the tier-1 body vocabulary either lowers to a named block shape or
//! refuses with a typed error, never the other way around.
//!
//! The row table matches [`Uop`] exhaustively, so a vocabulary addition in
//! `ds-abi` fails this file's compilation until the new construct's side of the
//! split is stated here. Four further exhaustive matches pin the vocabularies
//! the pin itself renders (instructions, terminators, errors, refusal details),
//! so a renamed or added variant reds instead of slipping past a wildcard.
//!
//! A refusal row also pins the word the error names: the construct's own pc,
//! never the function's first word.

use ds_abi::{
    BoundRet, ConstIdx, FrameLayout, SlotType,
    native::{GENERIC_NATIVES, NATIVES, NativeModule},
    uop::{RcOp, Uop},
};
use ds_jit::{
    AnswerShape, Ins, LowerError, LoweredModule, PoolKind, SsaFunction, Term,
    lower::{UnsupportedCallee, lower},
};
use ds_mod::{Constant, FuncRefKey, Hash128, Module, TargetClass};

/// The builtin row a callable-word refusal addresses.
const LIST_NEW: u32 = ds_abi::native::BUILTIN_LIST_NEW;

/// The ok discriminant the checked reads answer.
const IO_OK: u8 = ds_abi::native::PLATFORM_IO_OK;

/// One pool entry in the row DSL, materialized the way a dsmod constant does.
#[derive(Clone, Copy)]
enum Pool {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(&'static str),
    /// The fixture module's own function at this name.
    Callee(&'static str),
    /// A builtin row's table index.
    Builtin(u32),
    /// A platform world-op's table index (the std surface).
    Platform(u32),
    /// A builtin row's table index beside the answer span its call site
    /// sizes.
    NativeCall {
        index: u32,
        answer: &'static [SlotType],
    },
    /// A callable-call site's own shape: the staged argument count and
    /// the answer span.
    CallsSpan {
        nargs: u8,
        answer: &'static [SlotType],
    },
}

/// One fixture function: the frame facts, the pool, the body words.
struct FnFix {
    name: &'static str,
    slots: Vec<SlotType>,
    params: usize,
    args: usize,
    pool: Vec<Pool>,
    body: Vec<ds_abi::Inst>,
}

impl FnFix {
    /// A body opening with `FUNCF` and continuing with `ops`.
    fn new(
        name: &'static str,
        slots: &[SlotType],
        params: usize,
        args: usize,
        pool: Vec<Pool>,
        ops: &[Uop],
    ) -> Self {
        let mut body = Vec::with_capacity(ops.len() + 1);
        body.push(ds_abi::Inst::Uop(Uop::Funcf {
            frame_slots: u16::try_from(slots.len()).expect("the fixture frame fits u16"),
        }));
        body.extend(ops.iter().copied().map(ds_abi::Inst::Uop));
        Self {
            name,
            slots: slots.to_vec(),
            params,
            args,
            pool,
            body,
        }
    }
}

/// What the lowering must answer for one fixture module.
enum Want {
    /// It accepts, and every function renders exactly this shape, in table
    /// order.
    Accepts(Vec<&'static str>),
    /// It refuses with this error kind at this word (`at: None` for a refusal
    /// a function-level fact owns), naming `detail` where the error carries a
    /// construct spelling.
    Refuses {
        kind: &'static str,
        at: Option<u32>,
        detail: Option<&'static str>,
    },
}

/// One coverage row: the fixture module and the answer it must draw.
struct Case {
    defs: Vec<FnFix>,
    want: Want,
}

impl Case {
    fn accepts(defs: Vec<FnFix>, shapes: &[&'static str]) -> Vec<Self> {
        vec![Self {
            defs,
            want: Want::Accepts(shapes.to_vec()),
        }]
    }

    fn refuses(
        defs: Vec<FnFix>,
        kind: &'static str,
        at: Option<u32>,
        detail: Option<&'static str>,
    ) -> Vec<Self> {
        vec![Self {
            defs,
            want: Want::Refuses { kind, at, detail },
        }]
    }

    fn check(&self, label: &str) {
        let module = build(&self.defs);
        match (&self.want, lower(&module)) {
            (Want::Accepts(shapes), Ok(lowered)) => {
                let got: Vec<String> = lowered
                    .functions
                    .iter()
                    .filter_map(|f| f.as_ref())
                    .map(render)
                    .collect();
                let want: Vec<String> = shapes.iter().map(|shape| (*shape).to_owned()).collect();
                assert_eq!(got, want, "{label}: the lowered shape moved");
            },
            (Want::Accepts(_), Err(error)) => {
                panic!("{label}: the lowering refuses an accepted construct: {error:?}");
            },
            (Want::Refuses { kind, at, detail }, Err(error)) => {
                assert_eq!(
                    err_name(&error),
                    *kind,
                    "{label}: the refusal kind moved: {error:?}"
                );
                assert_eq!(
                    pc_of(&error),
                    *at,
                    "{label}: the refusal names another word: {error:?}"
                );
                if let Some(detail) = detail {
                    assert_eq!(
                        refusal_detail(&error),
                        Some(*detail),
                        "{label}: the refusal names another construct: {error:?}"
                    );
                }
            },
            (Want::Refuses { kind, .. }, Ok(_)) => {
                panic!("{label}: the lowering accepts a construct it must refuse ({kind})");
            },
        }
    }
}

fn build(defs: &[FnFix]) -> Module {
    let mut module = Module::new("jitcov", TargetClass::Bytecode, Hash128::ZERO);
    for def in defs {
        let record = ds_mod::Function::new(
            def.name,
            FrameLayout::new(def.slots.clone(), def.params, def.args).expect("the fixture layout"),
            pool_of(defs, &def.pool),
            def.body.iter().copied(),
        )
        .expect("the fixture record builds");
        module = module.with_function(record);
    }
    module
}

fn func_index(defs: &[FnFix], name: &str) -> u32 {
    u32::try_from(
        defs.iter()
            .position(|d| d.name == name)
            .expect("the fixture callee is in the module"),
    )
    .expect("the function table fits u32")
}

fn pool_of(defs: &[FnFix], pool: &[Pool]) -> Vec<Constant> {
    pool.iter()
        .map(|entry| match entry {
            Pool::Int(v) => Constant::I64(*v),
            Pool::Float(v) => Constant::F64(*v),
            Pool::Bool(v) => Constant::Bool(*v),
            Pool::Str(s) => Constant::Str((*s).to_owned()),
            // position 0: the enclosing module
            Pool::Callee(name) => Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: func_index(defs, name),
            },
            Pool::Builtin(index) => Constant::FuncRef {
                key: FuncRefKey::Native("builtin".to_owned()),
                func: *index,
            },
            Pool::Platform(index) => Constant::FuncRef {
                key: FuncRefKey::Native("std".to_owned()),
                func: *index,
            },
            Pool::NativeCall { index, answer } => Constant::NativeCall {
                key: FuncRefKey::Native("builtin".to_owned()),
                func: *index,
                answer: answer.to_vec(),
            },
            Pool::CallsSpan { nargs, answer } => Constant::CallsSpan {
                nargs: *nargs,
                answer: answer.to_vec(),
            },
        })
        .collect()
}

/// One function's block shape: each block's instruction names, then its
/// terminator, blocks in table order.
fn render(func: &SsaFunction) -> String {
    func.blocks
        .iter()
        .map(|block| {
            let words: Vec<&'static str> = block.insts.iter().map(ins_name).collect();
            format!("{}->{}", words.join(" "), term_name(&block.term))
        })
        .collect::<Vec<String>>()
        .join(" | ")
}

/// An instruction's SSA spelling. Exhaustive: a new variant reds this file.
fn ins_name(ins: &Ins) -> &'static str {
    match ins {
        Ins::LoadI64 { .. } => "LoadI64",
        Ins::LoadF64 { .. } => "LoadF64",
        Ins::LoadBool { .. } => "LoadBool",
        Ins::LoadStr { .. } => "LoadStr",
        Ins::LoadFunc { .. } => "LoadFunc",
        Ins::Binary { .. } => "Binary",
        Ins::Cvt { .. } => "Cvt",
        Ins::TagTest { .. } => "TagTest",
        Ins::TagTestNot { .. } => "TagTestNot",
        Ins::TagNew { .. } => "TagNew",
        Ins::Call { .. } => "Call",
        Ins::CallSpan { .. } => "CallSpan",
        Ins::CallGeneric { .. } => "CallGeneric",
        Ins::Calls { .. } => "Calls",
        Ins::LoadZero { .. } => "LoadZero",
        Ins::Rc { .. } => "Rc",
        Ins::ErrMark => "ErrMark",
        Ins::ArenaMark { .. } => "ArenaMark",
        Ins::ArenaRestore { .. } => "ArenaRestore",
        Ins::ArenaConcat { .. } => "ArenaConcat",
        Ins::ClosureNew { .. } => "ClosureNew",
    }
}

/// A terminator's SSA spelling. Exhaustive.
fn term_name(term: &Term) -> &'static str {
    match term {
        Term::Jmp { .. } => "Jmp",
        Term::Jmpif { .. } => "Jmpif",
        Term::Ret { .. } => "Ret",
        Term::RetSpan { .. } => "RetSpan",
        Term::Halt { .. } => "Halt",
    }
}

/// A refusal's kind. Exhaustive: a new error reds this file.
fn err_name(error: &LowerError) -> &'static str {
    match error {
        LowerError::Decode { .. } => "Decode",
        LowerError::MissingFuncf => "MissingFuncf",
        LowerError::FuncfNotAtEntry { .. } => "FuncfNotAtEntry",
        LowerError::FuncfSlotMismatch { .. } => "FuncfSlotMismatch",
        LowerError::PoolIndexOutOfRange { .. } => "PoolIndexOutOfRange",
        LowerError::PoolRebaseOverflow { .. } => "PoolRebaseOverflow",
        LowerError::CalleeIndexOutOfRange { .. } => "CalleeIndexOutOfRange",
        LowerError::PoolKindMismatch { .. } => "PoolKindMismatch",
        LowerError::PoolCalleeUnsupported { .. } => "PoolCalleeUnsupported",
        LowerError::ConstantNotConst { .. } => "ConstantNotConst",
        LowerError::CallableWordUnsupported { .. } => "CallableWordUnsupported",
        LowerError::UnknownBuiltinRow { .. } => "UnknownBuiltinRow",
        LowerError::UnknownPlatformRow { .. } => "UnknownPlatformRow",
        LowerError::IndeterminateAnswerWidth { .. } => "IndeterminateAnswerWidth",
        LowerError::Unsupported { .. } => "Unsupported",
        LowerError::UndefSlotRead { .. } => "UndefSlotRead",
        LowerError::SlotTypeMismatch { .. } => "SlotTypeMismatch",
        LowerError::ArityMismatch { .. } => "ArityMismatch",
        LowerError::EvidenceUnderflow { .. } => "EvidenceUnderflow",
        LowerError::StagingOverflow { .. } => "StagingOverflow",
        LowerError::UnreachableBlock { .. } => "UnreachableBlock",
        LowerError::MissingTerminator { .. } => "MissingTerminator",
        LowerError::FallthroughEscapes { .. } => "FallthroughEscapes",
        LowerError::AnswerShapeConflict { .. } => "AnswerShapeConflict",
        LowerError::NoAnswerPath { .. } => "NoAnswerPath",
        LowerError::CalleeUnlowered { .. } => "CalleeUnlowered",
    }
}

/// The word a refusal names, where it names one.
fn pc_of(error: &LowerError) -> Option<u32> {
    match *error {
        LowerError::Decode { pc }
        | LowerError::FuncfNotAtEntry { pc }
        | LowerError::PoolIndexOutOfRange { pc, .. }
        | LowerError::PoolRebaseOverflow { pc, .. }
        | LowerError::PoolKindMismatch { pc, .. }
        | LowerError::ConstantNotConst { pc, .. }
        | LowerError::CallableWordUnsupported { pc, .. }
        | LowerError::UnknownBuiltinRow { pc, .. }
        | LowerError::UnknownPlatformRow { pc, .. }
        | LowerError::IndeterminateAnswerWidth { pc, .. }
        | LowerError::Unsupported { pc, .. }
        | LowerError::UndefSlotRead { pc, .. }
        | LowerError::SlotTypeMismatch { pc, .. }
        | LowerError::ArityMismatch { pc, .. }
        | LowerError::EvidenceUnderflow { pc, .. }
        | LowerError::StagingOverflow { pc, .. }
        | LowerError::MissingTerminator { pc }
        | LowerError::FallthroughEscapes { pc } => Some(pc),
        LowerError::MissingFuncf
        | LowerError::FuncfSlotMismatch { .. }
        | LowerError::CalleeIndexOutOfRange { .. }
        | LowerError::PoolCalleeUnsupported { .. }
        | LowerError::UnreachableBlock { .. }
        | LowerError::AnswerShapeConflict { .. }
        | LowerError::NoAnswerPath { .. }
        | LowerError::CalleeUnlowered { .. } => None,
    }
}

/// The construct spelling a refusal carries, where it carries one. Exhaustive
/// over the errors that name a construct.
fn refusal_detail(error: &LowerError) -> Option<&'static str> {
    match error {
        LowerError::Unsupported { op, .. } => Some(op),
        LowerError::ConstantNotConst { found, .. } => Some(match found {
            PoolKind::I64 => "I64",
            PoolKind::F64 => "F64",
            PoolKind::Bool => "Bool",
            PoolKind::Str => "Str",
            PoolKind::FuncRef => "FuncRef",
            PoolKind::CallsSpan => "CallsSpan",
        }),
        LowerError::PoolCalleeUnsupported { callee, .. } => Some(match callee {
            UnsupportedCallee::ForeignModule(_) => "ForeignModule",
            UnsupportedCallee::ForeignNative(_) => "ForeignNative",
            UnsupportedCallee::Bound(_) => "Bound",
        }),
        _ => None,
    }
}

/// The canonical instance of every uop variant, in opcode order.
///
/// [`VOCABULARY`] is this list's own length: a vocabulary addition that reaches
/// the row match below must add its instance here too.
// a table over the whole vocabulary, one instance each
#[allow(clippy::too_many_lines)]
fn vocabulary() -> Vec<Uop> {
    vec![
        Uop::Kimm {
            dst: 1,
            kidx: ConstIdx(0),
        },
        Uop::Kconst {
            dst: 1,
            kidx: ConstIdx(0),
        },
        Uop::Kstr {
            dst: 1,
            kidx: ConstIdx(0),
        },
        Uop::KstrBorrow {
            dst: 1,
            kidx: ConstIdx(0),
        },
        Uop::AddI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::SubI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::MulI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::DivI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::ModI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::WrapAddI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::WrapSubI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::WrapMulI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::ShlI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::ShrI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::BitAndI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::BitXorI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::BitOrI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::AddF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::SubF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::MulF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::DivF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::EqI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::NeqI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::LtI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::GeI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::LeI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::GtI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::EqF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::NeqF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::LtF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::GeF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::LeF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::GtF64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::EqBool {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::NeqBool {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::EqStr {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::NeqStr {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::StrCat {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::StrCatArena {
            dst: 2,
            lhs: 0,
            rhs: 1,
        },
        Uop::ClosureNew {
            dst: 1,
            func: 0,
            n: 0,
        },
        Uop::CaptureStore {
            src: 2,
            obj: 0,
            idx: 0,
        },
        Uop::TagTest {
            dst: 2,
            src: 0,
            tag: 4,
        },
        Uop::TagTestNot {
            dst: 2,
            src: 0,
            tag: 4,
        },
        Uop::TagNew { dst: 1, tag: 4 },
        Uop::CvtI2F { dst: 1, src: 0 },
        Uop::CvtF2I { dst: 1, src: 0 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Jmp { target: 2 },
        Uop::Jmpif { cond: 0, target: 3 },
        Uop::JmpifNot { cond: 0, target: 3 },
        Uop::ArenaMark { dst: 1 },
        Uop::ArenaRestore { src: 1 },
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 1,
        },
        Uop::Callt {
            callee: ConstIdx(0),
            nargs: 1,
        },
        Uop::Callg {
            callee: ConstIdx(0),
            nargs: 1,
        },
        Uop::Calltg {
            callee: ConstIdx(0),
            nargs: 1,
        },
        Uop::Calls {
            callee_slot: 1,
            nargs: 1,
        },
        Uop::CallsSpan {
            callee_slot: 1,
            span: ConstIdx(1),
        },
        Uop::Ret { src: 0 },
        Uop::RetSpan { src: 0, n: 2 },
        Uop::Funcf { frame_slots: 1 },
        Uop::ErrMark,
        Uop::Halt { slot: 0 },
    ]
}

/// The vocabulary's size at this pin.
const VOCABULARY: usize = 63;

/// The rows one construct draws. Exhaustive over [`Uop`]: a vocabulary
/// addition in `ds-abi` fails this file's compilation until the construct's
/// acceptance or refusal is stated here.
// a table over the whole vocabulary, one row set each
#[allow(clippy::too_many_lines)]
fn cases(uop: Uop) -> Vec<Case> {
    match uop {
        // ---- constants: the pool's scalar and callable words
        Uop::Kimm { dst, .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::I64, SlotType::I64],
                2,
                0,
                vec![Pool::Int(41)],
                &[uop, Uop::Ret { src: dst }],
            )],
            &["LoadI64->Ret"],
        ),
        Uop::Kconst { kidx, .. } => {
            let mut rows = Vec::new();
            for (kind, entry, shape) in [
                (SlotType::F64, Pool::Float(1.5), "LoadF64->Ret"),
                (SlotType::Bool, Pool::Bool(true), "LoadBool->Ret"),
                (SlotType::Fn, Pool::Callee("entry"), "LoadFunc->Ret"),
            ] {
                rows.extend(Case::accepts(
                    vec![FnFix::new("entry", &[kind, kind], 2, 0, vec![entry], &[
                        Uop::Kconst { dst: 1, kidx },
                        Uop::Ret { src: 1 },
                    ])],
                    &[shape],
                ));
            }
            // a builtin row has no callable word here, and a string entry is no
            // constant word at all
            rows.extend(Case::refuses(
                vec![FnFix::new(
                    "entry",
                    &[SlotType::Fn, SlotType::Fn],
                    2,
                    0,
                    vec![Pool::Builtin(LIST_NEW)],
                    &[Uop::Kconst { dst: 1, kidx }, Uop::Ret { src: 1 }],
                )],
                "CallableWordUnsupported",
                Some(1),
                None,
            ));
            rows.extend(Case::refuses(
                vec![FnFix::new(
                    "entry",
                    &[SlotType::Ref, SlotType::Ref],
                    2,
                    0,
                    vec![Pool::Str("no constant word")],
                    &[Uop::Kconst { dst: 1, kidx }, Uop::Ret { src: 1 }],
                )],
                "ConstantNotConst",
                Some(1),
                Some("Str"),
            ));
            rows
        },
        Uop::Kstr { dst, .. } | Uop::KstrBorrow { dst, .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::Ref, SlotType::Ref],
                2,
                0,
                vec![Pool::Str("hello")],
                &[uop, Uop::Ret { src: dst }],
            )],
            &["LoadStr->Ret"],
        ),
        // ---- the arithmetic, the shifts, and the comparisons
        Uop::AddI64 { dst, .. }
        | Uop::SubI64 { dst, .. }
        | Uop::MulI64 { dst, .. }
        | Uop::DivI64 { dst, .. }
        | Uop::ModI64 { dst, .. }
        | Uop::WrapAddI64 { dst, .. }
        | Uop::WrapSubI64 { dst, .. }
        | Uop::WrapMulI64 { dst, .. }
        | Uop::ShlI64 { dst, .. }
        | Uop::ShrI64 { dst, .. }
        | Uop::BitAndI64 { dst, .. }
        | Uop::BitXorI64 { dst, .. }
        | Uop::BitOrI64 { dst, .. } => {
            binary(&[uop, Uop::Ret { src: dst }], SlotType::I64, SlotType::I64)
        },
        Uop::EqI64 { dst, .. }
        | Uop::NeqI64 { dst, .. }
        | Uop::LtI64 { dst, .. }
        | Uop::GeI64 { dst, .. }
        | Uop::LeI64 { dst, .. }
        | Uop::GtI64 { dst, .. } => {
            binary(&[uop, Uop::Ret { src: dst }], SlotType::I64, SlotType::Bool)
        },
        Uop::AddF64 { dst, .. }
        | Uop::SubF64 { dst, .. }
        | Uop::MulF64 { dst, .. }
        | Uop::DivF64 { dst, .. } => {
            binary(&[uop, Uop::Ret { src: dst }], SlotType::F64, SlotType::F64)
        },
        // no stencil: the body refuses at its own word and stays
        // interpreted, tier 1 answering the op
        Uop::NegF64 { .. } => Case::refuses(
            vec![FnFix::new(
                "entry",
                &[SlotType::F64, SlotType::F64],
                2,
                0,
                vec![],
                &[uop, Uop::Ret { src: 1 }],
            )],
            "Unsupported",
            Some(1),
            Some("NEG_F64"),
        ),
        Uop::EqF64 { dst, .. }
        | Uop::NeqF64 { dst, .. }
        | Uop::LtF64 { dst, .. }
        | Uop::GeF64 { dst, .. }
        | Uop::LeF64 { dst, .. }
        | Uop::GtF64 { dst, .. } => {
            binary(&[uop, Uop::Ret { src: dst }], SlotType::F64, SlotType::Bool)
        },
        Uop::EqBool { dst, .. } | Uop::NeqBool { dst, .. } => binary(
            &[uop, Uop::Ret { src: dst }],
            SlotType::Bool,
            SlotType::Bool,
        ),
        Uop::EqStr { dst, .. } | Uop::NeqStr { dst, .. } => {
            binary(&[uop, Uop::Ret { src: dst }], SlotType::Ref, SlotType::Bool)
        },
        Uop::StrCat { dst, .. } => {
            binary(&[uop, Uop::Ret { src: dst }], SlotType::Ref, SlotType::Ref)
        },
        // ---- the arena bracket trio: the mark opens the bracket, the
        // restore closes it, and a concat between them lowers with the
        // bracket fact stamped
        Uop::ArenaMark { .. } | Uop::ArenaRestore { .. } => arena_bracket(false),
        Uop::StrCatArena { .. } => arena_bracket(true),
        // the construction lowers: the minted header word rides the site,
        // the capture block reads the overlay words its count names (the
        // row's fixture stages none), and the fresh Ref writes the Ref
        // slot
        Uop::ClosureNew { dst, .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::Fn, SlotType::Ref],
                2,
                0,
                vec![],
                &[uop, Uop::Ret { src: dst }],
            )],
            &["ClosureNew->Ret"],
        ),
        Uop::CaptureStore { .. } => Case::refuses(
            vec![FnFix::new(
                "entry",
                &[SlotType::Ref, SlotType::Ref, SlotType::Ref],
                3,
                0,
                vec![],
                &[uop, Uop::Ret { src: 2 }],
            )],
            "Unsupported",
            Some(1),
            Some("CAPTURE_STORE"),
        ),
        // ---- tags
        Uop::TagTest { dst, .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::Tag, SlotType::Tag, SlotType::Bool],
                3,
                0,
                vec![],
                &[uop, Uop::Ret { src: dst }],
            )],
            &["TagTest->Ret"],
        ),
        Uop::TagTestNot { dst, .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::Tag, SlotType::Tag, SlotType::Bool],
                3,
                0,
                vec![],
                &[uop, Uop::Ret { src: dst }],
            )],
            &["TagTestNot->Ret"],
        ),
        Uop::TagNew { dst, .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::Tag, SlotType::Tag],
                2,
                0,
                vec![],
                &[uop, Uop::Ret { src: dst }],
            )],
            &["TagNew->Ret"],
        ),
        // ---- conversions
        Uop::CvtI2F { dst, .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::I64, SlotType::F64],
                2,
                0,
                vec![],
                &[uop, Uop::Ret { src: dst }],
            )],
            &["Cvt->Ret"],
        ),
        Uop::CvtF2I { dst, .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::F64, SlotType::I64],
                2,
                0,
                vec![],
                &[uop, Uop::Ret { src: dst }],
            )],
            &["Cvt->Ret"],
        ),
        // ---- the control flow: a move is a rebinding, a jump opens a block
        Uop::Mov { dst, src } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::I64, SlotType::I64],
                2,
                0,
                vec![],
                &[Uop::Mov { dst, src }, Uop::Ret { src: dst }],
            )],
            &["->Ret"],
        ),
        Uop::Jmp { .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::I64, SlotType::I64],
                2,
                0,
                vec![],
                &[uop, Uop::Ret { src: 0 }],
            )],
            &["->Jmp | ->Ret"],
        ),
        Uop::Jmpif { .. } | Uop::JmpifNot { .. } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::Bool, SlotType::I64],
                2,
                0,
                vec![],
                &[uop, Uop::Ret { src: 1 }, Uop::Ret { src: 1 }],
            )],
            &["->Jmpif | ->Ret | ->Ret"],
        ),
        Uop::Ret { .. } => Case::accepts(
            vec![FnFix::new("entry", &[SlotType::I64], 1, 0, vec![], &[
                Uop::Ret { src: 0 },
            ])],
            &["->Ret"],
        ),
        Uop::RetSpan { src, n } => Case::accepts(
            vec![FnFix::new(
                "entry",
                &[SlotType::I64, SlotType::I64],
                usize::from(n),
                0,
                vec![],
                &[Uop::RetSpan { src, n }],
            )],
            &["->RetSpan"],
        ),
        Uop::Halt { slot } => Case::accepts(
            vec![FnFix::new("entry", &[SlotType::Tag], 1, 0, vec![], &[
                Uop::Halt { slot },
            ])],
            &["->Halt"],
        ),
        // the frame declaration belongs to the entry's first word alone
        Uop::Funcf { .. } => {
            let mut rows = Case::accepts(
                vec![FnFix::new("entry", &[SlotType::I64], 1, 0, vec![], &[
                    Uop::Ret { src: 0 },
                ])],
                &["->Ret"],
            );
            rows.extend(Case::refuses(
                vec![FnFix {
                    name: "entry",
                    slots: vec![SlotType::I64, SlotType::I64],
                    params: 2,
                    args: 0,
                    pool: vec![],
                    body: vec![
                        ds_abi::Inst::Uop(Uop::Mov { dst: 1, src: 0 }),
                        ds_abi::Inst::Uop(Uop::Funcf { frame_slots: 2 }),
                        ds_abi::Inst::Uop(Uop::Ret { src: 1 }),
                    ],
                }],
                "FuncfNotAtEntry",
                Some(1),
                None,
            ));
            rows
        },
        // ---- the calls: a module callee, its generic twin, the callable word
        Uop::Call { .. } | Uop::Callt { .. } => call(uop),
        Uop::Callg { .. } | Uop::Calltg { .. } => generic_call(uop),
        Uop::Calls { callee_slot, nargs } => {
            let mut rows = Case::accepts(
                vec![
                    FnFix::new(
                        "entry",
                        &[SlotType::I64, SlotType::Fn, SlotType::I64],
                        2,
                        1,
                        vec![Pool::Callee("callee")],
                        &[
                            Uop::Kconst {
                                dst: callee_slot,
                                kidx: ConstIdx(0),
                            },
                            Uop::Mov { dst: 2, src: 0 },
                            Uop::Calls { callee_slot, nargs },
                            Uop::Ret { src: 2 },
                        ],
                    ),
                    FnFix::new(
                        "callee",
                        &[SlotType::I64, SlotType::I64],
                        1,
                        1,
                        vec![Pool::Int(5)],
                        &[
                            Uop::Kimm {
                                dst: 1,
                                kidx: ConstIdx(0),
                            },
                            Uop::Ret { src: 1 },
                        ],
                    ),
                ],
                &["LoadFunc Call->Ret", "LoadI64->Ret"],
            );
            // a word no mint names: its target is runtime data the lowered
            // words do not state
            rows.extend(Case::refuses(
                vec![FnFix::new(
                    "entry",
                    &[SlotType::I64, SlotType::Fn, SlotType::I64],
                    2,
                    1,
                    vec![Pool::Callee("entry")],
                    &[
                        Uop::Mov { dst: 2, src: 0 },
                        Uop::Calls { callee_slot, nargs },
                        Uop::Ret { src: 2 },
                    ],
                )],
                "Unsupported",
                Some(2),
                Some("CALLS"),
            ));
            // a closure word: its capture block is the closure seam's
            rows.extend(Case::refuses(
                vec![FnFix::new(
                    "entry",
                    &[SlotType::I64, SlotType::Ref, SlotType::I64],
                    2,
                    1,
                    vec![Pool::Callee("entry")],
                    &[
                        Uop::Mov { dst: 2, src: 0 },
                        Uop::Calls { callee_slot, nargs },
                        Uop::Ret { src: 2 },
                    ],
                )],
                "Unsupported",
                Some(2),
                Some("CALLS"),
            ));
            rows
        },
        // the spanned callable-call form: the site's pool entry carries
        // the answer span, so a minted word lowers like the plain form's
        // and a callable parameter's word lowers onto the dynamic call
        Uop::CallsSpan { callee_slot, span } => {
            let mut rows = Case::accepts(
                vec![
                    FnFix::new(
                        "entry",
                        &[SlotType::I64, SlotType::Fn, SlotType::I64],
                        2,
                        1,
                        vec![Pool::Callee("callee"), Pool::CallsSpan {
                            nargs: 1,
                            answer: &[SlotType::I64],
                        }],
                        &[
                            Uop::Kconst {
                                dst: callee_slot,
                                kidx: ConstIdx(0),
                            },
                            Uop::Mov { dst: 2, src: 0 },
                            Uop::CallsSpan { callee_slot, span },
                            Uop::Ret { src: 2 },
                        ],
                    ),
                    FnFix::new(
                        "callee",
                        &[SlotType::I64, SlotType::I64],
                        1,
                        1,
                        vec![Pool::Int(5)],
                        &[
                            Uop::Kimm {
                                dst: 1,
                                kidx: ConstIdx(0),
                            },
                            Uop::Ret { src: 1 },
                        ],
                    ),
                ],
                &["LoadFunc Call->Ret", "LoadI64->Ret"],
            );
            // the callable parameter's word: runtime data the lowered words
            // do not state, its answer span the site's entry carries
            rows.extend(Case::accepts(
                vec![FnFix::new(
                    "entry",
                    &[SlotType::Fn, SlotType::I64, SlotType::I64],
                    2,
                    1,
                    vec![Pool::CallsSpan {
                        nargs: 1,
                        answer: &[SlotType::I64],
                    }],
                    &[
                        Uop::Mov { dst: 2, src: 1 },
                        Uop::CallsSpan {
                            callee_slot: 0,
                            span: ConstIdx(0),
                        },
                        Uop::Ret { src: 2 },
                    ],
                )],
                &["Calls->Ret"],
            ));
            // a closure word rides the spanned site too: the dynamic call's
            // Ref half
            rows.extend(Case::accepts(
                vec![FnFix::new(
                    "entry",
                    &[SlotType::Ref, SlotType::I64, SlotType::I64],
                    2,
                    1,
                    vec![Pool::CallsSpan {
                        nargs: 1,
                        answer: &[SlotType::I64],
                    }],
                    &[
                        Uop::Mov { dst: 2, src: 1 },
                        Uop::CallsSpan {
                            callee_slot: 0,
                            span: ConstIdx(0),
                        },
                        Uop::Ret { src: 2 },
                    ],
                )],
                &["Calls->Ret"],
            ));
            rows
        },
        // ---- the ordered effect
        Uop::ErrMark => Case::accepts(
            vec![FnFix::new("entry", &[SlotType::I64], 1, 0, vec![], &[
                Uop::ErrMark,
                Uop::Ret { src: 0 },
            ])],
            &["ErrMark->Ret"],
        ),
    }
}

/// The operands the shared binary fixture carries: two reads and one write,
/// all parameters so the entry declares no zero word.
fn binary(ops: &[Uop], operand: SlotType, result: SlotType) -> Vec<Case> {
    let slots = [operand, operand, result];
    Case::accepts(
        vec![FnFix::new("entry", &slots, slots.len(), 0, vec![], ops)],
        &["Binary->Ret"],
    )
}

/// An arena bracket fixture: the mark word, two borrowed operands, the
/// construct, the restore, and the borrowed word read back — every row
/// inside one bracket, so the depth the walk keeps is exercised on each.
/// The mark's slot carries the row's own spelling: the mark word is an
/// i64 frame slot, the concat's the Ref pair the row names.
fn arena_bracket(concat: bool) -> Vec<Case> {
    let mut body: Vec<Uop> = vec![
        Uop::ArenaMark { dst: 3 },
        Uop::KstrBorrow {
            dst: 0,
            kidx: ConstIdx(0),
        },
        Uop::KstrBorrow {
            dst: 1,
            kidx: ConstIdx(0),
        },
    ];
    if concat {
        body.push(Uop::StrCatArena {
            dst: 2,
            lhs: 0,
            rhs: 1,
        });
    }
    body.push(Uop::ArenaRestore { src: 3 });
    body.push(Uop::Ret { src: 0 });
    let shape = if concat {
        "ArenaMark LoadStr LoadStr ArenaConcat ArenaRestore->Ret"
    } else {
        "ArenaMark LoadStr LoadStr ArenaRestore->Ret"
    };
    Case::accepts(
        vec![FnFix::new(
            "entry",
            &[SlotType::Ref, SlotType::Ref, SlotType::Ref, SlotType::I64],
            4,
            0,
            vec![Pool::Str("a")],
            &body,
        )],
        &[shape],
    )
}

/// A plain call over a same-module callee: the staged argument, the call, the
/// answer read back.
fn call(op: Uop) -> Vec<Case> {
    Case::accepts(
        vec![
            FnFix::new(
                "entry",
                &[SlotType::I64, SlotType::I64],
                1,
                1,
                vec![Pool::Callee("callee")],
                &[Uop::Mov { dst: 1, src: 0 }, op, Uop::Ret { src: 1 }],
            ),
            FnFix::new(
                "callee",
                &[SlotType::I64, SlotType::I64],
                1,
                1,
                vec![Pool::Int(1)],
                &[
                    Uop::Kimm {
                        dst: 1,
                        kidx: ConstIdx(0),
                    },
                    Uop::AddI64 {
                        dst: 0,
                        lhs: 0,
                        rhs: 1,
                    },
                    Uop::Ret { src: 0 },
                ],
            ),
        ],
        &["Call->Ret", "LoadI64 Binary->Ret"],
    )
}

/// A generic call over a user body's trailing evidence parameter.
fn generic_call(op: Uop) -> Vec<Case> {
    Case::accepts(
        vec![
            FnFix::new(
                "entry",
                &[SlotType::I64, SlotType::I64, SlotType::I64, SlotType::I64],
                1,
                3,
                vec![Pool::Callee("callee"), Pool::Int(7)],
                &[
                    Uop::Mov { dst: 1, src: 0 },
                    Uop::Kimm {
                        dst: 2,
                        kidx: ConstIdx(1),
                    },
                    op,
                    Uop::Ret { src: 1 },
                ],
            ),
            FnFix::new(
                "callee",
                &[SlotType::I64, SlotType::I64, SlotType::I64],
                2,
                1,
                vec![],
                &[Uop::Ret { src: 0 }],
            ),
        ],
        &["LoadI64 CallGeneric->Ret", "->Ret"],
    )
}

#[test]
fn the_lowered_vocabulary_split_is_pinned() {
    let words = vocabulary();
    assert_eq!(
        words.len(),
        VOCABULARY,
        "one canonical instance per uop variant"
    );
    for uop in words {
        for case in cases(uop) {
            case.check(&format!("{uop:?}"));
        }
    }
}

/// The load's count claim is the placement pass's per-word decision: `KSTR`
/// owns a count, `KSTR_BORROW` borrows. Both words lower to one SSA spelling,
/// so the instruction's flag is the only place the choice survives.
#[test]
fn the_load_claim_rides_the_instruction() {
    let kidx = ConstIdx(0);
    for (uop, want) in [
        (Uop::Kstr { dst: 0, kidx }, true),
        (Uop::KstrBorrow { dst: 0, kidx }, false),
    ] {
        let def = FnFix::new(
            "entry",
            &[SlotType::Ref],
            1,
            0,
            vec![Pool::Str("hello")],
            &[uop, Uop::Ret { src: 0 }],
        );
        let lowered = lower(&build(&[def])).expect("the load lowers");
        let loaded = lowered.function(0).expect("the function lowered").blocks[0]
            .insts
            .iter()
            .find_map(|ins| match ins {
                Ins::LoadStr { pool, claim, .. } => Some((*pool, *claim)),
                _ => None,
            });
        assert_eq!(
            loaded,
            Some((0, want)),
            "{uop:?}: the claim and the pool entry ride the instruction"
        );
    }
}

/// The RC pair is an ordered effect inside its block: the lowering keeps the
/// order and the walk's dataflow around it unchanged.
#[test]
fn the_rc_pair_stays_an_ordered_effect() {
    let def = FnFix {
        name: "entry",
        slots: vec![SlotType::I64, SlotType::I64],
        params: 2,
        args: 0,
        pool: vec![Pool::Int(9)],
        body: vec![
            ds_abi::Inst::Uop(Uop::Funcf { frame_slots: 2 }),
            ds_abi::Inst::Rc(RcOp::Inc { src: 0 }),
            ds_abi::Inst::Uop(Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(0),
            }),
            ds_abi::Inst::Rc(RcOp::Dec { src: 0 }),
            ds_abi::Inst::Uop(Uop::Ret { src: 1 }),
        ],
    };
    let case = Case {
        defs: vec![def],
        want: Want::Accepts(vec!["Rc LoadI64 Rc->Ret"]),
    };
    case.check("the RC pair");
}

/// The checked answer's payload re-spanned across a branch: the overlay
/// words carry block parameters, and the read admits where the call
/// dominates the join (the shape every checked `.ok` arm lowers into).
#[test]
fn a_vouched_overlay_read_re_spans_across_a_branch() {
    let def = FnFix::new(
        "rejoin",
        &[
            SlotType::Ref,  // 0: xs
            SlotType::I64,  // 1: idx
            SlotType::I64,  // 2: r
            SlotType::Bool, // 3: the tag test's answer
            SlotType::Raw,  // 4: overlay head
            SlotType::Raw,  // 5
            SlotType::Raw,  // 6
        ],
        2,
        3,
        vec![
            Pool::NativeCall {
                index: ds_abi::native::BUILTIN_LIST_GET,
                answer: &[SlotType::Tag, SlotType::I64],
            },
            Pool::Int(ds_abi::BuiltinInstance::List as i64),
        ],
        &[
            Uop::Mov { dst: 4, src: 0 },
            Uop::Mov { dst: 5, src: 1 },
            Uop::Kimm {
                dst: 6,
                kidx: ConstIdx(1),
            },
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            },
            Uop::TagTest {
                dst: 3,
                src: 4,
                tag: IO_OK,
            },
            Uop::Jmpif { cond: 3, target: 8 },
            Uop::Jmp { target: 9 },
            Uop::Mov { dst: 2, src: 5 },
            Uop::Ret { src: 2 },
        ],
    );
    let case = Case {
        defs: vec![def],
        want: Want::Accepts(vec![
            "LoadZero LoadZero LoadI64 CallGeneric TagTest->Jmpif | ->Jmp | ->Jmp | ->Ret",
        ]),
    };
    case.check("the vouched overlay read");
}

/// The same read with the write on one arm only: the call lives inside
/// the taken arm, the bare arm joins without it, the intersection loses
/// the word, and the read refuses naming its own pc. Tier 1 reads stale
/// overlay staging on the bare path — the word no path vouches.
#[test]
fn an_unvouched_overlay_read_refuses_at_its_word() {
    let def = FnFix::new(
        "rejoin",
        &[
            SlotType::Ref,  // 0: xs
            SlotType::I64,  // 1: idx
            SlotType::I64,  // 2: r
            SlotType::Bool, // 3: the tag test's answer
            SlotType::I64,  // 4: the comparison's constant
            SlotType::Raw,  // 5: overlay head
            SlotType::Raw,  // 6
            SlotType::Raw,  // 7
        ],
        2,
        3,
        vec![
            Pool::NativeCall {
                index: ds_abi::native::BUILTIN_LIST_GET,
                answer: &[SlotType::Tag, SlotType::I64],
            },
            Pool::Int(ds_abi::BuiltinInstance::List as i64),
            Pool::Int(55),
            Pool::Int(0),
        ],
        &[
            Uop::Kimm {
                dst: 2,
                kidx: ConstIdx(2),
            },
            Uop::Kimm {
                dst: 4,
                kidx: ConstIdx(3),
            },
            Uop::EqI64 {
                dst: 3,
                lhs: 1,
                rhs: 4,
            },
            Uop::Jmpif { cond: 3, target: 6 },
            Uop::Jmp { target: 10 },
            Uop::Mov { dst: 5, src: 0 },
            Uop::Kimm {
                dst: 6,
                kidx: ConstIdx(3),
            },
            Uop::Kimm {
                dst: 7,
                kidx: ConstIdx(1),
            },
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            },
            Uop::Mov { dst: 2, src: 6 },
            Uop::Ret { src: 2 },
        ],
    );
    let case = Case {
        defs: vec![def],
        want: Want::Refuses {
            kind: "UndefSlotRead",
            at: Some(10),
            detail: None,
        },
    };
    case.check("the unvouched overlay read");
}

/// A pool callee this slice does not lower refuses naming its own pool entry
/// and class, never a pc the module never had.
#[test]
fn a_pool_callee_refusal_names_its_entry() {
    let foreign = Constant::FuncRef {
        key: FuncRefKey::Dep(2),
        func: 0,
    };
    let native = Constant::FuncRef {
        key: FuncRefKey::Native("io".to_owned()),
        func: 0,
    };
    let bound = Constant::Bound {
        module: "libz".to_owned(),
        index: 0,
        ret: BoundRet::Unit,
        params: Vec::new(),
    };
    for (constant, want) in [
        (foreign, "ForeignModule"),
        (native, "ForeignNative"),
        (bound, "Bound"),
    ] {
        match lower_pool_entry(constant) {
            Err(error @ LowerError::PoolCalleeUnsupported { kidx, .. }) => {
                assert_eq!(kidx, 0, "the refusal names the pool entry");
                assert_eq!(
                    refusal_detail(&error),
                    Some(want),
                    "the refusal names the callee's class"
                );
            },
            other => panic!("a pool callee refuses naming its entry, got {other:?}"),
        }
    }
}

/// Lowers one body over a one-entry pool, the shape every pool-level refusal
/// is reached through.
fn lower_pool_entry(constant: Constant) -> Result<LoweredModule, LowerError> {
    let record = ds_mod::Function::new(
        "entry",
        FrameLayout::new(vec![SlotType::I64], 1, 0).expect("the fixture layout"),
        vec![constant],
        [Uop::Funcf { frame_slots: 1 }, Uop::Ret { src: 0 }],
    )
    .expect("the fixture record builds");
    lower(&Module::new("jitcov", TargetClass::Bytecode, Hash128::ZERO).with_function(record))
}

/// One builtin row's plain call site: the row's parameter kinds as the frame's
/// parameters, one overlay word per argument staged from them. `answer` is the
/// span the site's result type sizes, carried by the pool entry when the row's
/// width is the call site's own fact.
fn native_site(name: &str, answer: Option<&'static [SlotType]>) -> (Vec<FnFix>, u32) {
    let row = NATIVES
        .iter()
        .find(|row| row.module == NativeModule::Builtin && row.name == name)
        .unwrap_or_else(|| panic!("{name} is in the builtin table"));
    let nargs = u8::try_from(row.params.len()).expect("the fixture arity fits u8");
    let overlay = usize::from(nargs)
        .max(2)
        .max(answer.map_or(0, <[SlotType]>::len));
    let mut slots: Vec<SlotType> = row.params.to_vec();
    slots.extend(std::iter::repeat_n(SlotType::Raw, overlay));
    let mut ops = Vec::new();
    for at in 0..nargs {
        ops.push(Uop::Mov {
            dst: nargs + at,
            src: at,
        });
    }
    let at = 1 + u32::from(nargs);
    ops.push(Uop::Call {
        callee: ConstIdx(0),
        nargs,
    });
    ops.push(Uop::Ret { src: nargs });
    let entry = match answer {
        Some(answer) => Pool::NativeCall {
            index: row.index,
            answer,
        },
        None => Pool::Builtin(row.index),
    };
    let def = FnFix::new(
        "entry",
        &slots,
        usize::from(nargs),
        slots.len() - usize::from(nargs),
        vec![entry],
        &ops,
    );
    (vec![def], at)
}

/// One generic builtin row's call site: its parameters staged beside the
/// evidence words the row declares. `answer` is the span the site's result
/// type sizes, carried by the pool entry when the row's width is the call
/// site's own fact.
fn generic_site(name: &str, answer: Option<&'static [SlotType]>) -> (Vec<FnFix>, u32) {
    let row = GENERIC_NATIVES
        .iter()
        .find(|row| row.module == NativeModule::Builtin && row.name == name)
        .unwrap_or_else(|| panic!("{name} is in the generic table"));
    let nargs = u8::try_from(row.params.len()).expect("the fixture arity fits u8");
    let staged = usize::from(nargs) + usize::from(row.evidence);
    let overlay = staged.max(2).max(answer.map_or(0, <[SlotType]>::len));
    let mut slots: Vec<SlotType> = row.params.to_vec();
    slots.extend(std::iter::repeat_n(SlotType::Raw, overlay));
    let mut ops = Vec::new();
    for at in 0..nargs {
        ops.push(Uop::Mov {
            dst: nargs + at,
            src: at,
        });
    }
    // the evidence words trail the arguments, one per declared instance
    for at in 0..row.evidence {
        ops.push(Uop::Kimm {
            dst: nargs + nargs + at,
            kidx: ConstIdx(1),
        });
    }
    let at = 1 + u32::from(nargs) + u32::from(row.evidence);
    ops.push(Uop::Callg {
        callee: ConstIdx(0),
        nargs,
    });
    ops.push(Uop::Ret { src: nargs });
    let entry = match answer {
        Some(answer) => Pool::NativeCall {
            index: row.index,
            answer,
        },
        None => Pool::Builtin(row.index),
    };
    let def = FnFix::new(
        "entry",
        &slots,
        usize::from(nargs),
        slots.len() - usize::from(nargs),
        vec![entry, Pool::Int(1)],
        &ops,
    );
    (vec![def], at)
}

/// A builtin row's answer width: the spans the table states exactly lower, the
/// ones only the call site knows lower from the pool entry's answer span, and a
/// record carrying none refuses instead of guessing. Both tables answer the
/// same way.
#[test]
fn a_builtin_answer_width_split_is_pinned() {
    for (name, shape) in [
        ("list_new", "Call->Ret"),
        ("str_parse_int", "CallSpan->Ret"),
        ("box_get", "Call->Ret"),
    ] {
        let (defs, _) = native_site(name, None);
        Case {
            defs,
            want: Want::Accepts(vec![shape]),
        }
        .check(name);
    }
    // the four shapes whose width the call site sizes: the tag-less total,
    // the borrowed total, the keyed fallible span, and the checked read
    for (name, answer, shape) in [
        (
            "str_substring",
            &[SlotType::Tag, SlotType::Ref][..],
            "CallSpan->Ret",
        ),
        (
            "arena_ref",
            &[SlotType::I64, SlotType::I64][..],
            "CallSpan->Ret",
        ),
        ("ref_deref", &[SlotType::I64][..], "Call->Ret"),
        (
            "box_read",
            &[SlotType::Ref, SlotType::I64][..],
            "CallSpan->Ret",
        ),
        (
            "timeout",
            &[SlotType::Tag, SlotType::I64][..],
            "CallSpan->Ret",
        ),
        (
            "chan_recv_deadline",
            &[SlotType::Tag, SlotType::Ref][..],
            "CallSpan->Ret",
        ),
    ] {
        let (defs, _) = native_site(name, Some(answer));
        Case {
            defs,
            want: Want::Accepts(vec![shape]),
        }
        .check(name);
    }
    // the same rows without a carried span keep the refusal, one variant each
    for name in [
        "arena_ref",
        "ref_deref",
        "box_read",
        "timeout",
        "chan_recv_deadline",
        "str_substring",
    ] {
        let (defs, at) = native_site(name, None);
        Case {
            defs,
            want: Want::Refuses {
                kind: "IndeterminateAnswerWidth",
                at: Some(at),
                detail: None,
            },
        }
        .check(name);
    }
    let (defs, _) = generic_site("coll_len", None);
    Case {
        defs,
        want: Want::Accepts(vec!["LoadI64 CallGeneric->Ret"]),
    }
    .check("coll_len");
    // the checked read's span answers from the pool record; a record
    // spelling none refuses instead of guessing the element span
    let (defs, _) = generic_site("list_get", Some(&[SlotType::Tag, SlotType::I64]));
    Case {
        defs,
        want: Want::Accepts(vec!["LoadI64 CallGeneric->Ret"]),
    }
    .check("list_get");
    let (defs, at) = generic_site("list_get", None);
    Case {
        defs,
        want: Want::Refuses {
            kind: "IndeterminateAnswerWidth",
            at: Some(at),
            detail: None,
        },
    }
    .check("list_get");
    // the interior fold's solved fold kinds answer from the pool record
    // too (the folded type's own span, the checker's per-site fact); a
    // record spelling none refuses instead of guessing the fold span
    let (defs, _) = generic_site("list_reduce", Some(&[SlotType::I64]));
    Case {
        defs,
        want: Want::Accepts(vec!["LoadI64 CallGeneric->Ret"]),
    }
    .check("list_reduce");
    let (defs, at) = generic_site("list_reduce", None);
    Case {
        defs,
        want: Want::Refuses {
            kind: "IndeterminateAnswerWidth",
            at: Some(at),
            detail: None,
        },
    }
    .check("list_reduce");
    let (defs, at) = generic_site("list_partition", None);
    Case {
        defs,
        want: Want::Refuses {
            kind: "IndeterminateAnswerWidth",
            at: Some(at),
            detail: None,
        },
    }
    .check("list_partition");
    let (defs, _) = generic_site("list_partition", Some(&[SlotType::Ref, SlotType::Ref]));
    Case {
        defs,
        want: Want::Accepts(vec!["LoadI64 CallGeneric->Ret"]),
    }
    .check("list_partition");
}

/// The std platform surface lowers: the covered console row both as the
/// kernel mains' trailing tail — the body's exit, the term the call's
/// answer words name — and as the plain mid-body call. The trailing
/// tail's derived width is the row's own declared answer, folded with
/// every explicit return path's.
#[test]
fn the_std_tail_call_lowers() {
    // the trailing tail: the body ends at the transfer, the frame's
    // answer the row's declared word
    Case {
        defs: vec![FnFix::new(
            "main",
            &[SlotType::Ref, SlotType::Raw],
            0,
            1,
            vec![
                Pool::Str("result"),
                Pool::Platform(ds_abi::native::OP_PRINTLN),
            ],
            &[
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Callt {
                    callee: ConstIdx(1),
                    nargs: 1,
                },
            ],
        )],
        want: Want::Accepts(vec!["LoadStr Call->Ret"]),
    }
    .check("the std tail");
    // the plain call: the same row mid-body, its answer a local the
    // explicit return reads
    Case {
        defs: vec![FnFix::new(
            "main",
            &[SlotType::Ref, SlotType::Raw],
            0,
            1,
            vec![
                Pool::Str("result"),
                Pool::Platform(ds_abi::native::OP_PRINTLN),
            ],
            &[
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 1,
                },
                Uop::Ret { src: 1 },
            ],
        )],
        want: Want::Accepts(vec!["LoadStr Call->Ret"]),
    }
    .check("the std plain call");
    // the trailing tail's answer width: the row declares one total word,
    // the same width the emitted return names
    let module = build(&[FnFix::new(
        "main",
        &[SlotType::Ref, SlotType::Raw],
        0,
        1,
        vec![
            Pool::Str("result"),
            Pool::Platform(ds_abi::native::OP_PRINTLN),
        ],
        &[
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            },
            Uop::Mov { dst: 1, src: 0 },
            Uop::Callt {
                callee: ConstIdx(1),
                nargs: 1,
            },
        ],
    )]);
    let lowered = lower(&module).expect("the std tail lowers");
    let func = lowered
        .functions
        .first()
        .and_then(Option::as_ref)
        .expect("main lowered");
    assert_eq!(func.answer, AnswerShape::One, "the tail answers one word");
    // the builtin tail carries the same derivation: a covered row's
    // declared total word
    Case {
        defs: vec![FnFix::new(
            "main",
            &[SlotType::I64, SlotType::Raw],
            0,
            1,
            vec![Pool::Int(7), Pool::Builtin(ds_abi::native::BUILTIN_STR_INT)],
            &[
                Uop::Kimm {
                    dst: 0,
                    kidx: ConstIdx(0),
                },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Callt {
                    callee: ConstIdx(1),
                    nargs: 1,
                },
            ],
        )],
        want: Want::Accepts(vec!["LoadZero LoadI64 Call->Ret"]),
    }
    .check("the builtin tail");
}

/// A platform op no row names refuses at the call site naming the index,
/// and the platform surface rides the plain dispatch alone: a generic
/// site naming a std op refuses with the same face.
#[test]
fn an_unnamed_platform_row_refuses_at_the_site() {
    Case {
        defs: vec![FnFix::new(
            "main",
            &[SlotType::Ref, SlotType::Raw],
            0,
            1,
            vec![Pool::Str("result"), Pool::Platform(999)],
            &[
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 1,
                },
                Uop::Ret { src: 1 },
            ],
        )],
        want: Want::Refuses {
            kind: "UnknownPlatformRow",
            at: Some(3),
            detail: None,
        },
    }
    .check("the unnamed platform row");
    Case {
        defs: vec![FnFix::new(
            "main",
            &[SlotType::Ref, SlotType::Raw, SlotType::I64],
            0,
            2,
            vec![
                Pool::Str("result"),
                Pool::Platform(ds_abi::native::OP_PRINTLN),
            ],
            &[
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Calltg {
                    callee: ConstIdx(1),
                    nargs: 1,
                },
                Uop::Ret { src: 1 },
            ],
        )],
        want: Want::Refuses {
            kind: "UnknownPlatformRow",
            at: Some(3),
            detail: None,
        },
    }
    .check("the generic std site");
}
