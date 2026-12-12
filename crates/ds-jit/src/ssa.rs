//! The typed SSA IR over the tier-1 body semantics.
//!
//! One function lowers to blocks of instructions over typed virtual
//! registers. The register type vocabulary is the frame slot's own
//! ([`SlotType`]): the uop contract gives every operand a compile-time
//! type, and the SSA keeps that fact on the register so a later tier reads
//! it without re-deriving the layout.
//!
//! # Block parameters are the whole frame environment
//!
//! Every block takes one parameter per frame slot — parameters, locals,
//! and the outgoing-argument area alike, in slot order — and every
//! incoming edge transfers the predecessor's exit versions of exactly
//! those slots. No edge argument vector is stored anywhere: the edge is
//! defined by the predecessor's exit environment. Two consequences
//! a reader should hold onto:
//!
//! - SSA construction cannot be wrong about a loop-carried slot: the back edge names the slot's
//!   version at the loop tail, the head's parameter is the joined value, and both arms of an `if`
//!   write their version into the same parameter.
//! - The transfer is the running frame's state in slot order, which is exactly the list an OSR
//!   entry replays and a J-variant stencil patches against. Nothing here needs redesign when those
//!   land.
//!
//! The overlay words (`body_len..`) are staging words: a block binds its
//! overlay parameter into the walk only where the overlay must-def
//! analysis vouches a write on every path (tier 1 reads a defined frame
//! word there); elsewhere the parameter stays unbound, reads refuse
//! statically, and the edges transfer the anchor register, which no
//! admitted read observes.

use ds_abi::{RcOp, SlotType};

/// A virtual register: the index into [`SsaFunction::vregs`], which holds
/// the register's [`SlotType`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Vreg(pub u32);

impl Vreg {
    /// The register table index. The u32 index names any table a frame's
    /// slot count bounds, so the widening is lossless on every target.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// A block index: the position in [`SsaFunction::blocks`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u32);

impl BlockId {
    /// The block table index, lossless for the same reason as
    /// [`Vreg::index`].
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// The typed binary operations, uop-shaped: every variant's operand and
/// result types are static facts, so no dynamic arithmetic variant exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bin {
    /// i64 add, trapping on overflow.
    AddI64,
    /// i64 subtract, trapping on overflow and `MIN - 1`.
    SubI64,
    /// i64 multiply, trapping on overflow.
    MulI64,
    /// i64 divide, trapping on zero divide and `MIN / -1`.
    DivI64,
    /// i64 remainder, trapping on zero divide and `MIN % -1`.
    ModI64,
    /// i64 wrapping add, the one add form that never traps.
    WrapAddI64,
    /// i64 wrapping subtract, never traps.
    WrapSubI64,
    /// i64 wrapping multiply, never traps.
    WrapMulI64,
    /// i64 left shift; traps when the shift amount leaves `0..64`.
    ShlI64,
    /// i64 arithmetic (sign-propagating) right shift, same shift trap.
    ShrI64,
    /// i64 bitwise and, total.
    BitAndI64,
    /// i64 bitwise xor, total.
    BitXorI64,
    /// i64 bitwise or, total.
    BitOrI64,
    /// f64 add.
    AddF64,
    /// f64 subtract.
    SubF64,
    /// f64 multiply.
    MulF64,
    /// f64 divide.
    DivF64,
    /// i64 equality.
    EqI64,
    /// i64 inequality.
    NeqI64,
    /// i64 less-than.
    LtI64,
    /// i64 greater-or-equal.
    GeI64,
    /// i64 less-or-equal.
    LeI64,
    /// i64 greater-than.
    GtI64,
    /// f64 equality, bit-structural (reflexive, total, dict-safe): `0.0`
    /// and `-0.0` differ, a NaN equals only its own payload.
    EqF64,
    /// f64 inequality, bit-structural.
    NeqF64,
    /// f64 less-than; the partial order, so NaN answers false.
    LtF64,
    /// f64 greater-or-equal; NaN answers false.
    GeF64,
    /// f64 less-or-equal; NaN answers false.
    LeF64,
    /// f64 greater-than; NaN answers false.
    GtF64,
    /// bool equality.
    EqBool,
    /// bool inequality.
    NeqBool,
    /// string equality: the referenced contents' byte equality, not object
    /// identity.
    EqStr,
    /// string inequality, the contents' comparison.
    NeqStr,
    /// a fresh heap string holding the operands' concatenated bytes.
    /// Allocating, so its order is observable.
    StrCat,
}

impl Bin {
    /// The result's word kind.
    #[must_use]
    pub const fn result_ty(self) -> SlotType {
        match self {
            Self::AddI64
            | Self::SubI64
            | Self::MulI64
            | Self::DivI64
            | Self::ModI64
            | Self::WrapAddI64
            | Self::WrapSubI64
            | Self::WrapMulI64
            | Self::ShlI64
            | Self::ShrI64
            | Self::BitAndI64
            | Self::BitXorI64
            | Self::BitOrI64 => SlotType::I64,
            Self::AddF64 | Self::SubF64 | Self::MulF64 | Self::DivF64 => SlotType::F64,
            Self::StrCat => SlotType::Ref,
            _ => SlotType::Bool,
        }
    }

