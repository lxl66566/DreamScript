//! The uop set: the one instruction contract for every tier.
//!
//! This module defines the micro-operation set once, as a Rust enum. Every
//! tier consumes exactly this set: the tier-1 dispatch loop (`ds-vm`), the
//! copy-and-patch stencil source (one stencil per uop, one-to-one by
//! construction), and the bytecode-to-SSA lowering. The tier-1
//! reachable core is complete here by construction: constants, typed
//! arithmetic, typed comparisons, control flow, calls, frame protocol, slot
//! moves, ADT tag words, heap string loads and data ops, and multi-word
//! returns. There are no dynamic "V" variants — every operand's type is a
//! compile-time fact.
//!
//! # Encoding: 32-bit fixed format
//!
//! ```text
//!  31         24 23         16 15                              0
//! +-------------+-------------+---------------------------------+
//! | opcode byte |      a      |                bc               |
//! | major | min |   u8 slot   |  b (u8) | c (u8)  or  d (u16)   |
//! +-------------+-------------+---------------------------------+
//! ```
//!
//! - The opcode byte \[31:24] is a major/minor pair: major \[31:28] selects the operation class
//!   (operand shape), minor \[27:24] the variant within it. [`Major`] lists the assigned majors; 14
//!   of 16 are used. Major 0xE is the RC pair RCINC/RCDEC, carried by [`rc::RcOp`] beside `Uop`
//!   ([`Inst`] is the one-body-word union both majors decode into); 0xF stays reserved.
//! - `a` \[23:16] is the primary slot operand: destination for data ops, the condition for
//!   conditional jumps, the argument count for calls.
//! - `bc` \[15:0] is either two slot operands `b` \[15:8] / `c` \[7:0] (the three-register data ops
//!   fill `a`, `b`, `c`) or one `d` \[15:0] field: a constant-pool index ([`ConstIdx`]), a biased
//!   jump offset, or the frame slot count (FUNCF).
//! - Every unused field bit must be zero ([`DecodeError::ReservedField`] on violation), so `decode`
//!   is canonical: an encoding decodes to exactly one uop, and that uop re-encodes to the same
//!   word.
//!
//! Field map by class:
//!
//! | class (major)        | variants                | a        | b          | c          | d
//! |----------------------|-------------------------|----------|------------|------------|----------
//! | Const (0x0)          | KIMM, KCONST, KSTR,   | dst slot | —          | —          | const idx
//! |                      | KSTR_BORROW           |          |            |            |           |
//! | IntArith (0x1)       | ADDI64 .. BITORI64      | dst slot | lhs slot   | rhs slot   | —
//! | FloatArith (0x2)     | ADDF64 .. DIVF64,       | dst slot | lhs slot   | rhs slot   | —
//! |                      | NEGF64                  |          | (src)      | (zero)     |   |
//! | IntCmp (0x3)         | EQI64 .. GTI64          | dst slot | lhs slot   | rhs slot   | —
//! | FloatCmp (0x4)       | EQF64 .. GTF64          | dst slot | lhs slot   | rhs slot   | —
//! | BoolCmp (0x5)        | EQBOOL, NEQBOOL         | dst slot | lhs slot   | rhs slot   | —
//! | Ref (0xD)            | EQSTR, NEQSTR, STRCAT,  | dst slot | lhs slot   | rhs slot   | —
//! |                      | STRCAT_ARENA,           | or src    | or fn slot | or n or    |
//! |                      | CLOSURE_NEW,            | (STORE)  | or obj     | cap idx    |
//! |                      | CAPTURE_STORE            |          | (NEW/STORE)| (NEW/STORE) |
//! | Tag (0x6)            | TAG_TEST(_NOT), TAG_NEW | dst slot | src slot   | tag id     | —
//! |                      |                         |          | (TEST) or  | (TEST only)|
//! |                      |                         |          | tag (NEW)  |            |
//! | Cvt (0x7)            | CVTI2F, CVTF2I          | dst slot | src slot   | —          | —
//! | Mov (0x8)            | MOV                     | dst slot | src slot   | —          | —
//! | Ctl (0x9)            | JMPIF, JMPIF_NOT, JMP,  | cond / — /  | —          | —          | jump bias  |
//! |                      | ARENA_MARK, ARENA_      | mark slot / |            |            | / —        |
//! |                      | RESTORE                 | restore slot|            |            |            |
//! | Call (0xA)           | CALL, CALLT, RET,       | nargs /  | callee slot  | span       | const idx    |
//! |                      | RETSPAN, CALLG, CALLTG, | src slot | (CALLS only) | (RETSPAN)  | (CALL/       |
//! |                      | CALLS                   |          |             |            | CALLT/CALLG/ |
//! |                      |                         |          |             |            | CALLTG)      |
//! | Frame (0xB)          | FUNCF, ERR_MARK         | —        | —          | —          | frame slots
//! | Halt (0xC)           | HALT                    | slot     | —          | —          | —
//!
//! # Immediates go through the constant pool
//!
//! The fixed format leaves 16 operand bits after the opcode and one slot
//! operand. An i64 immediate needs 64 bits, an f64 needs 64, and even an
//! i64 truncated to the available 16 bits would split the integer domain in
//! two representations (inline small, pooled large), so no immediate fits
//! inline except by compromising the domain. The constant pool is the
//! single immediate channel: KIMM loads an i64 pool entry, KCONST loads
//! any other constant (f64, bool, reference, unit), KSTR materializes a pool
//! string as a heap string reference (KSTR_BORROW the claim-free form the placement
//! pass emits for frame temporaries), and CALL/CALLT reference
//! callees as pool entries (a FuncRef: module index + function index for
//! fully-qualified cross-module calls, the entry hot reload
//! swaps). The uop contract fixes only the index shape: pool indices are u16
//! ([`ConstIdx`]); the pool CONTAINER is a dsmod-format concern, not part of
//! the ISA — the shipped format carries one pool per function, and a
//! module-level pool remains representable at the format layer if a future
//! revision chooses it.
//!
//! # Biased jump offsets
//!
//! Conditional and unconditional jumps carry a signed displacement in the
//! unsigned u16 `d` field, biased by [`BIAS_J`] in the LuaJIT `BCBIAS_J`
//! style: `field = offset + 0x8000` with `offset = target - next_pc` in
//! `[-32768, 32767]` (32 KiB each way — per-function code is far shorter).
//! The bias exists so the hot loop needs no sign logic: the branch-free
//! decode is `offset = (field ^ BIAS_J) as i16`, i.e. flipping the top bit
//! of the field *is* the subtraction. A field of exactly [`BIAS_J`] is the
//! zero offset (a jump to the next instruction).
//!
//! # XOR-negated pairs
//!
//! Comparison variants sit at adjacent minors within their major with the
//! negation bit in the minor's lowest bit, so `opcode ^ 1` yields the
//! negated comparison: EQI64^1 == NEQI64, LTI64^1 == GEI64, LEI64^1 ==
//! GTI64, and likewise for EQF64 and EQBOOL; TAG_TEST^1 == TAG_TEST_NOT.
//! [`Uop::negate`] is the semantic counterpart. The same free adjacency
//! holds for the conditional jumps (JMPIF^1 == JMPIF_NOT): a branch-sense
//! flip is a one-bit rewrite with no operand re-encoding, which is the
//! foundation of the compare-and-branch fusion.
//!
//! # CALLT operands
//!
//! CALLT carries the callee ([`ConstIdx`]) and the argument count; the slide
//! source span is not an instruction operand because the locked call ABI
//! already fixes it: the staged arguments are the first `nargs` slots of the
//! caller's outgoing-argument area ([`crate::slide_plan`]), so `src` is
//! derived as `caller.arg_area().start`. The `CALLT odd, nargs=1, src=r3`
//! spelling names that derived slot (r3 is the arg-area slot of even's
//! frame). RET likewise needs no extra convention: the return word overlays
//! slot 0.
//!
//! # CALLS operands
//!
//! CALLS is the callable-word call form: the callee operand is a frame slot,
//! so the call dispatches on a word computed at runtime — the ISA's one
//! dynamic-dispatch point. It keeps the call family's operand shape (`a` =
//! nargs, staged arguments in the caller's outgoing-argument area, result
//! overlaying slot 0) with the callee moving from the `d` pool field to the
//! `b` slot field and `c` reserved zero. The slot's static classification
//! tells the handler where
//! the FuncRef lives: a Fn slot holds the copyable scalar FuncRef word
//! itself; a Ref slot holds a closure object whose header word is the
//! FuncRef, the capture block following inside the object. This is not one
//! of the banned dynamic "V" variants: the word's type is a
//! compile-time fact, and only which function it names is dynamic — the
//! same register-operand shape as JMPIF's condition slot.
//!
//! A closure callee's frame reserves one extra Ref-classified slot right
//! past the capture block (at `params_len + block_len`, the block the
//! object carried in): CALLS writes the callee word there, and
//! CAPTURE_STORE reads it back as the `obj` operand — the mut window's
//! one address of the closure object inside its own body.
//!
//! # Budgets and caps
//!
//! Slot operands are u8 by type: an out-of-range slot index is unrepresentable
//! rather than a runtime error, and frames address at most 256 value slots
//! (LuaJIT register parity), the cap [`MAX_FRAME_SLOTS`] enforces at both
//! encode and decode. Pools address at most 65536 constants, tag ids at most
//! 256 per module. FUNCF declares the frame slot count for the VM's entry
//! cross-check against the function's [`crate::FrameLayout`].

