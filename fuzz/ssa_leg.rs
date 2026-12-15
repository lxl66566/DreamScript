//! The shared leg for the typed-SSA fuzz target: arbitrary module bytes
//! through the dsmod reader, and every module it accepts through
//! [`ds_jit::lower`]. The property is the lowering's documented contract:
//!
//! - total: no byte string and no accepted module answers a panic;
//! - an accepted module's SSA re-reads consistently — every register it names resolves through
//!   [`SsaFunction::ty`] to the kind its operation reads or writes, every block's parameter list
//!   and every edge's argument vector is the frame's whole body environment in slot order, and
//!   every terminator target lands in the block table;
//! - lowering is a pure function: the same module lowers to the identical IR;
//! - every refusal is one of the typed [`LowerError`] classes, never a placeholder.
//!
//! Included by the cargo-fuzz target `fuzz_lower` and the nextest mirror in
//! `crates/ds-jit/tests/fuzz_lower.rs`.

use ds_abi::SlotType;
use ds_jit::{Block, Cvt, Ins, LowerError, LoweredModule, SsaFunction, Term, Vreg, lower::lower};
use ds_mod::Module;

/// What one input drove: modules the reader accepted and the verdict the
/// lowering answered. The mirror asserts that both verdicts occur, so a
/// sweep that refused every module cannot pass on the never-panic half
/// alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct Census {
    /// Modules the reader accepted.
    pub modules: u64,
    /// Accepted modules the lowering answered with an IR.
    pub lowered: u64,
    /// Accepted modules the lowering refused with a typed error.
    pub refused: u64,
}

/// What the lowering answered for one accepted module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The module lowered; its IR held the re-read property.
    Lowered,
    /// The module refused with a typed error.
    Refused,
}

/// The property over arbitrary module bytes: the reader either refuses the
/// bytes or hands a module to [`inspect`].
pub fn exercise(data: &[u8]) -> Census {
    let mut census = Census::default();
    if let Ok(module) = ds_mod::read(data) {
        record(&mut census, inspect(&module));
    }
    census
}

/// Counts one verdict into `census`.
pub fn record(census: &mut Census, verdict: Verdict) {
    census.modules += 1;
    match verdict {
        Verdict::Lowered => census.lowered += 1,
        Verdict::Refused => census.refused += 1,
    }
}

/// The property over one accepted module: the lowering answers an IR that
/// re-reads consistently and is the one the module lowers to again, or it
/// refuses with a typed error.
pub fn inspect(module: &Module) -> Verdict {
    match lower(module) {
        Ok(ir) => {
            check(&ir, module);
            let again = lower(module).unwrap_or_else(|error| {
                panic!("a module that lowered refused when lowered again: {error:?}")
            });
            assert_eq!(again, ir, "the same module must lower to the identical IR");
            Verdict::Lowered
        },
        Err(error) => {
            check_refusal(&error);
            Verdict::Refused
        },
    }
}

/// Re-reads the IR the way its consumers do: table lookups, slot-ordered
/// parameter and edge vectors, terminator targets.
fn check(ir: &LoweredModule, module: &Module) {
    assert_eq!(ir.name, module.name(), "the IR keeps the module's name");
    let records = module.functions();
    assert_eq!(
        ir.functions.len(),
        records.len(),
        "the IR holds one function per record"
    );
    for (record, func) in records
        .iter()
        .zip(&ir.functions)
        .filter_map(|(record, func)| func.as_ref().map(|func| (record, func)))
    {
        let layout = record.layout();
        assert_eq!(
            func.name,
            record.name(),
            "the functions stay in table order"
        );
        assert_eq!(
            func.slot_tys,
            layout.slots(),
            "the register kinds are the layout's slot kinds"
        );
        assert_eq!(func.params_len, layout.params_len());
        assert_eq!(func.body_len, layout.body_len());
        assert_eq!(
            func.pool.len(),
            record.constants().len(),
            "the IR's pool holds one entry per constant"
        );
        assert!(
            !func.blocks.is_empty(),
            "an accepted function holds at least its entry block"
        );
        for block in &func.blocks {
            check_block(func, block);
        }
    }
}

/// One block: the whole body environment as parameters, typed instructions,
/// one terminator whose targets exist.
fn check_block(func: &SsaFunction, block: &Block) {
    assert_eq!(
        block.params.len(),
        func.body_len,
        "a block's parameters are the whole body environment"
    );
    for (slot, &param) in block.params.iter().enumerate() {
        expect_ty(func, param, func.slot_tys[slot]);
    }
    for inst in &block.insts {
        check_inst(func, inst);
    }
    check_term(func, &block.term);
}