    /// Both operands' word kind: one kind per operation, the uop contract's
    /// typed-operand rule.
    #[must_use]
    pub const fn operand_ty(self) -> SlotType {
        match self {
            Self::AddI64
            | Self::SubI64
            | Self::MulI64
            | Self::DivI64
            | Self::ModI64
            | Self::WrapAddI64
            | Self::WrapSubI64
            | Self::WrapMulI64
            | Self::ShlI64
            | Self::ShrI64
            | Self::BitAndI64
            | Self::BitXorI64
            | Self::BitOrI64
            | Self::EqI64
            | Self::NeqI64
            | Self::LtI64
            | Self::GeI64
            | Self::LeI64
            | Self::GtI64 => SlotType::I64,
            Self::AddF64
            | Self::SubF64
            | Self::MulF64
            | Self::DivF64
            | Self::EqF64
            | Self::NeqF64
            | Self::LtF64
            | Self::GeF64
            | Self::LeF64
            | Self::GtF64 => SlotType::F64,
            // the string trio reads reference words; the contents walk is
            // the op's own semantics
            Self::EqStr | Self::NeqStr | Self::StrCat => SlotType::Ref,
            Self::EqBool | Self::NeqBool => SlotType::Bool,
        }
    }
}

/// The typed conversions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cvt {
    /// i64 to f64.
    I2F,
    /// f64 to i64, trapping when the value leaves the i64 range.
    F2I,
}

/// A call's resolved target: a function of the lowered module, or a builtin
/// row addressed by its table index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Callee {
    /// The lowered module's function at this table index.
    Uop(u32),
    /// A builtin plain native row (the CALL dispatch).
    Native(u32),
    /// A platform world-op row (the std surface's CALL/CALLT dispatch),
    /// addressed by its op index — the installed platform's table serves
    /// the body at runtime.
    Platform(u32),
    /// A builtin generic row: the one body a CALLG site's evidence words
    /// select.
    GenericNative(u32),
}