mod effects;
mod encode;
pub mod inst;
pub mod rc;

#[cfg(test)]
mod tests;

pub use effects::{Major, SlotList};
pub use encode::{DecodeError, EncodeError};
pub use inst::{Inst, InstDecodeError};
pub use rc::{RC_MAJOR, RcDecodeError, RcOp};

/// The jump-offset bias: the additive origin of the u16 jump field,
/// in the LuaJIT `BCBIAS_J` style. Biased fields decode branch-free:
/// `(field ^ BIAS_J) as i16` is the signed offset from the next pc.
pub const BIAS_J: u16 = 0x8000;

/// The frame-slot cap: slot operands are u8, so a frame addressing more than
/// 256 value slots is unrepresentable (LuaJIT register parity). FUNCF counts
/// above it are rejected by encode and decode with a typed error.
pub const MAX_FRAME_SLOTS: u16 = 256;

/// Index into a constant pool. The uop contract fixes the index shape (u16),
/// not the container: the dsmod format carries one pool per function.
/// Pool entries are: i64 (KIMM), any other constant word (KCONST: f64, bool,
/// reference, unit), or a FuncRef (CALL/CALLT: module index + function index).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ConstIdx(pub u16);

/// One micro-operation. Slot operands are frame-slot indices (slot 0
/// is the first parameter); jump targets are absolute instruction indices —
/// encoding resolves them to biased offsets. Each variant documents its
/// major.minor opcode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Uop {
    /// `0x0.0` — `slots[dst] =` the i64 at pool entry `kidx`.
    Kimm { dst: u8, kidx: ConstIdx },
    /// `0x0.1` — `slots[dst] =` the constant at pool entry `kidx` (f64, bool,
    /// reference, or unit).
    Kconst { dst: u8, kidx: ConstIdx },
    /// `0x0.2` — `slots[dst] =` a heap string reference materialized from
    /// the pool `Str` entry `kidx`. Interned: one object per distinct
    /// constant content, so a constant string is one heap object however
    /// often it loads. An extension: KCONST is a pure constant
    /// load while string materialization is a heap-interning effect — a
    /// separate opcode keeps KCONST's purity-table entry true.
    Kstr { dst: u8, kidx: ConstIdx },
    /// `0x0.3` — `slots[dst] =` the same interned heap string as
    /// [`Uop::Kstr`], materialized with no count claim: the placement
    /// pass proves the word's count never moves inside its frame (a
    /// designated temporary), so the load borrows the intern map's
    /// canonical copy — the map pins the object for the store's life —
    /// and the frame's terminal dec is deleted with the acquire. The
    /// strictness is a placement fact, not a runtime check: a borrow
    /// word escapes only if the lowerer misclassified it, and the
    /// pass's transition marks are the compile-time escape proof.
    KstrBorrow { dst: u8, kidx: ConstIdx },
    /// `0x1.0` — `slots[dst] = slots[lhs] + slots[rhs]`, i64, traps on
    /// overflow.
    AddI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.1` — `slots[dst] = slots[lhs] - slots[rhs]`, i64, traps on
    /// overflow.
    SubI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.2` — `slots[dst] = slots[lhs] * slots[rhs]`, i64, traps on
    /// overflow.
    MulI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.3` — `slots[dst] = slots[lhs] / slots[rhs]`, i64, traps on
    /// zero divide and on `MIN / -1` overflow.
    DivI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.4` — `slots[dst] = slots[lhs] % slots[rhs]`, i64, traps on zero
    /// divide and on `MIN % -1` overflow.
    ModI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.5` — `slots[dst] = slots[lhs] +% slots[rhs]`, i64 wrapping
    /// modulo 2^64; the one add form that never traps.
    WrapAddI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.6` — `slots[dst] = slots[lhs] -% slots[rhs]`, i64 wrapping
    /// modulo 2^64; never traps.
    WrapSubI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.7` — `slots[dst] = slots[lhs] *% slots[rhs]`, i64 wrapping
    /// modulo 2^64; never traps.
    WrapMulI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.8` — `slots[dst] = slots[lhs] << slots[rhs]`, i64 left shift;
    /// traps when the shift amount leaves `0..64` (shifts trap past
    /// the bit width, wrapping stays the explicit operators).
    ShlI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.9` — `slots[dst] = slots[lhs] >> slots[rhs]`, i64 arithmetic
    /// (sign-propagating) right shift; traps when the shift amount
    /// leaves `0..64`.
    ShrI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.A` — `slots[dst] = slots[lhs] & slots[rhs]`, i64 bitwise and;
    /// a total operation, never traps.
    BitAndI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.B` — `slots[dst] = slots[lhs] ^ slots[rhs]`, i64 bitwise xor;
    /// a total operation, never traps.
    BitXorI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x1.C` — `slots[dst] = slots[lhs] | slots[rhs]`, i64 bitwise or; a
    /// total operation, never traps.
    BitOrI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x2.0` — `slots[dst] = slots[lhs] + slots[rhs]`, f64.
    AddF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x2.1` — `slots[dst] = slots[lhs] - slots[rhs]`, f64.
    SubF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x2.2` — `slots[dst] = slots[lhs] * slots[rhs]`, f64.
    MulF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x2.3` — `slots[dst] = slots[lhs] / slots[rhs]`, f64.
    DivF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x2.4` — `slots[dst] = -slots[src]`, f64 negation: the IEEE sign
    /// bit flips, so a zero carries its own sign away (`-(0.0)` answers
    /// `-0.0`, the bits `0.0 - x` cannot produce) and a NaN keeps its
    /// payload quiet. An extension: the checker types `-` over floats and
    /// no existing uop negates one; `c` is reserved zero.
    NegF64 { dst: u8, src: u8 },
    /// `0x3.0` — `slots[dst] = slots[lhs] == slots[rhs]`, unboxed bool;
    /// `0x3.0 ^ 1 == 0x3.1` (NEQI64).
    EqI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x3.1` — `slots[dst] = slots[lhs] != slots[rhs]`.
    NeqI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x3.2` — `slots[dst] = slots[lhs] < slots[rhs]`; `^ 1` is GEI64.
    LtI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x3.3` — `slots[dst] = slots[lhs] >= slots[rhs]`.
    GeI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x3.4` — `slots[dst] = slots[lhs] <= slots[rhs]`; `^ 1` is GTI64.
    LeI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x3.5` — `slots[dst] = slots[lhs] > slots[rhs]`.
    GtI64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x4.0` — `slots[dst] = slots[lhs] == slots[rhs]`, f64 bit-structural
    /// equality; `0x4.0 ^ 1 == 0x4.1` (NEQF64).
    EqF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x4.1` — `slots[dst] = slots[lhs] != slots[rhs]`, f64.
    NeqF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x4.2` — `slots[dst] = slots[lhs] < slots[rhs]`, f64; `^ 1` is GEF64.
    LtF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x4.3` — `slots[dst] = slots[lhs] >= slots[rhs]`, f64.
    GeF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x4.4` — `slots[dst] = slots[lhs] <= slots[rhs]`, f64; `^ 1` is GTF64.
    LeF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x4.5` — `slots[dst] = slots[lhs] > slots[rhs]`, f64.
    GtF64 { dst: u8, lhs: u8, rhs: u8 },
    /// `0x5.0` — `slots[dst] = slots[lhs] == slots[rhs]`, bool; `0x5.0 ^ 1 ==
    /// 0x5.1` (NEQBOOL).
    EqBool { dst: u8, lhs: u8, rhs: u8 },
    /// `0x5.1` — `slots[dst] = slots[lhs] != slots[rhs]`, bool.
    NeqBool { dst: u8, lhs: u8, rhs: u8 },
    /// `0xD.0` — `slots[dst] =` `slots[lhs] ==` `slots[rhs]`, strings:
    /// structural byte equality of the referenced contents, not object
    /// identity; `0xD.0 ^ 1 == 0xD.1` (NEQSTR). An extension:
    /// string equality is content equality, which no existing comparison
    /// expresses (EQI64 compares the reference words).
    EqStr { dst: u8, lhs: u8, rhs: u8 },
    /// `0xD.1` — `slots[dst] =` `slots[lhs] !=` `slots[rhs]`, strings.
    NeqStr { dst: u8, lhs: u8, rhs: u8 },
    /// `0xD.2` — `slots[dst] =` a fresh heap string
    /// `concat(slots[lhs], slots[rhs])`. Allocating, so impure for the
    /// same reason as KSTR: reordering or duplicating an allocation breaks
    /// dup/drop placement. An extension: concatenation is
    /// the primitive interpolation lowers onto, and no existing uop
    /// builds a new string.
    StrCat { dst: u8, lhs: u8, rhs: u8 },
    /// `0xD.4` — `slots[dst] =` the arena temporary
    /// `concat(slots[lhs], slots[rhs])`: the same byte concatenation as
    /// [`Uop::StrCat`] over the operands' string contents (each an arena word
    /// or a heap string), but the bytes land in the running fiber's frame
    /// arena and the result word carries no count — the placement pass
    /// proved the result a designated temporary whose count never transits,
    /// so no acquire and no terminal dec exist, and the word dies inside its
    /// own loop iteration or frame. Impure for the same reason as STRCAT,
    /// and the first allocation in a frame also serves its arena entry mark
    /// (the frame-pop restore).
    StrCatArena { dst: u8, lhs: u8, rhs: u8 },
    /// `0xD.3` — `slots[dst] =` a fresh heap closure object: the header is
    /// the scalar FuncRef word read at `slots[func]` (KCONST-minted), the
    /// capture block the `n` words staged at overlay positions `0..n`.
    /// Allocating, so impure for the same reason as KSTR and STRCAT, and
    /// the object acquires one count per `Ref` capture word as it adopts
    /// the block (the store-acquires rule: the staged sources keep their
    /// own counts and die their ordinary deaths — a captured `var`'s
    /// binding is dead in the source scope by the checker's move row,
    /// its frame word's count dying at the binder's scope end). The
    /// acquire stays inside the op on purpose: an object's count must
    /// stay unreachable from frame-word dec noise (the fuzz mirror's
    /// structured-stop property pins it). An extension: a capturing lambda
    /// value is one `Ref` word naming the object, and no existing uop builds
    /// one; the FuncRef rides a slot because the fixed format cannot carry a
    /// destination, a capture span, and a pool index in one word.
    ClosureNew { dst: u8, func: u8, n: u8 },
    /// `0xD.5` — `slots[obj]` names the running closure object (the
    /// callee word CALLS staged for this frame) and `idx` one word of its
    /// capture block; the op replaces that word with `slots[src]`, the
    /// mut window a closure body's assignment to its own captured binding
    /// lowers onto. The object is the closure's own and the
    /// slot uniquely held (the capture moved at construction), so no
    /// runtime check guards the window. The op acquires one edge count
    /// for the incoming `Ref` word and releases the replaced word's —
    /// the same retain contract a closure's free cascade carries — so
    /// the frame keeps its own copy and the store is never a move.
    /// Impure for the same reason as RCINC/RCDEC: reordering or
    /// duplicating a count mutation breaks dup/drop balance.
    /// An extension: no existing uop writes another object's
    /// stored word, and a closure's captures are addressable only through
    /// the callee's own frame word.
    CaptureStore { src: u8, obj: u8, idx: u8 },
    /// `0x6.0` — `slots[dst] = (slots[src] == tag)`, unboxed bool: reads the
    /// tag word of a tag+payload union and compares its discriminant
    /// against immediate tag id `tag` (in the `c` field). `0x6.0 ^ 1 ==
    /// 0x6.1`.
    TagTest { dst: u8, src: u8, tag: u8 },
    /// `0x6.1` — `slots[dst] = (slots[src] != tag)`: the negated tag test.
    TagTestNot { dst: u8, src: u8, tag: u8 },
    /// `0x6.2` — `slots[dst] = tag`: writes the discriminant word of a
    /// tag+payload union. Payload words are the immediately following
    /// slots, filled by ordinary slot ops; fusing construction into a
    /// payloaded TAG_NEW is a superinstruction decision from profile
    /// data, not a new uop.
    TagNew { dst: u8, tag: u8 },
    /// `0x7.0` — `slots[dst] = slots[src] as f64`, i64 to f64.
    CvtI2F { dst: u8, src: u8 },
    /// `0x7.1` — `slots[dst] = slots[src] as i64`, f64 to i64, traps when
    /// the value is out of i64 range.
    CvtF2I { dst: u8, src: u8 },
    /// `0x8.0` — `slots[dst] = slots[src]`, one raw word.
    Mov { dst: u8, src: u8 },
    /// `0x9.2` — jump to `target` (biased offset in the `d` field).
    Jmp { target: u32 },
    /// `0x9.0` — jump to `target` when `slots[cond]` is `true`;
    /// `0x9.0 ^ 1 == 0x9.1`.
    Jmpif { cond: u8, target: u32 },
    /// `0x9.1` — jump to `target` when `slots[cond]` is `false`. Polarity
    /// is literal: exiting a `while cond` loop takes JMPIF on the negated
    /// condition (jump when done), not JMPIF_NOT on `cond` (which would
    /// jump straight out whenever `cond` holds).
    JmpifNot { cond: u8, target: u32 },
    /// `0x9.3` — `slots[dst] =` the packed arena cursor, taken at a loop
    /// head whose body carries designated arena temporaries: the paired
    /// `0x9.4` restore at the back edge rewinds the arena to this position,
    /// so per-iteration temporaries never accumulate inside the frame.
    /// Impure: the cursor is global arena state, so the op cannot move across
    /// a dataflow window's allocations.
    ArenaMark { dst: u8 },
    /// `0x9.4` — rewinds the arena to the packed cursor at `slots[src]`,
    /// freeing every arena temporary allocated since the paired `0x9.3`
    /// mark. Impure for the same reason, and the pair's LIFO order is the
    /// placement pass's compile-time fact.
    ArenaRestore { src: u8 },
    /// `0xA.0` — call pool FuncRef `callee` with `nargs` arguments staged in
    /// the caller's outgoing-argument area; the callee frame overlays that
    /// area. The VM re-checks `nargs` against the callee's
    /// layout.
    Call { callee: ConstIdx, nargs: u8 },
    /// `0xA.1` — tail call: slide the staged arguments into slots
    /// `0..nargs` per [`crate::slide_plan`], rewrite the metadata word in
    /// place, and enter the callee. The stack never grows at any depth. The
    /// VM re-checks `nargs` against the callee's layout. The slide source is
    /// derived from the caller layout (see module docs).
    Callt { callee: ConstIdx, nargs: u8 },
    /// `0xA.4` — CALLG (the `CALL_GENERIC` emission form):
    /// call the pool FuncRef `callee`, the ONE body of a generic function,
    /// with `nargs` real arguments staged in the outgoing-argument area
    /// followed by the call's evidence words at overlay positions
    /// `nargs .. nargs + arity`, one per entry of the constraint list the
    /// callee attaches. The callee's own descriptor carries that arity, so
    /// the uop needs no count field: its operand layout is CALL's, and the
    /// dispatch reads the evidence words to select the body's behavior on
    /// the resolved types — monomorphic instances never exist at runtime.
    /// Evidence words are ordinary register arguments, so a generic call
    /// in tail position tail-calls normally through CALLTG, minor 5.
    /// Phase-1 convention: each evidence word is an i64 pool constant, a
    /// statically-resolved instance reference ([`BuiltinInstance`]); the
    /// future runtime-resolved shape (a slot keyed by the runtime tag,
    /// later patched into a 1-2 entry inline cache) stages through
    /// the same overlay positions, so the layout admits both.
    Callg { callee: ConstIdx, nargs: u8 },
    /// `0xA.5` — CALLTG: the tail form of CALLG (the guarantee admits no
    /// callee-class exception). The dispatch resolution is CALLG's own (the
    /// FuncRef names the impl body a statically solved instance picked, or the
    /// sentinel naming the frame's evidence slot, or a generic builtin's ONE
    /// body); the transfer is CALLT's: the staged words — real arguments plus
    /// the evidence/instance words trailing them — slide into the reused
    /// frame's parameter slots per [`crate::slide_plan`], the metadata word
    /// rewrites in place, and the stack never grows at any depth. The
    /// evidence/instance words past the callee's parameters ride the transfer
    /// as dead words (count-free i64 constants the callee never claims), so
    /// the slide moves exactly the callee's parameter count.
    Calltg { callee: ConstIdx, nargs: u8 },
    /// `0xA.6` — CALLS (the callable-word call form): call the function
    /// named by frame slot `callee_slot` with `nargs` arguments staged in
    /// the caller's outgoing-argument area; the result overlays slot 0 like
    /// CALL. The callee is a slot operand — the ISA's one dynamic-dispatch
    /// point: a Fn slot holds the copyable scalar FuncRef word itself
    /// (module id plus function index, zero RC cost); a Ref slot holds a
    /// closure object whose header word is the FuncRef and whose following
    /// words are the capture block. The slot's static classification selects
    /// the read, never a runtime value test. The encoding is locked.
    /// `c` is reserved zero.
    Calls { callee_slot: u8, nargs: u8 },
    /// `0xA.7` — the CALLS form beside the call site's own answer span: the
    /// operand layout is CALLS's own callee slot in `a`, and the wide field
    /// `d` names the pool entry carrying the site's staged argument count
    /// and answer words in overlay order — the point-resolved span the
    /// callee's runtime identity cannot give a static reader (the frame's
    /// overlay slot kinds are a cross-site union, so they cannot spell one
    /// site's answer). The entry is the callable-call analogue of the
    /// native call site's `NativeCall` record: the producer solves the
    /// answer span at the site from the callee's fn type, and a tier that
    /// needs static answer kinds reads them off the entry. A CALLS site
    /// carrying no span keeps the plain `0xA.6` form, so a reader that
    /// cannot resolve a width refuses that site honestly instead of
    /// guessing. Tier 1 runs both forms identically: the span entry is
    /// caller-side metadata, and the callee's own return discipline is
    /// unchanged.
    CallsSpan { callee_slot: u8, span: ConstIdx },
    /// `0xA.2` — return `slots[src]`; the word overlays slot 0 of the
    /// caller's outgoing-argument area.
    Ret { src: u8 },
    /// `0xA.3` — return the `n` consecutive slots starting at `src`: the
    /// span is placed at overlay words `0..n` (the caller's
    /// outgoing-argument slots, which the callee's own slots already alias
    /// below its call word), then the frame returns exactly like RET with
    /// the span's head as the single-word result. The caller's
    /// outgoing-argument area must be at least `n` wide (the VM checks;
    /// the lowering sizes it). An extension: RET moves one word
    /// while values (payloaded unions, structs) span consecutive
    /// slots, and moves cannot carry a span across the popped frame
    /// boundary — the callee's words above the caller's frame are
    /// truncated at the pop.
    RetSpan { src: u8, n: u8 },
    /// `0xB.0` — function entry: declares `frame_slots` value slots, at most
    /// [`MAX_FRAME_SLOTS`] (encode and decode reject larger counts with a
    /// typed error); the VM cross-checks it against the function's
    /// [`crate::FrameLayout`] slot count. FUNCF belongs to this set because
    /// it is part of the tier-1 entry protocol every tier must recognize
    /// (tier 2 entry stubs keep the check); it is not a data op.
    Funcf { frame_slots: u16 },
    /// `0xB.1` — the `?` error leg's propagation mark: no operands, no
    /// slot effects, and the running frame's pc is the datum (the
    /// dispatcher reads it off the instruction itself). Under the VM's
    /// error-trace switch the arm writes the frame's position into the
    /// running fiber's private ring; with the switch off it falls
    /// through. The mark always lowers — the switch is VM state, never
    /// lowering state — and it is impure (it observes global trace
    /// state), so a reordering window may not move it. An extension,
    /// justified: the error return trace names each propagating frame by
    /// position alone, and no existing uop observes one.
    ErrMark,
    /// `0xC.0` — stop the VM and report `slots[slot]` as the run result.
    Halt { slot: u8 },
}