/// A named register's kind, asserting the register table has it.
fn ty_of(func: &SsaFunction, v: Vreg) -> SlotType {
    assert!(
        v.index() < func.vregs.len(),
        "register {v:?} is missing from the table"
    );
    func.ty(v)
}

/// A register the lowering defines with exactly this kind.
#[track_caller]
fn expect_ty(func: &SsaFunction, v: Vreg, want: SlotType) {
    let found = ty_of(func, v);
    assert_eq!(found, want, "a definition's register kind is the op's");
}

/// A register read at this kind: the op's own kind, or the `Raw` staging
/// word whose kind tier 1 checks at run time.
#[track_caller]
fn expect_read_ty(func: &SsaFunction, v: Vreg, want: SlotType) {
    let found = ty_of(func, v);
    assert!(
        found == want || found == SlotType::Raw,
        "a read demands {want:?} and admits Raw, found {found:?}"
    );
}

/// One edge's argument vector: one register per body slot, in slot order,
/// each carrying that slot's kind (or `Raw`).
#[track_caller]
fn check_args(func: &SsaFunction, args: &[Vreg]) {
    assert_eq!(
        args.len(),
        func.body_len,
        "an edge transfers the whole body environment"
    );
    for (slot, &arg) in args.iter().enumerate() {
        expect_read_ty(func, arg, func.slot_tys[slot]);
    }
}

/// One terminator: a target in the block table, and its edge arguments
/// slot-ordered.
fn check_term(func: &SsaFunction, term: &Term) {
    let blocks = u32::try_from(func.blocks.len()).expect("the block table fits u32");
    match term {
        Term::Jmp { target, args, .. } => {
            assert!(target.0 < blocks, "a jump target is a block of the table");
            check_args(func, args);
        },
        Term::Jmpif {
            cond,
            target,
            targs,
            otherwise,
            oargs,
            ..
        } => {
            assert!(target.0 < blocks, "a branch target is a block of the table");
            assert!(
                otherwise.0 < blocks,
                "a branch's other arm is a block of the table"
            );
            expect_read_ty(func, *cond, SlotType::Bool);
            check_args(func, targs);
            check_args(func, oargs);
        },
        Term::Ret { word } | Term::Halt { word } => {
            ty_of(func, *word);
        },
        Term::RetSpan { words } => {
            for &word in words {
                ty_of(func, word);
            }
        },
    }
}

/// One instruction's register kinds: results are the op's, reads demand the
/// op's operand kind.
fn check_inst(func: &SsaFunction, inst: &Ins) {
    match inst {
        Ins::LoadI64 { dst, .. } | Ins::ArenaMark { dst, .. } => {
            expect_ty(func, *dst, SlotType::I64);
        },
        Ins::LoadF64 { dst, .. } => expect_ty(func, *dst, SlotType::F64),
        Ins::LoadBool { dst, .. } => expect_ty(func, *dst, SlotType::Bool),
        Ins::LoadStr { dst, .. } => expect_ty(func, *dst, SlotType::Ref),
        Ins::LoadFunc { dst, .. } => expect_ty(func, *dst, SlotType::Fn),
        Ins::Binary {
            dst, op, lhs, rhs, ..
        } => {
            expect_ty(func, *dst, op.result_ty());
            expect_read_ty(func, *lhs, op.operand_ty());
            expect_read_ty(func, *rhs, op.operand_ty());
        },
        Ins::Cvt { dst, op, src, .. } => {
            let (dst_ty, src_ty) = match op {
                Cvt::I2F => (SlotType::F64, SlotType::I64),
                Cvt::F2I => (SlotType::I64, SlotType::F64),
            };
            expect_ty(func, *dst, dst_ty);
            expect_read_ty(func, *src, src_ty);
        },
        Ins::TagTest { dst, src, .. } | Ins::TagTestNot { dst, src, .. } => {
            expect_ty(func, *dst, SlotType::Bool);
            expect_read_ty(func, *src, SlotType::Tag);
        },
        Ins::TagNew { dst, .. } => expect_ty(func, *dst, SlotType::Tag),
        Ins::Call { dst, args, .. } => {
            ty_of(func, *dst);
            for &arg in args {
                ty_of(func, arg);
            }
        },
        Ins::CallSpan { dsts, args, .. } => {
            for &dst in dsts {
                ty_of(func, dst);
            }
            for &arg in args {
                ty_of(func, arg);
            }
        },
        Ins::CallGeneric {
            dsts,
            args,
            evidence,
            ..
        } => {
            for &dst in dsts {
                ty_of(func, dst);
            }
            for &arg in args.iter().chain(evidence) {
                ty_of(func, arg);
            }
        },
        Ins::Calls {
            callee, args, dsts, ..
        } => {
            ty_of(func, *callee);
            for &dst in dsts {
                ty_of(func, dst);
            }
            for &arg in args {
                ty_of(func, arg);
            }
        },
        Ins::LoadZero { dst } => {
            let kind = ty_of(func, *dst);
            assert!(
                matches!(
                    kind,
                    SlotType::I32
                        | SlotType::I64
                        | SlotType::F64
                        | SlotType::Bool
                        | SlotType::Tag
                        | SlotType::Raw
                ),
                "a frame-entry zero word is defined for a zeroable kind, found {kind:?}"
            );
        },
        Ins::ArenaRestore { src, .. } => expect_read_ty(func, *src, SlotType::I64),
        Ins::ArenaConcat { dst, lhs, rhs, .. } => {
            expect_ty(func, *dst, SlotType::Ref);
            expect_read_ty(func, *lhs, SlotType::Ref);
            expect_read_ty(func, *rhs, SlotType::Ref);
        },
        Ins::ClosureNew {
            dst,
            func: header,
            caps,
            ..
        } => {
            expect_ty(func, *dst, SlotType::Ref);
            expect_read_ty(func, *header, SlotType::Fn);
            for &cap in caps {
                ty_of(func, cap);
            }
        },
        Ins::Rc { .. } | Ins::ErrMark => {},
    }
}