/// One instruction. Every variant names its results (`dst`/`dsts`) as
/// freshly defined registers; the register types join [`SsaFunction::vregs`]
/// at construction.
#[derive(Clone, Debug, PartialEq)]
pub enum Ins {
    /// The pool's i64 entry, inline as a pure constant.
    LoadI64 { dst: Vreg, imm: i64 },
    /// The pool's f64 entry, inline as a pure constant.
    LoadF64 { dst: Vreg, imm: f64 },
    /// The pool's bool entry, inline as a pure constant.
    LoadBool { dst: Vreg, imm: bool },
    /// Heap-string materialization from the function's pool: interned, one
    /// object per distinct content. Allocating, so it stays an instruction
    /// and keeps its order — never a pure constant. `claim` is the placement
    /// pass's per-word decision: a claiming load's slot owns a count, a
    /// borrowing one rides the intern map's pin and owns none. `pc` is the
    /// word index in the tier-1 stream, the position a shim failure's trap
    /// edge reports.
    LoadStr {
        dst: Vreg,
        pool: u16,
        claim: bool,
        pc: u32,
    },
    /// The pool's callable word: the enclosing module's function at this
    /// table index, minted as the scalar Fn word (`KCONST` over a FuncRef
    /// entry). The CALLS seam resolves its target from this word.
    LoadFunc { dst: Vreg, func: u32 },
    /// `dst = op(lhs, rhs)`. `pc` is the word index in the tier-1 stream,
    /// the position a trap edge reports.
    Binary {
        dst: Vreg,
        op: Bin,
        lhs: Vreg,
        rhs: Vreg,
        pc: u32,
    },
    /// `dst = op(src)`, with the stream word index `pc` a trap edge reports.
    Cvt {
        dst: Vreg,
        op: Cvt,
        src: Vreg,
        pc: u32,
    },
    /// `dst = (src's tag word == tag)`.
    TagTest { dst: Vreg, src: Vreg, tag: u8 },
    /// `dst = (src's tag word != tag)`.
    TagTestNot { dst: Vreg, src: Vreg, tag: u8 },
    /// `dst = tag`: the discriminant word of a tag+payload union; the
    /// payload words are ordinary register definitions in the following
    /// instructions.
    TagNew { dst: Vreg, tag: u8 },
    /// A one-word answer call. `pc` is the word index of the call in the
    /// tier-1 stream, the call site a trap report names for this frame.
    /// `tail` marks the CALLT form: the callee takes this frame's place,
    /// so a compiled transfer reuses the caller's own scratch array.
    Call {
        dst: Vreg,
        callee: Callee,
        args: Vec<Vreg>,
        pc: u32,
        tail: bool,
    },
    /// A multi-word answer call: the words overlay `dsts` in order in the
    /// tier-1 spelling (a native span channel's discriminant plus payload,
    /// or a span-returning callee). `pc` is the word index of the call in
    /// the tier-1 stream, the call site a trap report names for this
    /// frame.
    CallSpan {
        dsts: Vec<Vreg>,
        callee: Callee,
        args: Vec<Vreg>,
        pc: u32,
    },
    /// CALLG/CALLTG: `args` are the real arguments, `evidence` the staged
    /// words past them — the generic row's dispatch facts, or the callee
    /// body's trailing evidence parameters. The solved instance word a user
    /// dispatch validates past the evidence params rides no register: it is
    /// dead staging by the time the callee's frame claims its slots. `pc`
    /// is the word index of the call in the tier-1 stream, the call site a
    /// trap report names for this frame. `tail` marks the CALLTG form:
    /// the frame answers the body's result through a boundary return, a
    /// shape no compiled page covers (the answer's payload words land on
    /// the original caller's overlay, not this frame's).
    CallGeneric {
        dsts: Vec<Vreg>,
        callee: Callee,
        args: Vec<Vreg>,
        evidence: Vec<Vreg>,
        pc: u32,
        tail: bool,
    },
    /// CALLS over a callable word no mint names (a callable parameter, a
    /// closure word, a word across a block edge, a call answer): the
    /// callee rides `callee` as runtime data, the page resolving the
    /// target through the word-1 trip seam at the call — tier 1's own
    /// dynamic-dispatch point, driven whole. `args` stage like every
    /// call form's. `dsts` take their kinds off the site's span entry
    /// (the callee's fn type solved at the site): the callee is runtime
    /// data, so the entry is the one honest width source a static reader
    /// has, and a `CALLS` site carrying none never lowers to this
    /// instruction. `pc` is the word index of the call in the tier-1
    /// stream, the call site a trap report names for this frame.
    Calls {
        callee: Vreg,
        args: Vec<Vreg>,
        dsts: Vec<Vreg>,
        pc: u32,
    },
    /// A frame-entry zero word for a local slot: the value stack's grow
    /// default (a zero of the slot's own kind). Reference and callable
    /// slots take no zero — an unwritten word of those kinds reads as a
    /// lowering refusal, never as a fake null.
    LoadZero { dst: Vreg },
    /// A placed RC word: a count effect with no results and no dataflow.
    /// The ordering stays in the block (dup/drop balance is an effect
    /// ordering), and an interpreting reader skips it. `src` is the
    /// counted slot's current register — the version the count move
    /// serves, resolved through the same environment every operand reads
    /// — and `pc` the word index in the tier-1 stream, the position a
    /// shim failure's trap edge reports.
    Rc { op: RcOp, src: Vreg, pc: u32 },
    /// The error trace mark: tier 1 records the raise's hop in the fiber's
    /// error ring. No result and no dataflow, but an ordered effect —
    /// impure and never movable, so it keeps its place in the block, and
    /// an interpreting reader skips it.
    ErrMark,
    /// The loop-head arena mark: `dst` takes the packed cursor word (an
    /// i64 spelling, the bits the paired restore reads). An ordered
    /// effect over the running fiber's arena — the cursor is global arena
    /// state, so the instruction cannot move. `pc` is the word index in
    /// the tier-1 stream, the position a shim failure's trap edge
    /// reports.
    ArenaMark { dst: Vreg, pc: u32 },
    /// The back-edge arena restore: rewinds the arena to the packed
    /// cursor at `src`. No result and no dataflow, and an ordered effect
    /// for the same reason as the mark. `pc` is the word index in the
    /// tier-1 stream, the position a shim failure's trap edge reports.
    ArenaRestore { src: Vreg, pc: u32 },
    /// `dst =` the arena temporary `concat(lhs, rhs)`: the same byte
    /// concatenation as `Bin::StrCat` over the operands' string contents,
    /// each an arena word or a counted store word, with the bytes landing
    /// in the running fiber's frame arena and the result carrying no
    /// count. Allocating, so it keeps its place in the block. `bracketed`
    /// is the placement's stream fact the lowering carries: a mark/restore
    /// pair encloses the site, so the word dies at the back-edge restore.
    /// An unbracketed site keeps the frame-close face (tier 1's lazy
    /// frame-entry mark) interpreter-only, and the writer refuses it.
    /// `pc` is the word index in the tier-1 stream, the position a shim
    /// failure's trap edge reports.
    ArenaConcat {
        dst: Vreg,
        lhs: Vreg,
        rhs: Vreg,
        pc: u32,
        bracketed: bool,
    },
    /// `dst =` a fresh heap closure object: the header the minted callable
    /// word at `func` (the raw bits ride the object verbatim), the capture
    /// block the words at `caps` in order. Allocating, so it keeps its
    /// place in the block, and the object acquires one count per `Ref`
    /// capture as it adopts the block (the store-acquires rule — the
    /// staged sources keep their own counts and die their ordinary
    /// deaths), the acquire living inside the op exactly as tier 1 spells
    /// it. `pc` is the word index in the tier-1 stream, the position a
    /// shim failure's trap edge reports.
    ClosureNew {
        dst: Vreg,
        func: Vreg,
        caps: Vec<Vreg>,
        pc: u32,
    },
}