/// The statically-resolved instance reference one CALLG evidence word
/// carries: the builtin instance the call's receiver addresses.
/// Lowering mints an i64 pool constant from this enumeration; the
/// callee's one body dispatches on it (`len` answers per instance; the
/// container reads and counts record the instance and stay
/// element-agnostic). The scalar instances name the numeric receivers
/// (`cons`'s element, `max`'s operands). A runtime-resolved evidence
/// word (the future inline-cache shape keyed by the runtime tag) reuses
/// the same i64 word, so the vocabulary stays stable when the patching
/// arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i64)]
pub enum BuiltinInstance {
    /// The `string` instance: the receiver is a heap string reference.
    Str = 0,
    /// The `list` instance: the receiver is a list object reference,
    /// whatever the element type.
    List = 1,
    /// The `map` instance: the receiver is a map object reference,
    /// whatever the key and value types.
    Map = 2,
    /// The `int` instance: the receiver is an unboxed i64 word.
    Int = 3,
    /// The `float` instance: the receiver is an unboxed f64 word.
    Float = 4,
    /// The record instance: the receiver is a struct value's inline word
    /// span (the native channel's wider list element), recorded by the
    /// element-taking closes whose one bodies stay element-agnostic.
    Record = 5,
    /// The `bytes` instance: the receiver is a heap byte-string
    /// reference (the immutable byte sequence, `string`'s shape over
    /// bytes), whatever the collection seam answering it.
    Bytes = 6,
    /// The `arena` instance: the receiver is an arena object reference,
    /// whatever the element type — the free `len`'s instance over the
    /// read-side aliasing container.
    Arena = 7,
}