/// The refusal classes, pinned exhaustively: a new [`LowerError`] variant
/// fails this match's compilation until its side of the property is stated,
/// and each class's carried facts are asserted to be the shape the variant
/// names.
fn check_refusal(error: &LowerError) {
    match error {
        LowerError::SlotTypeMismatch {
            expected, found, ..
        } => {
            assert_ne!(expected, found, "a mismatch names two kinds");
        },
        LowerError::PoolKindMismatch {
            expected, found, ..
        } => {
            assert_ne!(expected, found, "a mismatch names two kinds");
        },
        LowerError::AnswerShapeConflict { first, second, .. } => {
            assert_ne!(first, second, "a conflict names two widths");
        },
        LowerError::FuncfSlotMismatch {
            declared,
            frame_slots,
        } => {
            assert_ne!(
                usize::from(*frame_slots),
                *declared,
                "a mismatch names two slot counts"
            );
        },
        LowerError::ArityMismatch {
            expected, given, ..
        } => {
            assert_ne!(
                *expected,
                usize::from(*given),
                "a mismatch names two counts"
            );
        },
        LowerError::EvidenceUnderflow {
            nargs, params_len, ..
        } => {
            assert!(
                usize::from(*nargs) > *params_len,
                "the staged evidence must outrun the parameter list"
            );
        },
        LowerError::PoolRebaseOverflow { kidx, base, .. } => {
            assert!(
                usize::from(*kidx) + *base > u16::MAX as usize,
                "a rebase overflow names an operand the u16 space carries"
            );
        },
        LowerError::Decode { .. }
        | LowerError::MissingFuncf
        | LowerError::FuncfNotAtEntry { .. }
        | LowerError::PoolIndexOutOfRange { .. }
        | LowerError::CalleeIndexOutOfRange { .. }
        | LowerError::PoolCalleeUnsupported { .. }
        | LowerError::ConstantNotConst { .. }
        | LowerError::CallableWordUnsupported { .. }
        | LowerError::UnknownBuiltinRow { .. }
        | LowerError::UnknownPlatformRow { .. }
        | LowerError::IndeterminateAnswerWidth { .. }
        | LowerError::Unsupported { .. }
        | LowerError::UndefSlotRead { .. }
        | LowerError::StagingOverflow { .. }
        | LowerError::UnreachableBlock { .. }
        | LowerError::MissingTerminator { .. }
        | LowerError::FallthroughEscapes { .. }
        | LowerError::NoAnswerPath { .. }
        // the callee cascade's face: the pc names the call site, the
        // index names the callee whose own record refused
        | LowerError::CalleeUnlowered { .. } => {},
    }
}