/// A block's terminator: the only control flow there is. Every edge names
/// its argument registers explicitly — one per body slot, in slot order,
/// the predecessor's current version of each — so a reader (the
/// interpreter, a stencil patcher, an OSR entry) never re-derives the
/// slot-to-register map.
#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    /// Transfer to `target`, carrying `args`. `pc` is the transfer's own
    /// stream word — a fallthrough edge has none, so it names the
    /// landing — and the writer's back-edge door reports it as the
    /// position a stop taken at the edge answers at.
    Jmp {
        target: BlockId,
        args: Vec<Vreg>,
        pc: u32,
    },
    /// Test `cond` and transfer to `target` carrying `targs`, or to
    /// `otherwise` carrying `oargs`. `pc` is the branch's own stream
    /// word, the same report position.
    Jmpif {
        cond: Vreg,
        target: BlockId,
        targs: Vec<Vreg>,
        otherwise: BlockId,
        oargs: Vec<Vreg>,
        pc: u32,
    },
    /// Return one word.
    Ret { word: Vreg },
    /// Return the span `words`, overlay order preserved.
    RetSpan { words: Vec<Vreg> },
    /// Stop and report one word as the run result.
    Halt { word: Vreg },
}

/// One block: parameters (the whole frame environment, slot-ordered), the
/// ordered instructions, one terminator.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// The block's parameter registers: one per body slot, in slot order.
    /// The entry block's parameters past the function's own arguments are
    /// the frame-entry zero words its own [`Ins::LoadZero`] instructions
    /// define (a never-written reference local leaves its parameter
    /// unbound — its reads refuse statically, and an edge transfers the
    /// frame's zero word, exactly what the tier-1 value stack grew).
    pub params: Vec<Vreg>,
    /// The instructions, in order.
    pub insts: Vec<Ins>,
    /// The terminator.
    pub term: Term,
}