/// The biased u16 field for a jump from pc to `target`:
/// `field = (target - next_pc) + BIAS_J`. Errors when the displacement
/// exceeds the signed 16-bit window.
// the bias trick is a guarded bit-level reinterpretation: the range check
// above makes the narrowing exact
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
#[must_use = "the bias arithmetic is the contract; use or test the field"]
pub(crate) fn jump_field(target: u32, pc: u32) -> Result<u16, EncodeError> {
    let offset = i64::from(target) - (i64::from(pc) + 1);
    if !(-0x8000..=0x7fff).contains(&offset) {
        return Err(EncodeError::JumpOutOfRange { pc, target });
    }
    Ok((i64::from(BIAS_J) + offset) as u16)
}

/// The jump target of a biased field at pc:
/// `target = pc + 1 + (field ^ BIAS_J) as i16`. Errors when the biased
/// offset cannot be a valid pc (below zero or past u32 range; only
/// reachable for a corrupted stream, since encode validates).
// the bias trick is a bit-level reinterpretation by design: the XOR flips
// the top bit, and the i16 read is the signed offset
#[allow(clippy::cast_possible_wrap)]
#[must_use = "the bias arithmetic is the contract; use or test the target"]
pub fn jump_target(field: u16, pc: u32) -> Result<u32, DecodeError> {
    let target = i64::from(pc) + 1 + i64::from((field ^ BIAS_J) as i16);
    u32::try_from(target).map_err(|_| DecodeError::JumpOutOfRange { pc, field })
}