/// A function's answer width: one word, or a span of this many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerShape {
    /// A single word (`RET`).
    One,
    /// A whole span of this many words (`RETSPAN`).
    Span(u8),
}

/// One pool entry, the SSA's view of the function's constant pool.
#[derive(Clone, Debug, PartialEq)]
pub enum PoolConst {
    /// An i64 immediate (`KIMM`).
    I64(i64),
    /// An f64 immediate (`KCONST`).
    F64(f64),
    /// A bool immediate (`KCONST`).
    Bool(bool),
    /// A string constant (`KSTR`/`KSTR_BORROW` materialize it).
    Str(String),
    /// The enclosing module's function at this table index: a CALL/CALLT/
    /// CALLG callee or a callable word. Cross-module callees do not lower
    /// in this slice.
    UopFunc(u32),
    /// A builtin row addressed by its table index; the dispatching opcode
    /// (CALL vs CALLG) picks the plain or the generic table row.
    Builtin(u32),
    /// A platform world-op row addressed by its op index, the std
    /// surface's FuncRef spelling: the row table declares the signature,
    /// the installed platform serves the body.
    Platform(u32),
    /// A builtin row beside the answer span its call site's result type
    /// sizes: the pool entry the producer emits for the shapes whose row
    /// only floors the width.
    NativeCall {
        /// The row's table index.
        index: u32,
        /// The answer words, in overlay order.
        answer: Vec<SlotType>,
    },
    /// A callable-call site's own shape, the `CALLS_SPAN` uop's entry:
    /// the staged argument count and the answer words in overlay order,
    /// the span the site's callee's fn type solved at record time. The
    /// callee word is runtime data, so the entry is the one honest width
    /// source a static reader has — the callable-call analogue of
    /// [`PoolConst::NativeCall`].
    CallsSpan {
        /// The site's staged argument count.
        nargs: u8,
        /// The answer words, in overlay order.
        answer: Vec<SlotType>,
    },
}

/// One lowered function: the frame's static facts, the pool, and the body
/// in SSA form.
#[derive(Clone, Debug, PartialEq)]
pub struct SsaFunction {
    /// The function's name.
    pub name: String,
    /// The frame's slot kinds, parameters then locals then the
    /// outgoing-argument area (the layout's own order).
    pub slot_tys: Vec<SlotType>,
    /// How many leading slots are parameters.
    pub params_len: usize,
    /// Parameters plus locals: the span below the frame's call word, and
    /// the width of every block's parameter list.
    pub body_len: usize,
    /// The lowered constant pool, indexed by uop `ConstIdx` operands.
    pub pool: Vec<PoolConst>,
    /// The register table: one [`SlotType`] per register.
    pub vregs: Vec<SlotType>,
    /// The blocks; index 0 is the entry.
    pub blocks: Vec<Block>,
    /// The answer width every return path carries.
    pub answer: AnswerShape,
}

impl SsaFunction {
    /// A register's word kind.
    #[must_use]
    pub fn ty(&self, v: Vreg) -> SlotType {
        self.vregs[v.index()]
    }

    /// A block's parameter register for a body slot.
    #[must_use]
    pub fn param_of(&self, block: BlockId, slot: u8) -> Option<Vreg> {
        self.blocks
            .get(block.index())
            .and_then(|b| b.params.get(usize::from(slot)).copied())
    }
}
