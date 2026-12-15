//! The differential harness: one fixture body runs on tier 1 (the real
//! dispatch loop over `ds-vm`) and on the lowered SSA (the test-only
//! interpreter over `ds-jit`), and the answers must agree — values, spans,
//! tags, and which runs trap. The fixtures are hand-written bodies speaking
//! the exact tier-1 body vocabulary the entry slice lowers, each pc
//! annotated: pool constants, typed arithmetic, locals and branches,
//! loops with carried slots, plain and tail calls, CALLG with evidence
//! words (a user generic body's trailing evidence parameters, and the
//! checked container rows), callable-value calls (a fn value minted from a plain module fn, called
//! through it), the error-face mark and rethrow, tag construction and tests, a span-returning
//! constructor, list and map basics over the real builtin natives, and
//! placed RC words. Reference words never cross the comparison: the
//! fixtures answer scalars and tags only, their heap objects observed
//! through the modeled natives.

mod interp;

use ds_abi::{
    CodePc, ConstIdx, FrameLayout, Inst, SlotType,
    uop::{RcOp, Uop},
};
use ds_jit::lower::lower;
use ds_mod::{Constant, FuncRefKey, Hash128, Module, TargetClass};
use ds_vm::{
    Const, ConstFuncRef, FiberId, FrameAnswer, FramePc, FunctionDef, JoinOutcome, ModuleRegistry,
    ModuleVersion, Platform, RefId, Trap, Value, Vm,
};
use interp::{Answer, Machine, Value as Word};

const MODULE: &str = "jitdiff";
const TRAPS: &str = "jitdiff_traps";

/// The instance words the generic rows' evidence slots carry.
const LIST_INSTANCE: i64 = ds_abi::BuiltinInstance::List as i64;
const MAP_INSTANCE: i64 = ds_abi::BuiltinInstance::Map as i64;
const INT_INSTANCE: i64 = ds_abi::BuiltinInstance::Int as i64;
const FLOAT_INSTANCE: i64 = ds_abi::BuiltinInstance::Float as i64;

/// The ok/none discriminants the checked reads answer.
const IO_OK: u8 = ds_abi::native::PLATFORM_IO_OK;

/// The builtin rows the fixtures address.
mod rows {
    pub const LIST_NEW: u32 = ds_abi::native::BUILTIN_LIST_NEW;
    pub const LIST_GET: u32 = ds_abi::native::BUILTIN_LIST_GET;
    pub const LIST_PUSH: u32 = ds_abi::native::BUILTIN_LIST_PUSH;
    pub const LIST_PUSH_UNIQUE: u32 = ds_abi::native::BUILTIN_LIST_PUSH_UNIQUE;
    pub const MAP_NEW: u32 = ds_abi::native::BUILTIN_MAP_NEW;
    pub const MAP_GET: u32 = ds_abi::native::BUILTIN_MAP_GET;
    pub const MAP_SET: u32 = ds_abi::native::BUILTIN_MAP_SET;
    pub const MAP_LEN: u32 = ds_abi::native::BUILTIN_MAP_LEN;
    pub const MAP_CONTAINS: u32 = ds_abi::native::BUILTIN_MAP_CONTAINS;
    /// `coll_len`, the one body per instance the evidence word selects.
    pub const COLL_LEN: u32 = ds_abi::native::BUILTIN_LEN;
    /// The checked reads: the answer-span rows.
    pub const LIST_FIRST: u32 = ds_abi::native::BUILTIN_FIRST;
    /// The numeric magnitude row: the one body per int/float instance.
    pub const NUM_ABS: u32 = ds_abi::native::BUILTIN_ABS;
    /// The generic re-entry legs' rows: the producers, the map face, and
    /// the callable combinator that stays the interpreter's.
    pub const MAP_KEYS: u32 = ds_abi::native::BUILTIN_MAP_KEYS;
    /// The ord pair: the first callable rows, the hosted-drive face.
    pub const MAX_ROW: u32 = ds_abi::native::BUILTIN_MAX;
    pub const MIN_ROW: u32 = ds_abi::native::BUILTIN_MIN;
    /// The combinators and the sorts: the callable rows' pages.
    pub const FILTER_ROW: u32 = ds_abi::native::BUILTIN_FILTER;
    /// The interior fold: the staged init span rides between the list and
    /// the callable, the solved fold kinds the site's record carries.
    pub const REDUCE_ROW: u32 = ds_abi::native::BUILTIN_REDUCE;
    /// The fork-join pair's map row: its site stays the interpreter's.
    pub const PAR_MAP_ROW: u32 = ds_abi::native::BUILTIN_PAR_MAP;
    pub const COUNT_ROW: u32 = ds_abi::native::BUILTIN_LIST_COUNT;
    pub const MAP_COUNT_ROW: u32 = ds_abi::native::BUILTIN_MAP_COUNT;
    pub const PARTITION_ROW: u32 = ds_abi::native::BUILTIN_PARTITION;
    pub const SORT_ROW: u32 = ds_abi::native::BUILTIN_SORT;
    pub const LIST_TAIL: u32 = ds_abi::native::BUILTIN_TAIL;
    pub const LIST_CONS: u32 = ds_abi::native::BUILTIN_CONS;
    pub const LIST_COLLECT: u32 = ds_abi::native::BUILTIN_COLLECT;
    pub const LIST_MAP: u32 = ds_abi::native::BUILTIN_MAP;
    /// The page-covered rows the call-out legs drive.
    pub const SQRT: u32 = ds_abi::native::BUILTIN_SQRT;
    /// The str rows and the map make/set pair: the strings and maps
    /// kernels' named faces, the window rows beside the register rows.
    pub const SUBSTRING: u32 = ds_abi::native::BUILTIN_SUBSTRING;
    pub const PARSE_INT: u32 = ds_abi::native::BUILTIN_PARSE_INT;
    pub const SPLIT_ROW: u32 = ds_abi::native::BUILTIN_SPLIT;
    pub const CHAR_AT: u32 = ds_abi::native::BUILTIN_CHAR_AT;
    pub const INDEX_OF: u32 = ds_abi::native::BUILTIN_INDEX_OF;
    pub const REPLACE: u32 = ds_abi::native::BUILTIN_REPLACE;
    pub const MAP_NEW_ROW: u32 = ds_abi::native::BUILTIN_MAP_NEW;
    pub const MAP_SET_ROW: u32 = ds_abi::native::BUILTIN_MAP_SET;
    pub const TO_FLOAT: u32 = ds_abi::native::BUILTIN_TO_FLOAT;
    pub const STR_BYTE_LEN: u32 = ds_abi::native::BUILTIN_STR_BYTE_LEN;
    pub const STR_CONCAT: u32 = ds_abi::native::BUILTIN_CONCAT;
    /// The scalar show rows: every interpolation hole's conversion.
    pub const STR_INT: u32 = ds_abi::native::BUILTIN_STR_INT;
    pub const LIST_EQ: u32 = ds_abi::native::BUILTIN_LIST_EQ;
    pub const BOX_READ: u32 = ds_abi::native::BUILTIN_BOX_READ;
    /// The world-op slice's native rows: the compare and hash families,
    /// the trim/case pair, the width bridges and checked constructions,
    /// the bytes family, the utf8 bridges, and the bare trap row.
    pub const TO_LOWER: u32 = ds_abi::native::BUILTIN_TO_LOWER;
    pub const TRIM: u32 = ds_abi::native::BUILTIN_TRIM;
    pub const TOTAL_COMPARE: u32 = ds_abi::native::BUILTIN_TOTAL_COMPARE;
    pub const STR_COMPARE: u32 = ds_abi::native::BUILTIN_STR_COMPARE;
    pub const CHAR_COMPARE: u32 = ds_abi::native::BUILTIN_CHAR_COMPARE;
    pub const BYTE_COMPARE: u32 = ds_abi::native::BUILTIN_BYTE_COMPARE;
    pub const STR_HASH: u32 = ds_abi::native::BUILTIN_STR_HASH;
    pub const FLOAT_HASH: u32 = ds_abi::native::BUILTIN_FLOAT_HASH;
    pub const CHAR_HASH: u32 = ds_abi::native::BUILTIN_CHAR_HASH;
    pub const CHAR_OF: u32 = ds_abi::native::BUILTIN_CHAR_OF;
    pub const CODE_OF: u32 = ds_abi::native::BUILTIN_CODE_OF;
    pub const BYTE_OF: u32 = ds_abi::native::BUILTIN_BYTE_OF;
    pub const INT_OF_BYTE: u32 = ds_abi::native::BUILTIN_INT_OF_BYTE;
    pub const U32_OF: u32 = ds_abi::native::BUILTIN_U32_OF;
    pub const INT_OF_U32: u32 = ds_abi::native::BUILTIN_INT_OF_U32;
    pub const BYTES_OF: u32 = ds_abi::native::BUILTIN_BYTES_OF;
    pub const BYTE_LIST: u32 = ds_abi::native::BUILTIN_BYTE_LIST;
    pub const BYTE_AT: u32 = ds_abi::native::BUILTIN_BYTE_AT;
    pub const BYTES_COMPARE: u32 = ds_abi::native::BUILTIN_BYTES_COMPARE;
    pub const BYTES_HASH: u32 = ds_abi::native::BUILTIN_BYTES_HASH;
    pub const BYTES_CONCAT: u32 = ds_abi::native::BUILTIN_BYTES_CONCAT;
    pub const BYTES_INDEX_OF: u32 = ds_abi::native::BUILTIN_BYTES_INDEX_OF;
    pub const BYTES_JOIN: u32 = ds_abi::native::BUILTIN_BYTES_JOIN;
    pub const UTF8_ENCODE: u32 = ds_abi::native::BUILTIN_UTF8_ENCODE;
    pub const UTF8_DECODE: u32 = ds_abi::native::BUILTIN_UTF8_DECODE;
    pub const TRAP: u32 = ds_abi::native::BUILTIN_TRAP;
}

/// One pool entry in the fixture DSL, materialized per tier.
#[derive(Clone, Copy)]
enum Pool {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(&'static str),
    /// The fixture module's own function (the same-module callee).
    Callee(&'static str),
    /// A builtin row's table index.
    Builtin(u32),
    /// A platform world-op's table index (the std surface).
    Platform(u32),
    /// A builtin row beside the solved answer span its call site sizes:
    /// the `NativeCall` pool entry the tag-less and borrowed widths read
    /// (`Pool::Builtin` floors those to the row shape's own answer).
    NativeCallBuiltin(u32, &'static [SlotType]),
    /// A callable-call site's own fact: the staged argument count and
    /// the answer span the site's callee's fn type solves — the
    /// `CallsSpan` pool entry the producer emits beside every spanned
    /// CALLS.
    CallsSpan {
        nargs: u8,
        answer: &'static [SlotType],
    },
}

struct FnFix {
    name: &'static str,
    slots: Vec<SlotType>,
    params: usize,
    args: usize,
    pool: Vec<Pool>,
    body: Vec<Inst>,
}

/// Builds a fixture whose body is pure uops.
fn fix(
    name: &'static str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    pool: Vec<Pool>,
    body: Vec<Uop>,
) -> FnFix {
    FnFix {
        name,
        slots: slots.to_vec(),
        params,
        args,
        pool,
        body: body.into_iter().map(Inst::from).collect(),
    }
}

/// Builds a fixture whose body mixes uops with placed RC words.
fn fix_insts(
    name: &'static str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    pool: Vec<Pool>,
    body: Vec<Inst>,
) -> FnFix {
    FnFix {
        name,
        slots: slots.to_vec(),
        params,
        args,
        pool,
        body,
    }
}

fn func_index(defs: &[FnFix], name: &str) -> u32 {
    u32::try_from(
        defs.iter()
            .position(|d| d.name == name)
            .unwrap_or_else(|| panic!("fixture callee {name} is in the module")),
    )
    .expect("function table fits u32")
}

fn tier1_pool(defs: &[FnFix], pool: &[Pool]) -> Vec<Const> {
    pool.iter()
        .map(|entry| match entry {
            Pool::Int(v) => Const::I64(*v),
            Pool::Float(v) => Const::F64(*v),
            Pool::Bool(v) => Const::Bool(*v),
            Pool::Str(s) => Const::Str((*s).to_owned()),
            Pool::Callee(name) => Const::FuncRef(ConstFuncRef::Named {
                module: MODULE.to_owned(),
                func: func_index(defs, name),
            }),
            Pool::Builtin(index) | Pool::NativeCallBuiltin(index, _) => {
                Const::FuncRef(ConstFuncRef::Named {
                    module: "builtin".to_owned(),
                    func: *index,
                })
            },
            Pool::CallsSpan { nargs, answer } => Const::CallsSpan {
                nargs: *nargs,
                answer: answer.to_vec(),
            },
            Pool::Platform(index) => Const::FuncRef(ConstFuncRef::Named {
                module: "std".to_owned(),
                func: *index,
            }),
        })
        .collect()
}

fn mod_pool(defs: &[FnFix], pool: &[Pool]) -> Vec<Constant> {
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
            Pool::NativeCallBuiltin(index, answer) => Constant::NativeCall {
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

/// The normalized answer word both tiers compare on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NWord {
    I(i64),
    F(u64),
    B(bool),
    T(u8),
}

fn of_vm(v: &Value) -> NWord {
    match *v {
        Value::I64(x) => NWord::I(x),
        Value::F64(x) => NWord::F(x.to_bits()),
        Value::Bool(b) => NWord::B(b),
        Value::Tag(t) => NWord::T(t),
        Value::Ref(_) | Value::Fn(_) | Value::Arena { .. } => {
            panic!("fixture answers stay comparable: got {v:?}")
        },
    }
}

fn of_word(v: &Word) -> NWord {
    match *v {
        Word::I64(x) => NWord::I(x),
        Word::F64(x) => NWord::F(x.to_bits()),
        Word::Bool(b) => NWord::B(b),
        Word::Tag(t) => NWord::T(t),
        Word::Ref(_) | Word::Fn(_) | Word::Arena { .. } => {
            panic!("fixture answers stay comparable: got {v:?}")
        },
    }
}

fn vm_words(answer: &FrameAnswer) -> Vec<NWord> {
    match answer {
        FrameAnswer::Words { head, n } => head[..*n].iter().map(of_vm).collect(),
        FrameAnswer::Wide(words) => words.iter().map(of_vm).collect(),
    }
}

fn ssa_words(answer: &Answer) -> Vec<NWord> {
    match answer {
        Answer::One(v) => vec![of_word(v)],
        Answer::Span(words) => words.iter().map(of_word).collect(),
    }
}

/// Runs one fixture entry on both tiers and asserts the answers agree,
/// then checks the golden expectation when one is given. `both_trap` says
/// the fixture's own semantics end in a trap on both tiers.
fn assert_same(
    module: &str,
    defs: &[FnFix],
    entry: &str,
    args: &[Value],
    expected: Option<&[NWord]>,
    both_trap: bool,
) {
    // tier 1: the real dispatch loop
    let version = ModuleVersion::new(
        module,
        defs.iter()
            .map(|f| FunctionDef {
                name: f.name.to_owned(),
                layout: FrameLayout::new(f.slots.clone(), f.params, f.args)
                    .expect("fixture layout"),
                pool: tier1_pool(defs, &f.pool),
                code: ds_vm::assemble(&f.body).expect("fixture body encodes"),
            })
            .collect(),
    )
    .expect("fixture module builds");
    let mut reg = ModuleRegistry::new();
    reg.install(version);
    let mut vm = Vm::new(reg);
    let tier1 = vm.run(module, entry, args);

    // the SSA side: the same bodies through the dsmod record, lowered
    let mut record_module = Module::new(module, TargetClass::Bytecode, Hash128::ZERO);
    for f in defs {
        let record = ds_mod::Function::new(
            f.name,
            FrameLayout::new(f.slots.clone(), f.params, f.args).expect("fixture layout"),
            mod_pool(defs, &f.pool),
            f.body.iter().copied(),
        )
        .expect("fixture record builds");
        record_module = record_module.with_function(record);
    }
    let lowered = lower(&record_module).expect("fixture lowers");
    let entry_idx = lowered
        .index_of(entry)
        .unwrap_or_else(|| panic!("fixture entry {entry} is in the module"));
    let interp_args: Vec<Word> = args
        .iter()
        .map(|v| match *v {
            Value::I64(x) => Word::I64(x),
            Value::F64(x) => Word::F64(x),
            Value::Bool(b) => Word::Bool(b),
            Value::Tag(t) => Word::Tag(t),
            Value::Ref(_) | Value::Fn(_) | Value::Arena { .. } => {
                panic!("entry args stay comparable")
            },
        })
        .collect();
    let ssa = Machine::new().run(&lowered, entry_idx, &interp_args);

    match (tier1, ssa) {
        (Ok(a), Ok(b)) => {
            let wa = vm_words(&a);
            let wb = ssa_words(&b);
            assert_eq!(wa, wb, "{module}.{entry}: the tiers disagree on the answer");
            if let Some(expected) = expected {
                assert_eq!(
                    wa,
                    expected.to_vec(),
                    "{module}.{entry}: the golden drifted"
                );
            }
        },
        (Err(_), Err(_)) => {
            assert!(
                both_trap,
                "{module}.{entry}: both tiers trapped but the fixture did not say so"
            );
        },
        (Ok(_), Err(e)) => panic!("{module}.{entry}: the SSA trapped where tier 1 answered: {e:?}"),
        (Err(t), Ok(_)) => panic!("{module}.{entry}: tier 1 trapped where the SSA answered: {t:?}"),
    }
}

// ---- small body spellings the fixtures reuse ----

/// `slots[dst] = slots[src]`
fn mov(dst: u8, src: u8) -> Uop {
    Uop::Mov { dst, src }
}

/// `slots[dst] =` pool i64 `k`
fn kimm(dst: u8, k: u16) -> Uop {
    Uop::Kimm {
        dst,
        kidx: ConstIdx(k),
    }
}

fn kconst(dst: u8, k: u16) -> Uop {
    Uop::Kconst {
        dst,
        kidx: ConstIdx(k),
    }
}

fn ret(src: u8) -> Uop {
    Uop::Ret { src }
}

// ---- the fixtures ----

#[test]
fn int_arithmetic_agrees() {
    // slots: a b | add sub mul div mod shl shr and xor | ov  (12, args 1)
    let defs = vec![fix("mix", &[SlotType::I64; 12], 2, 1, vec![], vec![
        Uop::Funcf { frame_slots: 12 }, // 0
        Uop::AddI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        }, // 1
        Uop::SubI64 {
            dst: 3,
            lhs: 0,
            rhs: 1,
        }, // 2
        Uop::MulI64 {
            dst: 4,
            lhs: 2,
            rhs: 3,
        }, // 3
        Uop::DivI64 {
            dst: 5,
            lhs: 2,
            rhs: 1,
        }, // 4
        Uop::ModI64 {
            dst: 6,
            lhs: 2,
            rhs: 1,
        }, // 5
        Uop::ShlI64 {
            dst: 7,
            lhs: 2,
            rhs: 1,
        }, // 6
        Uop::ShrI64 {
            dst: 8,
            lhs: 2,
            rhs: 1,
        }, // 7
        Uop::BitAndI64 {
            dst: 9,
            lhs: 7,
            rhs: 8,
        }, // 8
        Uop::BitXorI64 {
            dst: 10,
            lhs: 9,
            rhs: 4,
        }, // 9
        Uop::BitOrI64 {
            dst: 10,
            lhs: 10,
            rhs: 6,
        }, // 10
        Uop::WrapAddI64 {
            dst: 10,
            lhs: 10,
            rhs: 5,
        }, // 11
        mov(11, 10),                    // 12
        ret(11),                        // 13
    ])];
    // b = 3 keeps the divisions and the shift window honest; -9 and 0
    // cover the signed shift and the zero-dividend edges
    for (a, b) in [(21i64, 3i64), (-9, 2), (0, 7), (63, 6)] {
        assert_same(
            MODULE,
            &defs,
            "mix",
            &[Value::I64(a), Value::I64(b)],
            None,
            false,
        );
    }
}

#[test]
fn int_comparisons_and_bool_folds_agree() {
    // slots: x y | lt gt le ge | t | ov  (8, args 0)
    let defs = vec![fix(
        "icmps",
        &[
            SlotType::I64,
            SlotType::I64,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
        ],
        0,
        0,
        vec![Pool::Int(1), Pool::Int(2)],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            kimm(0, 0),                    // 1: x = 1
            kimm(1, 1),                    // 2: y = 2
            Uop::LtI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: T
            Uop::GtI64 {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 4: F
            Uop::LeI64 {
                dst: 4,
                lhs: 0,
                rhs: 1,
            }, // 5: T
            Uop::GeI64 {
                dst: 5,
                lhs: 0,
                rhs: 1,
            }, // 6: F
            Uop::EqBool {
                dst: 2,
                lhs: 2,
                rhs: 4,
            }, // 7: T
            Uop::NeqBool {
                dst: 3,
                lhs: 3,
                rhs: 5,
            }, // 8: F
            Uop::EqBool {
                dst: 2,
                lhs: 2,
                rhs: 3,
            }, // 9: F
            Uop::NeqBool {
                dst: 7,
                lhs: 2,
                rhs: 2,
            }, // 10: F
            ret(7),                        // 11
        ],
    )];
    assert_same(MODULE, &defs, "icmps", &[], Some(&[NWord::B(false)]), false);
}

#[test]
fn wrap_arithmetic_agrees() {
    // slots: max one two four w  (5, args 0)
    let defs = vec![fix(
        "wraps",
        &[SlotType::I64; 5],
        0,
        0,
        vec![
            Pool::Int(i64::MAX),
            Pool::Int(1),
            Pool::Int(2),
            Pool::Int(4),
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            kimm(0, 0),                    // 1: MAX
            kimm(1, 1),                    // 2: 1
            kimm(2, 2),                    // 3: 2
            kimm(3, 3),                    // 4: 4
            Uop::WrapAddI64 {
                dst: 4,
                lhs: 0,
                rhs: 1,
            }, // 5: MIN
            Uop::WrapMulI64 {
                dst: 0,
                lhs: 4,
                rhs: 2,
            }, // 6: 0
            Uop::WrapSubI64 {
                dst: 4,
                lhs: 0,
                rhs: 3,
            }, // 7: -4
            ret(4),                        // 8
        ],
    )];
    assert_same(MODULE, &defs, "wraps", &[], Some(&[NWord::I(-4)]), false);
}

#[test]
fn float_arithmetic_conversions_agree() {
    // slots: a b | quo round | cmp | int | ov  (7, args 1)
    let defs = vec![fix(
        "fmix",
        &[
            SlotType::F64,
            SlotType::F64,
            SlotType::F64,
            SlotType::F64,
            SlotType::Bool,
            SlotType::I64,
            SlotType::I64,
        ],
        2,
        1,
        vec![Pool::Int(100), Pool::Int(200)],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::AddF64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1: 4.75
            Uop::DivF64 {
                dst: 2,
                lhs: 2,
                rhs: 2,
            }, // 2: 1.0
            Uop::CvtF2I { dst: 5, src: 2 }, // 3: 1
            Uop::CvtI2F { dst: 3, src: 5 }, // 4: 1.0
            Uop::EqF64 {
                dst: 4,
                lhs: 3,
                rhs: 2,
            }, // 5: T (bit-structural)
            Uop::JmpifNot { cond: 4, target: 9 }, // 6
            kimm(6, 0),                    // 7
            ret(6),                        // 8 -> 100
            kimm(6, 1),                    // 9
            ret(6),                        // 10 -> 200
        ],
    )];
    assert_same(
        MODULE,
        &defs,
        "fmix",
        &[Value::F64(3.5), Value::F64(1.25)],
        Some(&[NWord::I(100)]),
        false,
    );
}

#[test]
fn float_bit_equality_and_nan_order_agree() {
    // slots: f0 f1 f2 | eqf neqf ltf lef gtf | x y  (10, args 0)
    let defs = vec![fix(
        "feq",
        &[
            SlotType::F64,
            SlotType::F64,
            SlotType::F64,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
        ],
        0,
        0,
        vec![Pool::Float(0.0), Pool::Float(-0.0), Pool::Float(f64::NAN)],
        vec![
            Uop::Funcf { frame_slots: 10 }, // 0
            kconst(0, 0),                   // 1: 0.0
            kconst(1, 1),                   // 2: -0.0
            kconst(2, 2),                   // 3: NaN
            Uop::EqF64 {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 4: F (the bits differ)
            Uop::NeqF64 {
                dst: 4,
                lhs: 0,
                rhs: 1,
            }, // 5: T
            Uop::LtF64 {
                dst: 5,
                lhs: 2,
                rhs: 0,
            }, // 6: F
            Uop::LeF64 {
                dst: 6,
                lhs: 0,
                rhs: 2,
            }, // 7: F
            Uop::GtF64 {
                dst: 7,
                lhs: 2,
                rhs: 0,
            }, // 8: F
            Uop::NeqBool {
                dst: 8,
                lhs: 3,
                rhs: 4,
            }, // 9: T
            Uop::EqBool {
                dst: 9,
                lhs: 5,
                rhs: 6,
            }, // 10: T
            Uop::EqBool {
                dst: 8,
                lhs: 8,
                rhs: 9,
            }, // 11: T
            Uop::EqBool {
                dst: 9,
                lhs: 7,
                rhs: 5,
            }, // 12: T
            Uop::EqBool {
                dst: 8,
                lhs: 8,
                rhs: 9,
            }, // 13: T
            ret(8),                         // 14
        ],
    )];
    assert_same(MODULE, &defs, "feq", &[], Some(&[NWord::B(true)]), false);
}

#[test]
fn trapping_edges_trap_on_both_tiers() {
    let defs = vec![
        fix(
            "add_ov",
            &[SlotType::I64; 3],
            0,
            0,
            vec![Pool::Int(i64::MAX), Pool::Int(1)],
            vec![
                Uop::Funcf { frame_slots: 3 },
                kimm(0, 0),
                kimm(1, 1),
                Uop::AddI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                ret(2),
            ],
        ),
        fix(
            "div_zero",
            &[SlotType::I64; 3],
            0,
            0,
            vec![Pool::Int(5), Pool::Int(0)],
            vec![
                Uop::Funcf { frame_slots: 3 },
                kimm(0, 0),
                kimm(1, 1),
                Uop::DivI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                ret(2),
            ],
        ),
        fix(
            "min_div",
            &[SlotType::I64; 3],
            0,
            0,
            vec![Pool::Int(i64::MIN), Pool::Int(-1)],
            vec![
                Uop::Funcf { frame_slots: 3 },
                kimm(0, 0),
                kimm(1, 1),
                Uop::DivI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                ret(2),
            ],
        ),
        fix(
            "shl_big",
            &[SlotType::I64; 3],
            0,
            0,
            vec![Pool::Int(1), Pool::Int(64)],
            vec![
                Uop::Funcf { frame_slots: 3 },
                kimm(0, 0),
                kimm(1, 1),
                Uop::ShlI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                ret(2),
            ],
        ),
        fix(
            "shl_neg",
            &[SlotType::I64; 3],
            0,
            0,
            vec![Pool::Int(1), Pool::Int(-3)],
            vec![
                Uop::Funcf { frame_slots: 3 },
                kimm(0, 0),
                kimm(1, 1),
                Uop::ShlI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                ret(2),
            ],
        ),
        fix(
            "cvt_huge",
            &[SlotType::F64, SlotType::I64],
            0,
            0,
            vec![Pool::Float(2.0e30)],
            vec![
                Uop::Funcf { frame_slots: 2 },
                kconst(0, 0),
                Uop::CvtF2I { dst: 1, src: 0 },
                ret(1),
            ],
        ),
    ];
    for (entry, both) in [
        ("add_ov", true),
        ("div_zero", true),
        ("min_div", true),
        ("shl_big", true),
        ("shl_neg", true),
        ("cvt_huge", true),
    ] {
        assert_same(TRAPS, &defs, entry, &[], None, both);
    }
}

#[test]
fn branch_join_agrees() {
    // slots: a bound one t r ov  (6, args 1); the join block's parameter
    // carries `r` across both arms
    let defs = vec![fix(
        "pick",
        &[
            SlotType::I64,
            SlotType::I64,
            SlotType::I64,
            SlotType::Bool,
            SlotType::I64,
            SlotType::I64,
        ],
        1,
        1,
        vec![Pool::Int(10), Pool::Int(100), Pool::Int(1)],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(1, 0),                    // 1: bound = 10
            kimm(2, 2),                    // 2: one = 1
            Uop::GtI64 {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 3: a > 10
            Uop::JmpifNot { cond: 3, target: 8 }, // 4: small arm at 8
            kimm(4, 1),                    // 5: big: r = 100
            Uop::AddI64 {
                dst: 4,
                lhs: 4,
                rhs: 0,
            }, // 6:     + a
            Uop::Jmp { target: 9 },        // 7
            Uop::AddI64 {
                dst: 4,
                lhs: 1,
                rhs: 0,
            }, // 8: small: r = 10 + a
            Uop::AddI64 {
                dst: 4,
                lhs: 4,
                rhs: 2,
            }, // 9: join: r + 1
            mov(5, 4),                     // 10
            ret(5),                        // 11
        ],
    )];
    assert_same(
        MODULE,
        &defs,
        "pick",
        &[Value::I64(50)],
        Some(&[NWord::I(151)]),
        false,
    );
    assert_same(
        MODULE,
        &defs,
        "pick",
        &[Value::I64(3)],
        Some(&[NWord::I(14)]),
        false,
    );
}

#[test]
fn loop_carried_slots_agree() {
    // slots: n i acc t one ov  (6, args 1); i and acc are the carried pair
    let defs = vec![fix(
        "sum",
        &[
            SlotType::I64,
            SlotType::I64,
            SlotType::I64,
            SlotType::Bool,
            SlotType::I64,
            SlotType::I64,
        ],
        1,
        1,
        vec![Pool::Int(1), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(1, 0),                    // 1: i = 1
            kimm(2, 1),                    // 2: acc = 0
            kimm(4, 0),                    // 3: one = 1
            Uop::LeI64 {
                dst: 3,
                lhs: 1,
                rhs: 0,
            }, // 4: loop head
            Uop::JmpifNot { cond: 3, target: 9 }, // 5
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 1,
            }, // 6: acc += i
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 4,
            }, // 7: i += one
            Uop::Jmp { target: 4 },        // 8: back edge
            mov(5, 2),                     // 9: exit
            ret(5),                        // 10
        ],
    )];
    assert_same(
        MODULE,
        &defs,
        "sum",
        &[Value::I64(10)],
        Some(&[NWord::I(55)]),
        false,
    );
    assert_same(
        MODULE,
        &defs,
        "sum",
        &[Value::I64(0)],
        Some(&[NWord::I(0)]),
        false,
    );
    assert_same(
        MODULE,
        &defs,
        "sum",
        &[Value::I64(1)],
        Some(&[NWord::I(1)]),
        false,
    );
}

#[test]
fn plain_and_tail_calls_agree() {
    // the compiled-tier drive: the raw overlay head is the call ABI's own
    // staging the writer admits, so its page stages the arguments and its
    // own pasted call carries them into the entry page, whose pasted tail
    // transfer rebinds the forwarded argument
    let drive = fix(
        "drive",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: r
            SlotType::Raw, // 3: o0
            SlotType::Raw, // 4: o1
        ],
        2,
        2,
        vec![Pool::Callee("entry")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(3, 0),                     // 1: stage x
            mov(4, 1),                     // 2: stage y
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3: the compiled entry page
            mov(2, 3),                     // 4: r = the answer
            ret(2),                        // 5
        ],
    );
    let defs = vec![
        fix("add", &[SlotType::I64; 3], 2, 1, vec![], vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            ret(2),                        // 2
        ]),
        fix("mul", &[SlotType::I64; 3], 2, 1, vec![], vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::MulI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            ret(2),                        // 2
        ]),
        fix(
            "entry",
            &[SlotType::I64; 4],
            2,
            2,
            vec![Pool::Callee("add"), Pool::Callee("mul")],
            vec![
                Uop::Funcf { frame_slots: 4 }, // 0
                mov(2, 0),                     // 1: stage a
                mov(3, 1),                     // 2: stage b
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 2,
                }, // 3: a + b at 2
                mov(3, 0),                     // 4: stage a again
                Uop::Callt {
                    callee: ConstIdx(1),
                    nargs: 2,
                }, // 5: tail mul(a+b, a)
                ret(2),                        // 6 (dead: the tail transfer ends the frame)
            ],
        ),
        drive,
    ];
    // the tail call's answer is the entry's answer: mul(a+b, a) = (3+4)*3
    assert_same(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(3), Value::I64(4)],
        Some(&[NWord::I(21)]),
        false,
    );
    // the same shape through the compiled tier: the forwarded argument
    // rebinds to the parameter's own vreg, anchored at a word the copy
    // writes, so a clobbering order would answer mul(a+b, a+b)
    assert_tier_pair(
        MODULE,
        &defs,
        "drive",
        &[Value::I64(3), Value::I64(4)],
        Some(&[NWord::I(21)]),
        &["add", "mul", "entry", "drive"],
    );
}

/// A tail site copies its arguments down into the callee's parameter
/// words, where this page's own block parameters anchor: a source vreg
/// can sit at a destination word (a MOV rebinds to the source's vreg, so
/// a forwarded argument is the parameter itself), and the copy stages
/// through a window past every vreg first. Each drive's raw overlay
/// words keep it interpreted, so its call enters the compiled caller,
/// whose own pasted tail transfer carries the copy. The permuted pair
/// answers sub(y, x), the forwarded pair mul(x-1, x) — a clobbered source
/// would answer the doubled word instead.
#[test]
fn tail_arguments_survive_the_copy_down() {
    let sub = fix("sub", &[SlotType::I64; 3], 2, 1, vec![], vec![
        Uop::Funcf { frame_slots: 3 }, // 0
        Uop::SubI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        }, // 1
        ret(2),                        // 2
    ]);
    let mul = fix("mul", &[SlotType::I64; 3], 2, 1, vec![], vec![
        Uop::Funcf { frame_slots: 3 }, // 0
        Uop::MulI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        }, // 1
        ret(2),                        // 2
    ]);
    let swap = fix(
        "swap",
        &[SlotType::I64; 4],
        2,
        2,
        vec![Pool::Callee("sub")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            mov(2, 1),                     // 1: o0 = y
            mov(3, 0),                     // 2: o1 = x
            Uop::Callt {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3: tail sub(y, x)
            ret(2),                        // 4 (dead: the tail transfer ends the frame)
        ],
    );
    let fwd = fix(
        "fwd",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: one
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![Pool::Callee("mul"), Pool::Int(1)],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            kimm(2, 1),                    // 1: one = 1
            mov(3, 0),                     // 2: o0 = x
            Uop::SubI64 {
                dst: 3,
                lhs: 3,
                rhs: 2,
            }, // 3: o0 = x - 1
            mov(4, 0),                     // 4: o1 = x
            Uop::Callt {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 5: tail mul(x-1, x)
            ret(3),                        // 6 (dead: the tail transfer ends the frame)
        ],
    );
    let drive = |name: &'static str, callee: &'static str| {
        fix(
            name,
            &[
                SlotType::I64, // 0: x
                SlotType::I64, // 1: y
                SlotType::I64, // 2: r
                SlotType::Raw, // 3: o0
                SlotType::Raw, // 4: o1
            ],
            2,
            2,
            vec![Pool::Callee(callee)],
            vec![
                Uop::Funcf { frame_slots: 5 }, // 0
                mov(3, 0),                     // 1: stage x
                mov(4, 1),                     // 2: stage y
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 2,
                }, // 3: the compiled caller page
                mov(2, 3),                     // 4: r = the answer
                ret(2),                        // 5
            ],
        )
    };
    let defs = vec![
        sub,
        mul,
        swap,
        fwd,
        drive("drive_swap", "swap"),
        drive("drive_fwd", "fwd"),
    ];
    let covered = &["sub", "mul", "swap", "fwd", "drive_swap", "drive_fwd"];
    assert_tier_pair(
        MODULE,
        &defs,
        "drive_swap",
        &[Value::I64(3), Value::I64(4)],
        Some(&[NWord::I(1)]),
        covered,
    );
    assert_tier_pair(
        MODULE,
        &defs,
        "drive_fwd",
        &[Value::I64(5), Value::I64(9)],
        Some(&[NWord::I(20)]),
        covered,
    );
}

/// A callable-value call chain: a fn value minted from a plain module fn
/// (KCONST over a FuncRef pool entry), carried through a MOV rebinding,
/// and called through twice. Tier 1 resolves the word per CALLS; the SSA
/// resolves the same word statically from the mint the load defines and
/// lowers onto the plain call instructions.
#[test]
fn callable_value_call_chain_agrees() {
    let dbl = fix("dbl", &[SlotType::I64; 3], 1, 1, vec![Pool::Int(2)], vec![
        Uop::Funcf { frame_slots: 3 }, // 0
        kimm(1, 0),                    // 1: two = 2
        Uop::MulI64 {
            dst: 2,
            lhs: 0,
            rhs: 1,
        }, // 2
        ret(2),                        // 3
    ]);
    let defs = vec![
        dbl,
        fix(
            "chain",
            &[
                SlotType::I64, // 0: x
                SlotType::Fn,  // 1: f
                SlotType::Fn,  // 2: g
                SlotType::I64, // 3: a
                SlotType::Raw, // 4: overlay head
            ],
            1,
            1,
            vec![Pool::Callee("dbl")],
            vec![
                Uop::Funcf { frame_slots: 5 }, // 0
                kconst(1, 0),                  // 1: f = fn dbl
                mov(2, 1),                     // 2: g = f (the rebinding)
                mov(4, 0),                     // 3: stage x
                Uop::Calls {
                    callee_slot: 2,
                    nargs: 1,
                }, // 4: dbl(x) -> o0
                mov(3, 4),                     // 5: a = dbl(x)
                mov(4, 3),                     // 6: stage a
                Uop::Calls {
                    callee_slot: 1,
                    nargs: 1,
                }, // 7: dbl(a) -> o0
                mov(3, 4),                     // 8: a = dbl(a)
                ret(3),                        // 9
            ],
        ),
    ];
    assert_same(
        MODULE,
        &defs,
        "chain",
        &[Value::I64(5)],
        Some(&[NWord::I(20)]),
        false,
    );
}

/// The error-face mark and rethrow: a fallible body marks the `?` leg's
/// hop before answering its err span, and the caller marks the same hop
/// when it propagates the face upward. The mark is an ordered effect with
/// no dataflow — both tiers answer identical words, and the bodies lower
/// instead of refusing.
#[test]
fn error_face_mark_rethrow_agrees() {
    let err_tag: u8 = 3;
    let fail = fix(
        "fail",
        &[
            SlotType::I64, // 0: x
            SlotType::Tag, // 1: the discriminant
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        1,
        2,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::TagNew {
                dst: 1,
                tag: err_tag,
            }, // 1: the err face
            mov(2, 1),                     // 2: stage the tag
            mov(3, 0),                     // 3: stage the payload
            Uop::ErrMark,                  // 4: the raise face's hop
            Uop::RetSpan { src: 2, n: 2 }, // 5
        ],
    );
    let defs = vec![
        fail,
        fix(
            "entry",
            &[
                SlotType::I64,  // 0: x
                SlotType::I64,  // 1: r
                SlotType::Bool, // 2: t
                SlotType::I64,  // 3: p
                SlotType::Raw,  // 4: overlay head
                SlotType::Raw,  // 5
            ],
            1,
            2,
            vec![Pool::Callee("fail"), Pool::Int(0)],
            vec![
                Uop::Funcf { frame_slots: 6 }, // 0
                mov(4, 0),                     // 1: stage x
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 1,
                }, // 2: the (tag, payload) span
                Uop::TagTest {
                    dst: 2,
                    src: 4,
                    tag: err_tag,
                }, // 3: the err face?
                mov(3, 5),                     // 4: p = the payload
                Uop::JmpifNot { cond: 2, target: 9 }, // 5: the ok face at 9
                Uop::ErrMark,                  // 6: the rethrow face's hop
                mov(1, 3),                     // 7: r = the payload
                Uop::Jmp { target: 10 },       // 8
                kimm(1, 1),                    // 9: ok: r = 0
                ret(1),                        // 10
            ],
        ),
    ];
    assert_same(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(41)],
        Some(&[NWord::I(41)]),
        false,
    );
}

#[test]
fn generic_user_body_evidence_agrees() {
    // pick(x, y, ev): the trailing evidence parameter selects the int
    // instance's add against the float instance's mul — the ONE body the
    // dispatch reads its evidence words through
    let pick = fix(
        "pick",
        &[
            SlotType::I64,
            SlotType::I64,
            SlotType::I64,
            SlotType::I64,
            SlotType::Bool,
            SlotType::I64,
        ],
        3,
        1,
        vec![Pool::Int(INT_INSTANCE)],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(3, 0),                    // 1: inst = int instance
            Uop::EqI64 {
                dst: 4,
                lhs: 2,
                rhs: 3,
            }, // 2: ev == inst
            Uop::JmpifNot { cond: 4, target: 6 }, // 3
            Uop::AddI64 {
                dst: 5,
                lhs: 0,
                rhs: 1,
            }, // 4
            ret(5),                        // 5
            Uop::MulI64 {
                dst: 5,
                lhs: 0,
                rhs: 1,
            }, // 6
            ret(5),                        // 7
        ],
    );
    // slots: a b s | o0 o1 o2 o3  (7, args 4): args, evidence, and the
    // instance word the dispatch validates past them
    let entry = fix(
        "entry",
        &[SlotType::I64; 7],
        2,
        4,
        vec![Pool::Callee("pick"), Pool::Int(INT_INSTANCE)],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            mov(3, 0),                     // 1
            mov(4, 1),                     // 2
            kimm(5, 1),                    // 3: the evidence word
            kimm(6, 1),                    // 4: the instance word
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 5
            ret(3),                        // 6
        ],
    );
    let entry_float = fix(
        "entry_float",
        &[SlotType::I64; 7],
        2,
        4,
        vec![
            Pool::Callee("pick"),
            Pool::Int(ds_abi::BuiltinInstance::Float as i64),
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            mov(3, 0),                     // 1
            mov(4, 1),                     // 2
            kimm(5, 1),                    // 3: evidence = float
            kimm(6, 1),                    // 4: the instance word
            Uop::Calltg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 5: the tail form
            ret(3),                        // 6
        ],
    );
    let defs = vec![pick, entry, entry_float];
    assert_same(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(3), Value::I64(4)],
        Some(&[NWord::I(7)]),
        false,
    );
    assert_same(
        MODULE,
        &defs,
        "entry_float",
        &[Value::I64(3), Value::I64(4)],
        Some(&[NWord::I(12)]),
        false,
    );
}

#[test]
fn enum_construct_and_match_agrees() {
    // slots: flag zero t tg p r ov  (7, args 1); both arms write the same
    // tag+payload pair and the join block's parameters carry them
    let defs = vec![fix(
        "shape",
        &[
            SlotType::I64,
            SlotType::I64,
            SlotType::Bool,
            SlotType::Tag,
            SlotType::I64,
            SlotType::I64,
            SlotType::I64,
        ],
        1,
        1,
        vec![Pool::Int(0), Pool::Int(41), Pool::Int(24)],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            kimm(1, 0),                    // 1: zero = 0
            Uop::GtI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 2: flag > 0
            Uop::JmpifNot { cond: 2, target: 7 }, // 3: else arm at 7
            Uop::TagNew { dst: 3, tag: 7 }, // 4: the some tag
            kimm(4, 1),                    // 5: payload = 41
            Uop::Jmp { target: 9 },        // 6
            Uop::TagNew { dst: 3, tag: 9 }, // 7: the none tag
            kimm(4, 2),                    // 8: payload = 24
            Uop::TagTest {
                dst: 2,
                src: 3,
                tag: 7,
            }, // 9: the match test
            Uop::JmpifNot {
                cond: 2,
                target: 14,
            }, // 10
            Uop::AddI64 {
                dst: 5,
                lhs: 4,
                rhs: 4,
            }, // 11
            mov(6, 5),                     // 12
            ret(6),                        // 13
            Uop::MulI64 {
                dst: 5,
                lhs: 4,
                rhs: 4,
            }, // 14
            mov(6, 5),                     // 15
            ret(6),                        // 16
        ],
    )];
    assert_same(
        MODULE,
        &defs,
        "shape",
        &[Value::I64(5)],
        Some(&[NWord::I(82)]),
        false,
    );
    assert_same(
        MODULE,
        &defs,
        "shape",
        &[Value::I64(-3)],
        Some(&[NWord::I(576)]),
        false,
    );
}

/// The tag work pair the tier pair shares: `same` constructs a discriminant
/// and pins both tests against it, `other` pins the not-taken arm. Both
/// bodies are scalar worlds the writer covers end to end.
fn tag_ops() -> Vec<FnFix> {
    let probe = |name: &'static str, body: Vec<Uop>| {
        fix(
            name,
            &[SlotType::Tag, SlotType::Bool, SlotType::Bool],
            0,
            0,
            vec![],
            body,
        )
    };
    vec![
        probe("same", vec![
            Uop::Funcf { frame_slots: 3 },  // 0
            Uop::TagNew { dst: 0, tag: 7 }, // 1: the some tag
            Uop::TagTest {
                dst: 1,
                src: 0,
                tag: 7,
            }, // 2: true
            Uop::TagTestNot {
                dst: 2,
                src: 0,
                tag: 7,
            }, // 3: false
            Uop::EqBool {
                dst: 1,
                lhs: 1,
                rhs: 2,
            }, // 4: false
            ret(1),                         // 5
        ]),
        probe("other", vec![
            Uop::Funcf { frame_slots: 3 },  // 0
            Uop::TagNew { dst: 0, tag: 7 }, // 1
            Uop::TagTestNot {
                dst: 1,
                src: 0,
                tag: 9,
            }, // 2: true
            ret(1),                         // 3
        ]),
    ]
}

/// The tag world's answers: the construction, both tests, and the
/// same/different arms — tier 1 and the SSA reader agree.
#[test]
fn tag_construction_and_tests_agree() {
    let defs = tag_ops();
    assert_same(MODULE, &defs, "same", &[], Some(&[NWord::B(false)]), false);
    assert_same(MODULE, &defs, "other", &[], Some(&[NWord::B(true)]), false);
}

/// The compiled page answers the tag world identically: the writer covers
/// both bodies, so the descriptors flip behind the switch and every test
/// rides its own stencil.
#[test]
fn tier_pair_tag_construction_and_tests_answer_identically() {
    let defs = tag_ops();
    assert_tier_pair(MODULE, &defs, "same", &[], Some(&[NWord::B(false)]), &[
        "same", "other",
    ]);
    assert_tier_pair(MODULE, &defs, "other", &[], Some(&[NWord::B(true)]), &[
        "same", "other",
    ]);
}

/// The HALT edge: the script entry's program-end word stops the drive and
/// answers itself, so both tiers report the same run result.
#[test]
fn halt_answers_the_run_result_agrees() {
    let defs = vec![fix(
        "entry",
        &[SlotType::I64, SlotType::Tag],
        1,
        1,
        vec![Pool::Int(7)],
        vec![
            Uop::Funcf { frame_slots: 2 },  // 0
            kimm(0, 0),                     // 1
            Uop::TagNew { dst: 1, tag: 3 }, // 2: the run result's class
            Uop::Halt { slot: 1 },          // 3
        ],
    )];
    assert_same(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(0)],
        Some(&[NWord::T(3)]),
        false,
    );
}

#[test]
fn struct_span_return_agrees() {
    let defs = vec![
        fix("mkpair", &[SlotType::I64; 4], 2, 2, vec![], vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            mov(2, 0),                     // 1: the span's word 0
            mov(3, 1),                     // 2: the span's word 1
            Uop::RetSpan { src: 2, n: 2 }, // 3
        ]),
        fix(
            "entry",
            &[SlotType::I64; 5],
            2,
            2,
            vec![Pool::Callee("mkpair")],
            vec![
                Uop::Funcf { frame_slots: 5 }, // 0
                mov(3, 0),                     // 1: stage x
                mov(4, 1),                     // 2: stage y
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 2,
                }, // 3: the span at 3..5
                Uop::AddI64 {
                    dst: 2,
                    lhs: 3,
                    rhs: 4,
                }, // 4: the fields add
                ret(2),                        // 5
            ],
        ),
    ];
    assert_same(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(6), Value::I64(7)],
        Some(&[NWord::I(13)]),
        false,
    );
}

/// The list module's shared pool and slot shape: the list word, the loop
/// pair, the accumulator, the length, and a three-word overlay staging
/// every call shape (`Raw`, so every word kind lands).
fn list_module_defs() -> Vec<FnFix> {
    let slots = vec![
        SlotType::Ref,  // 0: xs
        SlotType::I64,  // 1: i
        SlotType::I64,  // 2: bound
        SlotType::Bool, // 3: t
        SlotType::I64,  // 4: acc
        SlotType::I64,  // 5: len
        SlotType::Raw,  // 6: overlay head
        SlotType::Raw,  // 7
        SlotType::Raw,  // 8: the evidence slot
    ];
    let pool = vec![
        Pool::Builtin(rows::LIST_NEW),  // 0
        Pool::Builtin(rows::LIST_PUSH), // 1
        // the checked get's solved span rides its pool entry: the ok
        // payload is the int element's own word, the miss side answers
        // inside the same span
        Pool::NativeCallBuiltin(rows::LIST_GET, &[SlotType::Tag, SlotType::I64]), // 2
        Pool::Builtin(rows::COLL_LEN),                                            // 3
        Pool::Int(5),                                                             // 4
        Pool::Int(1),                                                             // 5
        Pool::Int(LIST_INSTANCE),                                                 // 6
        Pool::Int(1000),                                                          // 7
        Pool::Int(0),                                                             // 8
        Pool::Int(7),                                                             // 9
        Pool::Int(99),                                                            // 10
        Pool::Int(-1),                                                            // 11
        Pool::Int(1), // 12: the increment's one
    ];
    let build = fix_insts("list_cycle", &slots, 0, 3, pool.clone(), vec![
        Uop::Funcf { frame_slots: 9 }.into(), // 0
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 0,
        }
        .into(), // 1: the empty list
        mov(0, 6).into(),                     // 2: xs = list
        kimm(2, 4).into(),                    // 3: bound = 5
        kimm(1, 5).into(),                    // 4: i = 1
        Uop::LeI64 {
            dst: 3,
            lhs: 1,
            rhs: 2,
        }
        .into(), // 5: build head
        Uop::JmpifNot {
            cond: 3,
            target: 14,
        }
        .into(), // 6
        mov(6, 0).into(),                     // 7: stage xs
        mov(7, 1).into(),                     // 8: stage the element
        kimm(8, 5).into(),                    // 9: one (o2 free here)
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }
        .into(), // 10: push
        mov(0, 6).into(),                     // 11: xs = answer
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 8,
        }
        .into(), // 12: i += one
        Uop::Jmp { target: 5 }.into(),        // 13: back edge
        kimm(1, 8).into(),                    // 14: the index from 0
        kimm(4, 8).into(),                    // 15: acc = 0
        Uop::LtI64 {
            dst: 3,
            lhs: 1,
            rhs: 2,
        }
        .into(), // 16: index < bound
        Uop::JmpifNot {
            cond: 3,
            target: 29,
        }
        .into(), // 17
        mov(6, 0).into(),                     // 18: stage xs
        mov(7, 1).into(),                     // 19: stage the index
        kimm(8, 6).into(),                    // 20: evidence = list
        Uop::Callg {
            callee: ConstIdx(2),
            nargs: 2,
        }
        .into(), // 21: ok/none span
        Uop::TagTest {
            dst: 3,
            src: 6,
            tag: IO_OK,
        }
        .into(), // 22
        mov(5, 7).into(),                     // 23: the payload into a slot
        Uop::JmpifNot {
            cond: 3,
            target: 29,
        }
        .into(), // 24
        Uop::AddI64 {
            dst: 4,
            lhs: 4,
            rhs: 5,
        }
        .into(), // 25: acc += element
        kimm(8, 12).into(),                   // 26: one (the increment's block)
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 8,
        }
        .into(), // 27: i += one
        Uop::Jmp { target: 16 }.into(),       // 28: back edge
        mov(6, 0).into(),                     // 29: stage xs
        kimm(7, 6).into(),                    // 30: evidence = list
        Uop::Callg {
            callee: ConstIdx(3),
            nargs: 1,
        }
        .into(), // 31: coll_len
        mov(5, 6).into(),                     // 32: len
        kimm(7, 7).into(),                    // 33: 1000
        Uop::MulI64 {
            dst: 7,
            lhs: 5,
            rhs: 7,
        }
        .into(), // 34
        Uop::AddI64 {
            dst: 4,
            lhs: 4,
            rhs: 7,
        }
        .into(), // 35: acc += len*1000
        Inst::Rc(RcOp::Inc { src: 0 }),       // 36: the staging pair
        Inst::Rc(RcOp::Dec { src: 0 }),       // 37
        mov(6, 4).into(),                     // 38
        ret(6).into(),                        // 39
    ]);
    let miss = fix_insts("list_miss", &slots, 0, 3, pool, vec![
        Uop::Funcf { frame_slots: 9 }.into(), // 0
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 0,
        }
        .into(), // 1
        mov(0, 6).into(),                     // 2
        kimm(7, 9).into(),                    // 3: the element 7
        mov(6, 0).into(),                     // 4: stage xs
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }
        .into(), // 5: push
        mov(0, 6).into(),                     // 6
        mov(6, 0).into(),                     // 7: stage xs
        kimm(7, 10).into(),                   // 8: the index 99
        kimm(8, 6).into(),                    // 9: evidence = list
        Uop::Callg {
            callee: ConstIdx(2),
            nargs: 2,
        }
        .into(), // 10: the none span
        Uop::TagTest {
            dst: 3,
            src: 6,
            tag: IO_OK,
        }
        .into(), // 11
        mov(5, 7).into(),                     // 12: the payload into a slot
        Uop::JmpifNot {
            cond: 3,
            target: 17,
        }
        .into(), // 13
        kimm(5, 8).into(),                    // 14: (dead hit arm: 0)
        mov(6, 5).into(),                     // 15
        ret(6).into(),                        // 16
        mov(6, 5).into(),                     // 17: the miss payload (99)
        ret(6).into(),                        // 18
    ]);
    vec![build, miss]
}

#[test]
fn list_basics_agree() {
    let defs = list_module_defs();
    // 1..=5 pushed, read back through the checked get: 15 + 5*1000
    assert_same(
        MODULE,
        &defs,
        "list_cycle",
        &[],
        Some(&[NWord::I(5015)]),
        false,
    );
    // the out-of-range read answers the none span's payload: the index
    assert_same(
        MODULE,
        &defs,
        "list_miss",
        &[],
        Some(&[NWord::I(99)]),
        false,
    );
}

#[test]
fn map_basics_agree() {
    // slots: m acc t tmp val | o0..o3  (9, args 4); every checked read's
    // payload moves into `val` before its branch, and each join re-stages
    // its own overlay words
    let slots = vec![
        SlotType::Ref,  // 0: m
        SlotType::I64,  // 1: acc
        SlotType::Bool, // 2: t
        SlotType::Bool, // 3: tmp
        SlotType::I64,  // 4: val
        SlotType::Raw,  // 5: overlay head
        SlotType::Raw,  // 6
        SlotType::Raw,  // 7
        SlotType::Raw,  // 8: the second evidence slot
    ];
    let pool = vec![
        Pool::Builtin(rows::MAP_NEW), // 0
        Pool::Builtin(rows::MAP_SET), // 1
        // the checked get's solved span: the int value's own word beside
        // the discriminant
        Pool::NativeCallBuiltin(rows::MAP_GET, &[SlotType::Tag, SlotType::I64]), // 2
        Pool::Builtin(rows::MAP_CONTAINS),                                       // 3
        Pool::Builtin(rows::MAP_LEN),                                            // 4
        Pool::Int(1),                                                            // 5
        Pool::Int(10),                                                           // 6
        Pool::Int(2),                                                            // 7
        Pool::Int(20),                                                           // 8
        Pool::Int(99),                                                           // 9
        Pool::Int(5),                                                            // 10
        Pool::Int(9),                                                            // 11
        Pool::Int(MAP_INSTANCE),                                                 // 12
        Pool::Int(100),                                                          // 13
        Pool::Int(200),                                                          // 14
        Pool::Int(10000),                                                        // 15
        Pool::Int(0),                                                            // 16
    ];
    let defs = vec![fix_insts("map_cycle", &slots, 0, 4, pool, vec![
        Uop::Funcf { frame_slots: 9 }.into(), // 0
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 0,
        }
        .into(), // 1: the empty map
        mov(0, 5).into(),                     // 2: m = map
        kimm(1, 16).into(),                   // 3: acc = 0
        mov(5, 0).into(),                     // 4: stage m
        kimm(6, 5).into(),                    // 5: key 1
        kimm(7, 6).into(),                    // 6: value 10
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 3,
        }
        .into(), // 7: set
        mov(0, 5).into(),                     // 8
        mov(5, 0).into(),                     // 9
        kimm(6, 7).into(),                    // 10: key 2
        kimm(7, 8).into(),                    // 11: value 20
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 3,
        }
        .into(), // 12: set
        mov(0, 5).into(),                     // 13
        mov(5, 0).into(),                     // 14
        kimm(6, 5).into(),                    // 15: key 1 again
        kimm(7, 9).into(),                    // 16: value 99 (re-store)
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 3,
        }
        .into(), // 17
        mov(0, 5).into(),                     // 18
        mov(5, 0).into(),                     // 19: stage m
        kimm(6, 7).into(),                    // 20: key 2
        Uop::Call {
            callee: ConstIdx(3),
            nargs: 2,
        }
        .into(), // 21: contains -> T
        mov(3, 5).into(),                     // 22
        Uop::JmpifNot {
            cond: 3,
            target: 26,
        }
        .into(), // 23 (skip +100)
        kimm(6, 13).into(),                   // 24: +100
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 6,
        }
        .into(), // 25
        mov(5, 0).into(),                     // 26: join: stage m
        kimm(6, 10).into(),                   // 27: key 5
        Uop::Call {
            callee: ConstIdx(3),
            nargs: 2,
        }
        .into(), // 28: contains -> F
        mov(3, 5).into(),                     // 29
        Uop::JmpifNot {
            cond: 3,
            target: 33,
        }
        .into(), // 30 (skip +200)
        kimm(6, 14).into(),                   // 31: +200
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 6,
        }
        .into(), // 32
        mov(5, 0).into(),                     // 33: join: stage m
        kimm(6, 7).into(),                    // 34: key 2
        kimm(7, 12).into(),                   // 35: evidence k
        kimm(8, 12).into(),                   // 36: evidence v
        Uop::Callg {
            callee: ConstIdx(2),
            nargs: 2,
        }
        .into(), // 37: ok/none span
        Uop::TagTest {
            dst: 2,
            src: 5,
            tag: IO_OK,
        }
        .into(), // 38
        mov(4, 6).into(),                     // 39: the payload into val
        Uop::JmpifNot {
            cond: 2,
            target: 43,
        }
        .into(), // 40 (skip +20)
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 4,
        }
        .into(), // 41: acc += 20
        Uop::Jmp { target: 43 }.into(),       // 42
        mov(5, 0).into(),                     // 43: join: stage m
        kimm(6, 11).into(),                   // 44: key 9
        kimm(7, 12).into(),                   // 45: evidence k
        kimm(8, 12).into(),                   // 46: evidence v
        Uop::Callg {
            callee: ConstIdx(2),
            nargs: 2,
        }
        .into(), // 47: the miss span
        Uop::TagTest {
            dst: 2,
            src: 5,
            tag: IO_OK,
        }
        .into(), // 48
        mov(4, 6).into(),                     // 49: the payload into val
        Uop::Jmpif {
            cond: 2,
            target: 54,
        }
        .into(), // 50 (dead hit arm)
        kimm(4, 15).into(),                   // 51: +10000
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 4,
        }
        .into(), // 52
        Uop::Jmp { target: 56 }.into(),       // 53
        kimm(4, 16).into(),                   // 54: +0
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 4,
        }
        .into(), // 55
        mov(5, 0).into(),                     // 56: join: stage m
        kimm(6, 12).into(),                   // 57: evidence k
        kimm(7, 12).into(),                   // 58: evidence v
        Uop::Callg {
            callee: ConstIdx(4),
            nargs: 1,
        }
        .into(), // 59: len -> 2
        kimm(6, 13).into(),                   // 60: 100
        Uop::MulI64 {
            dst: 6,
            lhs: 5,
            rhs: 6,
        }
        .into(), // 61
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 6,
        }
        .into(), // 62: acc += 200
        mov(5, 1).into(),                     // 63
        ret(5).into(),                        // 64
    ])];
    // 100 (contains 2) + 20 (get 2) + 10000 (miss 9) + 200 (len 2 * 100)
    assert_same(
        MODULE,
        &defs,
        "map_cycle",
        &[],
        Some(&[NWord::I(10320)]),
        false,
    );
}

#[test]
fn string_equality_agrees() {
    // slots: s0 s1 s2 | b0 b1 b2 | ov  (7, args 0)
    let defs = vec![fix(
        "streq",
        &[
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
        ],
        0,
        0,
        vec![
            Pool::Str("abc"),
            Pool::Str("abc"),
            Pool::Str("xyz"),
            Pool::Bool(true),
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::Kstr {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::Kstr {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::Kstr {
                dst: 2,
                kidx: ConstIdx(2),
            }, // 3
            Uop::EqStr {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 4: T
            Uop::NeqStr {
                dst: 4,
                lhs: 0,
                rhs: 2,
            }, // 5: T
            Uop::EqStr {
                dst: 5,
                lhs: 1,
                rhs: 2,
            }, // 6: F
            Uop::EqBool {
                dst: 3,
                lhs: 3,
                rhs: 4,
            }, // 7: T
            Uop::NeqBool {
                dst: 3,
                lhs: 3,
                rhs: 5,
            }, // 8: T
            kconst(4, 3),                  // 9: true
            Uop::EqBool {
                dst: 6,
                lhs: 3,
                rhs: 4,
            }, // 10: T
            ret(6),                        // 11
        ],
    )];
    assert_same(MODULE, &defs, "streq", &[], Some(&[NWord::B(true)]), false);
}

/// Both load shapes answer the same: a borrowed load interns the intern map's
/// canonical copy with no count claim, and the test SSA reader's interning is
/// the same object either way, so the claim the SSA carries changes no answer.
#[test]
fn the_two_load_shapes_agree() {
    // slots: s0 s1 s2 | b0 b1 b2 | ov  (7, args 0)
    let defs = vec![fix(
        "bstr",
        &[
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
        ],
        0,
        0,
        vec![Pool::Str("abc"), Pool::Str("abc"), Pool::Str("xyz")],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: no count claim
            Uop::Kstr {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2: the same content, claiming a count
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(2),
            }, // 3
            Uop::EqStr {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 4: T
            Uop::NeqStr {
                dst: 4,
                lhs: 0,
                rhs: 2,
            }, // 5: T
            Uop::EqBool {
                dst: 5,
                lhs: 3,
                rhs: 4,
            }, // 6: T
            ret(5),                        // 7
        ],
    )];
    assert_same(MODULE, &defs, "bstr", &[], Some(&[NWord::B(true)]), false);
}

/// The tier pairs ride the string face: a borrowed-constant body
/// comparing equal and unequal through the compiled page answers the
/// interpreted answer — the shims route the words the entry stamped.
#[test]
fn tier_pair_borrow_string_constants_answer_identically() {
    // slots: s0 s1 s2 | b0 b1 b2 | ov  (7, args 0)
    let defs = vec![fix(
        "streq",
        &[
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
        ],
        0,
        0,
        vec![
            Pool::Str("abc"),
            Pool::Str("abc"),
            Pool::Str("xyz"),
            Pool::Bool(true),
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(2),
            }, // 3
            Uop::EqStr {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 4: T
            Uop::NeqStr {
                dst: 4,
                lhs: 0,
                rhs: 2,
            }, // 5: T
            Uop::EqBool {
                dst: 5,
                lhs: 3,
                rhs: 4,
            }, // 6: T
            kconst(6, 3),                  // 7: true
            Uop::EqBool {
                dst: 3,
                lhs: 5,
                rhs: 6,
            }, // 8: T
            ret(3),                        // 9
        ],
    )];
    assert_tier_pair(MODULE, &defs, "streq", &[], Some(&[NWord::B(true)]), &[
        "streq",
    ]);
}

/// Both load shapes over the compiled boundary: the mixed-shape body
/// compiles — both intern shapes ride the one load row, the claim
/// entering the running fiber's ledger row — and both tier states answer
/// identically word for word, the flip pinned.
#[test]
fn tier_pair_the_mixed_shape_loads_compile_and_answer_identically() {
    let defs = vec![fix(
        "bstr",
        &[
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
        ],
        0,
        0,
        vec![Pool::Str("abc"), Pool::Str("abc"), Pool::Str("xyz")],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: no count claim
            Uop::Kstr {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2: the claim shape
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(2),
            }, // 3
            Uop::EqStr {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 4: T
            Uop::NeqStr {
                dst: 4,
                lhs: 0,
                rhs: 2,
            }, // 5: T
            Uop::EqBool {
                dst: 5,
                lhs: 3,
                rhs: 4,
            }, // 6: T
            ret(5),                        // 7
        ],
    )];
    assert_tier_pair(MODULE, &defs, "bstr", &[], Some(&[NWord::B(true)]), &[
        "bstr",
    ]);
}

/// The borrow-only spelling of the same body compiles and answers the
/// same through the shims — every load the page mints is the intern
/// map's pinned canonical word.
#[test]
fn tier_pair_the_borrow_only_loads_compile_and_answer_identically() {
    let defs = vec![fix(
        "bstr",
        &[
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
            SlotType::Bool,
        ],
        0,
        0,
        vec![Pool::Str("abc"), Pool::Str("abc"), Pool::Str("xyz")],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(2),
            }, // 3
            Uop::EqStr {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 4: T
            Uop::NeqStr {
                dst: 4,
                lhs: 0,
                rhs: 2,
            }, // 5: T
            Uop::EqBool {
                dst: 5,
                lhs: 3,
                rhs: 4,
            }, // 6: T
            ret(5),                        // 7
        ],
    )];
    assert_tier_pair(MODULE, &defs, "bstr", &[], Some(&[NWord::B(true)]), &[
        "bstr",
    ]);
}

/// A claimed answer crossing the seam boundary: the leaf's claiming load
/// compiles, its claimed `Ref` word rides the answer boundary raw into an
/// interpreted caller (the error mark keeps the caller's page refused),
/// and the caller's own placed dec releases the claim — the ledger tracks
/// counts, not slots, so no boundary operation touches it, both tiers.
#[test]
fn tier_pair_a_claimed_answer_crosses_the_seam_boundary() {
    let leaf = fix(
        "leaf",
        &[SlotType::Ref, SlotType::Ref],
        0,
        1,
        vec![Pool::Str("abc")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Kstr {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: the claim shape, the answer's own word
            ret(0),                        // 2
        ],
    );
    // the error mark keeps the caller's page interpreted; the overlay
    // word carries the answer's own kind, the claimed Ref
    let entry = fix_insts(
        "entry",
        &[SlotType::I64, SlotType::Ref],
        0,
        1,
        vec![Pool::Callee("leaf"), Pool::Int(1)],
        vec![
            Uop::Funcf { frame_slots: 2 }.into(), // 0
            Uop::ErrMark.into(),                  // 1: the uncovered mark
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }
            .into(), // 2: the claimed answer overlays slot 1
            Inst::Rc(RcOp::Dec { src: 1 }),       // 3: the caller's drop releases the claim
            kimm(0, 1).into(),                    // 4
            ret(0).into(),                        // 5
        ],
    );
    let defs = vec![leaf, entry];
    assert_tier_pair(MODULE, &defs, "entry", &[], Some(&[NWord::I(1)]), &["leaf"]);
}

/// A compiled caller over a compiled leaf: the pasted call forwards the
/// context beside the staged arguments, one entry's context riding the
/// two-page chain.
#[test]
fn tier_pair_a_string_chain_rides_one_context_through_the_page_hop() {
    let leaf = fix(
        "leaf",
        &[SlotType::Ref, SlotType::Ref, SlotType::Bool],
        0,
        0,
        vec![Pool::Str("abc"), Pool::Str("abc")],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::EqStr {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: T
            ret(2),                        // 4
        ],
    );
    let entry = fix(
        "entry",
        &[SlotType::Bool, SlotType::Bool],
        0,
        1,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, /* 1: the callee's empty overlay floors its answer
                                            * kind to Raw */
            mov(0, 1), // 2
            // the bool re-types the answer register (the answer-kind gate)
            Uop::EqBool {
                dst: 0,
                lhs: 0,
                rhs: 0,
            }, // 3
            ret(0), // 4
        ],
    );
    let defs = vec![leaf, entry];
    assert_tier_pair(MODULE, &defs, "entry", &[], Some(&[NWord::B(true)]), &[
        "entry", "leaf",
    ]);
}

/// A KstrBorrow-holding hop-callee behind a compiled hop: the borrowed
/// loads' operands name the version-wide pool, so the leaf reads its own
/// constants through the forwarded context — the chain shape that red
/// `PoolKind` while the context carried the entered function's pool.
#[test]
fn tier_pair_a_borrow_leaf_behind_a_hop_answers_identically() {
    let leaf = fix(
        "leaf",
        &[SlotType::Ref, SlotType::Ref, SlotType::Bool],
        0,
        0,
        vec![Pool::Str("abc"), Pool::Str("abc")],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::EqStr {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: T
            ret(2),                        // 4
        ],
    );
    let mid = fix(
        "mid",
        &[SlotType::Bool, SlotType::Bool],
        0,
        1,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, /* 1: the hop; the empty overlay floors the answer
                                            * kind to Raw */
            mov(0, 1), // 2
            // the bool re-types the answer register (the answer-kind gate)
            Uop::EqBool {
                dst: 0,
                lhs: 0,
                rhs: 0,
            }, // 3
            ret(0), // 4
        ],
    );
    let entry = fix(
        "entry",
        &[SlotType::Bool, SlotType::Bool],
        0,
        1,
        vec![Pool::Callee("mid")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1
            mov(0, 1),                     // 2
            Uop::EqBool {
                dst: 0,
                lhs: 0,
                rhs: 0,
            }, // 3
            ret(0),                        // 4
        ],
    );
    let defs = vec![leaf, mid, entry];
    assert_tier_pair(MODULE, &defs, "entry", &[], Some(&[NWord::B(true)]), &[
        "leaf", "mid", "entry",
    ]);
}

/// The same hop chain trapping in the borrow-holding leaf: the checked
/// add overflows past the borrowed loads, and the whole-backtrace report
/// keeps every position across the two-page chain entered at the root —
/// the entered page's row rides the standing frame, the hop's row pushes
/// above it, both tiers rendering the same shape.
#[test]
fn tier_pair_a_borrow_hop_chain_trap_keeps_every_position() {
    let leaf = fix(
        "leaf",
        &[
            SlotType::Ref,
            SlotType::Ref,
            SlotType::I64,
            SlotType::I64,
            SlotType::I64,
        ],
        0,
        0,
        vec![
            Pool::Str("abc"),
            Pool::Str("abc"),
            Pool::Int(i64::MAX),
            Pool::Int(1),
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            kimm(2, 2),                    // 3: max
            kimm(3, 3),                    // 4: one
            Uop::AddI64 {
                dst: 4,
                lhs: 2,
                rhs: 3,
            }, // 5: the trapping word
            ret(4),                        // 6
        ],
    );
    let entry = fix(
        "entry",
        &[SlotType::I64, SlotType::I64],
        0,
        1,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: the hop
            ret(1),                        // 2
        ],
    );
    let defs = vec![leaf, entry];
    assert_tier_trap_pair(MODULE, &defs, "entry", &[], &["leaf", "entry"]);
}

/// The dynamic dispatch point stays an honest refusal: this CALLS's
/// callable word is the entry parameter itself — its target is runtime
/// data no mint names, a fact the lowered words do not carry — so the
/// lowering refuses instead of guessing a target.
#[test]
fn unsupported_call_form_refuses_loudly() {
    let module = Module::new(MODULE, TargetClass::Bytecode, Hash128::ZERO).with_function(
        ds_mod::Function::new(
            "calls_form",
            FrameLayout::new(vec![SlotType::Fn, SlotType::Raw], 1, 1).expect("layout"),
            vec![],
            [
                Uop::Funcf { frame_slots: 2 },
                Uop::Calls {
                    callee_slot: 0,
                    nargs: 0,
                },
                ret(1),
            ],
        )
        .expect("record builds"),
    );
    match lower(&module) {
        Err(ds_jit::LowerError::Unsupported { op: "CALLS", .. }) => {},
        other => panic!("CALLS must refuse with Unsupported, got {other:?}"),
    }
}

/// The raw uop lists the fixtures above spell by hand must stay consistent
/// with their pc annotations: every jump target below the body's length and
/// every leader reachable. The tier-1 loader and the lowering both check
/// this on every differential run; this test pins one extra case — the
/// implicit fallthrough a block takes when no jump closes it.
#[test]
fn implicit_fallthrough_lowers_as_an_edge() {
    let module = Module::new(MODULE, TargetClass::Bytecode, Hash128::ZERO).with_function(
        ds_mod::Function::new(
            "fall",
            FrameLayout::new(vec![SlotType::I64, SlotType::Bool, SlotType::I64], 0, 0)
                .expect("layout"),
            vec![Constant::I64(9)],
            [
                Uop::Funcf { frame_slots: 3 },
                kimm(0, 0),
                Uop::LtI64 {
                    dst: 1,
                    lhs: 0,
                    rhs: 0,
                },
                Uop::JmpifNot { cond: 1, target: 5 },
                kimm(2, 0),
                ret(2),
            ],
        )
        .expect("record builds"),
    );
    let lowered = lower(&module).expect("lowers");
    let func = lowered.function(0).expect("the function lowered");
    // the taken arm's block falls through: its terminator is the implicit
    // edge, the join block carries the whole environment as parameters
    assert_eq!(func.blocks.len(), 3, "entry, taken arm, join");
    let term = &func.blocks[1].term;
    match term {
        ds_jit::Term::Jmp { target, args, .. } => {
            assert_eq!(*target, ds_jit::BlockId(2));
            assert_eq!(args.len(), func.body_len, "the edge carries the whole env");
        },
        other => panic!("the taken arm falls through: {other:?}"),
    }
    assert_eq!(func.blocks[2].params.len(), func.body_len);
}

// ---- the tier pairs ----
//
// The word-1 writer's companion step: the writer-covered shapes run a
// third leg through the real compiled page. The fixture module installs
// behind the tier switch, every covered callee's descriptor flips at
// load, the interpreter's call sites resolve through the compiled entry,
// and the answers must agree with the switch-off run and the golden. A
// target without a verified stencil build keeps every descriptor
// interpreted behind the switch and answers the same: the degradation
// itself is pinned, never skipped.

use ds_vm::abi::Tier;

/// Builds the fixture module in the ds-mod spelling the load path
/// consumes (the same bodies the SSA leg lowers).
fn record_module(module: &str, defs: &[FnFix]) -> Module {
    let mut built = Module::new(module, TargetClass::Bytecode, Hash128::ZERO);
    for f in defs {
        let record = ds_mod::Function::new(
            f.name,
            FrameLayout::new(f.slots.clone(), f.params, f.args).expect("fixture layout"),
            mod_pool(defs, &f.pool),
            f.body.iter().copied(),
        )
        .expect("fixture record builds");
        built = built.with_function(record);
    }
    built
}

/// Runs one fixture entry through both tier states and demands identical
/// answers: the switch-off drive interprets everything, the switch-on
/// drive flips every covered callee's descriptor and enters the compiled
/// page from the interpreted call sites. `covered` names the functions
/// the writer must compile — a covered caller over covered callees
/// reaches their pages through its own pasted calls; the rest stay
/// interpreted, their calls the seam's callers. A target without
/// stencils keeps every descriptor interpreted and answers the same.
fn assert_tier_pair(
    module: &str,
    defs: &[FnFix],
    entry: &str,
    args: &[Value],
    expected: Option<&[NWord]>,
    covered: &[&str],
) {
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(record_module(module, defs))
        .expect("the fixture installs");
    let off_answer = off.run(module, entry, args).expect("the off drive answers");

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(record_module(module, defs))
        .expect("the fixture installs behind the switch");
    let version = on.registry().version(row).expect("the row is live");
    let compiled = ds_jit::word1::available();
    for def in defs {
        let flipped = version
            .functions()
            .iter()
            .find(|f| f.name == def.name)
            .expect("the fixture function is in the table")
            .entry
            .tier();
        let want = compiled && covered.contains(&def.name);
        assert_eq!(
            flipped,
            if want { Tier::Compiled } else { Tier::Interpreted },
            "{module}.{}: the descriptor's flip disagrees with the writer's coverage",
            def.name
        );
    }
    let on_answer = on.run(module, entry, args).expect("the on drive answers");
    assert_eq!(
        vm_words(&off_answer),
        vm_words(&on_answer),
        "{module}.{entry}: the tier states disagree on the answer"
    );
    if let Some(expected) = expected {
        assert_eq!(
            vm_words(&off_answer),
            expected.to_vec(),
            "{module}.{entry}: the golden drifted"
        );
    }
}

/// The wrap-arith leaf's diamond: the SSA leg agrees with tier 1 that the
/// taken arm's increment and the join's shared subtract both run.
#[test]
fn wrap_leaf_diamond_agrees() {
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(3, 0),                     // 1
            mov(4, 1),                     // 2
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3
            mov(2, 3),                     // 4
            ret(2),                        // 5
        ],
    );
    let defs = vec![wrap_leaf(), entry];
    assert_same(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(-2), Value::I64(9)],
        Some(&[NWord::I(91)]),
        false,
    );
    assert_same(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(3), Value::I64(5)],
        Some(&[NWord::I(125)]),
        false,
    );
}

/// The wrap-arith leaf the pair fixtures share: the covered body the
/// writer compiles (constants, wrapping arithmetic, a comparison branch,
/// the one-word return). `r = ((a*b + 100) ^ b) + 1` when `r < 100`,
/// `+ 7` otherwise.
fn wrap_leaf() -> FnFix {
    fix(
        "leaf",
        &[
            SlotType::I64,  // 0: a
            SlotType::I64,  // 1: b
            SlotType::I64,  // 2: r
            SlotType::I64,  // 3: k
            SlotType::Bool, // 4: t
            SlotType::I64,  // 5: big
            SlotType::I64,  // 6: o0
            SlotType::I64,  // 7: o1
        ],
        2,
        2,
        vec![Pool::Int(100), Pool::Int(1), Pool::Int(-7)],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            kimm(3, 0),                    // 1: k = 100
            Uop::WrapMulI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 2: r = a*b
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            }, // 3: r += k
            Uop::BitXorI64 {
                dst: 2,
                lhs: 2,
                rhs: 1,
            }, // 4: r ^= b
            Uop::LtI64 {
                dst: 4,
                lhs: 2,
                rhs: 3,
            }, // 5: t = r < k
            Uop::JmpifNot {
                cond: 4,
                target: 10,
            }, // 6
            kimm(5, 1),                    // 7: big = 1
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            }, // 8: r += big
            Uop::Jmp { target: 11 },       // 9
            kimm(5, 2),                    // 10: big = -7
            Uop::WrapSubI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            }, // 11: r -= big
            ret(2),                        // 12
        ],
    )
}

/// A plain call pair: the interpreted entry CALLs the covered leaf and
/// the compiled page answers over the overlay.
#[test]
fn tier_pair_wrap_leaf_answers_identically() {
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(3, 0),                     // 1: stage x
            mov(4, 1),                     // 2: stage y
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3
            mov(2, 3),                     // 4: r = the answer
            ret(2),                        // 5
        ],
    );
    let defs = vec![wrap_leaf(), entry];
    // a=3, b=5: (15+100)^5 = 118, and 118 < 100 is false, so r = 118+7 = 125
    // a=-2, b=9: (-18+100)^9 = 91, and 91 < 100 is true, so r = 91+1 = 92
    // the entry flips too: its one call names the covered leaf, so the
    // drive answers through the page's own pasted call
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(3), Value::I64(5)],
        Some(&[NWord::I(125)]),
        &["leaf", "entry"],
    );
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(-2), Value::I64(9)],
        Some(&[NWord::I(91)]),
        &["leaf", "entry"],
    );
}

/// A tail call pair: the interpreted entry CALLTs the covered leaf, the
/// compiled page answers the frame's own value, and the drive's outcome
/// mirrors RET's. The entry's own body is the same covered call shape
/// (the tail call lowers to the plain call), so it flips alongside the
/// leaf and the tail transfer enters its page.
#[test]
fn tier_pair_tail_call_answers_identically() {
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(3, 0),                     // 1
            mov(4, 1),                     // 2
            Uop::Callt {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3
            ret(3),                        // 4 (dead: the tail transfer ends the frame)
        ],
    );
    let defs = vec![wrap_leaf(), entry];
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(3), Value::I64(5)],
        Some(&[NWord::I(125)]),
        &["leaf", "entry"],
    );
}

/// The std boundary tail: a main whose one exit is the trailing CALLT to
/// the platform println — the kernel mains' shape — lowers whole, its
/// page answering the caller, and both tiers print the same line and
/// answer the same unit word. The plain mid-body println rides the same
/// coverage.
#[test]
fn std_tail_main_answers_identically() {
    let tail_main = fix(
        "main",
        &[SlotType::Ref, SlotType::Raw],
        0,
        1,
        vec![
            Pool::Str("result"),
            Pool::Platform(ds_abi::native::OP_PRINTLN),
        ],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: the text
            Uop::Mov { dst: 1, src: 0 },   // 2: stage the argument
            Uop::Callt {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 3: the trailing println transfer
        ],
    );
    let plain_main = fix(
        "main",
        &[SlotType::Ref, SlotType::Raw],
        0,
        1,
        vec![Pool::Str("plain"), Pool::Platform(ds_abi::native::OP_PRINT)],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::Mov { dst: 1, src: 0 },   // 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 3: the mid-body print
            Uop::Ret { src: 1 },           // 4: the unit word the row answered
        ],
    );
    for (label, def, line) in [
        ("the std tail", tail_main, "result\n"),
        ("the std plain call", plain_main, "plain"),
    ] {
        let def = &def;
        let mut off_reg = ModuleRegistry::new();
        off_reg.install_platform(Platform::std());
        let mut off = Vm::new(off_reg);
        off.install_dsmod(record_module(MODULE, std::slice::from_ref(def)))
            .expect("the fixture installs");
        off.capture_output();
        let off_answer = off.run(MODULE, "main", &[]).expect("the off drive answers");

        let mut on_reg = ModuleRegistry::new();
        on_reg.install_platform(Platform::std());
        let mut on = Vm::new(on_reg);
        on.enable_tier2();
        let row = on
            .install_dsmod(record_module(MODULE, std::slice::from_ref(def)))
            .expect("the fixture installs behind the switch");
        on.capture_output();
        let version = on.registry().version(row).expect("the row is live");
        let flipped = version
            .functions()
            .iter()
            .find(|f| f.name == "main")
            .expect("main is in the table")
            .entry
            .tier();
        assert_eq!(
            flipped,
            if ds_jit::word1::available() { Tier::Compiled } else { Tier::Interpreted },
            "{label}: main's flip disagrees with the writer's coverage"
        );
        let on_answer = on.run(MODULE, "main", &[]).expect("the on drive answers");
        assert_eq!(
            vm_words(&off_answer),
            vm_words(&on_answer),
            "{label}: the tier states disagree on the answer"
        );
        assert_eq!(
            vm_words(&off_answer),
            vec![NWord::I(0)],
            "{label}: the golden drifted"
        );
        assert_eq!(
            off.captured_output(),
            line.as_bytes(),
            "{label}: the off print"
        );
        assert_eq!(
            on.captured_output(),
            line.as_bytes(),
            "{label}: the on print"
        );
        // the SSA walk side: the modeled console answers the same line
        // and the same unit word
        let lowered =
            lower(&record_module(MODULE, std::slice::from_ref(def))).expect("the fixture lowers");
        let entry = lowered.index_of("main").expect("main is in the module");
        let mut machine = Machine::new();
        let ssa = machine
            .run(&lowered, entry, &[])
            .expect("the SSA drive answers");
        assert_eq!(ssa, Answer::One(Word::I64(0)), "{label}: the SSA answer");
        assert_eq!(
            machine.printed(),
            line.as_bytes(),
            "{label}: the modeled console's line"
        );
    }
}

/// The self tail transfer's fixture: `sum(n, acc)` answers `acc` when `n`
/// is zero and otherwise tail-calls itself with `(n-1, acc+1)`. The
/// covered page stages the pair into its own parameter slots and jumps
/// back into its own body, so the loop keeps one native frame whatever
/// its hop count.
fn self_tail_loop() -> Vec<FnFix> {
    let sum = fix(
        "sum",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: acc
            SlotType::I64,  // 2: one
            SlotType::I64,  // 3: zero
            SlotType::Bool, // 4: t
            SlotType::I64,  // 5: o0
            SlotType::I64,  // 6: o1
        ],
        2,
        2,
        vec![Pool::Int(1), Pool::Int(0), Pool::Callee("sum")],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            kimm(2, 0),                    // 1: one = 1
            kimm(3, 1),                    // 2: zero = 0
            Uop::EqI64 {
                dst: 4,
                lhs: 0,
                rhs: 3,
            }, // 3: t = n == 0
            Uop::Jmpif {
                cond: 4,
                target: 11,
            }, // 4: the answer arm
            mov(5, 0),                     // 5: stage n
            Uop::SubI64 {
                dst: 5,
                lhs: 0,
                rhs: 2,
            }, // 6: n - 1
            mov(6, 1),                     // 7: stage acc
            Uop::AddI64 {
                dst: 6,
                lhs: 1,
                rhs: 2,
            }, // 8: acc + 1
            Uop::Callt {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 9: sum(n-1, acc+1)
            ret(1),                        // 10 (dead: the tail transfer ends the frame)
            ret(1),                        // 11: the answer
        ],
    );
    // the interpreted tail entry: main stages (n, 0) and CALLTs the loop
    let main = fix(
        "main",
        &[SlotType::I64, SlotType::I64, SlotType::I64],
        1,
        2,
        vec![Pool::Callee("sum"), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1: stage n
            kimm(2, 1),                    // 2: stage the zero accumulator
            Uop::Callt {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3
            ret(0),                        // 4 (dead)
        ],
    );
    vec![sum, main]
}

/// The self tail transfer: the compiled loop answers the interpreted
/// loop's count, and the tail entry's drive reuses its own frame for the
/// whole chain.
#[test]
fn tier_pair_self_tail_recursion_answers_identically() {
    let defs = self_tail_loop();
    for n in [0i64, 1, 5, 100] {
        assert_tier_pair(
            MODULE,
            &defs,
            "main",
            &[Value::I64(n)],
            Some(&[NWord::I(n)]),
            &["sum", "main"],
        );
    }
    // the SSA leg reads the same flag and answers the same: the tail fact
    // is a codegen concern, never an answer's
    assert_same(
        MODULE,
        &defs,
        "main",
        &[Value::I64(3)],
        Some(&[NWord::I(3)]),
        false,
    );
}

/// The frame bound: the same loop over a hundred thousand hops answers
/// the same count on both tier states, and the compiled page runs the
/// whole chain inside the one seam frame (the small-stack pin in the
/// writer's own suite holds the structural half).
#[test]
fn tier_pair_self_tail_loop_runs_a_hundred_thousand_hops() {
    let defs = self_tail_loop();
    assert_tier_pair(
        MODULE,
        &defs,
        "main",
        &[Value::I64(100_000)],
        Some(&[NWord::I(100_000)]),
        &["sum", "main"],
    );
}

/// A callable-word pair: the entry mints the leaf's scalar fn word and
/// CALLS through it, the word-1 seam resolving the compiled entry from
/// the word's target.
#[test]
fn tier_pair_callable_word_answers_identically() {
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::Fn,  // 2: f
            SlotType::I64, // 3: r
            SlotType::I64, // 4: o0
            SlotType::I64, // 5: o1
        ],
        2,
        2,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kconst(2, 0),                  // 1: f = fn leaf
            mov(4, 0),                     // 2: stage x
            mov(5, 1),                     // 3: stage y
            Uop::Calls {
                callee_slot: 2,
                nargs: 2,
            }, // 4
            mov(3, 4),                     // 5: r = the answer
            ret(3),                        // 6
        ],
    );
    let defs = vec![wrap_leaf(), entry];
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(-2), Value::I64(9)],
        Some(&[NWord::I(91)]),
        // the entry compiles beside the leaf: the minted callable word
        // transits its Fn slot as raw bits and the CALLS resolves the
        // mint onto a pasted call
        &["leaf", "entry"],
    );
}

/// A loop pair: the covered leaf carries two slots across the back edge,
/// so the compiled page rides the pasted branches and the edge moves
/// both ways.
#[test]
fn tier_pair_loop_leaf_answers_identically() {
    let leaf = fix(
        "leaf",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: i
            SlotType::I64,  // 2: acc
            SlotType::I64,  // 3: one
            SlotType::Bool, // 4: t
            SlotType::I64,  // 5: tmp
            SlotType::I64,  // 6: o0
        ],
        1,
        1,
        vec![Pool::Int(0), Pool::Int(1)],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            kimm(1, 0),                    // 1: i = 0
            kimm(2, 0),                    // 2: acc = 0
            kimm(3, 1),                    // 3: one = 1
            Uop::LeI64 {
                dst: 4,
                lhs: 1,
                rhs: 0,
            }, // 4: head: t = i <= n
            Uop::JmpifNot { cond: 4, target: 9 }, // 5
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 1,
            }, // 6: acc += i
            Uop::WrapAddI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 7: i += one
            Uop::Jmp { target: 4 },        // 8: back edge
            mov(5, 2),                     // 9: tmp = acc
            ret(5),                        // 10
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: n
            SlotType::I64, // 1: r
            SlotType::I64, // 2: o0
        ],
        1,
        1,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(2, 0),                     // 1: stage n
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2
            mov(1, 2),                     // 3
            ret(1),                        // 4
        ],
    );
    let defs = vec![leaf, entry];
    for n in [0i64, 1, 10, 100] {
        assert_tier_pair(
            MODULE,
            &defs,
            "entry",
            &[Value::I64(n)],
            Some(&[NWord::I(n * (n + 1) / 2)]),
            &["leaf", "entry"],
        );
    }
}

/// An f64 pair: the covered leaf speaks the float stencils — arithmetic,
/// the i64-to-f64 conversion, the bit-structural equality, the partial
/// order, and branches over them.
#[test]
fn tier_pair_float_leaf_answers_identically() {
    let leaf = fix(
        "leaf",
        &[
            SlotType::F64,  // 0: a
            SlotType::F64,  // 1: b
            SlotType::F64,  // 2: g
            SlotType::I64,  // 3: i
            SlotType::F64,  // 4: h
            SlotType::Bool, // 5: t
            SlotType::F64,  // 6: nan
            SlotType::F64,  // 7: o0
            SlotType::F64,  // 8: o1
        ],
        2,
        2,
        vec![Pool::Float(f64::NAN), Pool::Int(2)],
        vec![
            Uop::Funcf { frame_slots: 9 }, // 0
            kconst(6, 0),                  // 1: nan
            kimm(3, 1),                    // 2: i = 2
            Uop::AddF64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: g = a+b
            Uop::DivF64 {
                dst: 2,
                lhs: 2,
                rhs: 2,
            }, // 4: g = g/g (= 1.0)
            Uop::EqF64 {
                dst: 5,
                lhs: 2,
                rhs: 2,
            }, // 5: bit-structural true
            Uop::JmpifNot {
                cond: 5,
                target: 10,
            }, // 6
            Uop::MulF64 {
                dst: 2,
                lhs: 2,
                rhs: 1,
            }, // 7: g = g*b
            Uop::CvtI2F { dst: 4, src: 3 }, // 8: h = (f64) i (2.0)
            Uop::Jmp { target: 11 },       // 9
            Uop::MulF64 {
                dst: 2,
                lhs: 1,
                rhs: 6,
            }, // 10: g = b*nan (unreached: t holds)
            Uop::LtF64 {
                dst: 5,
                lhs: 2,
                rhs: 6,
            }, // 11: g < nan -> false
            Uop::JmpifNot {
                cond: 5,
                target: 14,
            }, // 12
            ret(2),                        // 13: only if < held (never)
            kconst(2, 0),                  // 14: g = nan
            ret(2),                        // 15
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::F64, // 0: x
            SlotType::F64, // 1: y
            SlotType::F64, // 2: r
            SlotType::F64, // 3: o0
            SlotType::F64, // 4: o1
        ],
        2,
        2,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(3, 0),                     // 1
            mov(4, 1),                     // 2
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3
            mov(2, 3),                     // 4
            ret(2),                        // 5
        ],
    );
    let defs = vec![leaf, entry];
    // g = ((x+y)/(x+y)) * y = y; y < nan is false, so g becomes nan
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::F64(3.5), Value::F64(1.25)],
        Some(&[NWord::F(f64::NAN.to_bits())]),
        &["leaf", "entry"],
    );
}

/// A page-to-page chain pair: the uncovered root CALLs the covered
/// middle, whose own pasted call reaches the covered leaf — the chain
/// rides the host's native stack through two compiled pages before the
/// answer comes back to the interpreted frame.
#[test]
fn tier_pair_call_chain_answers_identically() {
    // the middle: computes over its arguments, calls the leaf on a
    // derived pair, and adds the leaf's answer back
    let mid = fix(
        "mid",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: t
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![Pool::Int(2), Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            kimm(2, 0),                    // 1: t = 2
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 0,
                rhs: 2,
            }, // 2: t = x + t
            mov(3, 2),                     // 3: stage t
            mov(4, 1),                     // 4: stage y
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: leaf(t, y)
            Uop::WrapAddI64 {
                dst: 3,
                lhs: 3,
                rhs: 0,
            }, // 6: the answer + x
            ret(3),                        // 7
        ],
    );
    // the root: an uncovered word keeps its descriptor interpreted, so
    // the drive enters the middle's page from the interpreter's own call
    // site
    let root = fix(
        "root",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![Pool::Callee("mid")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::ErrMark,                  // 1: the form the writer refuses
            mov(3, 0),                     // 2: stage x
            mov(4, 1),                     // 3: stage y
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4
            mov(2, 3),                     // 5
            ret(2),                        // 6
        ],
    );
    let defs = vec![wrap_leaf(), mid, root];
    // mid(3,5): t = 3+2 = 5; leaf(5,5) = (25+100)^5 = 120, 120 >= 100, so
    // 120+7 = 127; 127 + 3 = 130
    // mid(-2,9): t = 0; leaf(0,9) = 100^9 = 109, 109 >= 100, so 109+7 =
    // 116; 116 - 2 = 114
    assert_tier_pair(
        MODULE,
        &defs,
        "root",
        &[Value::I64(3), Value::I64(5)],
        Some(&[NWord::I(130)]),
        &["leaf", "mid"],
    );
    assert_tier_pair(
        MODULE,
        &defs,
        "root",
        &[Value::I64(-2), Value::I64(9)],
        Some(&[NWord::I(114)]),
        &["leaf", "mid"],
    );
}

/// A refusal-propagation pair: the leaf's uncovered word refuses it, so
/// the plain caller over it refuses too and nothing flips, while both
/// tier states answer the same drive.
#[test]
fn tier_pair_refused_callee_refuses_its_caller() {
    let uncovered = fix(
        "uncovered",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1: r = a + b
            Uop::ErrMark,                  // 2: the word the writer refuses
            ret(2),                        // 3
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![Pool::Callee("uncovered")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(3, 0),                     // 1
            mov(4, 1),                     // 2
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3
            mov(2, 3),                     // 4
            ret(2),                        // 5
        ],
    );
    let defs = vec![uncovered, entry];
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(3), Value::I64(5)],
        Some(&[NWord::I(8)]),
        &[],
    );
}

// ---- the trap pairs ----
//
// The writer's trap report path: a covered body traps inside its page
// exactly where the dispatcher traps it, and the drive's report must
// agree — the same trap, the same rendered position, frame for frame.
// The page's record names the trapping word's own pc and function, the
// call seam raises the trap, and the interpreter's call sites render
// the trapping function's frame where a pushed frame's report would.

/// Runs one fixture entry through both tier states and demands the same
/// trap and the same backtrace: the switch-off drive interprets
/// everything and traps in the dispatcher; the switch-on drive enters
/// the compiled page, the page traps, and the report must render
/// identically. `covered` names the functions whose descriptors flip.
fn assert_tier_trap_pair(
    module: &str,
    defs: &[FnFix],
    entry: &str,
    args: &[Value],
    covered: &[&str],
) {
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(record_module(module, defs))
        .expect("the fixture installs");
    let off_trap = off
        .run(module, entry, args)
        .expect_err("the switch-off drive traps");
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(record_module(module, defs))
        .expect("the fixture installs behind the switch");
    let version = on.registry().version(row).expect("the row is live");
    let compiled = ds_jit::word1::available();
    for def in defs {
        let flipped = version
            .functions()
            .iter()
            .find(|f| f.name == def.name)
            .expect("the fixture function is in the table")
            .entry
            .tier();
        let want = compiled && covered.contains(&def.name);
        assert_eq!(
            flipped,
            if want { Tier::Compiled } else { Tier::Interpreted },
            "{module}.{}: the descriptor's flip disagrees with the writer's coverage",
            def.name
        );
    }
    let on_trap = on
        .run(module, entry, args)
        .expect_err("the switch-on drive traps");
    assert_eq!(
        off_trap, on_trap,
        "{module}.{entry}: the tier states disagree on the trap"
    );
    assert_eq!(
        off.backtrace(),
        on.backtrace(),
        "{module}.{entry}: the tier states disagree on the trap's report"
    );
}

/// A leaf adding its two arguments, covered through the trap report
/// path; `entry` calls it with the staged pool pair.
fn overflow_pair(pool: Vec<Pool>) -> Vec<FnFix> {
    let boom = fix(
        "boom",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1: the trapping word
            ret(2),                        // 2
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: t
            SlotType::I64, // 1: o0
            SlotType::I64, // 2: o1
        ],
        0,
        2,
        pool,
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kimm(1, 0),                    // 1: o0
            kimm(2, 1),                    // 2: o1
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 3
            mov(0, 1),                     // 4
            ret(0),                        // 5
        ],
    );
    vec![boom, entry]
}

/// The checked add's overflow: the page traps and the report names the
/// same word's position the dispatcher's fused pair does.
#[test]
fn tier_pair_add_overflow_traps_identically() {
    let defs = overflow_pair(vec![
        Pool::Int(i64::MAX),
        Pool::Int(1),
        Pool::Callee("boom"),
    ]);
    assert_tier_trap_pair(MODULE, &defs, "entry", &[], &["boom", "entry"]);
}

/// A constant-load pair before the trapping word: the dispatcher fuses
/// the load and attributes the trap to the arith's own pc, the page's
/// record does the same, and the reports agree.
#[test]
fn tier_pair_fused_add_traps_identically() {
    let boom = fix(
        "boom",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: t
            SlotType::I64, // 2: r
        ],
        1,
        1,
        vec![Pool::Int(i64::MAX)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kimm(1, 0),                    // 1: t = MAX (the fused load)
            Uop::AddI64 {
                dst: 2,
                lhs: 1,
                rhs: 0,
            }, // 2: the fused arith traps at its own pc
            ret(2),                        // 3
        ],
    );
    let defs = vec![boom];
    assert_tier_trap_pair(MODULE, &defs, "boom", &[Value::I64(1)], &["boom"]);
}

/// The divide's two trap edges: the zero divide and the `MIN / -1`
/// overflow, each rendering the same position both tiers.
#[test]
fn tier_pair_div_traps_identically() {
    let boom = fix(
        "boom",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::DivI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            ret(2),                        // 2
        ],
    );
    let defs = vec![boom];
    assert_tier_trap_pair(MODULE, &defs, "boom", &[Value::I64(5), Value::I64(0)], &[
        "boom",
    ]);
    assert_tier_trap_pair(
        MODULE,
        &defs,
        "boom",
        &[Value::I64(i64::MIN), Value::I64(-1)],
        &["boom"],
    );
    // the remainder's overflow edge over the same operands
    let rem = fix(
        "rem",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::ModI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            ret(2),                        // 2
        ],
    );
    let defs = vec![rem];
    assert_tier_trap_pair(
        MODULE,
        &defs,
        "rem",
        &[Value::I64(i64::MIN), Value::I64(-1)],
        &["rem"],
    );
}

/// The shift's range edge: an amount past the bit width and a negative
/// one, both oversized the same way on both tiers.
#[test]
fn tier_pair_shift_traps_identically() {
    let boom = fix(
        "boom",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::ShlI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            ret(2),                        // 2
        ],
    );
    let defs = vec![boom];
    assert_tier_trap_pair(MODULE, &defs, "boom", &[Value::I64(1), Value::I64(64)], &[
        "boom",
    ]);
    assert_tier_trap_pair(MODULE, &defs, "boom", &[Value::I64(1), Value::I64(-3)], &[
        "boom",
    ]);
}

/// The f64-to-i64 conversion's range edge, read through a compiled
/// callee: a NaN and a magnitude past 2^63 on either sign trap, and the
/// in-range edges — -2^63 itself included — still answer. The drive's
/// raw overlay word keeps it interpreted, so its call enters the compiled
/// page.
#[test]
fn tier_pair_f2i_traps_identically() {
    let cvt = fix(
        "cvt",
        &[
            SlotType::F64, // 0: x
            SlotType::I64, // 1: r
        ],
        1,
        1,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 2 },  // 0
            Uop::CvtF2I { dst: 1, src: 0 }, // 1
            ret(1),                         // 2
        ],
    );
    let drive = fix(
        "drive",
        &[
            SlotType::F64, // 0: x
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: the overlay head: stages x, answers cvt's word
        ],
        1,
        1,
        vec![Pool::Callee("cvt")],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(2, 0),                     // 1: stage x
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: the compiled cvt page
            mov(1, 2),                     // 3: r = the answer
            ret(1),                        // 4
        ],
    );
    let defs = vec![cvt, drive];
    assert_tier_trap_pair(MODULE, &defs, "drive", &[Value::F64(f64::NAN)], &[
        "cvt", "drive",
    ]);
    assert_tier_trap_pair(
        MODULE,
        &defs,
        "drive",
        &[Value::F64(9_223_372_036_854_775_808.0)],
        &["cvt", "drive"],
    );
    // a negative magnitude past 2^63, and the next double below -2^63
    assert_tier_trap_pair(MODULE, &defs, "drive", &[Value::F64(-1e19)], &[
        "cvt", "drive",
    ]);
    assert_tier_trap_pair(
        MODULE,
        &defs,
        "drive",
        &[Value::F64(f64::from_bits(0xc3e0_0000_0000_0001))],
        &["cvt", "drive"],
    );
    // the in-range negative half converts: -1.5 and -1.0 truncate toward
    // zero, -2^62 exactly, and -2^63 is exactly i64::MIN
    assert_tier_pair(
        MODULE,
        &defs,
        "drive",
        &[Value::F64(-1.5)],
        Some(&[NWord::I(-1)]),
        &["cvt", "drive"],
    );
    assert_tier_pair(
        MODULE,
        &defs,
        "drive",
        &[Value::F64(-1.0)],
        Some(&[NWord::I(-1)]),
        &["cvt", "drive"],
    );
    assert_tier_pair(
        MODULE,
        &defs,
        "drive",
        &[Value::F64(-4_611_686_018_427_387_904.0)],
        Some(&[NWord::I(-4_611_686_018_427_387_904)]),
        &["cvt", "drive"],
    );
    assert_tier_pair(
        MODULE,
        &defs,
        "drive",
        &[Value::F64(-9_223_372_036_854_775_808.0)],
        Some(&[NWord::I(i64::MIN)]),
        &["cvt", "drive"],
    );
}

/// A three-page trap chain: the interpreter's frame calls a compiled page,
/// whose pasted call reaches a compiled middle page, whose own call
/// reaches the trapping leaf. `tail_entry` makes the root's site a tail
/// transfer, `tail_hop` the middle's. The record propagates verbatim, and
/// the chain the call boundaries record answers a frame per hop, so both
/// tiers render the innermost trap word followed by every caller's call
/// site.
fn trap_chain(tail_entry: bool, tail_hop: bool) -> Vec<FnFix> {
    let leaf = fix(
        "leaf",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1: the trapping word
            ret(2),                        // 2
        ],
    );
    let mid = fix(
        "mid",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: o0
            SlotType::I64, // 3: o1
        ],
        2,
        2,
        vec![Pool::Callee("leaf")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            mov(2, 0),                     // 1: stage x
            mov(3, 1),                     // 2: stage y
            if tail_hop {
                Uop::Callt {
                    callee: ConstIdx(0),
                    nargs: 2,
                } // 3: the leaf's page, reusing this frame
            } else {
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 2,
                } // 3: the leaf's page
            },
            ret(2), // 4
        ],
    );
    let top = fix(
        "top",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: o0
            SlotType::I64, // 3: o1
        ],
        2,
        2,
        vec![Pool::Callee("mid")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            mov(2, 0),                     // 1: stage x
            mov(3, 1),                     // 2: stage y
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3: the middle page's
            ret(2),                        // 4
        ],
    );
    // the root stays the drive's interpreted entry whatever its own flip:
    // a run entry always pushes its frame and drives it, and the chain the
    // report pins starts at the root's call site
    let root = fix(
        "root",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::I64, // 2: o0
            SlotType::I64, // 3: o1
        ],
        0,
        2,
        vec![Pool::Int(i64::MAX), Pool::Int(1), Pool::Callee("top")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            kimm(2, 0),                    // 1: o0 = MAX
            kimm(3, 1),                    // 2: o1 = 1
            if tail_entry {
                Uop::Callt {
                    callee: ConstIdx(2),
                    nargs: 2,
                } // 3: the top page, reusing this frame
            } else {
                Uop::Call {
                    callee: ConstIdx(2),
                    nargs: 2,
                } // 3: the top page
            },
            ret(2), // 4 (dead: the trap ends the drive)
        ],
    );
    vec![leaf, mid, top, root]
}

/// The plain three-page chain trap: one report row per compiled hop, each
/// at the position tier 1's push would have rendered.
#[test]
fn tier_pair_chain_trap_keeps_every_position() {
    let defs = trap_chain(false, false);
    assert_tier_trap_pair(MODULE, &defs, "root", &[], &["leaf", "mid", "top", "root"]);
}

/// The same chain entered by a tail site: the tail contract's reused frame
/// answers the top page's row with the tail chain grown once, and the hops
/// above it keep their own rows — the frames tier 1 pushes between the
/// reused frame and the trapping page.
#[test]
fn tier_pair_tail_chain_trap_keeps_the_middle_rows() {
    let defs = trap_chain(true, false);
    assert_tier_trap_pair(MODULE, &defs, "root", &[], &["leaf", "mid", "top", "root"]);
}

/// The same chain with the middle's hop a tail transfer: the leaf takes
/// the middle's frame, so the report renders the leaf's row where the
/// middle's stood — the trap record never moves (the transfer stages in the
/// middle's own array), and the rows above it are the plain hops'.
#[test]
fn tier_pair_interior_tail_hop_traps_identically() {
    let defs = trap_chain(false, true);
    assert_tier_trap_pair(MODULE, &defs, "root", &[], &["leaf", "mid", "top", "root"]);
}

/// Both sites tail-transferring: the drive's own frame carries the whole
/// chain, and the reported frames are the leaf's plus the entry the root
/// rendered.
#[test]
fn tier_pair_tail_entry_and_hop_trap_identically() {
    let defs = trap_chain(true, true);
    assert_tier_trap_pair(MODULE, &defs, "root", &[], &["leaf", "mid", "top", "root"]);
}

/// A self tail loop that traps at its base case: `f(n)` tail-calls itself
/// with `n-1` until zero, where the checked add overflows. The frame the
/// loop reuses carries every hop, so the report's elision count is the
/// hop count itself.
fn self_tail_trap() -> Vec<FnFix> {
    let f = fix(
        "f",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: one
            SlotType::I64,  // 2: zero
            SlotType::Bool, // 3: t
            SlotType::I64,  // 4: max
            SlotType::I64,  // 5: r
            SlotType::I64,  // 6: o0
        ],
        1,
        1,
        vec![
            Pool::Int(1),
            Pool::Int(0),
            Pool::Int(i64::MAX),
            Pool::Callee("f"),
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            kimm(1, 0),                    // 1: one = 1
            kimm(2, 1),                    // 2: zero = 0
            Uop::EqI64 {
                dst: 3,
                lhs: 0,
                rhs: 2,
            }, // 3: t = n == 0
            Uop::Jmpif { cond: 3, target: 9 }, // 4: the base case
            mov(6, 0),                     // 5: stage n
            Uop::SubI64 {
                dst: 6,
                lhs: 0,
                rhs: 1,
            }, // 6: n - 1
            Uop::Callt {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 7: f(n-1)
            ret(0),                        // 8 (dead: the tail transfer ends the frame)
            kimm(4, 2),                    // 9: max
            kimm(5, 0),                    // 10: one
            Uop::AddI64 {
                dst: 5,
                lhs: 4,
                rhs: 5,
            }, // 11: the trapping word
            ret(5),                        // 12
        ],
    );
    let main = fix(
        "main",
        &[SlotType::I64, SlotType::I64],
        1,
        1,
        vec![Pool::Callee("f")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            mov(1, 0),                     // 1: stage n
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2
            ret(1),                        // 3
        ],
    );
    vec![f, main]
}

/// A self tail loop's trap: the reused frame answers the hops it ran, so
/// the report's elision count is tier 1's own.
#[test]
fn tier_pair_self_tail_trap_counts_the_hops() {
    let defs = self_tail_trap();
    for n in [0i64, 5, 100] {
        assert_tier_trap_pair(MODULE, &defs, "main", &[Value::I64(n)], &["f", "main"]);
    }
}

/// The near-limit degradation: the value stack cannot take the report
/// frames a compiled chain's trap would push, so the compiled drive answers
/// the trapping leaf on the caller's own frame instead — the divergence the
/// compiled call chain already pays, since its pages never run the
/// per-entry limit the interpreted pushes would. Tier 1 refuses the
/// callee's push outright.
#[test]
fn the_report_degrades_to_the_caller_when_the_limit_refuses_it() {
    // a target without a stencil build runs the interpreted drive, which
    // the switch-off assertions below already pin
    if !ds_jit::word1::available() {
        return;
    }
    let defs = trap_chain(false, false);
    // the entry frame alone fills the whole limit, so the first report
    // frame can never be pushed
    let mut probe = Vm::new(ModuleRegistry::new());
    let row = probe
        .install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs");
    let limit = probe
        .registry()
        .version(row)
        .expect("the row is live")
        .functions()
        .iter()
        .find(|f| f.name == "root")
        .expect("root is in the table")
        .layout
        .frame_size() as usize;
    let mut off = Vm::with_limit(ModuleRegistry::new(), limit);
    off.install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs");
    let off_trap = off
        .run(MODULE, "root", &[])
        .expect_err("the switch-off drive traps");
    assert!(
        matches!(off_trap, Trap::StackOverflow { .. }),
        "tier 1 refuses the callee's frame"
    );
    let mut on = Vm::with_limit(ModuleRegistry::new(), limit);
    on.enable_tier2();
    on.install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs behind the switch");
    let on_trap = on
        .run(MODULE, "root", &[])
        .expect_err("the switch-on drive traps");
    assert_eq!(on_trap, Trap::IntegerOverflow, "the page's own trap stands");
    let frames = on.backtrace();
    assert_eq!(frames.len(), 1, "the report frames' pushes are refused");
    assert_eq!(frames[0].func, "root");
    assert_eq!(
        frames[0].pc,
        FramePc::At(CodePc(3)),
        "the caller's own call site answers"
    );
}

/// A tail site's page trap: the tail contract already closed the
/// caller's frame, so the report reuses it on both tiers — the frame
/// renames the trapping function, the tail chain grows once, and the
/// rendered rows agree.
#[test]
fn tier_pair_tail_trap_reuses_the_frame() {
    let boom = fix(
        "boom",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::I64, // 3: o0
            SlotType::I64, // 4: o1
        ],
        2,
        2,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1: the trapping word
            ret(2),                        // 2
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: o0
            SlotType::I64, // 3: o1
        ],
        2,
        2,
        vec![Pool::Callee("boom")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            mov(2, 0),                     // 1: stage a
            mov(3, 1),                     // 2: stage b
            Uop::Callt {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3: the tail transfer into the page
            ret(2),                        // 4 (dead)
        ],
    );
    let defs = vec![boom, entry];
    assert_tier_trap_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(i64::MAX), Value::I64(1)],
        &["boom", "entry"],
    );
}

/// The placed RC pair over a borrowed word: the count moves ride the
/// context's RC shims (the running fiber's own ledger rows, the heap face
/// tier 1 routes), the inc and the dec balance, and the body answers the
/// interpreted answer with the pair's page flipped.
#[test]
fn tier_pair_the_rc_pair_moves_counts_identically() {
    let defs = vec![fix_insts(
        "rcpair",
        &[SlotType::Ref, SlotType::I64],
        0,
        0,
        vec![Pool::Str("abc"), Pool::Int(7)],
        vec![
            Uop::Funcf { frame_slots: 2 }.into(), // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }
            .into(), // 1: the pinned canonical word
            Inst::Rc(RcOp::Inc { src: 0 }),       // 2: the count in
            Inst::Rc(RcOp::Dec { src: 0 }),       // 3: the count out
            kimm(1, 1).into(),                    // 4
            ret(1).into(),                        // 5
        ],
    )];
    assert_tier_pair(MODULE, &defs, "rcpair", &[], Some(&[NWord::I(7)]), &[
        "rcpair",
    ]);
}

/// The RC shim's failure across a page hop: a double dec of the pinned
/// word frees the object at the first dec and traps at the second — the
/// same UnknownObject, at the same word, with the same payload, both
/// tiers, the interpreted entry riding the compiled leaf's trap.
#[test]
fn tier_pair_an_rc_failure_traps_identically_across_the_hop() {
    let leaf = fix_insts(
        "rcboom",
        &[SlotType::Ref, SlotType::I64],
        0,
        0,
        vec![Pool::Str("dying"), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 2 }.into(), // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }
            .into(), // 1: the pin holds the only count
            Inst::Rc(RcOp::Dec { src: 0 }),       // 2: the pin's own count: freed
            Inst::Rc(RcOp::Dec { src: 0 }),       // 3: the freed id: UnknownObject
            kimm(1, 1).into(),                    // 4
            ret(1).into(),                        // 5
        ],
    );
    let entry = fix(
        "entry",
        &[SlotType::I64, SlotType::I64],
        0,
        1,
        vec![Pool::Callee("rcboom")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, /* 1: the callee's empty overlay floors its answer
                                            * kind to Raw */
            mov(0, 1), // 2
            // the dead fold re-types the answer register (the answer-kind
            // gate), and the trap fires inside the call, so tier 1 never
            // runs it
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 0,
            }, // 3
            ret(0), // 4
        ],
    );
    let defs = vec![leaf, entry];
    // both pages flip: the shim failure rides the page-to-page hop, the
    // take forwarding the kind and payload out of the callee's record
    assert_tier_trap_pair(MODULE, &defs, "entry", &[], &["rcboom", "entry"]);
}

/// An RC-bearing claiming body compiles: the load's claim enters the
/// ledger row, the page's placed pair dupes and releases it, and the
/// count arithmetic — acquire, inc, dec, the claim surviving at one —
/// runs identically on both tiers, the mixed page flipped.
#[test]
fn tier_pair_the_claiming_rc_body_compiles_and_answers_identically() {
    let defs = vec![fix_insts(
        "mixed",
        &[SlotType::Ref, SlotType::Ref, SlotType::I64],
        0,
        0,
        vec![Pool::Str("abc"), Pool::Str("abc"), Pool::Int(7)],
        vec![
            Uop::Funcf { frame_slots: 3 }.into(), // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }
            .into(), // 1: no count claim
            Uop::Kstr {
                dst: 1,
                kidx: ConstIdx(1),
            }
            .into(), // 2: the claim shape
            Inst::Rc(RcOp::Inc { src: 1 }),       // 3: the dup inc
            Inst::Rc(RcOp::Dec { src: 1 }),       // 4: the release, the claim surviving
            kimm(2, 2).into(),                    // 5
            ret(2).into(),                        // 6
        ],
    )];
    assert_tier_pair(MODULE, &defs, "mixed", &[], Some(&[NWord::I(7)]), &[
        "mixed",
    ]);
}

/// The Raw operand stays the interpreter's: the writer's gate refuses the
/// frame, and the runtime-typed read (a `Raw` slot's kind is a runtime
/// fact) moves the staged reference's count identically in both switch
/// states.
#[test]
fn tier_pair_a_raw_rc_operand_stays_interpreted() {
    let rawrc = fix_insts(
        "rawrc",
        &[SlotType::Raw, SlotType::I64],
        1,
        1,
        vec![Pool::Int(7)],
        vec![
            Uop::Funcf { frame_slots: 2 }.into(), // 0
            Inst::Rc(RcOp::Inc { src: 0 }),       // 1
            Inst::Rc(RcOp::Dec { src: 0 }),       // 2
            kimm(1, 0).into(),                    // 3
            ret(1).into(),                        // 4
        ],
    );
    let entry = fix(
        "entry",
        &[SlotType::Ref, SlotType::I64, SlotType::Raw],
        0,
        1,
        vec![Pool::Str("host"), Pool::Callee("rawrc")],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            mov(2, 0),                     // 2: the word into the Raw outgoing slot
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 3: the answer overlays the staged word
            ret(2),                        // 4
        ],
    );
    let defs = vec![rawrc, entry];
    assert_tier_pair(MODULE, &defs, "entry", &[], Some(&[NWord::I(7)]), &[]);
}

/// The two-operand concatenation through the compiled path: the shim
/// joins the borrowed words on the running store and the fresh row
/// compares equal to the same content borrowed whole — the produced
/// `Ref` answers exactly the interpreted arm's value, both switch
/// states, the concat page flipped.
#[test]
fn tier_pair_a_concat_compiles_and_answers_identically() {
    let defs = vec![fix(
        "cat",
        &[
            SlotType::Ref,  // 0: ab
            SlotType::Ref,  // 1: cd
            SlotType::Ref,  // 2: the produced row
            SlotType::Ref,  // 3: abcd borrowed whole
            SlotType::Bool, // 4: eq
        ],
        0,
        0,
        vec![Pool::Str("ab"), Pool::Str("cd"), Pool::Str("abcd")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::StrCat {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: the fresh row, the producer's claim
            Uop::KstrBorrow {
                dst: 3,
                kidx: ConstIdx(2),
            }, // 4
            Uop::EqStr {
                dst: 4,
                lhs: 2,
                rhs: 3,
            }, // 5: T
            ret(4),                        // 6
        ],
    )];
    assert_tier_pair(MODULE, &defs, "cat", &[], Some(&[NWord::B(true)]), &["cat"]);
}

/// A claiming operand compiles through the concatenation: the load's
/// claim enters the ledger row, the concat spends the produced row's own,
/// and both tier states answer identically — the claims draining at the
/// owner's death door, the same arithmetic either way.
#[test]
fn tier_pair_the_claiming_concat_body_compiles_and_answers_identically() {
    let defs = vec![fix(
        "mixed",
        &[
            SlotType::Ref, // 0: the claimed load
            SlotType::Ref, // 1: the borrowed load
            SlotType::Ref, // 2: the produced row
            SlotType::I64, // 3: the answer
        ],
        0,
        0,
        vec![Pool::Str("ab"), Pool::Str("cd"), Pool::Int(9)],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Kstr {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: the claim shape, the concat's first operand
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::StrCat {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3
            kimm(3, 2),                    // 4
            ret(3),                        // 5
        ],
    )];
    assert_tier_pair(MODULE, &defs, "mixed", &[], Some(&[NWord::I(9)]), &[
        "mixed",
    ]);
}

/// The concat shim's failure across a page hop: the borrowed pin decs
/// away (the object frees while the second operand holds another id) and
/// the concatenation reads the freed word — the same UnknownObject, at
/// the same word, with the same payload, both tiers, the interpreted
/// entry riding the compiled leaf's trap.
#[test]
fn tier_pair_a_concat_failure_traps_identically_across_the_hop() {
    let leaf = fix_insts(
        "catboom",
        &[SlotType::Ref, SlotType::Ref, SlotType::Ref, SlotType::I64],
        0,
        0,
        vec![Pool::Str("dying"), Pool::Str("x"), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 4 }.into(), // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }
            .into(), // 1: the pin holds the only count
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }
            .into(), // 2: the second operand, a different id
            Inst::Rc(RcOp::Dec { src: 0 }),       // 3: the pin's own count: freed
            Uop::StrCat {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }
            .into(), // 4: the freed word: UnknownObject
            kimm(3, 2).into(),                    // 5
            ret(3).into(),                        // 6
        ],
    );
    let entry = fix(
        "entry",
        &[SlotType::I64, SlotType::I64],
        0,
        1,
        vec![Pool::Callee("catboom")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, /* 1: the callee's empty overlay floors its answer
                                            * kind to Raw */
            mov(0, 1), // 2
            // the dead fold retypes the answer register: a return naming
            // the raw word refuses at the writer (the answer-kind gate),
            // and the trap fires inside the call, so tier 1 never runs it
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 0,
            }, // 3
            ret(0), // 4
        ],
    );
    let defs = vec![leaf, entry];
    // both pages flip: the shim failure rides the page-to-page hop, the
    // take forwarding the kind and payload out of the callee's record
    assert_tier_trap_pair(MODULE, &defs, "entry", &[], &["catboom", "entry"]);
}

// ---- the arena bracket legs ----
//
// The mark/restore pair and the designated concat ride the page through
// the ctx face's arena word: the mark and the restore paste as checked
// calling stencils, the arena concat and the mixed-domain join call out
// through the parked window, and the interpreter's own arms answer the
// same per-value semantics — the differential's bump buffer the fiber
// arena's model, every answer compared as raw bits.

/// The bracket's lifecycle across the hop: the mark answers the bump
/// cursor, the designated concat grows past it, the paired restore
/// rewinds, and the mark's own cursor word crosses the page boundary as
/// an i64 raw word. Two hops in a row answer the same cursor — the
/// first leaf's bracket closed the arena byte-identical, so the second
/// hop's mark names the same position — and the entry compares the two
/// answers over the page-to-page window.
#[test]
fn tier_pair_the_bracket_returns_the_bump_cursor_across_the_hop() {
    let leaf = fix(
        "cursor_of",
        &[
            SlotType::Ref, // 0: ab
            SlotType::Ref, // 1: cd
            SlotType::Ref, // 2: the arena word
            SlotType::I64, // 3: the mark
        ],
        0,
        0,
        vec![Pool::Str("ab"), Pool::Str("cd")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::ArenaMark { dst: 3 },     // 3: the cursor word, i64 raw bits
            Uop::StrCatArena {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 4: "abcd" at the bump position
            Uop::ArenaRestore { src: 3 },  // 5: the rewind reclaims it
            ret(3),                        // 6: the mark's cursor
        ],
    );
    let entry = fix(
        "hop",
        &[
            SlotType::I64,  // 0: the first cursor
            SlotType::I64,  // 1: the second cursor
            SlotType::Bool, // 2: eq
            SlotType::Raw,  // 3: the overlay head
        ],
        0,
        1,
        vec![Pool::Callee("cursor_of")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1
            mov(0, 3),                     // 2
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 3
            mov(1, 3),                     // 4
            Uop::EqI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 5: the bracket closed byte-identical
            ret(2),                        // 6
        ],
    );
    let defs = vec![leaf, entry];
    assert_same(MODULE, &defs, "hop", &[], Some(&[NWord::B(true)]), false);
    assert_tier_pair(MODULE, &defs, "hop", &[], Some(&[NWord::B(true)]), &[
        "cursor_of",
        "hop",
    ]);
}

/// The mixed-domain join over the bracket word: the arena concat's
/// handle feeds a plain STRCAT operand, the site's window carrying its
/// domain bit, and the interpreter's mixed arm runs on both tiers —
/// the contents read through both string domains, the joined text a
/// counted store row that survives the bracket's restore.
#[test]
fn tier_pair_the_mixed_domain_join_rides_the_bracket_word() {
    let leaf = fix(
        "mixed_join",
        &[
            SlotType::Ref,  // 0: ab
            SlotType::Ref,  // 1: cd
            SlotType::Ref,  // 2: the arena word
            SlotType::Ref,  // 3: the joined store row
            SlotType::Ref,  // 4: ef
            SlotType::Ref,  // 5: abcdef borrowed whole
            SlotType::Bool, // 6: eq
            SlotType::I64,  // 7: the mark
        ],
        0,
        0,
        vec![
            Pool::Str("ab"),
            Pool::Str("cd"),
            Pool::Str("ef"),
            Pool::Str("abcdef"),
        ],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::ArenaMark { dst: 7 },     // 3
            Uop::StrCatArena {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 4: "abcd" in the arena
            Uop::KstrBorrow {
                dst: 4,
                kidx: ConstIdx(2),
            }, // 5
            Uop::StrCat {
                dst: 3,
                lhs: 2,
                rhs: 4,
            }, // 6: the mixed join, a counted store row
            Uop::ArenaRestore { src: 7 },  // 7: the rewind, the row survives
            Uop::KstrBorrow {
                dst: 5,
                kidx: ConstIdx(3),
            }, // 8
            Uop::EqStr {
                dst: 6,
                lhs: 3,
                rhs: 5,
            }, // 9: the join's content
            ret(6),                        // 10
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::Bool, // 0: the leaf's answer
            SlotType::Bool, // 1: the borrowed true
            SlotType::Bool, // 2: eq
            SlotType::Raw,  // 3: the overlay head
        ],
        0,
        1,
        vec![Pool::Callee("mixed_join"), Pool::Bool(true)],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1
            mov(0, 3),                     // 2
            kconst(1, 1),                  // 3: the true the answer names
            Uop::EqBool {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 4: the join's own verdict, retyped
            ret(2),                        // 5
        ],
    );
    let defs = vec![leaf, entry];
    assert_same(MODULE, &defs, "entry", &[], Some(&[NWord::B(true)]), false);
    assert_tier_pair(MODULE, &defs, "entry", &[], Some(&[NWord::B(true)]), &[
        "mixed_join",
        "entry",
    ]);
}

/// The bracket's trap arm across the hop: the restore truncates the
/// designated word's bytes back out of the arena, and the next read of
/// that dangling handle — a mixed join's operand read — traps the same
/// `ArenaHandle` misuse, same payload, frame for frame, the interpreted
/// entry riding the compiled leaf's report.
#[test]
fn tier_pair_a_truncated_arena_word_traps_identically_across_the_hop() {
    let leaf = fix(
        "stale_read",
        &[
            SlotType::Ref, // 0: ab
            SlotType::Ref, // 1: cd
            SlotType::Ref, // 2: the arena word, truncated by the restore
            SlotType::Ref, // 3: ef
            SlotType::Ref, // 4: the join's answer, never reached
            SlotType::I64, // 5: the mark
        ],
        0,
        0,
        vec![Pool::Str("ab"), Pool::Str("cd"), Pool::Str("ef")],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::ArenaMark { dst: 5 },     // 3
            Uop::StrCatArena {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 4: "abcd" at the bump position
            Uop::ArenaRestore { src: 5 },  // 5: the rewind truncates the range
            Uop::KstrBorrow {
                dst: 3,
                kidx: ConstIdx(2),
            }, // 6
            Uop::StrCat {
                dst: 4,
                lhs: 2,
                rhs: 3,
            }, // 7: the dangling read: ArenaHandle
            ret(4),                        // 8: never reached
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::Bool, // 0: the eq the answer folds into
            SlotType::Raw,  // 1: the overlay head the Ref answer lands on
        ],
        0,
        1,
        vec![Pool::Callee("stale_read")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: the callee's ret slot spells the Ref answer
            // the eq reads the Ref answer register; the trap fires inside
            // the call, so tier 1 never runs it
            Uop::EqStr {
                dst: 0,
                lhs: 1,
                rhs: 1,
            }, // 2: the self-eq folds the typed word
            ret(0), // 3
        ],
    );
    let defs = vec![leaf, entry];
    // both pages flip: the shim's operand read rides the page-to-page
    // hop, the take forwarding the kind and payload out of the record
    assert_tier_trap_pair(MODULE, &defs, "entry", &[], &["stale_read", "entry"]);
}

// ---- the native call-out legs ----
//
// The covered builtin rows ride the context's per-row shim slots: the
// writer pastes the call-out stencil, the shim runs the same body fn the
// interpreted CALL arm runs, and the answer words land in the overlay
// slots. Every leg is a tier pair: the switch-off drive interprets the
// call, the switch-on drive enters a page whose stencil calls out, and
// the answers must agree.

/// A scalar-total leaf pair: the f64 answer word rides the shim's span
/// base, the i64-to-f64 conversion rides its bits. The `Ref`-parameter
/// leg rides `str_byte_len` over a staged reference word — the seam
/// stages the owner-stamped raw word the relaxation admits.
fn native_scalar_defs() -> Vec<FnFix> {
    let float_leaf = fix(
        "sqrt_of",
        &[SlotType::F64, SlotType::Raw],
        1,
        1,
        vec![Pool::Builtin(rows::SQRT)],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            mov(1, 0),                     // 1: x -> the overlay head
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: sqrt, the answer overlays the head
            ret(1),                        // 3
        ],
    );
    let to_float = fix(
        "float_of",
        &[SlotType::I64, SlotType::Raw],
        1,
        1,
        vec![Pool::Builtin(rows::TO_FLOAT)],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            mov(1, 0),                     // 1
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2
            ret(1),                        // 3
        ],
    );
    // a `Ref`-kind parameter slot compiles: the seam stages the word, the
    // covered row reads it
    let byte_len = fix(
        "blen",
        &[SlotType::Ref, SlotType::Raw],
        1,
        1,
        vec![Pool::Builtin(rows::STR_BYTE_LEN)],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            mov(1, 0),                     // 1
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2
            ret(1),                        // 3
        ],
    );
    // the caller builds a real string and hands the word across the page
    // hop: the construction's list answers no count read and the
    // concatenation's owned row rides the ledger
    let str_pair = fix(
        "strpair",
        &[
            SlotType::Ref, // 0: the borrowed word
            SlotType::I64, // 1: the answer
            SlotType::Raw, // 2: overlay head
        ],
        0,
        1,
        vec![
            Pool::Str("abcde"),   // 0
            Pool::Callee("blen"), // 1
            Pool::Int(0),         // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: the pinned canonical word
            mov(2, 0),                     // 2: stage the word
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, /* 3: blen over the page hop, the answer over the Raw
                                            * head */
            mov(1, 2),  // 4: the typed local takes the word
            kimm(2, 2), // 5: the zero word
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 2,
            }, // 6: the fold re-types the answer register (the gate)
            ret(1),     // 7
        ],
    );
    vec![float_leaf, to_float, byte_len, str_pair]
}

#[test]
fn tier_pair_scalar_and_ref_parameter_natives_answer_identically() {
    let defs = native_scalar_defs();
    assert_tier_pair(
        MODULE,
        &defs,
        "sqrt_of",
        &[Value::F64(4.0)],
        Some(&[NWord::F(2.0f64.to_bits())]),
        &["sqrt_of", "float_of", "blen", "strpair"],
    );
    assert_tier_pair(
        MODULE,
        &defs,
        "float_of",
        &[Value::I64(9)],
        Some(&[NWord::F(9.0f64.to_bits())]),
        &["sqrt_of", "float_of", "blen", "strpair"],
    );
    // the caller's page hops into the `Ref`-parameter callee's page: both
    // flip, the staged word rides the seam and the call boundary
    assert_tier_pair(MODULE, &defs, "strpair", &[], Some(&[NWord::I(5)]), &[
        "sqrt_of", "float_of", "blen", "strpair",
    ]);
}

/// A ref-answer leg: the empty list's construction and the owned
/// concatenation both answer owned `Ref` words, the content walk's bool
/// and the byte length fold them into one scalar.
fn native_ref_answer_defs() -> FnFix {
    fix(
        "refpair",
        &[
            SlotType::Ref,  // 0: a
            SlotType::Ref,  // 1: b
            SlotType::Ref,  // 2: s
            SlotType::Ref,  // 3: s2
            SlotType::Bool, // 4: t
            SlotType::I64,  // 5: n
            SlotType::Raw,  // 6: overlay head
            SlotType::Raw,  // 7
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),     // 0
            Pool::Builtin(rows::LIST_EQ),      // 1
            Pool::Builtin(rows::STR_CONCAT),   // 2
            Pool::Builtin(rows::STR_BYTE_LEN), // 3
            Pool::Str("abc"),                  // 4
            Pool::Str("de"),                   // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: the empty list
            mov(0, 6),                     // 2: a
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 3
            mov(1, 6),                     // 4: b
            mov(6, 0),                     // 5: stage a
            mov(7, 1),                     // 6: stage b
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 7: list_eq -> bool
            mov(4, 6),                     // 8: t
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(4),
            }, // 9: "abc"
            Uop::KstrBorrow {
                dst: 3,
                kidx: ConstIdx(5),
            }, // 10: "de"
            mov(6, 2),                     // 11
            mov(7, 3),                     // 12
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 13: the owned concatenation
            mov(2, 6),                     // 14: s
            mov(6, 2),                     // 15
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 16: 5
            mov(5, 6),                     // 17: n
            mov(6, 5),                     // 18
            ret(6),                        // 19
        ],
    )
}

#[test]
fn tier_pair_ref_answer_natives_answer_identically() {
    assert_tier_pair(
        MODULE,
        &[native_ref_answer_defs()],
        "refpair",
        &[],
        Some(&[NWord::I(5)]),
        &["refpair"],
    );
}

#[test]
fn tier_pair_borrowed_span_answers_identically() {
    // the span leg: the maker builds a two-word box interpreted-side, the
    // reader's page calls `box_read` over the solved span, the words fold
    let maker = fix_insts(
        "maker",
        &[SlotType::I64, SlotType::Raw, SlotType::Raw, SlotType::I64],
        0,
        3,
        vec![
            Pool::Builtin(ds_abi::native::BUILTIN_BOX_NEW), // 0
            Pool::Int(7),                                   // 1
            Pool::Int(9),                                   // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }.into(), // 0
            kimm(1, 1).into(),                    // 1: 7 into the overlay head
            kimm(2, 2).into(),                    // 2: 9
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }
            .into(), // 3: the box (the dispatcher mints the hook)
            ret(1).into(),                        // 4
        ],
    );
    let reader = fix(
        "reader",
        &[SlotType::Ref, SlotType::Raw, SlotType::Raw],
        1,
        2,
        vec![Pool::NativeCallBuiltin(rows::BOX_READ, &[
            SlotType::I64,
            SlotType::I64,
        ])],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1: b -> the overlay head
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: the two borrowed words overlay the head
            Uop::AddI64 {
                dst: 2,
                lhs: 1,
                rhs: 2,
            }, // 3: 7 + 9
            ret(2),                        // 4
        ],
    );
    let main = fix(
        "main",
        &[SlotType::Raw, SlotType::Raw],
        0,
        2,
        vec![
            Pool::Callee("maker"),  // 0
            Pool::Callee("reader"), // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: the box word overlays the head
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 2: the reader's page answers 16
            ret(0),                        // 3
        ],
    );
    assert_tier_pair(
        MODULE,
        &[maker, reader, main],
        "main",
        &[],
        Some(&[NWord::I(16)]),
        &["reader"],
    );
}

/// The native trap's record path: a covered row's body refusing over a
/// corrupted word rides the record like the checked arithmetic — the
/// kind, the call site's stream pc, and the function's index surface
/// through the page's report exactly where tier 1's dispatch answers.
#[test]
fn tier_pair_a_native_trap_rides_the_record() {
    let trapper = fix(
        "trapper",
        &[SlotType::Ref, SlotType::Raw],
        1,
        1,
        vec![Pool::Builtin(rows::STR_BYTE_LEN)],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            mov(1, 0),                     // 1
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: the bogus word
            ret(1),                        // 3
        ],
    );
    // an owner the fiber pool never held routes the same refusal face
    // both tiers run
    let bogus = Value::Ref(RefId::new(FiberId(u32::MAX - 1), 999));
    assert_tier_trap_pair(MODULE, &[trapper], "trapper", &[bogus], &["trapper"]);
}
// The mutation-row call-out pins: the 170 trigger's shape, the
// construction push's free leg, the owned element's count hand-off, and
// the hook fact mint through the compiled call.

/// The 170 trigger's shape: one member push loop compiling end to end.
/// The receiver crosses the page hop as a `Ref` parameter, the loop's
/// pushes ride the span call-out (the staged span parks into the window:
/// the receiver, the element, and the kinds word trailing them), the back
/// edge rides the stop door, and the pushed contents read back through
/// the covered list equality against the literal the construction push
/// builds in the same page — the free leg beside the trigger.
#[test]
fn tier_pair_a_member_push_loop_compiles_end_to_end() {
    let push_loop = fix_insts(
        "push_loop",
        &[
            SlotType::Ref,  // 0: xs
            SlotType::I64,  // 1: n
            SlotType::I64,  // 2: i
            SlotType::Bool, // 3: t
            SlotType::Ref,  // 4: lit
            SlotType::Bool, // 5: eq
            SlotType::Raw,  // 6: overlay head
            SlotType::Raw,  // 7
        ],
        2,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),         // 0
            Pool::Builtin(rows::LIST_PUSH),        // 1
            Pool::Builtin(rows::LIST_PUSH_UNIQUE), // 2
            Pool::Builtin(rows::LIST_EQ),          // 3
            Pool::Int(0),                          // 4
            Pool::Int(1),                          // 5
            Pool::Int(2),                          // 6
        ],
        vec![
            Uop::Funcf { frame_slots: 8 }.into(), // 0
            kimm(2, 4).into(),                    // 1: i = 0
            Uop::LtI64 {
                dst: 3,
                lhs: 2,
                rhs: 1,
            }
            .into(), // 2
            Uop::JmpifNot {
                cond: 3,
                target: 11,
            }
            .into(), // 3
            mov(6, 0).into(),                     // 4: stage xs
            mov(7, 2).into(),                     // 5: stage the element
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }
            .into(), // 6: push
            mov(0, 6).into(),                     // 7: xs = the answer
            kimm(7, 5).into(),                    // 8
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 7,
            }
            .into(), // 9: i += 1
            Uop::Jmp { target: 2 }.into(),        // 10: the back edge
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }
            .into(), // 11: the literal
            mov(4, 6).into(),                     // 12
            mov(6, 4).into(),                     // 13
            kimm(7, 4).into(),                    // 14: the element 0
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 15: push_unique
            mov(4, 6).into(),                     // 16
            mov(6, 4).into(),                     // 17
            kimm(7, 5).into(),                    // 18: the element 1
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 19
            mov(4, 6).into(),                     // 20
            mov(6, 4).into(),                     // 21
            kimm(7, 6).into(),                    // 22: the element 2
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 23
            mov(4, 6).into(),                     // 24
            mov(6, 0).into(),                     // 25: stage xs
            mov(7, 4).into(),                     // 26: stage the literal
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 2,
            }
            .into(), // 27: list_eq
            mov(5, 6).into(),                     // 28
            Inst::Rc(RcOp::Dec { src: 0 }),       // 29: the receiver's death
            ret(5).into(),                        // 30
        ],
    );
    let entry = fix_insts(
        "entry",
        &[
            SlotType::Ref,  // 0: xs
            SlotType::Bool, // 1: eq
            SlotType::Raw,  // 2: overlay head
            SlotType::Raw,  // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW), // 0
            Pool::Callee("push_loop"),     // 1
            Pool::Int(3),                  // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }.into(), // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }
            .into(), // 1: the newborn list
            mov(0, 2).into(),                     // 2
            mov(2, 0).into(),                     // 3: stage xs
            kimm(3, 2).into(),                    // 4: n = 3
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }
            .into(), /* 5: the loop, the answer over a Raw overlay
                                                   * head */
            mov(1, 2).into(), // 6
            // the bool re-types the answer register: a return naming the
            // raw word refuses at the writer (the answer-kind gate)
            Uop::EqBool {
                dst: 1,
                lhs: 1,
                rhs: 1,
            }
            .into(), // 7
            Inst::Rc(RcOp::Dec { src: 0 }), // 8: the entry's receiver dies
            ret(1).into(),                  // 9
        ],
    );
    let defs = vec![push_loop, entry];
    assert_tier_pair(MODULE, &defs, "entry", &[], Some(&[NWord::B(true)]), &[
        "push_loop",
        "entry",
    ]);
}

/// The owned element's count hand-off observable through the page: the
/// concatenation's fresh row (its claim the producer's own) pushes onto a
/// member-built list, the staged word's flush dec rides the page's RC
/// shim after the call-out, and the contents read back through the
/// covered list equality against the literal's own fresh row — the same
/// acquire, flush, and release shape both tiers run.
#[test]
fn tier_pair_an_owned_element_push_moves_its_count_through_the_page() {
    let defs = vec![fix_insts(
        "owned_push",
        &[
            SlotType::Ref,  // 0: the first borrow
            SlotType::Ref,  // 1: the second borrow
            SlotType::Ref,  // 2: the fresh row
            SlotType::Ref,  // 3: x
            SlotType::Ref,  // 4: y
            SlotType::Bool, // 5: eq
            SlotType::Raw,  // 6: overlay head
            SlotType::Raw,  // 7
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::STR_CONCAT),       // 0
            Pool::Builtin(rows::LIST_NEW),         // 1
            Pool::Builtin(rows::LIST_PUSH),        // 2
            Pool::Builtin(rows::LIST_PUSH_UNIQUE), // 3
            Pool::Builtin(rows::LIST_EQ),          // 4
            Pool::Str("ab"),                       // 5
            Pool::Str("cd"),                       // 6
        ],
        vec![
            Uop::Funcf { frame_slots: 8 }.into(), // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(5),
            }
            .into(), // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(6),
            }
            .into(), // 2
            Uop::StrCat {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }
            .into(), // 3: the fresh row
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 0,
            }
            .into(), // 4: x = new
            mov(3, 6).into(),                     // 5
            mov(6, 3).into(),                     // 6: stage x
            mov(7, 2).into(),                     // 7: stage the fresh row
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 8: the push
            mov(3, 6).into(),                     // 9
            Inst::Rc(RcOp::Dec { src: 2 }),       // 10: the flush dec
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 0,
            }
            .into(), // 11: y = new
            mov(4, 6).into(),                     // 12
            mov(6, 4).into(),                     // 13: stage y
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(5),
            }
            .into(), // 14
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(6),
            }
            .into(), // 15
            Uop::StrCat {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }
            .into(), // 16
            mov(7, 2).into(),                     // 17: stage the fresh row
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 2,
            }
            .into(), // 18: push_unique
            mov(4, 6).into(),                     // 19
            Inst::Rc(RcOp::Dec { src: 2 }),       // 20: the flush dec
            mov(6, 3).into(),                     // 21: stage x
            mov(7, 4).into(),                     // 22: stage y
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 2,
            }
            .into(), // 23: list_eq
            mov(5, 6).into(),                     // 24
            Inst::Rc(RcOp::Dec { src: 3 }),       // 25: x's death
            Inst::Rc(RcOp::Dec { src: 4 }),       // 26: y's death
            ret(5).into(),                        // 27
        ],
    )];
    assert_tier_pair(
        MODULE,
        &defs,
        "owned_push",
        &[],
        Some(&[NWord::B(true)]),
        &["owned_push"],
    );
}

/// The RC pair's death face, observable where a balanced pair hides: the
/// page's own flush dec drives the fresh row's only count to zero (the
/// row dies inside the page), and the inc that follows refuses on both
/// tiers — the same unknown-object trap over the same id and the same
/// report. A skipped compiled count move leaves the row alive and the
/// inc answering, so the parity pins the compiled shims' movement, not
/// just their silence.
#[test]
fn tier_pair_a_pages_dec_to_death_refuses_the_late_inc() {
    let deather = fix_insts(
        "deather",
        &[
            SlotType::Ref, // 0: the first borrow
            SlotType::Ref, // 1: the second borrow
            SlotType::Ref, // 2: the fresh row
        ],
        0,
        0,
        vec![Pool::Str("ab"), Pool::Str("cd")],
        vec![
            Uop::Funcf { frame_slots: 3 }.into(), // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }
            .into(), // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }
            .into(), // 2
            Uop::StrCat {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }
            .into(), // 3: the fresh row, its one count
            Inst::Rc(RcOp::Dec { src: 2 }),       // 4: the death inside the page
            Inst::Rc(RcOp::Inc { src: 2 }),       // 5: the late inc, refused
            ret(0).into(),                        // 6 (dead: the inc trapped)
        ],
    );
    assert_tier_trap_pair(MODULE, &[deather], "deather", &[], &["deather"]);
}

/// The hook fact mint through the compiled span call-out: the push stages
/// the flat stamp trailing the element span, the shim mints against the
/// context's version and module faces (the calling frame's own context
/// exactly), and the element's death at the list's release fires the
/// minted hook. The hook's body calls the byte-length row over its scalar
/// element, whose staged-kind refusal traps the drive at the fire — the
/// trap parity across the tiers proving the mint resolved the same hook
/// body, and the no-trap control run beside it proving the trap came from
/// the hook the mint named, not from the machinery.
#[test]
fn tier_pair_a_push_mints_its_hook_fact_through_the_page() {
    // the control hook: it answers without reading its span, so the fire
    // runs clean and the drive answers the entry's own word
    let quiet = fix(
        "hook",
        &[SlotType::I64, SlotType::Bool, SlotType::Raw],
        1,
        1,
        vec![Pool::Bool(false)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::Kconst {
                dst: 1,
                kidx: ConstIdx(0),
            }, // 1
            Uop::Ret { src: 1 },           // 2
        ],
    );
    // the sounding hook: the byte-length row over the scalar element
    // refuses the staged kind, and the trap rides the fire out
    let loud = fix(
        "hook",
        &[SlotType::I64, SlotType::Bool, SlotType::Raw],
        1,
        1,
        vec![Pool::Builtin(rows::STR_BYTE_LEN), Pool::Bool(false)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(2, 0),                     // 1: stage the element word
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: the kind refusal
            Uop::Kconst {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 3
            Uop::Ret { src: 1 },           // 4
        ],
    );
    // the pusher: the compiled page whose span push mints the fact and
    // whose dec releases the list inside the page, so the fire queues
    // before the page returns
    let entry_for = |_hook_row: usize| {
        fix_insts(
            "pusher",
            &[
                SlotType::Ref,  // 0: l
                SlotType::Bool, // 1: r
                SlotType::Raw,  // 2: overlay head
                SlotType::Raw,  // 3
                SlotType::Raw,  // 4
                SlotType::Raw,  // 5: the stamp tag
            ],
            0,
            4,
            vec![
                Pool::Builtin(rows::LIST_NEW),  // 0
                Pool::Builtin(rows::LIST_PUSH), // 1
                Pool::Int(5),                   // 2: the element
                Pool::Int(1),                   // 3: the mint's index word: the hook's row
                Pool::Bool(true),               // 4
            ],
            vec![
                Uop::Funcf { frame_slots: 6 }.into(), // 0
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 0,
                }
                .into(), // 1: the list
                mov(0, 2).into(),                     // 2
                mov(2, 0).into(),                     // 3: stage the receiver
                kimm(3, 2).into(),                    // 4: the element 5
                kimm(4, 3).into(),                    // 5: the mint's index word
                Uop::TagNew {
                    dst: 5,
                    tag: ds_abi::native::HOOK_STAMP,
                }
                .into(), // 6: the stamp
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 4,
                }
                .into(), // 7: the span push
                Inst::Rc(RcOp::Dec { src: 0 }),       // 8: the replaced word's count dies
                mov(0, 2).into(),                     // 9: l = the answer (adopted)
                Inst::Rc(RcOp::Dec { src: 0 }),       // 10: the list dies: the fire queues
                Uop::Kconst {
                    dst: 1,
                    kidx: ConstIdx(4),
                }
                .into(), // 11
                Uop::Ret { src: 1 }.into(),           // 12
            ],
        )
    };
    // the boundary leaf: the interpreted caller's one call after the page,
    // whose dispatch boundary drains the queued fire mid-run
    let leaf = || {
        fix(
            "leaf",
            &[SlotType::Bool],
            0,
            0,
            vec![Pool::Bool(true)],
            vec![
                Uop::Funcf { frame_slots: 1 }, // 0
                Uop::Kconst {
                    dst: 0,
                    kidx: ConstIdx(0),
                }, // 1
                Uop::Ret { src: 0 },           // 2
            ],
        )
    };
    // the root: the pusher's page, then the boundary call
    let main = || {
        fix_insts(
            "main",
            &[
                SlotType::Bool, // 0: r
                SlotType::Raw,  // 1: overlay head
            ],
            0,
            1,
            vec![
                Pool::Callee("pusher"), // 0
                Pool::Callee("leaf"),   // 1
            ],
            vec![
                Uop::Funcf { frame_slots: 2 }.into(), // 0
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 0,
                }
                .into(), // 1: the page
                mov(0, 1).into(),                     // 2
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 0,
                }
                .into(), // 3: the boundary
                mov(0, 1).into(),                     // 4
                ret(0).into(),                        // 5
            ],
        )
    };
    let quiet_defs = vec![entry_for(1), quiet, leaf(), main()];
    let loud_defs = vec![entry_for(1), loud, leaf(), main()];
    let run = |defs: &[FnFix], tier2: bool| -> Result<FrameAnswer, Trap> {
        let mut reg = ModuleRegistry::new();
        reg.install_native(
            ds_vm::native::BUILTIN_MODULE,
            ds_vm::native::builtin_module(),
        );
        let mut vm = Vm::new(reg);
        if tier2 {
            vm.enable_tier2();
        }
        let row = vm
            .install_dsmod(record_module("hookmint", defs))
            .expect("the fixture installs");
        let version = vm.registry().version(row).expect("the row is live");
        if tier2 && ds_jit::word1::available() {
            assert_eq!(
                version.functions()[0].entry.tier(),
                Tier::Compiled,
                "the mint's page flips: the span push compiles"
            );
        }
        vm.run("hookmint", "main", &[])
    };
    // the mint's page flips and the quiet fire answers clean on both tiers
    let quiet_off = run(&quiet_defs, false);
    let quiet_on = run(&quiet_defs, true);
    assert_eq!(
        vm_words(&quiet_off.expect("the quiet fire runs clean")),
        vm_words(&quiet_on.expect("the quiet fire runs clean")),
        "the quiet mint disagrees across the tiers"
    );
    // the loud fire's trap rides the minted identity out on both tiers
    let loud_off = run(&loud_defs, false);
    let loud_on = run(&loud_defs, true);
    assert!(
        loud_off.is_err() && loud_on.is_err(),
        "the minted hook's refusal surfaced on both tiers: {loud_off:?} vs {loud_on:?}"
    );
}

// The count-door pins (card 170's JIT half): where the member push's
// `count_is_unique` read lives in a compiled page, measured on the
// harness's deterministic Ir counter, beside the shared-count copy
// semantics the door's runtime answer carries through the compiled leg.

/// The shared-receiver member push through the compiled leg: the sibling
/// pair's push rides the page's span call-out, whose shim body runs the
/// copy-before-write door — the shared count reads above one, the fresh
/// copy answers the call site, and the original keeps its span. `which`
/// picks the observation the fixture returns: `0` the sibling's
/// equality, `1` the copy's.
fn shared_push_for(which: u8) -> FnFix {
    fix_insts(
        "shared_push",
        &[
            SlotType::Ref,  // 0: xs
            SlotType::Ref,  // 1: ys
            SlotType::Ref,  // 2: lit
            SlotType::Bool, // 3: the sibling's eq
            SlotType::Bool, // 4: the copy's eq
            SlotType::Raw,  // 5: overlay head
            SlotType::Raw,  // 6
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),         // 0
            Pool::Builtin(rows::LIST_PUSH),        // 1
            Pool::Builtin(rows::LIST_PUSH_UNIQUE), // 2
            Pool::Builtin(rows::LIST_EQ),          // 3
            Pool::Int(1),                          // 4
            Pool::Int(2),                          // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }.into(), // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }
            .into(), // 1: xs = new
            mov(0, 5).into(),                     // 2
            mov(5, 0).into(),                     // 3: stage xs
            kimm(6, 4).into(),                    // 4: the element 1
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 5: push_unique: xs = [1]
            mov(0, 5).into(),                     // 6
            Inst::Rc(RcOp::Inc { src: 0 }),       // 7: the second owner's count
            mov(1, 0).into(),                     // 8: ys = xs, two owners
            mov(5, 1).into(),                     // 9: stage ys
            kimm(6, 5).into(),                    // 10: the element 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }
            .into(), // 11: the member push over the shared receiver
            Inst::Rc(RcOp::Dec { src: 1 }),       // 12: ys's old claim dies
            mov(1, 5).into(),                     // 13: ys = the copy
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }
            .into(), // 14
            mov(2, 5).into(),                     // 15
            mov(5, 2).into(),                     // 16
            kimm(6, 4).into(),                    // 17
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 18: push_unique: [1]
            mov(2, 5).into(),                     // 19
            mov(5, 0).into(),                     // 20: stage xs
            mov(6, 2).into(),                     // 21: stage the literal
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 2,
            }
            .into(), // 22: eq
            mov(3, 5).into(),                     // 23
            Inst::Rc(RcOp::Dec { src: 2 }),       // 24: the literal dies
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }
            .into(), // 25
            mov(2, 5).into(),                     // 26
            mov(5, 2).into(),                     // 27
            kimm(6, 4).into(),                    // 28
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 29
            mov(2, 5).into(),                     // 30
            mov(5, 2).into(),                     // 31
            kimm(6, 5).into(),                    // 32
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 33
            mov(2, 5).into(),                     // 34
            mov(5, 1).into(),                     // 35: stage ys
            mov(6, 2).into(),                     // 36: stage the literal
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 2,
            }
            .into(), // 37: eq
            mov(4, 5).into(),                     // 38
            Inst::Rc(RcOp::Dec { src: 2 }),       // 39: the literal dies
            Inst::Rc(RcOp::Dec { src: 0 }),       // 40: xs dies
            Inst::Rc(RcOp::Dec { src: 1 }),       // 41: the copy dies
            if which == 0 { ret(3).into() } else { ret(4).into() }, // 42
        ],
    )
}

/// The door's runtime answer, behaviorally: the shared receiver's push
/// copies through the page — the sibling keeps its span, the copy the
/// call site answers carries the pushed element — identical on both
/// tiers, the page flipped.
#[test]
fn tier_pair_a_shared_member_push_copies_through_the_page() {
    // `0`: the sibling keeps its span; `1`: the copy answers the call site
    for which in [0u8, 1u8] {
        let defs = vec![shared_push_for(which)];
        assert_tier_pair(
            MODULE,
            &defs,
            "shared_push",
            &[],
            Some(&[NWord::B(true)]),
            &["shared_push"],
        );
    }
}

/// The shared push's count balance observable through the page: the
/// fixture answers the surviving sibling, and the drive's store must
/// hold exactly it — the copy died at the fixture's own dec, the
/// sibling's count reads exactly one (the shared push neither stole a
/// count into the copy nor left the copy's claim on the original), and
/// its span is the untouched `[1]`. Inspected on both tiers' stores.
#[test]
fn tier_pair_the_shared_member_pushs_counts_balance_and_drain() {
    let defs = vec![fix_insts(
        "shared_sibling",
        &[
            SlotType::Ref, // 0: xs
            SlotType::Ref, // 1: ys
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),         // 0
            Pool::Builtin(rows::LIST_PUSH),        // 1
            Pool::Builtin(rows::LIST_PUSH_UNIQUE), // 2
            Pool::Int(1),                          // 3
            Pool::Int(2),                          // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }.into(), // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }
            .into(), // 1: xs = new
            mov(0, 2).into(),                     // 2
            mov(2, 0).into(),                     // 3: stage xs
            kimm(3, 3).into(),                    // 4: the element 1
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }
            .into(), // 5: push_unique: xs = [1]
            mov(0, 2).into(),                     // 6
            Inst::Rc(RcOp::Inc { src: 0 }),       // 7: the second owner's count
            mov(1, 0).into(),                     // 8: ys = xs, two owners
            mov(2, 1).into(),                     // 9: stage ys
            kimm(3, 4).into(),                    // 10: the element 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }
            .into(), // 11: the shared receiver's member push
            Inst::Rc(RcOp::Dec { src: 1 }),       // 12: ys's old claim dies
            mov(1, 2).into(),                     // 13: ys = the copy
            Inst::Rc(RcOp::Dec { src: 1 }),       // 14: the copy dies
            ret(0).into(),                        // 15: the sibling delivered
        ],
    )];
    let run = |tier2: bool| -> (Vm, FrameAnswer) {
        let mut vm = Vm::new(ModuleRegistry::new());
        if tier2 {
            vm.enable_tier2();
        }
        let row = vm
            .install_dsmod(record_module("siblingdrain", &defs))
            .expect("the fixture installs");
        let version = vm.registry().version(row).expect("the row is live");
        if tier2 && ds_jit::word1::available() {
            let flipped = version
                .functions()
                .iter()
                .find(|f| f.name == "shared_sibling")
                .expect("the fixture function is in the table")
                .entry
                .tier();
            assert_eq!(flipped, Tier::Compiled, "the shared push's page flips");
        }
        let answer = vm
            .run("siblingdrain", "shared_sibling", &[])
            .expect("the drive answers");
        (vm, answer)
    };
    let (off_vm, off_answer) = run(false);
    let (on_vm, on_answer) = run(true);
    let sibling = |answer: &FrameAnswer, tier: &str| -> RefId {
        match answer.as_slice() {
            [Value::Ref(word)] => *word,
            other => panic!("{tier}: the fixture answers the sibling, got {other:?}"),
        }
    };
    let off_word = sibling(&off_answer, "tier1");
    let on_word = sibling(&on_answer, "tier2");
    assert_eq!(off_word, on_word, "the tiers allocate identically");
    for (tier, vm, word) in [("tier1", &off_vm, off_word), ("tier2", &on_vm, on_word)] {
        let objects = vm.objects_of(word);
        assert_eq!(
            objects.rc_at(word.id()),
            Ok(1),
            "{tier}: the sibling's count survives exactly its own claim"
        );
        assert_eq!(
            objects.list_at(word.id()),
            Ok(&[Value::I64(1)][..]),
            "{tier}: the sibling's span is untouched"
        );
        assert_eq!(
            objects.len(),
            1,
            "{tier}: only the sibling survives, the copy drained behind the door"
        );
    }
}

/// The count door's locus, measured: the member push loop resident in
/// one page decodes no instruction per iteration — the interpreted twin
/// decodes its body every iteration (the dispatcher's fusions own the
/// exact count), the compiled
/// twin's whole drive decodes only the page-hop frames (the loop stays
/// under the back-edge door's threshold window, so no observation
/// charges the window either). The push and
/// its `count_is_unique` read therefore ride the span call-out's shim
/// body — `Vm::list_store` inside the call-out — and the page carries no
/// count load-and-branch to guard with: the read is inside the dominant
/// call-out, not a page-level cost.
#[test]
fn tier_pair_the_member_pushs_count_door_lives_in_the_shim_body() {
    const N: i64 = 1000;
    const FUEL: u64 = 10_000_000;
    let push_loop = fix_insts(
        "push_loop",
        &[
            SlotType::Ref,  // 0: xs
            SlotType::I64,  // 1: n
            SlotType::I64,  // 2: i
            SlotType::Bool, // 3: t
            SlotType::Raw,  // 4: overlay head
            SlotType::Raw,  // 5
        ],
        2,
        2,
        vec![
            Pool::Builtin(rows::LIST_PUSH), // 0
            Pool::Int(0),                   // 1
            Pool::Int(1),                   // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }.into(), // 0
            kimm(2, 1).into(),                    // 1: i = 0
            Uop::LtI64 {
                dst: 3,
                lhs: 2,
                rhs: 1,
            }
            .into(), // 2: t = i < n
            Uop::JmpifNot {
                cond: 3,
                target: 11,
            }
            .into(), // 3
            mov(4, 0).into(),                     // 4: stage xs
            mov(5, 2).into(),                     // 5: stage the element i
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }
            .into(), // 6: push
            mov(0, 4).into(),                     // 7: xs = the answer
            kimm(5, 2).into(),                    // 8: the step 1
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            }
            .into(), // 9: i += 1
            Uop::Jmp { target: 2 }.into(),        // 10: the back edge
            ret(2).into(),                        // 11: the final i
        ],
    );
    let entry = fix_insts(
        "entry",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: the answer
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW), // 0
            Pool::Callee("push_loop"),     // 1
            Pool::Int(N),                  // 2
            Pool::Int(0),                  // 3
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }.into(), // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }
            .into(), // 1: xs = new
            mov(0, 2).into(),                     // 2
            mov(2, 0).into(),                     // 3: stage xs
            kimm(3, 2).into(),                    // 4: n = 1000
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }
            .into(), /* 5: the loop, the answer i over the Raw
                                                   * overlay head */
            mov(1, 2).into(), // 6
            // the +0 fold re-types the answer register (the answer-kind
            // gate) without moving the answer
            kimm(2, 3).into(), // 7: the zero word
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 2,
            }
            .into(), // 8
            Inst::Rc(RcOp::Dec { src: 0 }), // 9: xs dies
            ret(1).into(),     // 10
        ],
    );
    let defs = vec![push_loop, entry];
    let run = |tier2: bool| -> u64 {
        let mut vm = Vm::new(ModuleRegistry::new());
        if tier2 {
            vm.enable_tier2();
        }
        let row = vm
            .install_dsmod(record_module("doorlocus", &defs))
            .expect("the fixture installs");
        let version = vm.registry().version(row).expect("the row is live");
        if tier2 && ds_jit::word1::available() {
            // both fixture functions carry only covered stencils, so both
            // flip: the loop's page residency is what the measurement reads
            for name in ["push_loop", "entry"] {
                let flipped = version
                    .functions()
                    .iter()
                    .find(|f| f.name == name)
                    .unwrap_or_else(|| panic!("{name} is in the table"))
                    .entry
                    .tier();
                assert_eq!(
                    flipped,
                    Tier::Compiled,
                    "{name}: the tier state disagrees with coverage"
                );
            }
        }
        let answer = vm
            .run_with_budget("doorlocus", "entry", &[], FUEL, 0)
            .expect("the loop answers");
        assert_eq!(vm_words(&answer), vec![NWord::I(N)], "the loop's answer");
        FUEL - vm.last_fuel_left()
    };
    let interp = run(false);
    let compiled = run(true);
    // the interpreted loop decodes its body per iteration (the fusion
    // set owns the exact count; the floor is the compare, the branch,
    // the call, and the back edge)
    assert!(
        interp >= 4 * u64::try_from(N).expect("the iteration count fits"),
        "the interpreted twin decodes per iteration: {interp}"
    );
    // the compiled legs' decoded stream is the two page hops' frames
    // alone: no decoded instruction carries the push or its door read
    assert!(
        compiled <= 256,
        "the compiled twin decodes no per-iteration instruction: {compiled}"
    );
    assert!(
        compiled < interp,
        "the door read is not a page-level cost: compiled {compiled} vs interpreted {interp}"
    );
}

// ---- the generic re-entry legs ----
//
// The covered generic rows ride the context's per-row shim slots: the page
// stages the real arguments and the evidence words into the window with a
// trailing kinds word, and the shim drives the same pure body fn the
// interpreted CALLG arm drives. Every leg is a tier pair: the switch-off
// drive interprets the call, the switch-on drive enters a page whose
// stencil calls out, and the answers and traps must agree.

/// The builders and the counter: the interpreted maker builds the two
/// containers (a two-element list, a two-key map with `I64` keys), the
/// covered counter runs one call per covered producer face over them and
/// folds the answers into one scalar. The owned `Ref` answers ride the
/// ledger like every call-out's.
fn reentry_defs() -> Vec<FnFix> {
    let maker = fix(
        "maker",
        &[
            SlotType::Ref, // 0: xs
            SlotType::Ref, // 1: m
            SlotType::I64, // 2: r
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        0,
        4,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Builtin(rows::MAP_NEW),   // 2
            Pool::Builtin(rows::MAP_SET),   // 3
            Pool::Int(10),                  // 4
            Pool::Int(20),                  // 5
            Pool::Int(1),                   // 6
            Pool::Int(2),                   // 7
            Pool::Callee("counter"),        // 8
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 3),                     // 2: xs
            mov(3, 0),                     // 3
            kimm(4, 4),                    // 4: 10
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [10]
            mov(0, 3),                     // 6
            mov(3, 0),                     // 7
            kimm(4, 5),                    // 8: 20
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [10, 20]
            mov(0, 3),                     // 10: xs
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 0,
            }, // 11: {}
            mov(1, 3),                     // 12: m
            mov(3, 1),                     // 13
            kimm(4, 6),                    // 14: key 1
            kimm(5, 4),                    // 15: value 10
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 3,
            }, // 16
            mov(1, 3),                     // 17
            mov(3, 1),                     // 18
            kimm(4, 7),                    // 19: key 2
            kimm(5, 5),                    // 20: value 20
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 3,
            }, // 21
            mov(1, 3),                     // 22
            mov(3, 0),                     // 23: stage xs
            mov(4, 1),                     // 24: stage m
            Uop::Call {
                callee: ConstIdx(8),
                nargs: 2,
            }, // 25: the counter's page answers
            ret(3),                        // 26
        ],
    );
    let counter = fix(
        "counter",
        &[
            SlotType::Ref, // 0: xs
            SlotType::Ref, // 1: m
            SlotType::I64, // 2: n
            SlotType::I64, // 3: t
            SlotType::Ref, // 4: keys
            SlotType::Ref, // 5: tl
            SlotType::Ref, // 6: cl
            SlotType::Ref, // 7: cp
            SlotType::I64, // 8: r
            SlotType::Raw, // 9: overlay head
            SlotType::Raw, // 10
            SlotType::Raw, // 11
            SlotType::Raw, // 12
        ],
        2,
        4,
        vec![
            Pool::Builtin(rows::COLL_LEN),     // 0
            Pool::Builtin(rows::MAP_KEYS),     // 1
            Pool::Builtin(rows::MAP_LEN),      // 2
            Pool::Builtin(rows::LIST_TAIL),    // 3
            Pool::Builtin(rows::LIST_CONS),    // 4
            Pool::Builtin(rows::LIST_COLLECT), // 5
            Pool::Int(10),                     // 6
            Pool::Int(1000),                   // 7
            Pool::Int(10000),                  // 8
            Pool::Int(LIST_INSTANCE),          // 9
            Pool::Int(MAP_INSTANCE),           // 10
            Pool::Int(42),                     // 11
            Pool::Int(100),                    // 12
        ],
        vec![
            Uop::Funcf { frame_slots: 13 }, // 0
            mov(9, 0),                      // 1: stage xs
            kimm(10, 9),                    // 2: evidence = list
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: coll_len -> 2
            mov(2, 9),                      // 4: n
            mov(9, 1),                      // 5: stage m
            kimm(10, 10),                   // 6: evidence = map
            kimm(11, 10),                   // 7: evidence = map
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 8: map_keys -> the owned key list
            mov(4, 9),                      // 9: keys
            mov(9, 4),                      // 10
            kimm(10, 9),                    // 11
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 12: 2
            kimm(10, 12),                   // 13: 100
            Uop::MulI64 {
                dst: 9,
                lhs: 9,
                rhs: 10,
            }, // 14: 200
            mov(3, 9),                      // 15: t
            Uop::AddI64 {
                dst: 8,
                lhs: 2,
                rhs: 3,
            }, // 16: r = 202
            mov(9, 1),                      // 17: stage m
            kimm(10, 10),                   // 18
            kimm(11, 10),                   // 19
            Uop::Callg {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 20: map_len -> 2
            kimm(10, 12),                   // 21
            Uop::MulI64 {
                dst: 9,
                lhs: 9,
                rhs: 10,
            }, // 22: 200
            Uop::AddI64 {
                dst: 8,
                lhs: 8,
                rhs: 9,
            }, // 23: r = 402
            mov(9, 0),                      // 24: stage xs
            kimm(10, 9),                    // 25
            Uop::Callg {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 26: list_tail -> the owned rest
            mov(5, 9),                      // 27: tl
            mov(9, 5),                      // 28
            kimm(10, 9),                    // 29
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 30: 1
            kimm(10, 6),                    // 31: 10
            Uop::MulI64 {
                dst: 9,
                lhs: 9,
                rhs: 10,
            }, // 32: 10
            Uop::AddI64 {
                dst: 8,
                lhs: 8,
                rhs: 9,
            }, // 33: r = 412
            kimm(9, 11),                    // 34: the head word 42
            mov(10, 5),                     // 35: the named list (tl)
            kimm(11, 9),                    // 36: evidence = list
            Uop::Callg {
                callee: ConstIdx(4),
                nargs: 2,
            }, // 37: list_cons -> the owned head+rest
            mov(6, 9),                      // 38: cl
            mov(9, 6),                      // 39
            kimm(10, 9),                    // 40
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 41: 2
            kimm(10, 7),                    // 42: 1000
            Uop::MulI64 {
                dst: 9,
                lhs: 9,
                rhs: 10,
            }, // 43
            Uop::AddI64 {
                dst: 8,
                lhs: 8,
                rhs: 9,
            }, // 44: r = 2412
            mov(9, 0),                      // 45
            kimm(10, 9),                    // 46
            Uop::Callg {
                callee: ConstIdx(5),
                nargs: 1,
            }, // 47: list_collect -> the owned copy
            mov(7, 9),                      // 48: cp
            mov(9, 7),                      // 49
            kimm(10, 9),                    // 50
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 51: 2
            kimm(10, 8),                    // 52: 10000
            Uop::MulI64 {
                dst: 9,
                lhs: 9,
                rhs: 10,
            }, // 53
            Uop::AddI64 {
                dst: 8,
                lhs: 8,
                rhs: 9,
            }, // 54: r = 22412
            mov(9, 8),                      // 55
            ret(9),                         // 56
        ],
    );
    vec![maker, counter]
}

/// One page runs the covered producers whole: the plain natives build the
/// containers interpreted, the page's generic call-outs answer the owned
/// lists and the counts, and both tiers fold the same scalar.
#[test]
fn tier_pair_generic_reentries_answer_identically() {
    assert_tier_pair(
        MODULE,
        &reentry_defs(),
        "maker",
        &[],
        Some(&[NWord::I(22412)]),
        &["counter"],
    );
}

// ---- the checked reads: the answer-span rows ----
//
// `list_get`, `list_first`, and `map_get` answer union spans: the miss is
// an honest answer word (the `none` discriminant beside the index, key,
// or inert word — the record never grows), and the hit's width is a site
// fact the pool's `NativeCall` record carries. The page stages the reads
// like every covered generic row; the shim marshals the hit's whole span
// (the `Span` arm flattening as the discriminant plus the payload words)
// and the miss's two words under the same site width.

/// The builder the checked-read pins share: a two-element int list, an
/// empty list, and a one-entry map, handed to the covered page as `Ref`
/// parameters (the seam stages the owner-stamped words like scalars).
fn checked_read_driver(callee: &'static str) -> FnFix {
    fix(
        "drive",
        &[
            SlotType::Ref, // 0: xs
            SlotType::Ref, // 1: ys
            SlotType::Ref, // 2: m
            SlotType::I64, // 3: r
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        0,
        3,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Builtin(rows::MAP_NEW),   // 2
            Pool::Builtin(rows::MAP_SET),   // 3
            Pool::Int(5),                   // 4
            Pool::Int(9),                   // 5
            Pool::Int(100),                 // 6
            Pool::Int(41),                  // 7
            Pool::Callee(callee),           // 8
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 4),                     // 2: xs
            mov(4, 0),                     // 3
            kimm(5, 4),                    // 4: 5
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [5]
            mov(0, 4),                     // 6
            mov(4, 0),                     // 7
            kimm(5, 5),                    // 8: 9
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [5, 9]
            mov(0, 4),                     // 10: xs = the answer
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 0,
            }, // 11: {}
            mov(2, 4),                     // 12: m
            mov(4, 2),                     // 13
            kimm(5, 6),                    // 14: key 100
            kimm(6, 7),                    // 15: value 41
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 3,
            }, // 16: {100: 41}
            mov(2, 4),                     // 17: m = the answer
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 18: [] (the empty ys)
            mov(1, 4),                     // 19: ys
            mov(4, 0),                     // 20
            mov(5, 1),                     // 21
            mov(6, 2),                     // 22: stage xs, ys, m
            Uop::Call {
                callee: ConstIdx(8),
                nargs: 3,
            }, // 23: the covered page answers
            mov(3, 4),                     // 24: r
            ret(3),                        // 25
        ],
    )
}

/// The three reads in one page: the hit and the miss per row, every
/// payload word folding into the scalar (5 + 99 + 5 + 0 + 41 + 55). The
/// miss payloads ride the answer — the none span carries the index, the
/// key, and the inert word — so a lost payload word moves the total.
#[test]
fn tier_pair_the_checked_reads_answer_their_spans() {
    let reads = fix(
        "reads",
        &[
            SlotType::Ref,  // 0: xs
            SlotType::Ref,  // 1: ys
            SlotType::Ref,  // 2: m
            SlotType::I64,  // 3: r
            SlotType::Bool, // 4: (unused scratch bool)
            SlotType::Raw,  // 5: overlay head
            SlotType::Raw,  // 6
            SlotType::Raw,  // 7
            SlotType::Raw,  // 8: the second evidence slot
        ],
        3,
        4,
        vec![
            Pool::NativeCallBuiltin(rows::LIST_GET, &[SlotType::Tag, SlotType::I64]), // 0
            Pool::NativeCallBuiltin(rows::LIST_FIRST, &[SlotType::Tag, SlotType::I64]), // 1
            Pool::NativeCallBuiltin(rows::MAP_GET, &[SlotType::Tag, SlotType::I64]),  // 2
            Pool::Int(0),                                                             // 3
            Pool::Int(LIST_INSTANCE),                                                 // 4
            Pool::Int(99),                                                            // 5
            Pool::Int(MAP_INSTANCE),                                                  // 6
            Pool::Int(100),                                                           // 7
            Pool::Int(55),                                                            // 8
        ],
        vec![
            Uop::Funcf { frame_slots: 9 }, // 0
            mov(5, 0),                     // 1
            kimm(6, 3),                    // 2: index 0
            kimm(7, 4),                    // 3: evidence = list
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4: hit 5
            mov(3, 6),                     // 5: r = 5
            mov(5, 0),                     // 6
            kimm(6, 5),                    // 7: index 99
            kimm(7, 4),                    // 8
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 9: miss (99)
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 6,
            }, // 10: r = 104
            mov(5, 0),                     // 11
            kimm(6, 4),                    // 12
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 13: first hit 5
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 6,
            }, // 14: r = 109
            mov(5, 1),                     // 15
            kimm(6, 4),                    // 16
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 17: first miss (the inert 0)
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 6,
            }, // 18: r = 109
            mov(5, 2),                     // 19
            kimm(6, 7),                    // 20: key 100
            kimm(7, 6),                    // 21
            kimm(8, 6),                    // 22
            Uop::Callg {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 23: hit 41
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 6,
            }, // 24: r = 150
            mov(5, 2),                     // 25
            kimm(6, 8),                    // 26: key 55
            kimm(7, 6),                    // 27
            kimm(8, 6),                    // 28
            Uop::Callg {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 29: miss (55)
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 6,
            }, // 30: r = 205
            ret(3),                        // 31
        ],
    );
    let drive = checked_read_driver("reads");
    assert_tier_pair(
        MODULE,
        &[drive, reads],
        "drive",
        &[],
        Some(&[NWord::I(205)]),
        &["reads", "drive"],
    );
}

/// The wider hit: a two-word element answers through the `Span` arm —
/// the solved span `[Tag, I64, I64]` sizes the site, the shim marshals
/// the three words, and the miss under the same site carries its two.
#[test]
fn tier_pair_a_wider_hit_answers_its_solved_span() {
    let wides = fix(
        "wides",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
            SlotType::Raw, // 4
        ],
        1,
        3,
        vec![
            Pool::NativeCallBuiltin(rows::LIST_GET, &[
                SlotType::Tag,
                SlotType::I64,
                SlotType::I64,
            ]), // 0
            Pool::Int(0),             // 1
            Pool::Int(LIST_INSTANCE), // 2
            Pool::Int(5),             // 3
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(2, 0),                     // 1
            kimm(3, 1),                    // 2: index 0
            kimm(4, 2),                    // 3
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4: the span hit (7, 8)
            Uop::AddI64 {
                dst: 1,
                lhs: 3,
                rhs: 4,
            }, // 5: r = 15
            mov(2, 0),                     // 6
            kimm(3, 3),                    // 7: index 5
            kimm(4, 2),                    // 8
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 9: the miss (5), two words under the width-3 site
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 10: r = 20
            ret(1),                        // 11
        ],
    );
    let drive = fix(
        "widedrive",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
            SlotType::Raw, // 4
        ],
        0,
        3,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Callee("wides"),          // 2
            Pool::Int(7),                   // 3
            Pool::Int(8),                   // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 2),                     // 2: xs
            mov(2, 0),                     // 3
            kimm(3, 3),                    // 4: 7
            kimm(4, 4),                    // 5: 8 (the element's second word)
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 3,
            }, // 6: the stride-2 push
            mov(0, 2),                     // 7: xs
            mov(2, 0),                     // 8
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 9: the covered page answers 20
            mov(1, 2),                     // 10
            ret(1),                        // 11
        ],
    );
    assert_tier_pair(
        MODULE,
        &[drive, wides],
        "widedrive",
        &[],
        Some(&[NWord::I(20)]),
        &["wides", "widedrive"],
    );
}

/// The checked answer's payload re-spanned across a branch: the read
/// consumes the call's overlay answer words in a block the branch edge
/// joins, the shape every `.ok`/`.err` chain lowers into. The overlay
/// words carry block parameters vouched by the must-def analysis, so the
/// arm's read admits and both tiers fold the same payload word.
fn rejoin_defs(miss_index: i64) -> Vec<FnFix> {
    let rejoin = fix(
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
            Pool::NativeCallBuiltin(rows::LIST_GET, &[SlotType::Tag, SlotType::I64]), // 0
            Pool::Int(LIST_INSTANCE),                                                 // 1
            Pool::Int(100),                                                           // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            mov(4, 0),                     // 1: stage xs
            mov(5, 1),                     // 2: stage idx
            kimm(6, 1),                    // 3: the list evidence word
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4: the answer rides overlay 4..6
            Uop::TagTest {
                dst: 3,
                src: 4,
                tag: IO_OK,
            }, // 5
            Uop::Jmpif { cond: 3, target: 9 }, // 6: ok jumps to the payload read
            kimm(2, 2),                    // 7: the miss arm folds its own word
            Uop::Jmp { target: 10 },       // 8: the miss arm joins at the fold
            mov(2, 5),                     // 9: the payload word, read across the edge
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            }, // 10: the join refolds the payload both arms left
            ret(2),                        // 11
        ],
    );
    let driver = fix(
        "drive",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Int(7),                   // 2
            Pool::Int(miss_index),          // 3
            Pool::Callee("rejoin"),         // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 2),                     // 2: xs
            mov(2, 0),                     // 3
            kimm(3, 2),                    // 4: the element
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [7]
            mov(0, 2),                     // 6: xs
            mov(2, 0),                     // 7
            kimm(3, 3),                    // 8: the read index
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 2,
            }, // 9: the covered page answers
            mov(1, 2),                     // 10
            ret(1),                        // 11
        ],
    );
    vec![driver, rejoin]
}

#[test]
fn tier_pair_a_hit_payload_re_spans_across_a_branch() {
    let defs = rejoin_defs(0);
    assert_tier_pair(MODULE, &defs, "drive", &[], Some(&[NWord::I(14)]), &[
        "rejoin", "drive",
    ]);
}

#[test]
fn tier_pair_a_miss_payload_re_spans_across_a_branch() {
    let defs = rejoin_defs(9);
    assert_tier_pair(MODULE, &defs, "drive", &[], Some(&[NWord::I(109)]), &[
        "rejoin", "drive",
    ]);
}

/// A `Ref` hit word: the count move lives inside the body (`heaps.inc`
/// per hit word), the marshal spells the reference raw, and the covered
/// byte-length row reads it — both tiers folding the same scalar.
#[test]
fn tier_pair_a_ref_hit_moves_its_count_inside_the_page() {
    let strs = fix(
        "strs",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
            SlotType::Raw, // 4
        ],
        1,
        3,
        vec![
            Pool::NativeCallBuiltin(rows::LIST_GET, &[SlotType::Tag, SlotType::Ref]), // 0
            Pool::Builtin(rows::STR_BYTE_LEN),                                        // 1
            Pool::Int(0),                                                             // 2
            Pool::Int(LIST_INSTANCE),                                                 // 3
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(2, 0),                     // 1
            kimm(3, 2),                    // 2: index 0
            kimm(4, 3),                    // 3
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4: the hit (the str word under one count)
            mov(2, 3),                     // 5: stage the str word
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 6: byte_len = 2
            mov(1, 2),                     // 7: r
            ret(1),                        // 8
        ],
    );
    let drive = fix(
        "strdrive",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Str("ab"),                // 2
            Pool::Callee("strs"),           // 3
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 2),                     // 2: xs
            mov(2, 0),                     // 3
            Uop::Kstr {
                dst: 3,
                kidx: ConstIdx(2),
            }, // 4: "ab"
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: ["ab"]
            mov(0, 2),                     // 6
            mov(2, 0),                     // 7
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 8: the covered page answers 2
            mov(1, 2),                     // 9
            ret(1),                        // 10
        ],
    );
    assert_tier_pair(
        MODULE,
        &[drive, strs],
        "strdrive",
        &[],
        Some(&[NWord::I(2)]),
        &["strs", "strdrive"],
    );
}

/// The corrupted receiver rides the record like every shim trap: the
/// whole report — the kind, the call site, the frame — matches tier 1's.
#[test]
fn tier_pair_a_checked_read_trap_rides_the_record() {
    let trapper = fix(
        "trapper",
        &[
            SlotType::Ref, // 0: xs (the bogus word)
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
            SlotType::Raw, // 4
        ],
        1,
        3,
        vec![
            Pool::NativeCallBuiltin(rows::LIST_GET, &[SlotType::Tag, SlotType::I64]), // 0
            Pool::Int(0),                                                             // 1
            Pool::Int(LIST_INSTANCE),                                                 // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(2, 0),                     // 1
            kimm(3, 1),                    // 2: index 0
            kimm(4, 2),                    // 3
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4: the corrupted word
            mov(1, 3),                     // 5
            ret(1),                        // 6 (dead: the frame traps)
        ],
    );
    // an owner the fiber pool never held routes the same refusal face
    // both tiers run
    let bogus = Value::Ref(RefId::new(FiberId(u32::MAX - 1), 999));
    assert_tier_trap_pair(MODULE, &[trapper], "trapper", &[bogus], &["trapper"]);
}

/// The refusal composition: a map key riding the `num_abs` answer stages
/// a `Raw` word the kinds nibbles cannot name — the writer refuses the
/// page (`SlotKind`) while the sibling with a literal key compiles, and
/// both drives answer the same.
#[test]
fn tier_pair_the_raw_keyed_map_get_stays_interpreted() {
    let rawkey = fix(
        "rawkey",
        &[
            SlotType::Ref, // 0: m
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
            SlotType::Raw, // 4
            SlotType::Raw, // 5
        ],
        1,
        4,
        vec![
            Pool::Builtin(rows::NUM_ABS), // 0
            Pool::NativeCallBuiltin(rows::MAP_GET, &[SlotType::Tag, SlotType::I64]), // 1
            Pool::Int(-3),                // 2
            Pool::Int(INT_INSTANCE),      // 3
            Pool::Int(MAP_INSTANCE),      // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(2, 2),                    // 1: the abs argument
            kimm(3, 3),                    // 2: the int evidence
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: the raw answer at o0
            mov(3, 2),                     // 4: the key stages from it
            mov(2, 0),                     // 5: stage m
            kimm(4, 4),                    // 6
            kimm(5, 4),                    // 7
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 8: map_get(m, abs(-3)) — the raw key refuses the page
            mov(1, 3),                     // 9: r = 50
            ret(1),                        // 10
        ],
    );
    let ikey = fix(
        "ikey",
        &[
            SlotType::Ref, // 0: m
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
            SlotType::Raw, // 4
            SlotType::Raw, // 5
        ],
        1,
        4,
        vec![
            Pool::NativeCallBuiltin(rows::MAP_GET, &[SlotType::Tag, SlotType::I64]), // 0
            Pool::Int(3),                                                            // 1
            Pool::Int(MAP_INSTANCE),                                                 // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            mov(2, 0),                     // 1
            kimm(3, 1),                    // 2: key 3
            kimm(4, 2),                    // 3
            kimm(5, 2),                    // 4
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 5: hit 50
            mov(1, 3),                     // 6
            ret(1),                        // 7
        ],
    );
    let drive = fix(
        "keydrive",
        &[
            SlotType::Ref, // 0: m
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
            SlotType::Raw, // 4
        ],
        0,
        3,
        vec![
            Pool::Builtin(rows::MAP_NEW), // 0
            Pool::Builtin(rows::MAP_SET), // 1
            Pool::Callee("rawkey"),       // 2
            Pool::Callee("ikey"),         // 3
            Pool::Int(3),                 // 4
            Pool::Int(50),                // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: {}
            mov(0, 2),                     // 2: m
            mov(2, 0),                     // 3
            kimm(3, 4),                    // 4: key 3
            kimm(4, 5),                    // 5: value 50
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 3,
            }, // 6: {3: 50}
            mov(0, 2),                     // 7: m = the answer
            mov(2, 0),                     // 8
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 9: the refused twin answers interpreted: 50
            mov(1, 2),                     // 10
            mov(2, 0),                     // 11
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 12: the sibling's compiled page answers 50
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 2,
            }, // 13: r = 100
            ret(1),                        // 14
        ],
    );
    assert_tier_pair(
        MODULE,
        &[drive, rawkey, ikey],
        "keydrive",
        &[],
        Some(&[NWord::I(100)]),
        &["ikey"],
    );
}

/// The list module's own bodies compile once the checked get is covered:
/// the build loop (the span-row push inside it) and the miss leg answer
/// through their pages exactly as the interpreted drives do.
#[test]
fn tier_pair_the_checked_list_cycle_compiles_and_answers() {
    let defs = list_module_defs();
    assert_tier_pair(
        MODULE,
        &defs,
        "list_cycle",
        &[],
        Some(&[NWord::I(5015)]),
        &["list_cycle", "list_miss"],
    );
    assert_tier_pair(MODULE, &defs, "list_miss", &[], Some(&[NWord::I(99)]), &[
        "list_cycle",
        "list_miss",
    ]);
}

/// The corrupted-reference trap: the covered row's body refusing over a
/// word no fiber held rides the record like every shim trap — the kind,
/// the call site's pc, and the function's index surface through the page's
/// report exactly where tier 1's CALLG arm answers.
#[test]
fn tier_pair_a_generic_trap_rides_the_record() {
    let trapper = fix(
        "trapper",
        &[SlotType::Ref, SlotType::Raw, SlotType::Raw],
        1,
        2,
        vec![Pool::Builtin(rows::COLL_LEN), Pool::Int(LIST_INSTANCE)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1: stage the bogus word
            kimm(2, 1),                    // 2: evidence = list
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: the corrupted word
            ret(1),                        // 4
        ],
    );
    // an owner the fiber pool never held routes the same refusal face
    // both tiers run
    let bogus = Value::Ref(RefId::new(FiberId(u32::MAX - 1), 999));
    assert_tier_trap_pair(MODULE, &[trapper], "trapper", &[bogus], &["trapper"]);
}

/// The evidence mismatch's faithful payload: a corrupted instance word
/// stages `UnknownInstance` with the word itself riding the record's
/// payload, both tiers answering the same trap and the same report.
#[test]
fn tier_pair_a_generic_evidence_mismatch_traps_identically() {
    let liar = fix(
        "liar",
        &[SlotType::Ref, SlotType::Raw, SlotType::Raw],
        1,
        2,
        vec![Pool::Builtin(rows::COLL_LEN), Pool::Int(99)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1: stage a real list
            kimm(2, 1),                    // 2: evidence = 99, no instance
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: the mismatched instance
            ret(1),                        // 4
        ],
    );
    let maker = fix(
        "maker",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: the folded answer
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![Pool::Builtin(rows::LIST_NEW), Pool::Callee("liar")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: a real (empty) list, already in the staging slot
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 2: the liar's page traps
            // the dead fold retypes the answer register: a return naming
            // the raw overlay word refuses at the writer (the answer-kind
            // gate), and the trap fires inside the call, so tier 1 never
            // runs the fold
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 1,
            }, // 3
            ret(1), // 4
        ],
    );
    assert_tier_trap_pair(MODULE, &[maker, liar], "maker", &[], &["maker", "liar"]);
}

/// The refusal composition: the callable combinator keeps its page
/// interpreted (its body reenters the dispatcher through the hosted seam
/// a page cannot carry) while the sibling count row flips, and both tier
/// states answer the same — the refusal invisible except as speed.
#[test]
fn tier_pair_the_callable_generic_stays_interpreted() {
    let iden = fix("iden", &[SlotType::I64, SlotType::Raw], 1, 1, vec![], vec![
        Uop::Funcf { frame_slots: 2 }, // 0
        mov(1, 0),                     // 1
        ret(1),                        // 2
    ]);
    let collside = fix(
        "collside",
        &[SlotType::Ref, SlotType::Raw, SlotType::Raw],
        1,
        2,
        vec![Pool::Builtin(rows::COLL_LEN), Pool::Int(LIST_INSTANCE)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1
            kimm(2, 1),                    // 2
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3
            ret(1),                        // 4
        ],
    );
    let mapper = fix(
        "mapper",
        &[
            SlotType::Ref, // 0: xs
            SlotType::Ref, // 1: out
            SlotType::I64, // 2: r
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        0,
        4,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Builtin(rows::LIST_MAP),  // 2
            Pool::Callee("iden"),           // 3
            Pool::Int(10),                  // 4
            Pool::Int(LIST_INSTANCE),       // 5
            Pool::Callee("collside"),       // 6
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 3),                     // 2: xs
            mov(3, 0),                     // 3
            kimm(4, 4),                    // 4: 10
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [10]
            mov(0, 3),                     // 6
            mov(3, 0),                     // 7
            kimm(4, 4),                    // 8: 10
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [10, 10]
            mov(0, 3),                     // 10: xs
            mov(3, 0),                     // 11: stage xs
            kconst(4, 3),                  // 12: the lambda word
            kimm(5, 5),                    // 13: evidence = list
            kimm(6, 5),                    // 14: evidence = list
            Uop::Callg {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 15: the callable row, interpreted both tiers
            mov(1, 3),                     // 16: out
            mov(3, 1),                     // 17: stage out
            Uop::Call {
                callee: ConstIdx(6),
                nargs: 1,
            }, // 18: the sibling's compiled page answers 2
            mov(2, 3),                     // 19
            ret(2),                        // 20
        ],
    );
    assert_tier_pair(
        MODULE,
        &[iden, collside, mapper],
        "mapper",
        &[],
        Some(&[NWord::I(2)]),
        &["iden", "collside"],
    );
}

/// The CALLTG-shaped site stays the interpreter's: the boundary-return
/// answer shape lands the body's words on the original caller's overlay,
/// a shape no compiled page covers, so the function stays interpreted and
/// both tiers answer the same.
#[test]
fn tier_pair_the_generic_tail_site_stays_interpreted() {
    let tailer = fix(
        "tailer",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Builtin(rows::COLL_LEN),  // 2
            Pool::Int(10),                  // 3
            Pool::Int(LIST_INSTANCE),       // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 2),                     // 2: xs
            mov(2, 0),                     // 3
            kimm(3, 3),                    // 4: 10
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [10]
            mov(0, 2),                     // 6: xs
            mov(2, 0),                     // 7: stage xs
            kimm(3, 4),                    // 8: evidence = list
            Uop::Calltg {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 9: the tail site answers the frame
            ret(2),                        // 10 (dead: the frame answered)
        ],
    );
    assert_tier_pair(MODULE, &[tailer], "tailer", &[], Some(&[NWord::I(1)]), &[]);
}

// ---- the answer-kind row and pin ----
//
// `num_abs` is the first covered row whose answer word's kind is a
// runtime fact: the `TotalByInstance` shape answers the instance's own
// word. The shim marshals it by the word's own spelling and the page
// carries it in the `Raw` wildcard register exactly as tier 1 does —
// the boundary has no kind agreement to check — while a function whose
// whole answer is that register refuses at the writer, the seam
// spelling the boundary's raw answer word by one static derivation.

/// The magnitude row over both instances in one page: the int words
/// answer through the `Raw` register into typed folds, the float word
/// converts through the covered cvt, and both tiers fold the same
/// scalar (9 + 12 + 2).
#[test]
fn tier_pair_num_abs_answers_identically() {
    let mix = fix(
        "absmix",
        &[
            SlotType::I64, // 0: r
            SlotType::Raw, // 1: overlay head: stages the argument, answers
            SlotType::Raw, // 2: the evidence word
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::NUM_ABS), // 0
            Pool::Int(-9),                // 1
            Pool::Int(INT_INSTANCE),      // 2
            Pool::Int(-12),               // 3
            Pool::Float(-2.5),            // 4
            Pool::Int(FLOAT_INSTANCE),    // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kimm(1, 1),                    // 1: stage -9
            kimm(2, 2),                    // 2: evidence = Int
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: abs(-9) = 9
            mov(0, 1),                     // 4: r = 9
            kimm(1, 3),                    // 5: stage -12
            kimm(2, 2),                    // 6: evidence = Int
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 7: abs(-12) = 12
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 1,
            }, // 8: r = 21
            kconst(1, 4),                  // 9: stage -2.5
            kimm(2, 5),                    // 10: evidence = Float
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 11: abs(-2.5) = 2.5
            Uop::CvtF2I { dst: 1, src: 1 }, // 12: the float face folds through cvt
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 1,
            }, // 13: r = 23
            ret(0),                        // 14
        ],
    );
    assert_tier_pair(MODULE, &[mix], "absmix", &[], Some(&[NWord::I(23)]), &[
        "absmix",
    ]);
}

/// The numeric family's own overflow: the magnitude row at the word's
/// floor traps `IntegerOverflow` through the record's zero-payload kind,
/// both tiers naming the call site.
#[test]
fn tier_pair_num_abs_overflow_traps_identically() {
    let floor = fix(
        "absfloor",
        &[
            SlotType::I64, // 0: the int argument
            SlotType::Raw, // 1: overlay head: stages the argument, answers
            SlotType::Raw, // 2: the evidence word
        ],
        1,
        2,
        vec![
            Pool::Builtin(rows::NUM_ABS), // 0
            Pool::Int(INT_INSTANCE),      // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1: stage the floor word
            kimm(2, 1),                    // 2: evidence = Int
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: no in-range magnitude exists
            ret(0),                        // 4 (dead: the frame traps)
        ],
    );
    assert_tier_trap_pair(MODULE, &[floor], "absfloor", &[Value::I64(i64::MIN)], &[
        "absfloor",
    ]);
}

/// The answer-kind row's tier face: the function whose whole answer is the
/// runtime-kind register stays interpreted in both tier states — the
/// writer refusing it, the seam's unreachable decode never reached —
/// while the sibling folding the same row's answer compiles, and both
/// drives answer the same.
#[test]
fn tier_pair_the_unspelled_answer_stays_interpreted() {
    let absret = fix(
        "absret",
        &[
            SlotType::I64, // 0: the int argument; takes the answer word
            SlotType::Raw, // 1: overlay head: stages the argument, answers
            SlotType::Raw, // 2: the evidence word
        ],
        1,
        2,
        vec![
            Pool::Builtin(rows::NUM_ABS), // 0
            Pool::Int(INT_INSTANCE),      // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1: stage the argument
            kimm(2, 1),                    // 2: evidence = Int
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: the runtime-kind answer overlays the head
            mov(0, 1),                     // 4: the typed slot takes the word
            ret(0),                        // 5: the register the return names is Raw
        ],
    );
    let absfold = fix(
        "absfold",
        &[
            SlotType::I64, // 0: the int argument / the folded answer
            SlotType::Raw, // 1: overlay head
            SlotType::Raw, // 2: the evidence word
        ],
        1,
        2,
        vec![
            Pool::Builtin(rows::NUM_ABS), // 0
            Pool::Int(INT_INSTANCE),      // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1: stage the argument
            kimm(2, 1),                    // 2: evidence = Int
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: 7
            mov(0, 1),                     // 4: the typed slot takes the word
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 1,
            }, // 5: 14, its own I64 register
            ret(0),                        // 6
        ],
    );
    let driver = fix(
        "absdriver",
        &[
            SlotType::I64, // 0: r
            SlotType::Raw, // 1: overlay head: stages the argument, answers
            SlotType::Raw, // 2
            SlotType::Raw, // 3
        ],
        0,
        3,
        vec![
            Pool::Callee("absret"),  // 0
            Pool::Callee("absfold"), // 1
            Pool::Int(-7),           // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            kimm(1, 2),                    // 1: stage -7
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: the refused twin answers interpreted: 7
            mov(0, 1),                     // 3: r = 7
            kimm(1, 2),                    // 4: stage -7
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 5: the folded twin's page answers: 14
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 1,
            }, // 6: r = 21
            ret(0),                        // 7
        ],
    );
    assert_tier_pair(
        MODULE,
        &[absret, absfold, driver],
        "absdriver",
        &[],
        Some(&[NWord::I(21)]),
        &["absfold"],
    );
}

/// The callable rows' first face: the ord pair's page re-enters the
/// staged comparator through the hosted seam, both selections riding one
/// page. The comparator answers a constant negative ordering, so `max`
/// must select the second span and `min` the first — the fold pins the
/// selections, not a symmetric sum: `2 * min + max = 2 * 7 + 5 = 19`
/// where an identity selection would answer 17.
#[test]
fn tier_pair_max_min_answers_identically() {
    let defs = vec![
        fix(
            "ord",
            &[SlotType::I64, SlotType::I64, SlotType::I64],
            2,
            1,
            vec![Pool::Int(-1)],
            vec![
                Uop::Funcf { frame_slots: 3 }, // 0
                kimm(2, 0),                    // 1: the ordering word
                ret(2),                        // 2
            ],
        ),
        fix(
            "pick",
            &[
                SlotType::I64, // 0: a
                SlotType::I64, // 1: b
                SlotType::I64, // 2: r
                SlotType::Raw, // 3: overlay head, answers
                SlotType::Raw, // 4
                SlotType::Raw, // 5
            ],
            2,
            3,
            vec![
                Pool::NativeCallBuiltin(rows::MAX_ROW, &[SlotType::I64]), // 0
                Pool::NativeCallBuiltin(rows::MIN_ROW, &[SlotType::I64]), // 1
                Pool::Callee("ord"),                                      // 2
            ],
            vec![
                Uop::Funcf { frame_slots: 6 }, // 0
                mov(3, 0),                     // 1: stage a
                mov(4, 1),                     // 2: stage b
                kconst(5, 2),                  // 3: the minted comparator
                Uop::Callg {
                    callee: ConstIdx(0),
                    nargs: 3,
                }, // 4: max(a, b) overlays the head
                Uop::AddI64 {
                    dst: 2,
                    lhs: 3,
                    rhs: 3,
                }, // 5: r = max + max = 10
                mov(3, 0),                     // 6: stage a
                mov(4, 1),                     // 7: stage b
                kconst(5, 2),                  // 8: re-mint
                Uop::Callg {
                    callee: ConstIdx(1),
                    nargs: 3,
                }, // 9: min(a, b) overlays the head
                Uop::AddI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 3,
                }, // 10: r = 10 + min = 17
                ret(2),                        // 11
            ],
        ),
    ];
    assert_tier_pair(
        MODULE,
        &defs,
        "pick",
        &[Value::I64(7), Value::I64(5)],
        Some(&[NWord::I(17)]),
        &["ord", "pick"],
    );
}

/// The callable body's honest trap through the hosted-trap face: the
/// comparator divides by zero inside the hosted drive, the shim stashes
/// the trap and pops the kept reentry frame, and the report rebuilds the
/// chain — the lambda row innermost at the CALLG word, the calling frame
/// hosted behind the sentinel, the caller at its call site. Whole
/// backtrace equality, the trap faithful.
#[test]
fn tier_pair_a_callable_trap_rides_the_hosted_report() {
    let boom = fix(
        "boom",
        &[SlotType::I64, SlotType::I64, SlotType::I64],
        2,
        1,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::DivI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1: the zero divisor
            ret(2),                        // 2
        ],
    );
    let pick = fix(
        "pick",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r (dead)
            SlotType::Raw, // 3: overlay head, answers
            SlotType::Raw, // 4
            SlotType::Raw, // 5
        ],
        2,
        3,
        vec![
            Pool::NativeCallBuiltin(rows::MAX_ROW, &[SlotType::I64]),
            Pool::Callee("boom"),
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            mov(3, 0),                     // 1: stage a
            mov(4, 1),                     // 2: stage b
            kconst(5, 1),                  // 3: the minted comparator
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 4: the comparator traps
            ret(2),                        // 5 (dead: the frame traps)
        ],
    );
    let driver = fix(
        "driver",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::Raw, // 3: overlay head, answers
            SlotType::Raw, // 4
        ],
        2,
        2,
        vec![Pool::Callee("pick")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(3, 0),                     // 1: stage a
            mov(4, 1),                     // 2: stage b
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3: the page's CALLG traps inside the drive
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 0,
            }, // 4 (dead: the raw register folds typed)
            ret(2),                        // 5 (dead)
        ],
    );
    assert_tier_trap_pair(
        MODULE,
        &[boom, pick, driver],
        "driver",
        &[Value::I64(10), Value::I64(0)],
        &["boom", "pick", "driver"],
    );
}

/// The staged callable word the body did not mint stays the
/// interpreter's: a `Fn`-kind parameter slot refuses the body at the
/// slot kinds, both tiers running it interpreted, the answer identical.
#[test]
fn tier_pair_the_parameter_lambda_stays_interpreted() {
    let ord = fix(
        "ord",
        &[SlotType::I64, SlotType::I64, SlotType::I64],
        2,
        1,
        vec![Pool::Int(-1)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kimm(2, 0),                    // 1
            ret(2),                        // 2
        ],
    );
    let holder = fix(
        "holder",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::Fn,  // 2: f — the parameter the body never mints
            SlotType::I64, // 3: r
            SlotType::Raw, // 4: overlay head, answers
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        3,
        3,
        vec![Pool::NativeCallBuiltin(rows::MAX_ROW, &[SlotType::I64])],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            mov(4, 0),                     // 1: stage a
            mov(5, 1),                     // 2: stage b
            mov(6, 2),                     // 3: stage the parameter's word
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 4: the row answers, the body stays interpreted
            mov(3, 4),                     // 5
            ret(3),                        // 6
        ],
    );
    let driver = fix(
        "driver",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        2,
        4,
        vec![Pool::Callee("holder"), Pool::Callee("ord")],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            mov(3, 0),                     // 1: stage a
            mov(4, 1),                     // 2: stage b
            kconst(5, 1),                  // 3: the comparator word for f's slot
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 4: the refused body answers interpreted
            mov(2, 3),                     // 5
            ret(2),                        // 6
        ],
    );
    assert_tier_pair(
        MODULE,
        &[ord, holder, driver],
        "driver",
        &[Value::I64(7), Value::I64(5)],
        Some(&[NWord::I(5)]),
        &["ord"],
    );
}

/// The combinators' page: one covered function runs `map`, `filter`,
/// `count`, `partition`, and `map_count` over a real list and a real
/// map, every lambda a baked mint, every answer folding into the scalar
/// (3 + 1 + 3 + 1 + 0 + 3, the positional weights in between). Both
/// tiers answer the same through the hosted seam.
// the body is the instruction set's own arms, one to one — the size is
// the fixture's five sites and their stagings, not a refactor smell
#[allow(clippy::too_many_lines)]
#[test]
fn tier_pair_the_combinator_pages_answer_identically() {
    let inc = fix(
        "inc",
        &[SlotType::I64, SlotType::I64, SlotType::I64],
        1,
        0,
        vec![Pool::Int(1)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kimm(1, 0),                    // 1: one
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 2: x + 1
            ret(2),                        // 3
        ],
    );
    let is_two = fix(
        "is_two",
        &[SlotType::I64, SlotType::I64, SlotType::Bool],
        1,
        0,
        vec![Pool::Int(2)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kimm(1, 0),                    // 1: two
            Uop::EqI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 2: x == 2
            ret(2),                        // 3
        ],
    );
    let yes_fn = fix(
        "yes_fn",
        &[SlotType::I64, SlotType::Bool],
        1,
        0,
        vec![Pool::Bool(true)],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            kconst(1, 0),                  // 1
            ret(1),                        // 2
        ],
    );
    let yes_kv = fix(
        "yes_kv",
        &[SlotType::I64, SlotType::I64, SlotType::Bool],
        2,
        0,
        vec![Pool::Bool(true)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kconst(2, 0),                  // 1
            ret(2),                        // 2
        ],
    );
    let no_fn = fix(
        "no_fn",
        &[SlotType::I64, SlotType::Bool],
        1,
        0,
        vec![Pool::Bool(false)],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            kconst(1, 0),                  // 1
            ret(1),                        // 2
        ],
    );
    let comb = fix(
        "comb",
        &[
            SlotType::Ref, // 0: xs
            SlotType::Ref, // 1: m
            SlotType::I64, // 2: r
            SlotType::Ref, // 3: mapped
            SlotType::Ref, // 4: kept
            SlotType::Ref, // 5: yes
            SlotType::Ref, // 6: no
            SlotType::I64, // 7: t
            SlotType::Raw, // 8: overlay head
            SlotType::Raw, // 9
            SlotType::Raw, // 10
            SlotType::Raw, // 11
        ],
        2,
        4,
        vec![
            Pool::NativeCallBuiltin(rows::PARTITION_ROW, &[SlotType::Ref, SlotType::Ref]), // 0
            Pool::Builtin(rows::COLL_LEN),                                                 // 1
            Pool::Builtin(rows::LIST_MAP),                                                 // 2
            Pool::Builtin(rows::FILTER_ROW),                                               // 3
            Pool::Builtin(rows::COUNT_ROW),                                                // 4
            Pool::NativeCallBuiltin(rows::MAP_COUNT_ROW, &[SlotType::I64]),                // 5
            Pool::Callee("inc"),                                                           // 6
            Pool::Callee("is_two"),                                                        // 7
            Pool::Callee("yes_fn"),                                                        // 8
            Pool::Callee("no_fn"),                                                         // 9
            Pool::Callee("yes_kv"),                                                        // 10
            Pool::Int(LIST_INSTANCE),                                                      // 11
            Pool::Int(MAP_INSTANCE),                                                       // 12
            Pool::Int(10),                                                                 // 13
            Pool::Int(100),                                                                // 14
            Pool::Int(1000),                                                               // 15
            Pool::Int(10),                                                                 // 12
            Pool::Int(100),                                                                // 13
            Pool::Int(1000),                                                               // 14
        ],
        vec![
            Uop::Funcf { frame_slots: 12 }, // 0
            kimm(10, 11),                   // 1: evidence = list
            kimm(11, 12),                   // 2: evidence = the element type
            mov(8, 0),                      // 3: stage xs
            kconst(9, 6),                   // 4: the inc mint
            Uop::Callg {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 5: mapped = [4, 2, 3]
            mov(3, 8),                      // 4
            mov(8, 3),                      // 5: stage mapped
            kconst(9, 7),                   // 6: the is_two mint
            Uop::Callg {
                callee: ConstIdx(3),
                nargs: 2,
            }, // 7: kept = [2]
            mov(4, 8),                      // 8
            mov(8, 0),                      // 9: stage xs
            kconst(9, 8),                   // 10: the yes mint
            Uop::Callg {
                callee: ConstIdx(4),
                nargs: 2,
            }, // 11: count(xs) = 3
            mov(2, 8),                      // 12: r = 3
            mov(8, 0),                      // 13: stage xs
            kconst(9, 9),                   // 14: the no mint
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 15: partition(xs) = ([], xs)
            mov(5, 8),                      // 16: yes
            mov(6, 9),                      // 17: no
            mov(8, 1),                      // 18: stage m
            kconst(9, 10),                  // 19: the key-and-value mint
            kimm(10, 11),                   // 20: evidence = map
            kimm(11, 11),                   // 21
            Uop::Callg {
                callee: ConstIdx(5),
                nargs: 2,
            }, // 22: map_count(m) = 1
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 23: r = 4
            mov(8, 3),                      // 24: stage mapped
            kimm(9, 11),                    // 25: evidence = list
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 26: len(mapped) = 3
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 27: r = 7
            mov(8, 4),                      // 28: stage kept
            kimm(9, 11),                    // 29
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 30: len(kept) = 1
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 31: r = 8
            kimm(8, 13),                    // 32: t = 10
            Uop::MulI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 33: r = 80
            mov(8, 5),                      // 34: stage yes
            kimm(9, 11),                    // 35
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 36: len(yes) = 0
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 37: r = 80
            kimm(8, 14),                    // 38: t = 100
            Uop::MulI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 39: r = 8000
            mov(8, 6),                      // 40: stage no
            kimm(9, 11),                    // 41
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 42: len(no) = 3
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 43: r = 8003
            kimm(8, 15),                    // 44: t = 1000
            Uop::MulI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 45: r = 8003000
            ret(2),                         // 46
        ],
    );
    let drive = fix(
        "drive",
        &[
            SlotType::Ref, // 0: xs
            SlotType::Ref, // 1: m
            SlotType::Raw, // 2: overlay head, answers
            SlotType::Raw, // 3
            SlotType::Raw, // 4
            SlotType::Raw, // 5
        ],
        0,
        4,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Builtin(rows::MAP_NEW),   // 2
            Pool::Builtin(rows::MAP_SET),   // 3
            Pool::Int(3),                   // 4
            Pool::Int(1),                   // 5
            Pool::Int(2),                   // 6
            Pool::Int(100),                 // 7
            Pool::Int(41),                  // 8
            Pool::Callee("comb"),           // 9
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 2),                     // 2: xs
            mov(2, 0),                     // 3: stage xs
            kimm(3, 4),                    // 4: 3
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [3]
            mov(0, 2),                     // 6
            mov(2, 0),                     // 7
            kimm(3, 5),                    // 8: 1
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [3, 1]
            mov(0, 2),                     // 10
            mov(2, 0),                     // 11
            kimm(3, 6),                    // 12: 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 13: [3, 1, 2]
            mov(0, 2),                     // 14: xs = the answer
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 0,
            }, // 15: {}
            mov(1, 2),                     // 16: m
            mov(2, 1),                     // 17: stage m
            kimm(3, 7),                    // 18: key 100
            kimm(4, 8),                    // 19: value 41
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 3,
            }, // 20: {100: 41}
            mov(1, 2),                     // 21: m = the answer
            mov(2, 0),                     // 22: stage xs
            mov(3, 1),                     // 23: stage m
            Uop::Call {
                callee: ConstIdx(9),
                nargs: 2,
            }, // 24: the combinator page answers 8003000
            ret(2),                        // 25
        ],
    );
    let defs = vec![inc, is_two, yes_fn, yes_kv, no_fn, comb, drive];
    assert_tier_pair(
        MODULE,
        &defs,
        "drive",
        &[],
        Some(&[NWord::I(8_003_000)]),
        &[
            "inc", "is_two", "yes_fn", "yes_kv", "no_fn", "comb", "drive",
        ],
    );
}

/// The fold pipelines' page: the interior staging one row spells — the
/// staged init span rides between the leading named word (the list) and
/// the final named word (the callable) — and the honest fold answer the
/// site's pool record carries. The int fold's answer register feeds an
/// `AddI64` directly (the Raw-register face the census named), the str
/// fold's `Ref` answer rides the covered byte-length row; both tiers
/// answer the same through the hosted seam.
#[test]
fn tier_pair_the_fold_pipelines_answer_identically() {
    let add = fix(
        "add",
        &[SlotType::I64, SlotType::I64, SlotType::I64],
        2,
        0,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1: acc + x
            ret(2),                        // 2
        ],
    );
    let pick = fix(
        "pick",
        &[SlotType::Ref, SlotType::Ref, SlotType::Ref],
        2,
        0,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(2, 1),                     // 1: the later element
            ret(2),                        // 2
        ],
    );
    let foldpage = fix(
        "foldpage",
        &[
            SlotType::Ref, // 0: xs_i
            SlotType::I64, // 1: init_i
            SlotType::Ref, // 2: xs_s
            SlotType::Ref, // 3: init_s
            SlotType::I64, // 4: r
            SlotType::Ref, // 5: last
            SlotType::Raw, // 6: overlay head
            SlotType::Raw, // 7
            SlotType::Raw, // 8
            SlotType::Raw, // 9
        ],
        4,
        4,
        vec![
            Pool::NativeCallBuiltin(rows::REDUCE_ROW, &[SlotType::I64]), // 0
            Pool::NativeCallBuiltin(rows::REDUCE_ROW, &[SlotType::Ref]), // 1
            Pool::Callee("add"),                                         // 2
            Pool::Callee("pick"),                                        // 3
            Pool::Builtin(rows::STR_BYTE_LEN),                           // 4
            Pool::Int(LIST_INSTANCE),                                    // 5
            Pool::Int(10),                                               // 6
        ],
        vec![
            Uop::Funcf { frame_slots: 10 }, // 0
            mov(6, 0),                      // 1: stage xs_i
            mov(7, 1),                      // 2: stage the int init
            kconst(8, 2),                   // 3: the add mint
            kimm(9, 5),                     // 4: evidence = list
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 5: sum = 6 over init 1 = 7
            Uop::AddI64 {
                dst: 4,
                lhs: 1,
                rhs: 6,
            }, // 6: the answer register folds typed
            mov(6, 2),                      // 7: stage xs_s
            mov(7, 3),                      // 8: stage the str init
            kconst(8, 3),                   // 9: the pick mint
            kimm(9, 5),                     // 10: evidence = list
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 3,
            }, // 11: last = "cde"
            mov(5, 6),                      // 12
            mov(6, 5),                      // 13: stage last
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 1,
            }, // 14: byte_len("cde") = 3
            kimm(7, 6),                     // 15: t = 10
            Uop::MulI64 {
                dst: 4,
                lhs: 4,
                rhs: 7,
            }, // 16: r = 70
            Uop::AddI64 {
                dst: 4,
                lhs: 4,
                rhs: 6,
            }, // 17: r = 73
            ret(4),                         // 18
        ],
    );
    let drive = fix(
        "drive",
        &[
            SlotType::I64, // 0: r
            SlotType::Ref, // 1: the list
            SlotType::Ref, // 2: the str word
            SlotType::Ref, // 3: the empty init
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
            SlotType::Raw, // 6
            SlotType::Raw, // 7
        ],
        0,
        4,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Callee("foldpage"),       // 2
            Pool::Str("ab"),                // 3
            Pool::Str("cde"),               // 4
            Pool::Str(""),                  // 5
            Pool::Int(3),                   // 6
            Pool::Int(1),                   // 7
            Pool::Int(2),                   // 8
            Pool::Int(1),                   // 9
        ],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(1, 4),                     // 2
            mov(4, 1),                     // 3
            kimm(5, 6),                    // 4: 3
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [3]
            mov(1, 4),                     // 6
            mov(4, 1),                     // 7
            kimm(5, 7),                    // 8: 1
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [3, 1]
            mov(1, 4),                     // 10
            mov(4, 1),                     // 11
            kimm(5, 8),                    // 12: 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 13: [3, 1, 2]
            mov(1, 4),                     // 14
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 15: []
            mov(2, 4),                     // 16
            Uop::Kstr {
                dst: 3,
                kidx: ConstIdx(3),
            }, // 17: "ab"
            mov(4, 2),                     // 18
            mov(5, 3),                     // 19
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 20: ["ab"]
            mov(2, 4),                     // 21
            Uop::Kstr {
                dst: 3,
                kidx: ConstIdx(4),
            }, // 22: "cde"
            mov(4, 2),                     // 23
            mov(5, 3),                     // 24
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 25: ["ab", "cde"]
            mov(2, 4),                     // 26
            Uop::Kstr {
                dst: 3,
                kidx: ConstIdx(5),
            }, // 27: "" — the init word, its own body slot
            mov(4, 1),                     // 28: stage xs_i
            kimm(5, 9),                    // 29: stage the int init
            mov(6, 2),                     // 30: stage xs_s
            mov(7, 3),                     // 31: stage the str init
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 4,
            }, // 32: 83
            mov(0, 4),                     // 33
            ret(0),                        // 34
        ],
    );
    let defs = vec![add, pick, foldpage, drive];
    assert_tier_pair(MODULE, &defs, "drive", &[], Some(&[NWord::I(83)]), &[
        "add", "pick", "foldpage", "drive",
    ]);
}

/// The `list[int]#sum` face: the fold's call-to-ret chain — the ret
/// rides the call's answer register, its boundary kind the solved fold
/// kind the pool record carries (`Facts.answer == I64`, the
/// `AnswerKindUnspelled` refusal retired green) — both tiers answering
/// the same through the page hop.
#[test]
fn tier_pair_the_sum_ret_spells_its_boundary_kind() {
    let add = fix(
        "add",
        &[SlotType::I64, SlotType::I64, SlotType::I64],
        2,
        0,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            ret(2),                        // 2
        ],
    );
    let sumf = fix(
        "sumf",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: init
            SlotType::I64, // 2: r — the ret slot, its kind the fold's
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        2,
        4,
        vec![
            Pool::NativeCallBuiltin(rows::REDUCE_ROW, &[SlotType::I64]), // 0
            Pool::Int(LIST_INSTANCE),                                    // 1
            Pool::Callee("add"),                                         // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            mov(3, 0),                     // 1: stage xs
            mov(4, 1),                     // 2: stage the init
            kconst(5, 2),                  // 3: the add mint
            kimm(6, 1),                    // 4: evidence = list
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 5: the fold answers the overlay head
            mov(2, 3),                     // 6
            ret(2),                        // 7
        ],
    );
    let drive = fix(
        "drive",
        &[
            SlotType::I64, // 0: r
            SlotType::Ref, // 1: xs
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Callee("sumf"),           // 2
            Pool::Int(3),                   // 3
            Pool::Int(1),                   // 4
            Pool::Int(2),                   // 5
            Pool::Int(1),                   // 6
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(1, 2),                     // 2
            mov(2, 1),                     // 3
            kimm(3, 3),                    // 4: 3
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [3]
            mov(1, 2),                     // 6
            mov(2, 1),                     // 7
            kimm(3, 4),                    // 8: 1
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [3, 1]
            mov(1, 2),                     // 10
            mov(2, 1),                     // 11
            kimm(3, 5),                    // 12: 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 13: [3, 1, 2]
            mov(1, 2),                     // 14
            mov(2, 1),                     // 15: stage xs
            kimm(3, 6),                    // 16: stage the init
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 17: sum = 7
            mov(0, 2),                     // 18
            ret(0),                        // 19
        ],
    );
    let defs = vec![add, sumf, drive];
    assert_tier_pair(MODULE, &defs, "drive", &[], Some(&[NWord::I(7)]), &[
        "add", "sumf", "drive",
    ]);
}

/// A trapping fold lambda rides the hosted-trap face: the fold's lambda
/// divides by zero mid-drive, the shim stashes the trap and pops the
/// kept reentry frame, and the report rebuilds the chain — the lambda
/// innermost at the CALLG word, the fold page hosted behind the
/// sentinel, the driver at its call site. Whole backtrace equality.
#[test]
fn tier_pair_a_fold_lambda_trap_rides_the_hosted_report() {
    let boom = fix(
        "boom",
        &[
            SlotType::I64, // 0: acc
            SlotType::I64, // 1: x
            SlotType::I64, // 2: the one
            SlotType::I64, // 3: r
        ],
        2,
        0,
        vec![Pool::Int(1)],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            kimm(2, 0),                    // 1: one
            Uop::SubI64 {
                dst: 3,
                lhs: 1,
                rhs: 2,
            }, // 2: x - 1
            Uop::DivI64 {
                dst: 3,
                lhs: 0,
                rhs: 3,
            }, // 3: the zero divisor at x = 1
            ret(3),                        // 4
        ],
    );
    let foldpage = fix(
        "foldpage",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
            SlotType::Raw, // 4
            SlotType::Raw, // 5
        ],
        1,
        4,
        vec![
            Pool::NativeCallBuiltin(rows::REDUCE_ROW, &[SlotType::I64]), // 0
            Pool::Callee("boom"),                                        // 1
            Pool::Int(LIST_INSTANCE),                                    // 2
            Pool::Int(0),                                                // 3
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(1, 3),                    // 1: r = 0
            mov(2, 0),                     // 2: stage xs
            kimm(3, 3),                    // 3: the zero init
            kconst(4, 1),                  // 4: the boom mint
            kimm(5, 2),                    // 5: evidence = list
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 6: the lambda traps mid-drive
            mov(1, 2),                     // 7 (dead: the frame traps)
            ret(1),                        // 8 (dead)
        ],
    );
    let drive = fix(
        "drive",
        &[
            SlotType::I64, // 0: r
            SlotType::Ref, // 1: xs
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Callee("foldpage"),       // 2
            Pool::Int(2),                   // 3
            Pool::Int(1),                   // 4
            Pool::Int(3),                   // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(1, 2),                     // 2
            mov(2, 1),                     // 3
            kimm(3, 3),                    // 4: 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [2]
            mov(1, 2),                     // 6
            mov(2, 1),                     // 7
            kimm(3, 4),                    // 8: 1
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [2, 1]
            mov(1, 2),                     // 10
            mov(2, 1),                     // 11
            kimm(3, 5),                    // 12: 3
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 13: [2, 1, 3]
            mov(1, 2),                     // 14
            mov(2, 1),                     // 15: stage xs
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 16: the fold page traps inside its hosted drive
            mov(0, 2),                     // 17 (dead)
            ret(0),                        // 18 (dead)
        ],
    );
    assert_tier_trap_pair(MODULE, &[boom, foldpage, drive], "drive", &[], &[
        "boom", "foldpage", "drive",
    ]);
}

/// The fold's staged callable word a mint does not name — a
/// callable-defaulted parameter slot — keeps the fold page the
/// interpreter's at the staged kinds, both tiers answering the same
/// while the minted lambda's own page flips.
#[test]
fn tier_pair_the_parameter_fold_lambda_stays_interpreted() {
    let add = fix(
        "add",
        &[SlotType::I64, SlotType::I64, SlotType::I64],
        2,
        0,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            ret(2),                        // 2
        ],
    );
    let holder = fix(
        "holder",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: init
            SlotType::Fn,  // 2: f — the parameter the body never mints
            SlotType::I64, // 3: r
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
            SlotType::Raw, // 6
            SlotType::Raw, // 7
        ],
        3,
        4,
        vec![
            Pool::NativeCallBuiltin(rows::REDUCE_ROW, &[SlotType::I64]), // 0
            Pool::Int(LIST_INSTANCE),                                    // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            mov(4, 0),                     // 1: stage xs
            mov(5, 1),                     // 2: stage the init
            mov(6, 2),                     // 3: stage the parameter's word
            kimm(7, 1),                    // 4: evidence = list
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 5: the fold runs, the page stays interpreted
            mov(3, 4),                     // 6
            ret(3),                        // 7
        ],
    );
    let drive = fix(
        "drive",
        &[
            SlotType::I64, // 0: r
            SlotType::Ref, // 1: xs
            SlotType::Fn,  // 2: f
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
            SlotType::Raw, // 5
        ],
        0,
        3,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Callee("add"),            // 2
            Pool::Callee("holder"),         // 3
            Pool::Int(3),                   // 4
            Pool::Int(1),                   // 5
            Pool::Int(2),                   // 6
            Pool::Int(1),                   // 7
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(1, 3),                     // 2
            mov(3, 1),                     // 3
            kimm(4, 4),                    // 4: 3
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [3]
            mov(1, 3),                     // 6
            mov(3, 1),                     // 7
            kimm(4, 5),                    // 8: 1
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [3, 1]
            mov(1, 3),                     // 10
            mov(3, 1),                     // 11
            kimm(4, 6),                    // 12: 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 13: [3, 1, 2]
            mov(1, 3),                     // 14
            kconst(2, 2),                  // 15: the add mint
            mov(3, 1),                     // 16: stage xs
            kimm(4, 7),                    // 17: stage the init
            mov(5, 2),                     // 18: stage f
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 3,
            }, // 19: the refused fold answers interpreted
            mov(0, 3),                     // 20
            ret(0),                        // 21
        ],
    );
    let defs = vec![add, holder, drive];
    assert_tier_pair(MODULE, &defs, "drive", &[], Some(&[NWord::I(7)]), &["add"]);
}

/// The fork site stays the interpreter's: the fork-join pair stays off
/// the covered list by the parked-site ruling, so the row-slot gate
/// refuses the site before staging — the fold-adjacent page keeps its
/// interpreted dispatch, the minted lambda's own page flips beside it.
#[test]
fn tier_pair_the_fork_site_stays_interpreted() {
    let wrap = fix(
        "wrap",
        &[
            SlotType::I64, // 0: x
            SlotType::Ref, // 1: r
            SlotType::Raw, // 2: overlay head
        ],
        1,
        1,
        vec![Pool::Builtin(rows::LIST_NEW)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: the fresh list
            mov(1, 2),                     // 2
            ret(1),                        // 3
        ],
    );
    let parpage = fix(
        "parpage",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Ref, // 2: mapped
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        1,
        4,
        vec![
            Pool::Builtin(rows::PAR_MAP_ROW), // 0
            Pool::Builtin(rows::COLL_LEN),    // 1
            Pool::Callee("wrap"),             // 2
            Pool::Int(LIST_INSTANCE),         // 3
            Pool::Int(0),                     // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            kimm(1, 4),                    // 1: r = 0
            mov(3, 0),                     // 2: stage xs
            kconst(4, 2),                  // 3: the wrap mint
            kimm(5, 3),                    // 4: evidence = the list instance
            kimm(6, 3),                    // 5: evidence = the answer instance
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 6: the fork site, the row-slot gate's refusal
            mov(2, 3),                     // 7
            mov(3, 2),                     // 8: stage mapped
            kimm(4, 3),                    // 9: evidence = list
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 10: len(mapped) = 3
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 11: r = 3
            ret(1),                        // 12
        ],
    );
    let drive = fix(
        "drive",
        &[
            SlotType::I64, // 0: r
            SlotType::Ref, // 1: xs
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Callee("parpage"),        // 2
            Pool::Int(3),                   // 3
            Pool::Int(1),                   // 4
            Pool::Int(2),                   // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(1, 2),                     // 2
            mov(2, 1),                     // 3
            kimm(3, 3),                    // 4: 3
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [3]
            mov(1, 2),                     // 6
            mov(2, 1),                     // 7
            kimm(3, 4),                    // 8: 1
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [3, 1]
            mov(1, 2),                     // 10
            mov(2, 1),                     // 11
            kimm(3, 5),                    // 12: 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 13: [3, 1, 2]
            mov(1, 2),                     // 14
            mov(2, 1),                     // 15: stage xs
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 16: 3
            mov(0, 2),                     // 17
            ret(0),                        // 18
        ],
    );
    let defs = vec![wrap, parpage, drive];
    assert_tier_pair(MODULE, &defs, "drive", &[], Some(&[NWord::I(3)]), &["wrap"]);
}

/// The sort's page: the ord-routed sort re-enters its comparator per
/// merge step through the hosted seam, and the sorted order reads back
/// through the covered checked read — `sort([3, 1, 2])` answers
/// `1 * 100 + 2 * 10 + 3 = 123`, both tiers identical.
#[test]
fn tier_pair_the_sort_page_answers_identically() {
    let ord = fix(
        "ord",
        &[SlotType::I64, SlotType::I64, SlotType::I64],
        2,
        1,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::SubI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1: a - b, ascending
            ret(2),                        // 2
        ],
    );
    let sortp = fix(
        "sortp",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Ref, // 2: sorted
            SlotType::I64, // 3: t
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        1,
        3,
        vec![
            Pool::NativeCallBuiltin(rows::SORT_ROW, &[SlotType::Ref]), // 0
            Pool::NativeCallBuiltin(rows::LIST_GET, &[SlotType::Tag, SlotType::I64]), // 1
            Pool::Callee("ord"),                                       // 2
            Pool::Int(LIST_INSTANCE),                                  // 3
            Pool::Int(0),                                              // 4
            Pool::Int(1),                                              // 5
            Pool::Int(2),                                              // 6
            Pool::Int(10),                                             // 7
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            mov(4, 0),                     // 1: stage xs
            kconst(5, 2),                  // 2: the comparator mint
            kimm(6, 3),                    // 3: evidence = list
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4: sorted = [1, 2, 3]
            mov(2, 4),                     // 5
            mov(4, 2),                     // 6: stage sorted
            kimm(5, 4),                    // 7: index 0
            kimm(6, 3),                    // 8: evidence = list
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: get(0) = 1
            mov(1, 5),                     // 10: r = 1
            mov(4, 2),                     // 11
            kimm(5, 5),                    // 12: index 1
            kimm(6, 3),                    // 13
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 14: get(1) = 2
            kimm(3, 7),                    // 15: t = 10
            Uop::MulI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 16: r = 10
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 5,
            }, // 17: r = 12
            mov(4, 2),                     // 18
            kimm(5, 6),                    // 19: index 2
            kimm(6, 3),                    // 20
            Uop::Callg {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 21: get(2) = 3
            Uop::MulI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 22: r = 120
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 5,
            }, // 23: r = 123
            ret(1),                        // 24
        ],
    );
    let drive = fix(
        "drive",
        &[
            SlotType::Ref, // 0: xs
            SlotType::I64, // 1: r
            SlotType::Raw, // 2: overlay head, answers
            SlotType::Raw, // 3
            SlotType::Raw, // 4
        ],
        0,
        3,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Int(3),                   // 2
            Pool::Int(1),                   // 3
            Pool::Int(2),                   // 4
            Pool::Callee("sortp"),          // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: []
            mov(0, 2),                     // 2: xs
            mov(2, 0),                     // 3: stage xs
            kimm(3, 2),                    // 4: 3
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 5: [3]
            mov(0, 2),                     // 6
            mov(2, 0),                     // 7
            kimm(3, 3),                    // 8: 1
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 9: [3, 1]
            mov(0, 2),                     // 10
            mov(2, 0),                     // 11
            kimm(3, 4),                    // 12: 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 13: [3, 1, 2]
            mov(0, 2),                     // 14: xs = the answer
            mov(2, 0),                     // 15: stage xs
            Uop::Call {
                callee: ConstIdx(5),
                nargs: 1,
            }, // 16: the sort page answers its fold: 123
            mov(1, 2),                     // 17: r takes the raw word
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 1,
            }, // 18: the fold re-types: 246
            ret(1),                        // 19
        ],
    );
    assert_tier_pair(
        MODULE,
        &[ord, sortp, drive],
        "drive",
        &[],
        Some(&[NWord::I(246)]),
        &["ord", "sortp", "drive"],
    );
}

// ---- lane-t2rows: the str row set and the map make/set rows ----
//
// The strings and maps kernels' named tier-2 faces: the six str rows
// (split, index_of, replace, parse_int, char_at, substring) and the map
// make/set pair, one page over each kernel's body shape. The str rows
// ride their two calling classes — the register rows' two words, the
// window rows' parked lists the writer packs a kinds word for — and the
// map pair rides the window class's hooked store (the map store's own
// face beside the list pushes'). The `.ok/.err` closure pair stays out
// of scope (word1-calls' named remainder): every fixture here folds its
// checked answers through scalar adds, never a staged lambda.

/// The str rows' page: the checked slice, the parse, the char read, the
/// search, the replacement, and the separator-union split in one body,
/// every honest answer folded into one scalar — 499, the terms 2, 5,
/// 413, 0, 59, 9, 1, 0, 6, and 4. The misses ride the answer span like
/// the hits: the `none` and `parse_err` discriminants and their
/// payloads fold too, so a lost word moves the total.
#[allow(clippy::too_many_lines)]
#[test]
fn tier_pair_the_str_rows_answer_their_pages() {
    let page = fix(
        "str_rows",
        &[
            SlotType::Ref, // 0: s
            SlotType::Ref, // 1: needle
            SlotType::Ref, // 2: with
            SlotType::Ref, // 3: lit (the pool strings)
            SlotType::Tag, // 4: the separator union's tag word
            SlotType::Ref, // 5: the text member's inert region word
            SlotType::I64, // 6: r
            SlotType::Ref, // 7: part
            SlotType::Raw, // 8: overlay head
            SlotType::Raw, // 9
            SlotType::Raw, // 10
            SlotType::Raw, // 11
            SlotType::Raw, // 12: the split's fifth staged word
        ],
        3,
        5,
        vec![
            Pool::NativeCallBuiltin(rows::SUBSTRING, &[SlotType::Tag, SlotType::Ref]), // 0
            Pool::Builtin(rows::PARSE_INT),                                            // 1
            Pool::NativeCallBuiltin(rows::CHAR_AT, &[SlotType::Tag, SlotType::I64]),   // 2
            Pool::NativeCallBuiltin(rows::INDEX_OF, &[SlotType::Tag, SlotType::I64]),  // 3
            Pool::Builtin(rows::REPLACE),                                              // 4
            Pool::Builtin(rows::SPLIT_ROW),                                            // 5
            Pool::Builtin(rows::STR_BYTE_LEN),                                         // 6
            Pool::Builtin(rows::COLL_LEN),                                             // 7
            Pool::Str("413"),                                                          // 8
            Pool::Str("z"),                                                            // 9
            Pool::Int(1),                                                              // 10
            Pool::Int(3),                                                              // 11
            Pool::Int(5),                                                              // 12
            Pool::Int(9),                                                              // 13
            Pool::Int(59),                                                             // 14
            Pool::Int(203),                                                            // 15
            Pool::Int(0),                                                              // 16
            Pool::Int(LIST_INSTANCE),                                                  // 17
            Pool::NativeCallBuiltin(rows::SUBSTRING, &[SlotType::Tag, SlotType::I64]), /* 18: the miss site */
        ],
        vec![
            Uop::Funcf { frame_slots: 13 }, // 0
            kimm(6, 16),                    // 1: r = 0
            mov(8, 0),                      // 2
            kimm(9, 10),                    // 3
            kimm(10, 11),                   // 4
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 5: substring hit [1,3)
            mov(7, 9),                      // 6: the part
            mov(8, 7),                      // 7
            Uop::Call {
                callee: ConstIdx(6),
                nargs: 1,
            }, // 8: byte_len(";b") = 2
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 8,
            }, // 9: r = 2
            mov(8, 0),                      // 10
            kimm(9, 12),                    // 11
            kimm(10, 13),                   // 12
            Uop::Call {
                callee: ConstIdx(18),
                nargs: 3,
            }, // 13: substring miss [5,9), the int-payload site
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 9,
            }, // 14: the none payload 5 rides, r = 7
            Uop::KstrBorrow {
                dst: 3,
                kidx: ConstIdx(8),
            }, // 15: "413"
            mov(8, 3),                      // 16
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 17: parse ok
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 9,
            }, // 18: r = 420
            mov(8, 1),                      // 19: the needle ";"
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 20: parse miss (the stop 0)
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 9,
            }, // 21: r = 420
            mov(8, 0),                      // 22
            kimm(9, 10),                    // 23
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 24: char_at hit (';' = 59)
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 9,
            }, // 25: r = 479
            mov(8, 0),                      // 26
            kimm(9, 13),                    // 27
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 28: char_at miss (the 9)
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 9,
            }, // 29: r = 488
            mov(8, 0),                      // 30
            mov(9, 1),                      // 31
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 2,
            }, // 32: index_of hit (char 1)
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 9,
            }, // 33: r = 489
            Uop::KstrBorrow {
                dst: 3,
                kidx: ConstIdx(9),
            }, // 34: "z"
            mov(8, 0),                      // 35
            mov(9, 3),                      // 36
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 2,
            }, // 37: index_of miss (the 0)
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 9,
            }, // 38: r = 489
            mov(8, 0),                      // 39
            mov(9, 1),                      // 40
            mov(10, 2),                     // 41
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 3,
            }, // 42: replace
            mov(7, 8),                      // 43
            mov(8, 7),                      // 44
            Uop::Call {
                callee: ConstIdx(6),
                nargs: 1,
            }, // 45: byte_len("aXbXcX") = 6
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 8,
            }, // 46: r = 495
            Uop::KstrBorrow {
                dst: 5,
                kidx: ConstIdx(9),
            }, // 47: the inert text member word
            Uop::TagNew { dst: 4, tag: 203 }, // 48: the char member's tag
            mov(8, 0),                      // 49
            mov(9, 4),                      // 50
            mov(10, 5),                     // 51
            kimm(11, 14),                   // 52: the ';' code point
            kimm(12, 15),                   // 53: the char member's tag id
            Uop::Call {
                callee: ConstIdx(5),
                nargs: 5,
            }, // 54: split
            mov(7, 8),                      // 55: the parts list
            mov(8, 7),                      // 56
            kimm(9, 17),                    // 57: the list evidence
            Uop::Callg {
                callee: ConstIdx(7),
                nargs: 1,
            }, // 58: coll_len = 4
            Uop::AddI64 {
                dst: 6,
                lhs: 6,
                rhs: 8,
            }, // 59: r = 499
            ret(6),                         // 60
        ],
    );
    let entry = fix(
        "str_drive",
        &[
            SlotType::Ref, // 0: s
            SlotType::Ref, // 1: needle
            SlotType::Ref, // 2: with
            SlotType::I64, // 3: the answer, re-typed off the raw overlay
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        0,
        3,
        vec![
            Pool::Str("a;b;c;"),      // 0
            Pool::Str(";"),           // 1
            Pool::Str("X"),           // 2
            Pool::Callee("str_rows"), // 3
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: "a;b;c;"
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2: ";"
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(2),
            }, // 3: "X"
            mov(4, 0),                     // 4
            mov(5, 1),                     // 5
            mov(6, 2),                     // 6
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 3,
            }, // 7: the page answers
            mov(3, 4),                     // 8: the answer re-typed
            ret(3),                        // 9
        ],
    );
    let defs = vec![page, entry];
    assert_same(
        MODULE,
        &defs,
        "str_drive",
        &[],
        Some(&[NWord::I(499)]),
        false,
    );
    // the page compiles whole; the drive's answer register types by the
    // page's ret slot, so the driver's own page flips too, the tier-1
    // call seam entering the compiled leaf on the drive
    assert_tier_pair(MODULE, &defs, "str_drive", &[], Some(&[NWord::I(499)]), &[
        "str_rows",
        "str_drive",
    ]);
}

/// The span answer's edge carry: a checked read whose two answer words
/// ride a tag-test join. The answer's words land on the overlay head, the
/// join's block parameters anchor those same overlay positions, and the
/// arms mint fresh registers before the join reads the carried payload —
/// the shape that caught the scratch pool handing a fresh word over a
/// slot position a carried block parameter still held. The parse row is
/// the fallible register row; the extraction folds the payload in the
/// join, the only read of the answer span past its own block.
#[test]
fn tier_pair_a_parse_answer_survives_the_tag_join() {
    let leaf = fix(
        "parse_leaf",
        &[
            SlotType::Ref,  // 0: s
            SlotType::Bool, // 1: the ok test
            SlotType::Tag,  // 2: the arm's tag word
            SlotType::I64,  // 3: acc
            SlotType::Raw,  // 4: overlay head (the tag word)
            SlotType::Raw,  // 5: the payload word
        ],
        1,
        2,
        vec![Pool::Builtin(rows::PARSE_INT), Pool::Int(100), Pool::Int(7)],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(3, 1),                    // 1: acc = 100
            mov(4, 0),                     // 2: stage s
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: parse: [tag@4, val@5]
            Uop::TagTest {
                dst: 1,
                src: 4,
                tag: IO_OK,
            }, // 4: is-ok
            Uop::JmpifNot { cond: 1, target: 9 }, // 5: miss -> 9
            Uop::TagNew { dst: 2, tag: 20 }, // 6: the ok arm's dead mint
            Uop::TagTest {
                dst: 1,
                src: 4,
                tag: IO_OK,
            }, // 7: the ok arm's dead test, the second fresh register
            Uop::Jmp { target: 12 },       // 8
            kimm(3, 2),                    // 9: the miss arm's answer seed
            Uop::TagNew { dst: 2, tag: 20 }, // 10: the miss arm's dead mint
            Uop::TagTest {
                dst: 1,
                src: 4,
                tag: IO_OK,
            }, /* 11: the miss arm's dead test, the second fresh
                                            * register */
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 5,
            }, // 12: the join reads the carried payload
            ret(3), // 13
        ],
    );
    let ok_entry = fix(
        "parse_ok",
        &[
            SlotType::Ref, // 0: s
            SlotType::I64, // 1: the answer
            SlotType::I64, // 2: the zero
            SlotType::Raw, // 3: overlay head (the staging word)
        ],
        0,
        1,
        vec![Pool::Str("123"), Pool::Callee("parse_leaf"), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            kimm(2, 2),                    // 2: the zero
            mov(3, 0),                     // 3: stage s at the arg head
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 4: the answer word @3
            Uop::AddI64 {
                dst: 1,
                lhs: 3,
                rhs: 2,
            }, // 5: the +0 fold re-types the raw answer register
            ret(1),                        // 6
        ],
    );
    let miss_entry = fix(
        "parse_miss",
        &[
            SlotType::Ref, // 0: s
            SlotType::I64, // 1: the answer
            SlotType::I64, // 2: the zero
            SlotType::Raw, // 3: overlay head (the staging word)
        ],
        0,
        1,
        vec![Pool::Str("x"), Pool::Callee("parse_leaf"), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            kimm(2, 2),                    // 2: the zero
            mov(3, 0),                     // 3: stage s at the arg head
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 4: the answer word @3
            Uop::AddI64 {
                dst: 1,
                lhs: 3,
                rhs: 2,
            }, // 5: the +0 fold re-types the raw answer register
            ret(1),                        // 6
        ],
    );
    let defs = vec![leaf, ok_entry, miss_entry];
    // ok: 100 + 123; miss: 7 + the reader's stop 0
    assert_tier_pair(MODULE, &defs, "parse_ok", &[], Some(&[NWord::I(223)]), &[
        "parse_leaf",
        "parse_ok",
        "parse_miss",
    ]);
    assert_tier_pair(MODULE, &defs, "parse_miss", &[], Some(&[NWord::I(7)]), &[
        "parse_leaf",
        "parse_ok",
        "parse_miss",
    ]);
}

/// The parse loop: the join-read shape inside a back-edge loop, the
/// checked parse's span answer carried into the iteration join while the
/// arms mint fresh registers, the fold and the counter riding the loop's
/// own edges — the kernel parse loop's page shape.
#[test]
fn tier_pair_a_parse_loop_folds_the_span_answer_across_its_edges() {
    let leaf = fix(
        "parse_loop",
        &[
            SlotType::Ref,  // 0: s
            SlotType::I64,  // 1: i
            SlotType::I64,  // 2: sum
            SlotType::Bool, // 3: the loop test
            SlotType::Bool, // 4: the ok test
            SlotType::Tag,  // 5: the arm's tag word
            SlotType::I64,  // 6: one
            SlotType::I64,  // 7: bound
            SlotType::Raw,  // 8: overlay head (the tag word)
            SlotType::Raw,  // 9: the payload word
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::PARSE_INT), // 0
            Pool::Int(0),                   // 1
            Pool::Int(10),                  // 2
            Pool::Int(1),                   // 3
            Pool::Int(100),                 // 4
            Pool::Str("123"),               // 5
            Pool::Int(7),                   // 6
        ],
        vec![
            Uop::Funcf { frame_slots: 10 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(5),
            }, // 1: s = "123"
            kimm(1, 1),                     // 2: i = 0
            kimm(2, 4),                     // 3: sum = 100
            kimm(6, 3),                     // 4: one = 1
            kimm(7, 2),                     // 5: bound = 10
            Uop::LtI64 {
                dst: 3,
                lhs: 1,
                rhs: 7,
            }, // 6: c = i < bound
            Uop::JmpifNot {
                cond: 3,
                target: 21,
            }, // 7: exit -> 21
            mov(8, 0),                      // 8: stage s
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 9: parse: [tag@8, n@9]
            Uop::TagTest {
                dst: 4,
                src: 8,
                tag: IO_OK,
            }, // 10: is-ok
            Uop::JmpifNot {
                cond: 4,
                target: 15,
            }, // 11: miss -> 15
            Uop::TagNew { dst: 5, tag: 20 }, // 12: the ok arm's dead mint
            Uop::TagTest {
                dst: 4,
                src: 8,
                tag: IO_OK,
            }, /* 13: the ok arm's dead test, the second fresh
                                             * register */
            Uop::Jmp { target: 18 },         // 14
            kimm(6, 6),                      // 15: the miss arm's dead seed
            Uop::TagNew { dst: 5, tag: 20 }, // 16: the miss arm's dead mint
            Uop::Jmp { target: 18 },         // 17
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 9,
            }, // 18: the join reads the carried payload
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 6,
            }, // 19: i += 1
            Uop::Jmp { target: 6 },          // 20: the back edge
            ret(2),                          // 21
        ],
    );
    let entry = fix(
        "parse_loop_drive",
        &[
            SlotType::I64, // 0: the answer
            SlotType::I64, // 1: the zero
            SlotType::Raw, // 2: overlay head
        ],
        0,
        1,
        vec![Pool::Callee("parse_loop"), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kimm(1, 1),                    // 1: the zero
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 2: the answer word @2
            Uop::AddI64 {
                dst: 0,
                lhs: 2,
                rhs: 1,
            }, // 3: the +0 fold re-types the raw answer register
            ret(0),                        // 4
        ],
    );
    let defs = vec![leaf, entry];
    // 100 + 123 * 10 iterations
    assert_tier_pair(
        MODULE,
        &defs,
        "parse_loop_drive",
        &[],
        Some(&[NWord::I(1330)]),
        &["parse_loop", "parse_loop_drive"],
    );
}

/// The checked slice's edge carry: substring's `[Tag, Ref]` answer rides
/// the same tag-test join, the hit arm staging the carried payload Ref
/// into the byte-length row's call while the miss arm folds the rejected
/// start — the window row beside the register row at the one shape.
#[test]
fn tier_pair_a_substring_answer_survives_the_tag_join() {
    let leaf = fix(
        "sub_leaf",
        &[
            SlotType::Ref,  // 0: s
            SlotType::I64,  // 1: start
            SlotType::I64,  // 2: end
            SlotType::Bool, // 3: the hit test
            SlotType::Tag,  // 4: the arm's dead tag word
            SlotType::I64,  // 5: acc
            SlotType::Raw,  // 6: overlay head (the tag word)
            SlotType::Raw,  // 7: the payload word
            SlotType::Raw,  // 8
        ],
        3,
        3,
        vec![
            Pool::NativeCallBuiltin(rows::SUBSTRING, &[SlotType::Tag, SlotType::Ref]), // 0
            Pool::Builtin(rows::STR_BYTE_LEN),                                         // 1
            Pool::Int(100),                                                            // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 9 }, // 0
            kimm(5, 2),                    // 1: acc = 100
            mov(6, 0),                     // 2
            mov(7, 1),                     // 3
            mov(8, 2),                     // 4: stage (s, start, end)
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 3,
            }, // 5: substring: [tag@6, part@7]
            Uop::TagTest {
                dst: 3,
                src: 6,
                tag: IO_OK,
            }, // 6: is-hit
            Uop::JmpifNot {
                cond: 3,
                target: 13,
            }, // 7: miss -> 13
            Uop::TagNew { dst: 4, tag: 20 }, // 8: the hit arm's dead mint
            mov(6, 7),                     // 9: stage the carried payload Ref at the head
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 10: byte_len(part) @6
            Uop::AddI64 {
                dst: 5,
                lhs: 5,
                rhs: 6,
            }, // 11: acc += len
            ret(5),                        // 12
            Uop::TagNew { dst: 4, tag: 20 }, // 13: the miss arm's dead mint
            Uop::TagTest {
                dst: 3,
                src: 6,
                tag: IO_OK,
            }, /* 14: the miss arm's dead test, the second fresh
                                            * register */
            Uop::AddI64 {
                dst: 5,
                lhs: 5,
                rhs: 7,
            }, // 15: the miss arm folds the rejected start
            ret(5), // 16
        ],
    );
    let mk_entry = |name: &'static str, start: u16, end: u16| {
        fix(
            name,
            &[
                SlotType::Ref, // 0: s
                SlotType::I64, // 1: the answer
                SlotType::I64, // 2: the zero
                SlotType::Raw, // 3: overlay head (the staging run)
                SlotType::Raw, // 4
                SlotType::Raw, // 5
            ],
            0,
            3,
            vec![
                Pool::Str("aXbXcX"),         // 0
                Pool::Callee("sub_leaf"),    // 1
                Pool::Int(i64::from(start)), // 2
                Pool::Int(i64::from(end)),   // 3
                Pool::Int(0),                // 4
            ],
            vec![
                Uop::Funcf { frame_slots: 6 }, // 0
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                }, // 1
                kimm(2, 4),                    // 2: the zero
                mov(3, 0),                     // 3: stage s at the arg head
                kimm(4, 2),                    // 4: the start
                kimm(5, 3),                    // 5: the end
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 3,
                }, // 6: the answer word @3
                Uop::AddI64 {
                    dst: 1,
                    lhs: 3,
                    rhs: 2,
                }, // 7: the +0 fold re-types the raw answer register
                ret(1),                        // 8
            ],
        )
    };
    let defs = vec![leaf, mk_entry("sub_hit", 1, 4), mk_entry("sub_miss", 7, 2)];
    // hit: 100 + byte_len("XbX") = 103; miss: the inverted request answers
    // the none member with the rejected start, 100 + 7 = 107
    assert_tier_pair(MODULE, &defs, "sub_hit", &[], Some(&[NWord::I(103)]), &[
        "sub_leaf", "sub_hit", "sub_miss",
    ]);
    assert_tier_pair(MODULE, &defs, "sub_miss", &[], Some(&[NWord::I(107)]), &[
        "sub_leaf", "sub_hit", "sub_miss",
    ]);
}

/// The map rows' page: the maps kernel's body shape — the constructor,
/// three set pairs over string keys by content, checked gets folding
/// their payloads, an overwrite re-stored and re-read, and the length —
/// one scalar (11 + 22 + 7 + 3). The set's staged window carries the
/// receiver, the key Ref, and the one-word value span; the hooked store
/// behind it is the same `map_store` face the interpreted dispatch arm
/// runs, the count moves and the copy-before-write door included.
#[allow(clippy::too_many_lines)]
#[test]
fn tier_pair_the_map_rows_build_and_store_through_the_page() {
    let page = fix(
        "map_rows",
        &[
            SlotType::Ref, // 0: m
            SlotType::Ref, // 1: lit (the key strings)
            SlotType::I64, // 2: r
            SlotType::I64, // 3: n
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
            SlotType::Raw, // 6
            SlotType::Raw, // 7: the evidence slots' tail
        ],
        0,
        4,
        vec![
            Pool::Builtin(rows::MAP_NEW_ROW), // 0
            Pool::Builtin(rows::MAP_SET_ROW), // 1
            Pool::NativeCallBuiltin(rows::MAP_GET, &[SlotType::Tag, SlotType::I64]), // 2
            Pool::Builtin(rows::MAP_LEN),     // 3
            Pool::Str("k0"),                  // 4
            Pool::Str("k1"),                  // 5
            Pool::Str("k2"),                  // 6
            Pool::Int(0),                     // 7
            Pool::Int(11),                    // 8
            Pool::Int(22),                    // 9
            Pool::Int(33),                    // 10
            Pool::Int(7),                     // 11
            Pool::Int(MAP_INSTANCE),          // 12
            Pool::Int(INT_INSTANCE),          // 13
        ],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: the empty map
            mov(0, 4),                     // 2
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(4),
            }, // 3: "k0"
            mov(4, 0),                     // 4
            mov(5, 1),                     // 5
            kimm(6, 8),                    // 6
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 3,
            }, // 7: set k0 11
            mov(0, 4),                     // 8
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(5),
            }, // 9: "k1"
            mov(4, 0),                     // 10
            mov(5, 1),                     // 11
            kimm(6, 9),                    // 12
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 3,
            }, // 13: set k1 22
            mov(0, 4),                     // 14
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(6),
            }, // 15: "k2"
            mov(4, 0),                     // 16
            mov(5, 1),                     // 17
            kimm(6, 10),                   // 18
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 3,
            }, // 19: set k2 33
            mov(0, 4),                     // 20
            kimm(2, 7),                    // 21: r = 0
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(4),
            }, // 22: "k0"
            mov(4, 0),                     // 23
            mov(5, 1),                     // 24
            kimm(6, 12),                   // 25
            kimm(7, 13),                   // 25b: the value instance
            Uop::Callg {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 26: get k0 → 11
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            }, // 27: r = 11
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(5),
            }, // 28: "k1"
            mov(4, 0),                     // 29
            mov(5, 1),                     // 30
            kimm(6, 12),                   // 31
            kimm(7, 13),                   // 31b: the value instance
            Uop::Callg {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 32: get k1 → 22
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            }, // 33: r = 33
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(5),
            }, // 34: "k1" again
            mov(4, 0),                     // 35
            mov(5, 1),                     // 36
            kimm(6, 11),                   // 37
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 3,
            }, // 38: overwrite k1 → 7
            mov(0, 4),                     // 39
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(5),
            }, // 40: "k1"
            mov(4, 0),                     // 41
            mov(5, 1),                     // 42
            kimm(6, 12),                   // 43
            kimm(7, 13),                   // 43b: the value instance
            Uop::Callg {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 44: re-get k1 → 7
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            }, // 45: r = 40
            mov(4, 0),                     // 46
            kimm(5, 12),                   // 47
            kimm(6, 13),                   // 47b: the value instance
            Uop::Callg {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 48: map_len = 3
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 4,
            }, // 49: r = 43
            ret(2),                        // 50
        ],
    );
    let defs = vec![page];
    assert_same(MODULE, &defs, "map_rows", &[], Some(&[NWord::I(43)]), false);
    assert_tier_pair(MODULE, &defs, "map_rows", &[], Some(&[NWord::I(43)]), &[
        "map_rows",
    ]);
}

// ---- the closure pair (lane/t2-closure) ----
//
// CLOSURE_NEW's covered face: the construction parks its header and
// capture block into the window and the shim allocates the object (the
// interpreted arm's store-acquires walk whole, hooks and refusal queue
// included), the interpreted CALLS over the built word enters the
// callee's page through the staged copy-in, an empty block dispatches
// like its own FuncRef, and the capture block lands past the callee's
// parameters exactly where the push's copy-in writes it. The fixtures
// keep the kernels' shapes — the factories build, the lambdas answer
// scalars over their captures, the string factory captures a Ref word,
// and the corrupted capture traps the same UnknownObject both tiers
// raise.

/// The int-capture factory pair: the maker builds the closure over its
/// parameter (CLOSURE_NEW, the minted header word beside the staged
/// capture), the entry CALLs the maker's page and CALLS the built word,
/// and the lambda answers its parameter plus the capture — the capture
/// slot's staged word, never a zero word, is the answer's other half.
#[test]
fn tier_pair_the_int_capture_factory_answers_over_the_page() {
    let adder = fix(
        "adder",
        &[
            SlotType::I64, // 0: y
            SlotType::I64, // 1: k — the capture block's word
            SlotType::Ref, // 2: the reserved closure word
            SlotType::I64, // 3: r
            SlotType::Raw, // 4: overlay head
        ],
        1,
        1,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::AddI64 {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 1: r = y + k
            ret(3),                        // 2
        ],
    );
    let mk = fix(
        "mk",
        &[
            SlotType::I64, // 0: k
            SlotType::Fn,  // 1: f — the minted header word
            SlotType::Ref, // 2: c
            SlotType::Raw, // 3: overlay head, stages the capture
        ],
        1,
        1,
        vec![Pool::Callee("adder")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            mov(3, 0),                     // 1: stage the capture
            kconst(1, 0),                  // 2: f = fn adder
            Uop::ClosureNew {
                dst: 2,
                func: 1,
                n: 1,
            }, // 3: c = the closure over k
            ret(2),                        // 4
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: r
            SlotType::Ref, // 2: c
            SlotType::Raw, // 3: overlay head
        ],
        1,
        1,
        vec![Pool::Callee("mk")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            mov(3, 0),                     // 1: stage x
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: c = mk(x)
            mov(2, 3),                     // 3
            mov(3, 0),                     // 4: stage x again
            Uop::Calls {
                callee_slot: 2,
                nargs: 1,
            }, // 5: r = c(x)
            mov(1, 3),                     // 6
            ret(1),                        // 7
        ],
    );
    // the entry stays interpreted by design (the CALLS over the built
    // word refuses the lowering), so the pair leg alone carries it: the
    // switch states answer the same, and the golden is the capture's own
    // value read back — a zeroed capture could not spell 14
    let defs = vec![adder, mk, entry];
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(7)],
        Some(&[NWord::I(14)]),
        &["adder", "mk"],
    );
}

/// The string-capture pair: the maker's page builds the closure over a
/// Ref word (the shim's store-acquire takes the edge), the lambda's page
/// reads both capture and parameter, and the placed decs the lambda's
/// exit carries balance the copy-in's counts on either tier — the answer
/// is the joined length, a scalar both comparisons can name.
#[test]
fn tier_pair_a_string_capture_moves_its_count_through_the_page() {
    let suf = fix_insts(
        "suf",
        &[
            SlotType::Ref, // 0: w
            SlotType::Ref, // 1: s — the capture block's word
            SlotType::Ref, // 2: the reserved closure word
            SlotType::I64, // 3: n
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
        ],
        1,
        2,
        vec![
            Pool::Builtin(rows::STR_CONCAT),
            Pool::Builtin(rows::STR_BYTE_LEN),
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }.into(), // 0
            mov(4, 0).into(),                     // 1: stage w
            mov(5, 1).into(),                     // 2: stage s
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }
            .into(), // 3: concat(w, s) answers the overlay head
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }
            .into(), // 4: its byte length
            mov(3, 4).into(),                     // 5: n
            Inst::Rc(RcOp::Dec { src: 0 }),       // 6
            Inst::Rc(RcOp::Dec { src: 1 }),       // 7
            ret(3).into(),                        // 8
        ],
    );
    let mks = fix_insts(
        "mks",
        &[
            SlotType::Ref, // 0: s
            SlotType::Fn,  // 1: f — the minted header word
            SlotType::Ref, // 2: c
            SlotType::Ref, /* 3: overlay head, stages the capture — the
                            * answer kinds the caller stages read here too */
        ],
        1,
        1,
        vec![Pool::Callee("suf")],
        vec![
            Uop::Funcf { frame_slots: 4 }.into(), // 0
            mov(3, 0).into(),                     // 1: stage the capture
            kconst(1, 0).into(),                  // 2: f = fn suf
            Uop::ClosureNew {
                dst: 2,
                func: 1,
                n: 1,
            }
            .into(), // 3: c = the closure over s
            Inst::Rc(RcOp::Dec { src: 0 }),       // 4: the maker's own claim dies
            ret(2).into(),                        // 5
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::Ref, // 0: w
            SlotType::Ref, // 1: c
            SlotType::Ref, // 2: s
            SlotType::I64, // 3: n
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
        ],
        0,
        2,
        vec![Pool::Callee("mks"), Pool::Str("-end"), Pool::Str("ab")],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(2),
            }, // 1: s = "ab"
            mov(4, 2),                     // 2: stage s
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: c = mks(s)
            mov(1, 4),                     // 4
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 5: w = "xy"
            mov(4, 0),                     // 6: stage w
            Uop::Calls {
                callee_slot: 1,
                nargs: 1,
            }, // 7: n = c(w)
            mov(3, 4),                     // 8
            ret(3),                        // 9
        ],
    );
    let defs = vec![suf, mks, entry];
    assert_tier_pair(MODULE, &defs, "entry", &[], Some(&[NWord::I(6)]), &[
        "suf", "mks",
    ]);
}

/// The empty capture block: the wrapper over a minted fn word dispatches
/// like its own FuncRef — no copy-in, no closure word, the callee's page
/// entered with its parameters alone. The `.ok`/`.err` lambdas' shape.
#[test]
fn tier_pair_an_empty_capture_dispatches_like_its_own_fn_word() {
    let id = fix(
        "id",
        &[SlotType::I64, SlotType::Raw], // 0: x, 1: overlay head
        1,
        1,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            ret(0),                        // 1
        ],
    );
    let mki = fix(
        "mki",
        &[
            SlotType::Fn,  // 0: f — the minted header word
            SlotType::Ref, // 1: c
            SlotType::Ref, /* 2: overlay head — the answer kinds the
                            * caller stages read here too */
        ],
        0,
        1,
        vec![Pool::Callee("id")],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kconst(0, 0),                  // 1: f = fn id
            Uop::ClosureNew {
                dst: 1,
                func: 0,
                n: 0,
            }, // 2: c = the bare wrapper
            ret(1),                        // 3
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: x
            SlotType::Ref, // 1: c
            SlotType::Raw, // 2: overlay head
        ],
        1,
        1,
        vec![Pool::Callee("mki")],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(2, 0),                     // 1: (overlay alive for the call)
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 2: c = mki()
            mov(1, 2),                     // 3
            mov(2, 0),                     // 4: stage x
            Uop::Calls {
                callee_slot: 1,
                nargs: 1,
            }, // 5
            ret(2),                        // 6
        ],
    );
    let defs = vec![id, mki, entry];
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(41)],
        Some(&[NWord::I(41)]),
        &["id", "mki"],
    );
}

/// The corrupted capture: a Ref word naming no object refuses its edge
/// at the adopt walk — the interpreted arm's trap and the shim's page
/// report carry the same kind and the same object id, and the tier
/// states raise it identically at the entry.
#[test]
fn tier_pair_a_corrupted_capture_traps_identically_through_the_shim() {
    let mkb = fix(
        "mkb",
        &[
            SlotType::Ref, // 0: s — the capture staged from the parameter
            SlotType::Fn,  // 1: f — the minted header word
            SlotType::Ref, // 2: c
            SlotType::Raw, // 3: overlay head
        ],
        1,
        1,
        vec![Pool::Callee("mkb")],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            mov(3, 0),                     // 1: stage the capture
            kconst(1, 0),                  // 2: f = the minted header word
            Uop::ClosureNew {
                dst: 2,
                func: 1,
                n: 1,
            }, // 3: the adopt walks the block and refuses
            ret(2),                        // 4
        ],
    );
    let defs = vec![mkb];
    let bogus = Value::Ref(RefId::new(FiberId(u32::MAX - 1), 123));
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs");
    let off_answer = off.run(MODULE, "mkb", &[bogus]);
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    on.install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs behind the switch");
    let on_answer = on.run(MODULE, "mkb", &[bogus]);
    assert_eq!(
        off_answer.err(),
        Some(Trap::UnknownObject { obj: 123 }),
        "tier 1's adopt names the bogus object"
    );
    assert_eq!(
        on_answer.err(),
        Some(Trap::UnknownObject { obj: 123 }),
        "the shim's page report names the same object"
    );
}

/// The construction's header face: a callable word no mint names (the
/// callable-defaulted parameter's word, whose runtime shape may be a
/// closure Ref the raw bits cannot carry) keeps the site interpreted.
#[test]
fn the_construction_header_demands_the_minted_word() {
    if !ds_jit::word1::available() {
        return;
    }
    let mk = fix(
        "mk",
        &[
            SlotType::Fn,  // 0: f — the parameter's word
            SlotType::Ref, // 1: c
            SlotType::Raw, // 2: overlay head
        ],
        1,
        1,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::ClosureNew {
                dst: 1,
                func: 0,
                n: 0,
            }, // 1: the header is the parameter's word
            ret(1),                        // 2
        ],
    );
    let defs = vec![mk];
    let lowered = lower(&record_module(MODULE, &defs)).expect("the fixture lowers");
    let error =
        ds_jit::word1::compile(lowered.function(0).expect("the function lowered"), 0, 0).err();
    assert_eq!(
        error,
        Some(ds_jit::word1::Refused::SlotKind),
        "the parameter's word refuses the construction"
    );
}
// ---------------------------------------------------------------------------
// The guarded self-recursion pair. The plain self cycle the writer once
// refused wholesale compiles under the depth gate: `rec_gate` reads the
// frame's hop counter against the baked bound, `rec_hop` takes the call
// onto a fresh frame below the host stack pointer, and past the bound the
// trip shim runs the callee interpreted through the hosted call seam. The
// section appends at the file's end: another lane owns the earlier legs.
// ---------------------------------------------------------------------------

/// The guarded recursion's fixture: `fib(n)` answers `n` under two and
/// otherwise `fib(n-1) + fib(n-2)`, both calls plain self sites the
/// guard covers.
fn fib_defs() -> Vec<FnFix> {
    let fib = fix(
        "fib",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: one
            SlotType::I64,  // 2: two
            SlotType::Bool, // 3: t
            SlotType::I64,  // 4: a
            SlotType::I64,  // 5: o0 (the staged argument, then the call's answer)
        ],
        1,
        1,
        vec![Pool::Int(1), Pool::Int(2), Pool::Callee("fib")],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(1, 0),                    // 1: one = 1
            kimm(2, 1),                    // 2: two = 2
            Uop::LtI64 {
                dst: 3,
                lhs: 0,
                rhs: 2,
            }, // 3: t = n < 2
            Uop::Jmpif {
                cond: 3,
                target: 14,
            }, // 4: the base arm
            mov(5, 0),                     // 5: stage n
            Uop::SubI64 {
                dst: 5,
                lhs: 0,
                rhs: 1,
            }, // 6: n - 1
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 7: fib(n-1) -> slot 5
            mov(4, 5),                     // 8: a = fib(n-1)
            mov(5, 0),                     // 9: stage n
            Uop::SubI64 {
                dst: 5,
                lhs: 0,
                rhs: 2,
            }, // 10: n - 2
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 11: fib(n-2) -> slot 5
            Uop::AddI64 {
                dst: 5,
                lhs: 4,
                rhs: 5,
            }, // 12: a + fib(n-2)
            ret(5),                        // 13
            ret(0),                        // 14: the base arm: n
        ],
    );
    let main = fix(
        "main",
        &[SlotType::I64, SlotType::I64],
        1,
        1,
        vec![Pool::Callee("fib")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            mov(1, 0),                     // 1: stage n
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2
            ret(1),                        // 3
        ],
    );
    vec![fib, main]
}

/// fib answers identically compiled and interpreted at the measured
/// C-baseline gap's own size: the compiled chain rides the guarded hop
/// (each level a fresh frame below the host stack pointer), well under
/// the depth bound.
#[test]
fn tier_pair_guarded_self_recursion_answers_identically() {
    let defs = fib_defs();
    for n in [0i64, 1, 2, 10, 20] {
        assert_tier_pair(
            MODULE,
            &defs,
            "main",
            &[Value::I64(n)],
            Some(&[NWord::I(fib_series(n))]),
            &["fib", "main"],
        );
    }
}

/// The fixture's own series: `fib` answers `n` under two and otherwise
/// `fib(n-1) + fib(n-2)`, so the goldens walk it directly.
fn fib_series(n: i64) -> i64 {
    let (mut a, mut b) = (0i64, 1i64);
    for _ in 0..n {
        let next = a + b;
        a = b;
        b = next;
    }
    a
}

/// The measured gap's own size: fib(34) answers identically on both
/// tier states, the compiled chain fully under the depth bound.
#[test]
fn tier_pair_fib_thirty_four_answers_identically() {
    let defs = fib_defs();
    assert_tier_pair(
        MODULE,
        &defs,
        "main",
        &[Value::I64(34)],
        Some(&[NWord::I(5_702_887)]),
        &["fib", "main"],
    );
}

/// The near-limit fixture: `spin(n)` answers `n` through `spin(n-1) + 1`,
/// every call a plain self site past the base — the shape the guard
/// bounds.
fn spin_defs() -> Vec<FnFix> {
    let spin = fix(
        "spin",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: one
            SlotType::Bool, // 2: t
            SlotType::I64,  // 3: zero
            SlotType::I64,  // 4: o0 (the staged argument, then the call's answer)
        ],
        1,
        1,
        vec![Pool::Int(1), Pool::Int(0), Pool::Callee("spin")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            kimm(1, 0),                    // 1: one = 1
            kimm(3, 1),                    // 2: zero = 0
            Uop::EqI64 {
                dst: 2,
                lhs: 0,
                rhs: 3,
            }, // 3: t = n == zero
            Uop::Jmpif {
                cond: 2,
                target: 10,
            }, // 4: the base arm
            mov(4, 0),                     // 5: stage n
            Uop::SubI64 {
                dst: 4,
                lhs: 0,
                rhs: 1,
            }, // 6: n - 1
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 7: spin(n-1) -> slot 4
            Uop::AddI64 {
                dst: 4,
                lhs: 4,
                rhs: 1,
            }, // 8: + 1
            Uop::Jmp { target: 11 },       // 9
            ret(3),                        // 10: the base arm: zero
            ret(4),                        // 11
        ],
    );
    let main = fix(
        "main",
        &[SlotType::I64, SlotType::I64],
        1,
        1,
        vec![Pool::Callee("spin")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            mov(1, 0),                     // 1: stage n
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2
            ret(1),                        // 3
        ],
    );
    vec![spin, main]
}

/// The near-limit leg: the interpreted drive traps StackOverflow where
/// tier 1's value-stack limit stands; the compiled chain trips past the
/// depth bound and the hosted seam's own reentry bound names the trap —
/// the divergence the card's ruling accepts (the compiled prefix pushes
/// no value-stack frames, so tier 1's limit alone cannot bound the
/// chain; the trips nest hosted drives, the seam's reentry bound counts
/// them). Both tiers refuse to answer, honestly, each naming its own
/// bound.
/// The spin drive on its own thread: the mixed chain's host-stack mass
/// rides the calling thread's stack, and the test worker's default is
/// narrower than the CLI's main thread — the near-limit face needs the
/// room the bound's honest trip takes.
fn spin_on_wide_thread(defs: Vec<FnFix>, depth: i64, stack: usize) -> Result<FrameAnswer, Trap> {
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let mut on = Vm::new(ModuleRegistry::new());
            on.enable_tier2();
            on.install_dsmod(record_module(MODULE, &defs))
                .expect("the fixture installs behind the switch");
            on.run(MODULE, "main", &[Value::I64(depth)])
        })
        .expect("the drive thread spawns")
        .join()
        .expect("the drive thread joins")
}

/// The mixed chain's mid depth: several trips nest the hosted seam under
/// the bound and the chain still answers exactly what the interpreted
/// drive answers — every hop's +1 landing through the gate's answer
/// word, the trips' answers riding the site slots.
#[test]
fn tier_pair_the_mixed_chain_answers_identically() {
    let defs = spin_defs();
    let depth = 1_000i64;
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs");
    let off_answer = off
        .run(MODULE, "main", &[Value::I64(depth)])
        .expect("the off drive answers");
    assert_eq!(vm_words(&off_answer), vec![NWord::I(1_000)]);
    let on_answer = spin_on_wide_thread(defs, depth, 4 << 20).expect("the on drive answers");
    assert_eq!(vm_words(&on_answer), vm_words(&off_answer));
}

/// The near-limit leg: the interpreted drive traps StackOverflow where
/// tier 1's value-stack limit stands; the compiled chain trips past the
/// depth bound and the hosted seam's own reentry bound names the trap —
/// the divergence the card's ruling accepts (the compiled prefix pushes
/// no value-stack frames, so tier 1's limit alone cannot bound the
/// chain; the trips nest hosted drives, the seam's reentry bound counts
/// them). Both tiers refuse to answer, honestly, each naming its own
/// bound.
#[test]
fn tier_pair_the_near_limit_run_traps_honestly_on_both_tiers() {
    let defs = spin_defs();
    let depth = 1_000_000i64;
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs");
    let off_run = off.run(MODULE, "main", &[Value::I64(depth)]);
    assert!(
        matches!(&off_run, Err(Trap::StackOverflow { .. })),
        "the interpreted drive answers the honest stack overflow: {off_run:?}"
    );

    let on_run = spin_on_wide_thread(defs, depth, 256 << 20);
    assert!(
        matches!(&on_run, Err(Trap::ReentryOverflow { .. })),
        "the compiled chain answers the hosted seam's own reentry bound: {on_run:?}"
    );
}

// ---------------------------------------------------------------------------
// The spanned callable-call pairs (lane/t2callable). A CALLS over an
// unminted word rides its site's own pool entry — `CallsSpan`, the
// staged count beside the answer span the callee's fn type solved — so
// the lowering lowers the site onto the dynamic-call instruction and the
// writer parks the callee word, the staged arguments, and a trailing
// kinds word, the trip shim resolving the word by its kind and driving
// the callee through the hosted seam. The plain CALLS without a span
// keeps its honest refusal (the site's own test above pins it), and a
// callable answer word keeps the function interpreted (the writer's
// seam test pins that boundary).
// ---------------------------------------------------------------------------

/// The callable-parameter fixture: `relay(f, x, y)` calls through its
/// own parameter's word — runtime data no mint names — its site's pool
/// entry carrying the leaf's two-word answer span.
fn spanned_relay() -> FnFix {
    fix(
        "relay",
        &[
            SlotType::Fn,  // 0: f — the callable parameter
            SlotType::I64, // 1: x
            SlotType::I64, // 2: y
            SlotType::I64, // 3: r
            SlotType::I64, // 4: o0 (staged argument, then the call's answer)
            SlotType::I64, // 5: o1
        ],
        3,
        2,
        vec![Pool::CallsSpan {
            nargs: 2,
            answer: &[SlotType::I64],
        }],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            mov(4, 1),                     // 1: stage x
            mov(5, 2),                     // 2: stage y
            Uop::CallsSpan {
                callee_slot: 0,
                span: ConstIdx(0),
            }, // 3: f(x, y) answers the overlay
            mov(3, 4),                     // 4: r = o0
            ret(3),                        // 5
        ],
    )
}

/// The spanned callable-parameter pair: `main` mints the leaf's word and
/// passes it as `relay`'s parameter, so the word crosses the compiled
/// caller's pasted call as raw bits. The relay page's dynamic call site
/// stages a `Fn`-kind word the relay body did not mint — the runtime
/// shape a `Fn` parameter carries is genuinely dynamic (a closure `Ref`
/// is the callable-defaulted staging the entry checks admit) — so the
/// writer keeps the relay the interpreter's, the refusal propagates to
/// `main`, and the tiers answer the same words through tier 1's own
/// CALLS dispatch with the staged word read by its runtime kind.
#[test]
fn tier_pair_a_spanned_callable_parameter_answers_identically() {
    let main = fix(
        "main",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: y
            SlotType::Fn,  // 2: f — the minted word
            SlotType::I64, // 3: r
            SlotType::Raw, // 4: o0 (staged argument, then the call's answer)
            SlotType::Raw, // 5: o1
            SlotType::Raw, // 6: o2
        ],
        2,
        3,
        vec![Pool::Callee("leaf"), Pool::Callee("relay")],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            kconst(2, 0),                  // 1: f = fn leaf
            mov(4, 2),                     // 2: stage f
            mov(5, 0),                     // 3: stage x
            mov(6, 1),                     // 4: stage y
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 3,
            }, // 5: relay(f, x, y)
            mov(3, 4),                     // 6: r = the relay's answer
            ret(3),                        // 7
        ],
    );
    let defs = vec![wrap_leaf(), spanned_relay(), main];
    // the mint crosses the pasted call as raw bits the relay body cannot
    // prove, so the relay stays interpreted over its dynamic site; the
    // refusal propagates to its only caller (the links walk refuses a
    // body whose callee refused), and the leaf's page still flips — the
    // interpreted drive reads the staged word by its runtime kind
    assert_tier_pair(
        MODULE,
        &defs,
        "main",
        &[Value::I64(-2), Value::I64(9)],
        Some(&[NWord::I(91)]),
        &["leaf"],
    );
}

/// The spanned closure pair: `entry` builds the closure over its own
/// parameter — the minted header word and the staged capture riding the
/// construction site — then calls through the object's Ref word, a count
/// the scalar half cannot carry. The trip shim reads the header word out
/// of the object and the hosted seam drives the capturing `adder` page
/// with the capture block the object carries. The same call stays
/// interpreted over the plain CALLS (the refusal above pins it); with
/// the span riding the site the page compiles and the tiers still agree
/// — the capture's own value read back, a zeroed capture could not
/// spell 14.
#[test]
fn tier_pair_a_spanned_closure_word_answers_identically() {
    let adder = fix(
        "adder",
        &[
            SlotType::I64, // 0: y
            SlotType::I64, // 1: k — the capture block's word
            SlotType::Ref, // 2: the reserved closure word
            SlotType::I64, // 3: r
            SlotType::Raw, // 4: overlay head
        ],
        1,
        1,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::AddI64 {
                dst: 3,
                lhs: 0,
                rhs: 1,
            }, // 1: r = y + k
            ret(3),                        // 2
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::I64, // 0: x
            SlotType::I64, // 1: r
            SlotType::Fn,  // 2: f — the minted header word
            SlotType::Ref, // 3: c — the closure word
            SlotType::Raw, // 4: overlay head (staged words, then the call's answer)
        ],
        1,
        1,
        vec![Pool::Callee("adder"), Pool::CallsSpan {
            nargs: 1,
            answer: &[SlotType::I64],
        }],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            kconst(2, 0),                  // 1: f = fn adder
            mov(4, 0),                     // 2: stage the capture
            Uop::ClosureNew {
                dst: 3,
                func: 2,
                n: 1,
            }, // 3: c = the closure over x
            mov(4, 0),                     // 4: stage x again
            Uop::CallsSpan {
                callee_slot: 3,
                span: ConstIdx(1),
            }, // 5: r = c(x)
            mov(1, 4),                     // 6
            ret(1),                        // 7
        ],
    );
    let defs = vec![adder, entry];
    assert_tier_pair(
        MODULE,
        &defs,
        "entry",
        &[Value::I64(7)],
        Some(&[NWord::I(14)]),
        &["adder", "entry"],
    );
}

// ---- lane-t2faces: the scalar show rows' real-body shapes ----
//
// The str-conversion rows the interpolation holes route through
// (str_int here; str_float, str_bool, str_char the same register class),
// driven in the shape the entry seam serves: a str-building loop whose
// body converts, concatenates, and folds across back edges, and the
// same body tripping the divide's trap edge after the build. The rows'
// fresh claims ride the ledger, the loop's back edges carry the pasted
// stop door, and both tiers answer one scalar.

/// The str-building loop's page: `acc += byte_len("#" ^ str_int(i))`
/// for `i` in `0..=n`, the counter's conversion and the join riding the
/// page across every back edge. `n = 12` folds 29: ten two-char joins
/// then three three-char ones.
#[test]
fn tier_pair_a_str_building_loop_answers_the_show_rows_identically() {
    let leaf = fix(
        "build",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: i
            SlotType::I64,  // 2: acc
            SlotType::I64,  // 3: one
            SlotType::Bool, // 4: t
            SlotType::Ref,  // 5: lit
            SlotType::Ref,  // 6: word
            SlotType::Ref,  // 7: part
            SlotType::I64,  // 8: len
            SlotType::I64,  // 9: tmp
            SlotType::Raw,  // 10: o0, the staged word, then the answer
        ],
        1,
        1,
        vec![
            Pool::Int(0),                      // 0
            Pool::Int(1),                      // 1
            Pool::Str("#"),                    // 2
            Pool::Builtin(rows::STR_INT),      // 3
            Pool::Builtin(rows::STR_BYTE_LEN), // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 11 }, // 0
            kimm(1, 0),                     // 1: i = 0
            kimm(2, 0),                     // 2: acc = 0
            kimm(3, 1),                     // 3: one = 1
            Uop::LeI64 {
                dst: 4,
                lhs: 1,
                rhs: 0,
            }, // 4: head: t = i <= n
            Uop::JmpifNot {
                cond: 4,
                target: 17,
            }, // 5: exit
            Uop::KstrBorrow {
                dst: 5,
                kidx: ConstIdx(2),
            }, // 6: the separator
            mov(10, 1),                     // 7: stage the counter
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 8: str_int(i)
            mov(6, 10),                     // 9: the word re-typed
            Uop::StrCat {
                dst: 7,
                lhs: 5,
                rhs: 6,
            }, // 10: part = "#" ^ word
            mov(10, 7),                     // 11: stage the part
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 1,
            }, // 12: byte_len(part)
            mov(8, 10),                     // 13: len
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 14: acc += len
            Uop::WrapAddI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 15: i += 1
            Uop::Jmp { target: 4 },         // 16: the back edge
            mov(9, 2),                      // 17: tmp = acc
            ret(9),                         // 18
        ],
    );
    let defs = vec![leaf];
    for (n, want) in [(0i64, 2i64), (5, 12), (12, 29)] {
        assert_tier_pair(
            MODULE,
            &defs,
            "build",
            &[Value::I64(n)],
            Some(&[NWord::I(want)]),
            &["build"],
        );
    }
}

/// The trap edge over the same build: the loop runs, then the folded
/// scalar divides by the zero constant — the record names the divide's
/// own pc both tiers, the page's pasted rows having run the build
/// before the trap.
#[test]
fn tier_pair_a_str_building_loop_traps_identically_after_the_build() {
    let leaf = fix(
        "build_trap",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: i
            SlotType::I64,  // 2: acc
            SlotType::I64,  // 3: one
            SlotType::Bool, // 4: t
            SlotType::Ref,  // 5: lit
            SlotType::Ref,  // 6: word
            SlotType::Ref,  // 7: part
            SlotType::I64,  // 8: len
            SlotType::I64,  // 9: tmp
            SlotType::I64,  // 10: zero
            SlotType::Raw,  // 11: o0, the staged word, then the answer
        ],
        1,
        1,
        vec![
            Pool::Int(0),                      // 0
            Pool::Int(1),                      // 1
            Pool::Str("#"),                    // 2
            Pool::Builtin(rows::STR_INT),      // 3
            Pool::Builtin(rows::STR_BYTE_LEN), // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 12 }, // 0
            kimm(1, 0),                     // 1: i = 0
            kimm(2, 0),                     // 2: acc = 0
            kimm(3, 1),                     // 3: one = 1
            kimm(10, 0),                    // 4: zero = 0
            Uop::LeI64 {
                dst: 4,
                lhs: 1,
                rhs: 0,
            }, // 5: head: t = i <= n
            Uop::JmpifNot {
                cond: 4,
                target: 18,
            }, // 6: exit, the divide
            Uop::KstrBorrow {
                dst: 5,
                kidx: ConstIdx(2),
            }, // 7
            mov(11, 1),                     // 8
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 9: str_int(i)
            mov(6, 11),                     // 10
            Uop::StrCat {
                dst: 7,
                lhs: 5,
                rhs: 6,
            }, // 11
            mov(11, 7),                     // 12
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 1,
            }, // 13: byte_len(part)
            mov(8, 11),                     // 14
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 8,
            }, // 15
            Uop::WrapAddI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 16
            Uop::Jmp { target: 5 },         // 17: the back edge
            Uop::DivI64 {
                dst: 9,
                lhs: 2,
                rhs: 10,
            }, // 18: acc / zero — the trap edge
            ret(9),                         // 19
        ],
    );
    let defs = vec![leaf];
    assert_tier_trap_pair(MODULE, &defs, "build_trap", &[Value::I64(3)], &[
        "build_trap",
    ]);
}

// ---- the arena bracket's edge-carry legs ----
//
// The whole-frame back edge carries the designated concat's slot version:
// tier 1's frame holds the same dead raw word across the edge (the
// restore reclaimed the range before the terminator), and the page's
// landing move stub moves it the same way. The gates refuse every read
// of a stale word past its defining block, so the carried bits stay
// unobserved; these legs drive the shape whole on both tiers.

/// The loop bracket's edge carry answering: the mark, the designated
/// concat, the counter, the rewind, and the back edge carrying the
/// concat's slot version — bound 24 iterations fold the counter, the
/// arena stays bounded (one concat's bytes per iteration, reclaimed at
/// the restore), and both tiers answer the same fold behind the flip.
#[test]
fn tier_pair_a_loop_answers_carrying_the_arena_word_across_its_back_edge() {
    let leaf = fix(
        "arena_loop",
        &[
            SlotType::I64,  // 0: i
            SlotType::Bool, // 1: t
            SlotType::Ref,  // 2: the arena word, dead raw across the edge
            SlotType::I64,  // 3: the mark
            SlotType::Ref,  // 4: lit
            SlotType::I64,  // 5: acc
            SlotType::I64,  // 6: bound
            SlotType::I64,  // 7: one
        ],
        0,
        0,
        vec![Pool::Int(0), Pool::Str(";"), Pool::Int(24), Pool::Int(1)],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            kimm(0, 0),                    // 1: i = 0
            kimm(5, 0),                    // 2: acc = 0
            kimm(6, 2),                    // 3: bound = 24
            kimm(7, 3),                    // 4: one = 1
            Uop::KstrBorrow {
                dst: 4,
                kidx: ConstIdx(1),
            }, // 5
            Uop::ArenaMark { dst: 3 },     // 6: the loop head
            Uop::StrCatArena {
                dst: 2,
                lhs: 4,
                rhs: 4,
            }, /* 7: the designated concat, its slot version the
                                            * edge carries */
            Uop::WrapAddI64 {
                dst: 0,
                lhs: 0,
                rhs: 7,
            }, // 8: i += 1
            Uop::LtI64 {
                dst: 1,
                lhs: 0,
                rhs: 6,
            }, // 9: t = i < bound
            Uop::AddI64 {
                dst: 5,
                lhs: 5,
                rhs: 0,
            }, // 10: acc += i (300 at the bound)
            Uop::ArenaRestore { src: 3 }, // 11: the rewind before the edge
            Uop::Jmpif { cond: 1, target: 6 }, // 12: the back edge carrying slot 2
            ret(5),                       // 13
        ],
    );
    let defs = vec![leaf];
    assert_tier_pair(MODULE, &defs, "arena_loop", &[], Some(&[NWord::I(300)]), &[
        "arena_loop",
    ]);
}

/// The same shape tripping the divide's trap edge inside the bracket:
/// the record names the divide's own pc for both tiers, the backtraces
/// ride row for row, and the carried arena word plays no part in the
/// report.
#[test]
fn tier_pair_a_loop_carrying_the_arena_word_traps_identically_inside_the_bracket() {
    let leaf = fix(
        "arena_loop_trap",
        &[
            SlotType::I64,  // 0: i
            SlotType::Bool, // 1: t
            SlotType::Ref,  // 2: the arena word, dead raw across the edge
            SlotType::I64,  // 3: the mark
            SlotType::Ref,  // 4: lit
            SlotType::I64,  // 5: acc
            SlotType::I64,  // 6: i - 3
            SlotType::I64,  // 7: the divide
            SlotType::I64,  // 8: bound
            SlotType::I64,  // 9: one
            SlotType::I64,  // 10: three
        ],
        0,
        0,
        vec![
            Pool::Int(0),   // 0
            Pool::Str(";"), // 1
            Pool::Int(24),  // 2
            Pool::Int(1),   // 3
            Pool::Int(3),   // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 11 }, // 0
            kimm(0, 0),                     // 1: i = 0
            kimm(5, 0),                     // 2: acc = 0
            kimm(8, 2),                     // 3: bound = 24
            kimm(9, 3),                     // 4: one = 1
            kimm(10, 4),                    // 5: three = 3
            Uop::KstrBorrow {
                dst: 4,
                kidx: ConstIdx(1),
            }, // 6
            Uop::ArenaMark { dst: 3 },      // 7: the loop head
            Uop::StrCatArena {
                dst: 2,
                lhs: 4,
                rhs: 4,
            }, // 8
            Uop::SubI64 {
                dst: 6,
                lhs: 0,
                rhs: 10,
            }, // 9: i - 3
            Uop::DivI64 {
                dst: 7,
                lhs: 9,
                rhs: 6,
            }, // 10: one / (i - 3), the trap edge at i == 3
            Uop::WrapAddI64 {
                dst: 0,
                lhs: 0,
                rhs: 9,
            }, // 11
            Uop::LtI64 {
                dst: 1,
                lhs: 0,
                rhs: 8,
            }, // 12
            Uop::AddI64 {
                dst: 5,
                lhs: 5,
                rhs: 0,
            }, // 13
            Uop::ArenaRestore { src: 3 },   // 14
            Uop::Jmpif { cond: 1, target: 7 }, // 15: the back edge carrying slot 2
            ret(5),                         // 16
        ],
    );
    let defs = vec![leaf];
    assert_tier_trap_pair(MODULE, &defs, "arena_loop_trap", &[], &["arena_loop_trap"]);
}

// ---- the span answer's boundary (the delimited end section) ----

/// The span-answer leaf: two computed words answer as one span. The
/// overlay slot kinds spell the answer's own kinds — the same facts the
/// lowering reads for every caller's overlay registers.
fn span_leaf() -> FnFix {
    fix(
        "span_leaf",
        &[
            SlotType::I64, // 0: n
            SlotType::I64, // 1: a
            SlotType::I64, // 2: b
            SlotType::I64, // 3: o0, the answer's head kind
            SlotType::I64, // 4: o1, the answer's tail kind
        ],
        1,
        2,
        vec![Pool::Int(10)],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            kimm(1, 0),                    // 1: a = 10
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 1,
                rhs: 0,
            }, // 2: b = a + n
            Uop::RetSpan { src: 1, n: 2 }, // 3: the span (10, 10 + n)
        ],
    )
}

/// The trapping twin: the span's second word divides by zero before the
/// span returns, the record naming the divide both tiers.
fn span_leaf_trap() -> FnFix {
    fix(
        "span_leaf_trap",
        &[
            SlotType::I64, // 0: n
            SlotType::I64, // 1: a
            SlotType::I64, // 2: b
            SlotType::I64, // 3: zero
            SlotType::I64, // 4: o0, the answer's head kind
            SlotType::I64, // 5: o1, the answer's tail kind
        ],
        1,
        2,
        vec![Pool::Int(10), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(1, 0),                    // 1: a = 10
            kimm(3, 1),                    // 2: zero = 0
            Uop::DivI64 {
                dst: 2,
                lhs: 1,
                rhs: 3,
            }, // 3: the trap edge
            Uop::RetSpan { src: 1, n: 2 }, // 4: never reached
        ],
    )
}

/// The span site's caller: stages one argument, reads the whole span
/// answer off its overlay words, folds it into one word answer.
fn span_user() -> FnFix {
    fix(
        "span_user",
        &[
            SlotType::I64, // 0: n
            SlotType::I64, // 1: acc
            SlotType::I64, // 2: tmp
            SlotType::I64, // 3: o0, the staged argument, then the answer's head
            SlotType::I64, // 4: o1, the answer's tail
        ],
        1,
        2,
        vec![Pool::Callee("span_leaf")],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            mov(3, 0),                     // 1: stage the argument
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: the span answer overlays words 0..2
            mov(2, 4),                     // 3: the answer's tail word
            Uop::WrapAddI64 {
                dst: 1,
                lhs: 3,
                rhs: 2,
            }, // 4: acc = head + tail
            ret(1),                        // 5
        ],
    )
}

/// The span-answer entry: its own answer is a span, and the pair's
/// drive enters it through the root door, which serves the compiled
/// span answer through the death boundary — the covered callees'
/// pages ride the call windows beneath the serving arm.
fn span_main() -> FnFix {
    fix(
        "span_main",
        &[
            SlotType::I64, // 0: n
            SlotType::I64, // 1: c
            SlotType::I64, // 2: o0, the staged argument, then the answer's head
            SlotType::I64, // 3: o1, the answer's tail
        ],
        1,
        2,
        vec![Pool::Callee("span_user"), Pool::Int(5)],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            kimm(1, 1),                    // 1: c = 5
            mov(2, 0),                     // 2: stage the argument
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: the word answer overlays o0
            mov(3, 1),                     // 4: the span's tail
            Uop::RetSpan { src: 2, n: 2 }, // 5: the span (answer, c)
        ],
    )
}

/// The span answer's whole chain: the entry's span answer rides the
/// root door through the death boundary, the covered caller's span
/// site rides the window to the covered leaf's page — the answers
/// byte-identical, the descriptors flipping exactly the covered set.
#[test]
fn tier_pair_a_span_answer_rides_the_page_whole() {
    let defs = vec![span_leaf(), span_user(), span_main()];
    // span_main answers (user(n), 5); user answers (10, 10 + n) folded to
    // 20 + n — the span (20 + n, 5)
    for (n, want) in [(0i64, 20i64), (7, 27), (95, 115)] {
        assert_tier_pair(
            MODULE,
            &defs,
            "span_main",
            &[Value::I64(n)],
            Some(&[NWord::I(want), NWord::I(5)]),
            &["span_leaf", "span_user", "span_main"],
        );
    }
}

/// The trap edge through the span chain: the leaf divides by zero
/// computing the span's second word, the whole backtrace — the caller's
/// hop row above the leaf's innermost — matching tier 1 row for row.
#[test]
fn tier_pair_a_span_answer_traps_identically_across_the_hop() {
    let leaf = span_leaf_trap();
    let mut user = span_user();
    user.name = "span_user_trap";
    user.pool = vec![Pool::Callee("span_leaf_trap")];
    let mut main = span_main();
    main.name = "span_main_trap";
    main.pool = vec![Pool::Callee("span_user_trap"), Pool::Int(5)];
    let defs = vec![leaf, user, main];
    assert_tier_trap_pair(MODULE, &defs, "span_main_trap", &[Value::I64(7)], &[
        "span_leaf_trap",
        "span_user_trap",
        "span_main_trap",
    ]);
}

/// The spawned child's span-answer entry: a loop folds `2*n` into the
/// head word, one mid-body print, then the two-word ret — the shape
/// whose facts row answers a span width, so the spawned-child entry
/// seam's one reachable fall-through is the facts-width face (the
/// staged words fit the scratch, no `Fn` slot stages).
fn span_child() -> FnFix {
    fix(
        "span_child",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: acc
            SlotType::I64,  // 2: i
            SlotType::I64,  // 3: two
            SlotType::I64,  // 4: one
            SlotType::I64,  // 5: zero
            SlotType::Bool, // 6: t
            SlotType::Ref,  // 7: the print's text
            SlotType::Raw,  // 8: the staged argument, the arg area's head
            SlotType::I64,  // 9: o0, the answer's head
            SlotType::I64,  // 10: o1, the answer's tail
        ],
        1,
        3,
        vec![
            Pool::Int(2),
            Pool::Int(1),
            Pool::Int(0),
            Pool::Str("once"),
            Pool::Platform(ds_abi::native::OP_PRINTLN),
            Pool::Int(5),
        ],
        vec![
            Uop::Funcf { frame_slots: 11 }, // 0
            kimm(1, 2),                     // 1: acc = 0
            kimm(3, 0),                     // 2: two = 2
            kimm(4, 1),                     // 3: one = 1
            kimm(5, 2),                     // 4: zero = 0
            mov(2, 0),                      // 5: i = n
            Uop::KstrBorrow {
                dst: 7,
                kidx: ConstIdx(3),
            }, // 6: the print's text
            Uop::Jmp { target: 10 },        // 7: the condition
            Uop::WrapAddI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 8: acc += two — the back edge lands here
            Uop::WrapSubI64 {
                dst: 2,
                lhs: 2,
                rhs: 4,
            }, // 9: i -= one
            Uop::LtI64 {
                dst: 6,
                lhs: 5,
                rhs: 2,
            }, // 10: t = 0 < i
            Uop::JmpifNot {
                cond: 6,
                target: 13,
            }, // 11: the exit
            Uop::Jmp { target: 8 },         // 12: the sampled back edge
            mov(8, 7),                      // 13: stage the text at the arg area's head
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 1,
            }, // 14: the once print
            mov(9, 1),                      // 15: o0 = acc
            kimm(10, 5),                    // 16: o1 = 5
            Uop::RetSpan { src: 9, n: 2 },  // 17: the span (2n, 5)
        ],
    )
}

/// The spawned-child entry seam's span refusal: a spawned child whose
/// entry answers a span stays interpreted pre-run — the seam consults
/// the facts row before anything stages or runs and hands the dispatch
/// back, so the body runs exactly once. The other fall-through faces
/// are out by construction (the descriptor flips and the facts row
/// stands with the span width, the staged words fit the scratch, no
/// `Fn` slot stages), and the sampled back edges name the face's
/// effect: the loop ran interpreted, the page never did. The pair
/// answers identically, the print firing once either tier.
#[test]
fn a_spawned_span_answer_entry_refuses_pre_run_and_answers_interpreted_once() {
    let defs = vec![span_child()];
    let program = |vm: &mut Vm| -> FrameAnswer {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, MODULE, "span_child", &[Value::I64(7)])
            .expect("the child spawns");
        match vm.join_nursery(n).expect("the join joins") {
            JoinOutcome::Joined(spans) => spans.into_iter().next().expect("the child answers"),
            outcome @ JoinOutcome::Failed(_) => panic!("the child completes: {outcome:?}"),
        }
    };

    let mut off_reg = ModuleRegistry::new();
    off_reg.install_platform(Platform::std());
    let mut off = Vm::new(off_reg);
    off.install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs");
    off.capture_output();
    let off_answer = program(&mut off);

    let mut on_reg = ModuleRegistry::new();
    on_reg.install_platform(Platform::std());
    let mut on = Vm::new(on_reg);
    on.enable_tier2();
    let row = on
        .install_dsmod(record_module(MODULE, &defs))
        .expect("the fixture installs behind the switch");
    on.capture_output();
    let version = on.registry().version(row).expect("the row is live");
    let compiled = ds_jit::word1::available();
    let flipped = version
        .functions()
        .iter()
        .find(|f| f.name == "span_child")
        .expect("the child entry is in the table")
        .entry
        .tier();
    assert_eq!(
        flipped,
        if compiled { Tier::Compiled } else { Tier::Interpreted },
        "the child entry's flip disagrees with the writer's coverage"
    );
    if compiled {
        let facts = version
            .word1(0)
            .expect("the child entry's facts row stands");
        assert_eq!(
            facts.words, 2,
            "the facts row answers a span width: the seam's one reachable fall-through face"
        );
    }
    on.arm_sampling(1);
    let on_answer = program(&mut on);
    assert_eq!(
        vm_words(&off_answer),
        vm_words(&on_answer),
        "the spawned child answers identically either tier"
    );
    assert_eq!(
        vm_words(&off_answer),
        vec![NWord::I(14), NWord::I(5)],
        "the golden drifted"
    );
    if compiled {
        assert!(
            !on.sampling_report().is_empty(),
            "the child's loop ran interpreted: the entry seam refused before the page staged or \
             ran"
        );
    }
    assert_eq!(off.captured_output(), b"once\n", "the off body ran once");
    assert_eq!(
        on.captured_output(),
        b"once\n",
        "the on body ran once, interpreted"
    );
}

// ---------------------------------------------------------------------------
// The answer crossing (lane/r17-slots). The caller's answer registers
// type by the callee's staged answer kinds — the ret words' slot kinds
// the callee's own record carries — not by the callee's mixed overlay
// slots the old proxy read. A Ref answer crossing into the caller's Ref
// slots types Ref: the strict reads (the count moves, the counted
// concatenation) compile, and a ret through the answer register spells
// the boundary's kind. The datetime_str shape: per-field text calls
// whose answers concat and die inside the caller.
// ---------------------------------------------------------------------------

/// The text leaf: the staged field index in, one claimed constant out. Its
/// answer kinds are its ret slot's own Ref — the overlay proxy read the
/// callee's own outgoing-arg words and found none at the answer position
/// (the leaf stages no call of its own), so it answered Raw.
fn ans_text_leaf() -> FnFix {
    fix(
        "ans_text",
        &[
            SlotType::I64, // 0: the staged field index, the parameter
            SlotType::Ref, // 1: the claimed word, the answer
        ],
        1,
        0,
        vec![Pool::Str("v")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Kstr {
                dst: 1,
                kidx: ConstIdx(0),
            }, // 1: the claim shape
            ret(1),                        // 2
        ],
    )
}

/// The datetime-shaped caller: two covered text calls, each answer
/// landing on the one overlay word (the staged I64 argument and the Ref
/// answer sharing it — the honest mixed slot), the answers moving into
/// Ref body slots, the count moves and the counted concatenation
/// reading them, the fresh row's neq folding the answer comparable. The
/// strict reads compile because the answer registers type by the leaf's
/// ret slot, not by the overlay's Raw. The calling entry keeps the
/// interpreted dispatch, so the seam enters the leaf's page stamping
/// the leaf's own pool.
fn ans_fmt() -> FnFix {
    fix_insts(
        "ans_fmt",
        &[
            SlotType::I64,  // 0: a
            SlotType::I64,  // 1: b
            SlotType::Ref,  // 2: t0, the first answer
            SlotType::Ref,  // 3: t1, the second answer
            SlotType::Ref,  // 4: cat, the counted concatenation's fresh row
            SlotType::Bool, // 5: the answer
            SlotType::Raw,  // 6: the overlay word: stages the I64 argument, answers Ref
        ],
        2,
        1,
        vec![Pool::Callee("ans_text")],
        vec![
            Uop::Funcf { frame_slots: 7 }.into(), // 0
            mov(6, 0).into(),                     // 1: stage a
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }
            .into(), // 2: the answer overlays word 6
            mov(2, 6).into(),                     // 3: t0 = the answer
            mov(6, 1).into(),                     // 4: stage b
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }
            .into(), // 5: the answer overlays again
            mov(3, 6).into(),                     // 6: t1 = the answer
            Uop::StrCat {
                dst: 4,
                lhs: 2,
                rhs: 3,
            }
            .into(), // 7: the counted concat, the producer's claim
            Uop::NeqStr {
                dst: 5,
                lhs: 4,
                rhs: 2,
            }
            .into(), // 8: "vv" neq "v" folds true
            Inst::Rc(RcOp::Dec { src: 2 }),       // 9: t0's claim dies
            Inst::Rc(RcOp::Dec { src: 3 }),       // 10: t1's claim dies
            Inst::Rc(RcOp::Dec { src: 4 }),       // 11: the fresh row's claim dies
            ret(5).into(),                        // 12
        ],
    )
}

/// The strict reads over the typed answer registers compile and both
/// tiers answer the same: the leaf's page, the caller's page riding its
/// link, the claims dying through the caller's placed decs.
#[test]
fn tier_pair_the_answer_crossing_types_and_answers_identically() {
    let defs = vec![ans_text_leaf(), ans_fmt()];
    // fmt(2, 7) answers the neq of the two-call concat against its first
    // leaf: "vv" neq "v", true
    assert_tier_pair(
        MODULE,
        &defs,
        "ans_fmt",
        &[Value::I64(2), Value::I64(7)],
        Some(&[NWord::B(true)]),
        &["ans_text", "ans_fmt"],
    );
}

/// The answer-ret chain: the middle function rets the call's answer
/// register directly — the ret through the overlay word whose version
/// is the typed answer register — so its boundary kind spells the
/// leaf's ret slot (Ref), the spelling the seam's decode reads. Before
/// the typing landed the ret register answered Raw and the function
/// refused AnswerKindUnspelled. The staged argument rides the leaf's
/// one-parameter shape; the baked constant is compile-time. The
/// calling entry keeps the interpreted dispatch, so the seam enters
/// this function's page stamping its own pool, and the leaf's page
/// pasted under it reads from it — the leaf's string must spell at the
/// index the leaf's page reads.
fn ans_pass() -> FnFix {
    fix(
        "ans_pass",
        &[
            SlotType::Ref, // 0: t, the ret's word (the answer register)
            SlotType::I64, // 1: c, the staged argument's source
            SlotType::Raw, // 2: the overlay word: stages the I64 argument, answers Ref
        ],
        0,
        1,
        vec![Pool::Str("v"), Pool::Callee("ans_text"), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            kimm(1, 2),                    // 1: c = 0
            mov(2, 1),                     // 2: stage c
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 3: the Ref answer overlays word 2
            mov(0, 2),                     // 4: t = the answer
            ret(0),                        // 5
        ],
    )
}

/// The wrapper: the typed boundary answer crosses back and folds into a
/// comparable word — the whole chain flipping, the seam decoding the
/// middle function's Ref answer by its spelled kind.
fn ans_len() -> FnFix {
    fix(
        "ans_len",
        &[
            SlotType::Bool, // 0: the answer
            SlotType::Ref,  // 1: the overlay word the call answers onto
        ],
        0,
        1,
        vec![Pool::Callee("ans_pass")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 1: the Ref answer overlays word 1
            Uop::EqStr {
                dst: 0,
                lhs: 1,
                rhs: 1,
            }, // 2: the self-eq folds the typed word
            ret(0),                        // 3
        ],
    )
}

/// The chain answers identically with every descriptor flipped: the
/// middle function's ret through the answer register compiles, its Ref
/// answer crossing the plain call seam into the wrapper's overlay word.
#[test]
fn tier_pair_the_answer_ret_spells_its_boundary_kind() {
    let defs = vec![ans_text_leaf(), ans_pass(), ans_len()];
    assert_tier_pair(MODULE, &defs, "ans_len", &[], Some(&[NWord::B(true)]), &[
        "ans_text", "ans_pass", "ans_len",
    ]);
}

// ---------------------------------------------------------------------------
// The scratch pool pair (lane/r14-t2scratch). The writer's scratch map
// reuses the words a short-lived fresh vreg frees at its last use inside
// its own defining block, and the page's own span rides the re-baselined
// budget (the trap record plus the generated PAGE_OWN_WORDS). The leg's
// body is the real kernel mains' shape: a loop dense in per-iteration
// temporaries whose static fresh vregs outnumber the page's own span, so
// only the pool folds the demand under the budget — the one-word-per-vreg
// walk refused the whole body, and a pool that killed a word early would
// corrupt the fold the answer checks.
// ---------------------------------------------------------------------------

/// The dense loop: `dense(n)` folds sixty temp pairs per iteration
/// (`acc += tmp + tmp`), every temporary dead inside the loop's own
/// block. The static body mints three fresh vregs per pair — 180 plus
/// the carried pair — against a seven-word body span.
fn dense_pool_defs() -> Vec<FnFix> {
    let pairs = 60usize;
    let mut body = vec![
        Uop::Funcf { frame_slots: 8 }, // 0
        kimm(1, 0),                    // 1: acc = 0
        kimm(5, 1),                    // 2: one = 1
        kimm(6, 0),                    // 3: zero = 0
        Uop::EqI64 {
            dst: 2,
            lhs: 0,
            rhs: 6,
        }, // 4: t = n == 0
        Uop::Jmpif {
            cond: 2,
            target: 0u32,
        }, // 5: patched to the exit below
    ];
    for _ in 0..pairs {
        body.push(kimm(3, 1)); // tmp = one
        body.push(Uop::WrapAddI64 {
            dst: 4,
            lhs: 3,
            rhs: 3,
        }); // fold = tmp + tmp
        body.push(Uop::WrapAddI64 {
            dst: 1,
            lhs: 1,
            rhs: 4,
        }); // acc += fold
    }
    body.push(Uop::SubI64 {
        dst: 0,
        lhs: 0,
        rhs: 5,
    }); // n -= one
    let exit = u32::try_from(body.len() + 1).expect("the exit target fits");
    body.push(Uop::Jmp { target: 4 });
    body.push(ret(1));
    body[5] = Uop::Jmpif {
        cond: 2,
        target: exit,
    };
    let dense = fix(
        "dense",
        &[
            SlotType::I64,  // 0: n
            SlotType::I64,  // 1: acc
            SlotType::Bool, // 2: t
            SlotType::I64,  // 3: tmp
            SlotType::I64,  // 4: fold
            SlotType::I64,  // 5: one
            SlotType::I64,  // 6: zero
            SlotType::I64,  // 7: the outgoing-argument area
        ],
        1,
        1,
        vec![Pool::Int(0), Pool::Int(1)],
        body,
    );
    let main = fix(
        "main",
        &[SlotType::I64, SlotType::I64],
        1,
        1,
        vec![Pool::Callee("dense")],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            mov(1, 0),                     // 1: stage n
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2
            ret(1),                        // 3
        ],
    );
    vec![dense, main]
}

/// The pooled page answers the dense loop's fold identically on both
/// tiers with every descriptor flipped: the loop body's fresh vregs
/// (three per burst pair, past the page's own span many times over) ride
/// the reused words, and the fold the carried accumulator answers proves
/// no word died before its last use.
#[test]
fn tier_pair_the_scratch_pool_answers_the_dense_loop_identically() {
    let defs = dense_pool_defs();
    // dense(n) folds 60 pairs of (+2) per iteration: 120 per iteration
    for (n, want) in [(0i64, 0i64), (1, 120), (7, 840), (95, 11_400)] {
        assert_tier_pair(
            MODULE,
            &defs,
            "main",
            &[Value::I64(n)],
            Some(&[NWord::I(want)]),
            &["dense", "main"],
        );
    }
}

// ---- the frame-close arena concat's boundary bracket ----

/// The frame-close face: a main whose trailing println interpolation is
/// one unbracketed designated concat — the shape the census named on the
/// maps and containers mains — lowers whole behind the page-side
/// boundary bracket, and both tiers print the same line, answer the same
/// unit word, and ride main's page through the entry seam.
#[test]
fn tier_pair_a_frame_close_concat_answers_identically() {
    let tail_main = fix(
        "main",
        &[
            SlotType::Ref, // 0: lit a
            SlotType::Ref, // 1: lit b
            SlotType::Ref, // 2: the unbracketed arena temporary
            SlotType::Ref, // 3: lit c
            SlotType::Ref, // 4: the store join the sink reads
            SlotType::Raw, // 5: the staged argument
        ],
        0,
        1,
        vec![
            Pool::Str("ab"),
            Pool::Str("cd"),
            Pool::Str("ef"),
            Pool::Platform(ds_abi::native::OP_PRINTLN),
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 2
            Uop::StrCatArena {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: the unbracketed designated concat
            Uop::KstrBorrow {
                dst: 3,
                kidx: ConstIdx(2),
            }, // 4
            Uop::StrCat {
                dst: 4,
                lhs: 2,
                rhs: 3,
            }, /* 5: the store join (the sink reads claimed rows,
                                            * not temps) */
            Uop::Mov { dst: 5, src: 4 }, // 6: the reload the tail stages
            Uop::Callt {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 7: the trailing println transfer
        ],
    );
    let def = &tail_main;
    let mut off_reg = ModuleRegistry::new();
    off_reg.install_platform(Platform::std());
    let mut off = Vm::new(off_reg);
    off.install_dsmod(record_module(MODULE, std::slice::from_ref(def)))
        .expect("the fixture installs");
    off.capture_output();
    let off_answer = off.run(MODULE, "main", &[]).expect("the off drive answers");

    let mut on_reg = ModuleRegistry::new();
    on_reg.install_platform(Platform::std());
    let mut on = Vm::new(on_reg);
    on.enable_tier2();
    let row = on
        .install_dsmod(record_module(MODULE, std::slice::from_ref(def)))
        .expect("the fixture installs behind the switch");
    on.capture_output();
    let version = on.registry().version(row).expect("the row is live");
    let flipped = version
        .functions()
        .iter()
        .find(|f| f.name == "main")
        .expect("main is in the table")
        .entry
        .tier();
    assert_eq!(
        flipped,
        Tier::Compiled,
        "the frame-close concat's main flips behind the boundary bracket"
    );
    let on_answer = on.run(MODULE, "main", &[]).expect("the on drive answers");
    assert_eq!(
        vm_words(&off_answer),
        vm_words(&on_answer),
        "the tier states disagree on the answer"
    );
    assert_eq!(
        vm_words(&off_answer),
        vec![NWord::I(0)],
        "the golden drifted"
    );
    assert_eq!(off.captured_output(), b"abcdef\n", "the off print");
    assert_eq!(on.captured_output(), b"abcdef\n", "the on print");
}

/// The tail-hop pairing rule: a boundary-bracketed self tail loop's
/// every hop restores the boundary mark ahead of the transfer (tier 1
/// closes the frame at the tail door), so the base case's cursor mark
/// answers the same packed bits however deep the loop ran — two calls at
/// different depths answer equal, and without the pairing restore the
/// leaked cursor compounds and the cursors drift apart.
#[test]
fn tier_pair_the_boundary_bracket_restores_before_the_tail_hop() {
    let hoploop = fix(
        "hoploop",
        &[
            SlotType::I64,  // 0: n
            SlotType::Bool, // 1: t
            SlotType::Ref,  // 2: lit
            SlotType::I64,  // 3: the mark
            SlotType::I64,  // 4: zero (the dead ret's word)
            SlotType::I64,  // 5: one
            SlotType::I64,  // 6: the staged argument
        ],
        1,
        1,
        vec![
            Pool::Callee("hoploop"),
            Pool::Int(0),
            Pool::Int(1),
            Pool::Str("#"),
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::Kimm {
                dst: 4,
                kidx: ConstIdx(1),
            }, // 1: zero
            Uop::Kimm {
                dst: 5,
                kidx: ConstIdx(2),
            }, // 2: one
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(3),
            }, // 3
            Uop::EqI64 {
                dst: 1,
                lhs: 0,
                rhs: 4,
            }, // 4: t = (n == 0)
            Uop::Jmpif {
                cond: 1,
                target: 10,
            }, // 5: the base case
            Uop::StrCatArena {
                dst: 2,
                lhs: 2,
                rhs: 2,
            }, // 6: the frame-level concat every level carries
            Uop::WrapSubI64 {
                dst: 6,
                lhs: 0,
                rhs: 5,
            }, // 7: the staged argument
            Uop::Callt {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 8: the self tail hop
            ret(4),                        // 9 (dead: the hop ends the frame)
            Uop::ArenaMark { dst: 3 },     // 10: the cursor at the base
            ret(3),                        // 11
        ],
    );
    let entry = fix(
        "entry",
        &[
            SlotType::I64,  // 0: the first cursor
            SlotType::I64,  // 1: the second cursor
            SlotType::Bool, // 2: eq
            SlotType::I64,  // 3: the staged argument
        ],
        0,
        1,
        vec![Pool::Callee("hoploop"), Pool::Int(5), Pool::Int(6)],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(1),
            }, // 1: 5
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: hoploop(5) at 0
            Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(2),
            }, // 3: 6
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 4: hoploop(6) at 1
            Uop::EqI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 5: the bracket closed byte-identical both depths
            ret(2),                        // 6
        ],
    );
    let defs = vec![hoploop, entry];
    assert_tier_pair(MODULE, &defs, "entry", &[], Some(&[NWord::B(true)]), &[
        "hoploop", "entry",
    ]);
}

/// A boundary-bracketed recursion rides the guarded hop: every level
/// carries a frame-level concat, and the hop serves each child's
/// boundary mark the skipped entry would have pasted — the levels fold
/// their depth on both tiers, which a stale child mark (a misuse trap at
/// the child's exits) could not answer.
#[test]
fn tier_pair_a_boundary_recursion_rides_the_guarded_hop_identically() {
    let brec = fix(
        "brec",
        &[
            SlotType::I64,  // 0: n
            SlotType::Bool, // 1: t
            SlotType::Ref,  // 2: lit
            SlotType::Ref,  // 3: the frame-level concat
            SlotType::I64,  // 4: one
            SlotType::I64,  // 5: the child's fold
            SlotType::I64,  // 6: zero
            SlotType::I64,  // 7: the staged argument
        ],
        1,
        1,
        vec![
            Pool::Callee("brec"),
            Pool::Int(0),
            Pool::Int(1),
            Pool::Str("#"),
        ],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            Uop::Kimm {
                dst: 6,
                kidx: ConstIdx(1),
            }, // 1: zero
            Uop::Kimm {
                dst: 4,
                kidx: ConstIdx(2),
            }, // 2: one
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(3),
            }, // 3
            Uop::EqI64 {
                dst: 1,
                lhs: 0,
                rhs: 6,
            }, // 4: t = (n == 0)
            Uop::Jmpif {
                cond: 1,
                target: 11,
            }, // 5: the base case
            Uop::StrCatArena {
                dst: 3,
                lhs: 2,
                rhs: 2,
            }, // 6: the frame-level concat
            Uop::WrapSubI64 {
                dst: 7,
                lhs: 0,
                rhs: 4,
            }, // 7: the staged argument
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 8: the guarded hop
            Uop::AddI64 {
                dst: 5,
                lhs: 7,
                rhs: 4,
            }, // 9: the overlay head's answer + 1
            ret(5),                        // 10
            ret(6),                        // 11: the base case answers zero
        ],
    );
    for (n, want) in [(0i64, 0i64), (1, 1), (5, 5), (40, 40)] {
        assert_same(
            MODULE,
            std::slice::from_ref(&brec),
            "brec",
            &[Value::I64(n)],
            Some(&[NWord::I(want)]),
            false,
        );
    }
    for (n, want) in [(0i64, 0i64), (1, 1), (5, 5), (40, 40)] {
        assert_tier_pair(
            MODULE,
            std::slice::from_ref(&brec),
            "brec",
            &[Value::I64(n)],
            Some(&[NWord::I(want)]),
            &["brec"],
        );
    }
}

/// The trap crossing: a boundary-bracketed page traps past its
/// frame-level concat, and the whole backtraces ride row for row — the
/// trap exit stays bare (the boundary mark plays no part in the report),
/// the record naming the divide's own pc for both tiers.
#[test]
fn tier_pair_a_boundary_page_traps_identically() {
    let main = fix(
        "main",
        &[
            SlotType::Ref, // 0: lit
            SlotType::Ref, // 1: the concat
            SlotType::I64, // 2: zero
            SlotType::I64, // 3: the divide
        ],
        0,
        0,
        vec![Pool::Str("ab"), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1
            Uop::Kimm {
                dst: 2,
                kidx: ConstIdx(1),
            }, // 2: zero
            Uop::StrCatArena {
                dst: 1,
                lhs: 0,
                rhs: 0,
            }, // 3: the frame-level concat
            Uop::DivI64 {
                dst: 3,
                lhs: 2,
                rhs: 2,
            }, // 4: the trap edge (zero / zero)
            ret(2),                        // 5 (dead: the trap ends the frame)
        ],
    );
    let defs = vec![main];
    assert_tier_trap_pair(MODULE, &defs, "main", &[], &["main"]);
}

/// Runs one fixture entry through both tier states with the std
/// platform installed, and demands identical answers: the platform
/// rows' fixtures need the world's bodies both drives share, the
/// switch-on drive entering the compiled pages through their shims
/// while the switch-off drive interprets the same calls.
fn assert_platform_pair(
    module: &str,
    defs: &[FnFix],
    entry: &str,
    args: &[Value],
    expected: Option<&[NWord]>,
    covered: &[&str],
) {
    let mut off_reg = ModuleRegistry::new();
    off_reg.install_platform(Platform::std());
    let mut off = Vm::new(off_reg);
    off.install_dsmod(record_module(module, defs))
        .expect("the fixture installs");
    let off_answer = off.run(module, entry, args).expect("the off drive answers");

    let mut on_reg = ModuleRegistry::new();
    on_reg.install_platform(Platform::std());
    let mut on = Vm::new(on_reg);
    on.enable_tier2();
    let row = on
        .install_dsmod(record_module(module, defs))
        .expect("the fixture installs behind the switch");
    let version = on.registry().version(row).expect("the row is live");
    let compiled = ds_jit::word1::available();
    for def in defs {
        let flipped = version
            .functions()
            .iter()
            .find(|f| f.name == def.name)
            .expect("the fixture function is in the table")
            .entry
            .tier();
        let want = compiled && covered.contains(&def.name);
        assert_eq!(
            flipped,
            if want { Tier::Compiled } else { Tier::Interpreted },
            "{module}.{}: the descriptor's flip disagrees with the writer's coverage",
            def.name
        );
    }
    let on_answer = on.run(module, entry, args).expect("the on drive answers");
    assert_eq!(
        vm_words(&off_answer),
        vm_words(&on_answer),
        "{module}.{entry}: the tier states disagree on the answer"
    );
    if let Some(expected) = expected {
        assert_eq!(
            vm_words(&off_answer),
            expected.to_vec(),
            "{module}.{entry}: the golden drifted"
        );
    }
}

/// The compare/hash page's body: one fold over every covered row's
/// answer.
fn compare_and_hash_page() -> FnFix {
    fix(
        "ord_rows",
        &[
            SlotType::Ref, // 0: s
            SlotType::Ref, // 1: t
            SlotType::I64, // 2: r
            SlotType::I64, // 3: x
            SlotType::I64, // 4: y
            SlotType::F64, // 5: f
            SlotType::F64, // 6: g
            SlotType::Raw, // 7: overlay head
            SlotType::Raw, // 8
        ],
        0,
        2,
        vec![
            Pool::Builtin(rows::STR_COMPARE),   // 0
            Pool::Builtin(rows::CHAR_COMPARE),  // 1
            Pool::Builtin(rows::BYTE_COMPARE),  // 2
            Pool::Builtin(rows::TOTAL_COMPARE), // 3
            Pool::Builtin(rows::CODE_OF),       // 4
            Pool::Builtin(rows::INT_OF_BYTE),   // 5
            Pool::Builtin(rows::INT_OF_U32),    // 6
            Pool::Builtin(rows::STR_HASH),      // 7
            Pool::Builtin(rows::CHAR_HASH),     // 8
            Pool::Builtin(rows::FLOAT_HASH),    // 9
            Pool::Builtin(rows::TO_LOWER),      // 10
            Pool::Builtin(rows::TRIM),          // 11
            Pool::Builtin(rows::STR_BYTE_LEN),  // 12
            Pool::Str("AbC"),                   // 13
            Pool::Str("abc"),                   // 14
            Pool::Int(97),                      // 15
            Pool::Int(98),                      // 16
            Pool::Int(255),                     // 17
            Pool::Int(0),                       // 18
            Pool::Int(65),                      // 19
            Pool::Int(70000),                   // 20
            Pool::Float(2.5),                   // 21
            Pool::Float(3.5),                   // 22
            Pool::Str("  x "),                  // 23
            Pool::Int(32767),                   // 24
        ],
        {
            let mut body = compare_and_hash_head();
            body.extend(compare_and_hash_tail());
            body
        },
    )
}

/// The compare/hash page's first half: the compare families' order
/// words over the pool strings.
fn compare_and_hash_head() -> Vec<Uop> {
    vec![
        Uop::Funcf { frame_slots: 9 }, // 0
        kimm(2, 18),                   // 1: r = 0
        Uop::KstrBorrow {
            dst: 0,
            kidx: ConstIdx(13),
        }, // 2: "AbC"
        Uop::KstrBorrow {
            dst: 1,
            kidx: ConstIdx(14),
        }, // 3: "abc"
        mov(7, 0),                     // 4
        mov(8, 1),                     // 5
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 2,
        }, // 6: str_compare = -1
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 7
        mov(7, 1),                     // 8
        mov(8, 1),                     // 9
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 2,
        }, // 10: 0
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 11
        mov(7, 1),                     // 12
        mov(8, 0),                     // 13
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 2,
        }, // 14: 1
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 15: r = 0
        kimm(3, 15),                   // 16: 97
        kimm(4, 16),                   // 17: 98
        mov(7, 3),                     // 18
        mov(8, 4),                     // 19
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }, // 20: char_compare = -1
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 21
        kimm(3, 16),                   // 22
        kimm(4, 15),                   // 23
        mov(7, 3),                     // 24
        mov(8, 4),                     // 25
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }, // 26: 1
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 27
        kimm(3, 17),                   // 28: 255
        kimm(4, 18),                   // 29: 0
        mov(7, 3),                     // 30
        mov(8, 4),                     // 31
        Uop::Call {
            callee: ConstIdx(2),
            nargs: 2,
        }, // 32: byte_compare = 1
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 33: r = 1
        kconst(5, 21),                 // 34: 2.5
        kconst(6, 22),                 // 35: 3.5
        mov(7, 5),                     // 36
        mov(8, 6),                     // 37
        Uop::Call {
            callee: ConstIdx(3),
            nargs: 2,
        }, // 38: total_compare = -1
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 39
        mov(7, 6),                     // 40
        mov(8, 6),                     // 41
        Uop::Call {
            callee: ConstIdx(3),
            nargs: 2,
        }, // 42: 0
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 43: r = 0
    ]
}

/// The compare/hash page's second half: the plain width bridges, the
/// hash family's low words, and the trim/case pair.
fn compare_and_hash_tail() -> Vec<Uop> {
    vec![
        kimm(3, 19), // 44: 65
        mov(7, 3),   // 45
        Uop::Call {
            callee: ConstIdx(4),
            nargs: 1,
        }, // 46: code_of = 65
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 47
        kimm(3, 17), // 48: 255
        mov(7, 3),   // 49
        Uop::Call {
            callee: ConstIdx(5),
            nargs: 1,
        }, // 50: int_of_byte = 255
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 51
        kimm(3, 20), // 52: 70000
        mov(7, 3),   // 53
        Uop::Call {
            callee: ConstIdx(6),
            nargs: 1,
        }, // 54: int_of_u32 = 70000
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 55: r = 70320
        mov(7, 1),   // 56: "abc"
        Uop::Call {
            callee: ConstIdx(7),
            nargs: 1,
        }, // 57: str_hash
        mov(3, 7),   // 58: the hash word
        kimm(4, 24), // 59: the low-word mask
        Uop::BitAndI64 {
            dst: 3,
            lhs: 3,
            rhs: 4,
        }, // 60
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 3,
        }, // 61
        kimm(3, 15), // 62: 97
        mov(7, 3),   // 63
        Uop::Call {
            callee: ConstIdx(8),
            nargs: 1,
        }, // 64: char_hash
        mov(3, 7),   // 65: the hash word
        kimm(4, 24), // 66
        Uop::BitAndI64 {
            dst: 3,
            lhs: 3,
            rhs: 4,
        }, // 67
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 3,
        }, // 68
        mov(7, 5),   // 69: 2.5
        Uop::Call {
            callee: ConstIdx(9),
            nargs: 1,
        }, // 70: float_hash
        mov(3, 7),   // 71: the hash word
        kimm(4, 24), // 72
        Uop::BitAndI64 {
            dst: 3,
            lhs: 3,
            rhs: 4,
        }, // 73
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 3,
        }, // 74
        mov(7, 0),   // 75: "AbC"
        Uop::Call {
            callee: ConstIdx(10),
            nargs: 1,
        }, // 76: to_lower
        mov(8, 7),   // 77
        Uop::Call {
            callee: ConstIdx(12),
            nargs: 1,
        }, // 78: byte_len = 3
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 79
        Uop::KstrBorrow {
            dst: 0,
            kidx: ConstIdx(23),
        }, // 80: "  x "
        mov(7, 0),   // 81
        Uop::Call {
            callee: ConstIdx(11),
            nargs: 1,
        }, // 82: trim
        mov(8, 7),   // 83
        Uop::Call {
            callee: ConstIdx(12),
            nargs: 1,
        }, // 84: byte_len = 1
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }, // 85
        ret(2),      // 86
    ]
}

/// The world-op slice's pure native rows on one page: the compare
/// families' order words, the hash family's content hashes, the
/// trim/case pair observed through the byte length, and the plain
/// width bridges — every answer one integer word the page folds.
#[test]
fn tier_pair_the_compare_and_hash_rows_answer_their_pages() {
    // 70320 (the compare orders and the plain width bridges) + the
    // three hashes' 15-bit low words + 3 + 1: the hash family's one
    // FNV-1a scheme, folded small enough the checked adds carry
    let golden = [NWord::I(136_940)];
    let defs = vec![compare_and_hash_page()];
    assert_same(MODULE, &defs, "ord_rows", &[], Some(&golden), false);
    assert_tier_pair(MODULE, &defs, "ord_rows", &[], Some(&golden), &["ord_rows"]);
}

/// The checked width constructions: every construction's ok and none
/// arm answers its two-word span, the rejected number riding the none
/// arm's payload word — byte_of's byte window, u32_of's u32 window,
/// and char_of's scalar range.
#[test]
fn tier_pair_the_checked_width_rows_answer_their_ok_and_none_spans() {
    let page = fix(
        "width_rows",
        &[
            SlotType::I64, // 0: r
            SlotType::I64, // 1: x
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::NativeCallBuiltin(rows::BYTE_OF, &[SlotType::Tag, SlotType::I64]), // 0
            Pool::NativeCallBuiltin(rows::U32_OF, &[SlotType::Tag, SlotType::I64]),  // 1
            Pool::NativeCallBuiltin(rows::CHAR_OF, &[SlotType::Tag, SlotType::I64]), // 2
            Pool::Int(200),                                                          // 3
            Pool::Int(300),                                                          // 4
            Pool::Int(4_294_967_295),                                                // 5
            Pool::Int(4_294_967_296),                                                // 6
            Pool::Int(65),                                                           // 7
            Pool::Int(1_114_112),                                                    // 8
            Pool::Int(0),                                                            // 9
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            kimm(0, 9),                    // 1: r = 0
            kimm(1, 3),                    // 2: 200
            mov(2, 1),                     // 3
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 4: [ok, 200]
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 5
            kimm(1, 4),                    // 6: 300
            mov(2, 1),                     // 7
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 8: [none, 300]
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 9
            kimm(1, 5),                    // 10: u32::MAX
            mov(2, 1),                     // 11
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 12: [ok, 4294967295]
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 13
            kimm(1, 6),                    // 14: u32::MAX + 1
            mov(2, 1),                     // 15
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 16: [none, 4294967296]
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 17
            kimm(1, 7),                    // 18: 65
            mov(2, 1),                     // 19
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 20: [ok, 65]
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 21
            kimm(1, 8),                    // 22: past the scalar range
            mov(2, 1),                     // 23
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 24: [none, 1114112]
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 25
            ret(0),                        // 26
        ],
    );
    let golden = [NWord::I(8_591_049_268)];
    let defs = vec![page];
    assert_same(MODULE, &defs, "width_rows", &[], Some(&golden), false);
    assert_tier_pair(MODULE, &defs, "width_rows", &[], Some(&golden), &[
        "width_rows",
    ]);
}

fn bytes_rows_page() -> FnFix {
    fix(
        "bytes_rows",
        &[
            SlotType::Ref, // 0: xs
            SlotType::Ref, // 1: b
            SlotType::Ref, // 2: c
            SlotType::Ref, // 3: lit
            SlotType::Ref, // 4: aux
            SlotType::I64, // 5: r
            SlotType::I64, // 6: x (unused scratch)
            SlotType::Raw, // 7: overlay head
            SlotType::Raw, // 8
            SlotType::Raw, // 9
        ],
        0,
        3,
        vec![
            Pool::Builtin(rows::LIST_NEW),  // 0
            Pool::Builtin(rows::LIST_PUSH), // 1
            Pool::Builtin(rows::BYTES_OF),  // 2
            Pool::NativeCallBuiltin(rows::BYTE_AT, &[SlotType::Tag, SlotType::I64]), // 3
            Pool::Builtin(rows::UTF8_ENCODE), // 4
            Pool::Builtin(rows::BYTES_CONCAT), // 5
            Pool::Builtin(rows::BYTE_LIST), // 6
            Pool::NativeCallBuiltin(rows::BYTES_INDEX_OF, &[SlotType::Tag, SlotType::I64]), // 7
            Pool::Builtin(rows::BYTES_COMPARE), // 8
            Pool::Builtin(rows::BYTES_HASH), // 9
            Pool::Builtin(rows::BYTES_JOIN), // 10
            Pool::NativeCallBuiltin(rows::UTF8_DECODE, &[SlotType::Tag, SlotType::Ref]), // 11
            Pool::Builtin(rows::STR_BYTE_LEN), // 12
            Pool::Builtin(rows::COLL_LEN),  // 13
            Pool::Int(104),                 // 14
            Pool::Int(105),                 // 15
            Pool::Int(1),                   // 16
            Pool::Int(9),                   // 17
            Pool::Int(0),                   // 18
            Pool::Int(2),                   // 19
            Pool::Str("!"),                 // 20
            Pool::Str("z"),                 // 21
            Pool::Int(LIST_INSTANCE),       // 22
            Pool::Int(255),                 // 23
        ],
        {
            let mut body = bytes_rows_head();
            body.extend(bytes_rows_tail());
            body
        },
    )
}

/// The bytes page's first half: the bridge in, the checked reads, and
/// the concat.
fn bytes_rows_head() -> Vec<Uop> {
    vec![
        Uop::Funcf { frame_slots: 10 }, // 0
        kimm(5, 18),                    // 1: r = 0
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 0,
        }, // 2: xs = []
        mov(0, 7),                      // 3
        mov(7, 0),                      // 4: stage xs
        kimm(8, 14),                    // 5: 104
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }, // 6: push
        mov(0, 7),                      // 7: xs
        mov(7, 0),                      // 8
        kimm(8, 15),                    // 9: 105
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }, // 10: push
        mov(0, 7),                      // 11: xs = [104, 105]
        mov(7, 0),                      // 12
        Uop::Call {
            callee: ConstIdx(2),
            nargs: 1,
        }, // 13: bytes_of = "hi"
        mov(1, 7),                      // 14: b
        mov(7, 1),                      // 15
        kimm(8, 16),                    // 16: index 1
        Uop::Call {
            callee: ConstIdx(3),
            nargs: 2,
        }, // 17: byte_at = [ok, 105]
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 8,
        }, // 18
        mov(7, 1),                      // 19
        kimm(8, 17),                    // 20: index 9
        Uop::Call {
            callee: ConstIdx(3),
            nargs: 2,
        }, // 21: [none, 9]
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 8,
        }, // 22: r = 114
        Uop::KstrBorrow {
            dst: 3,
            kidx: ConstIdx(20),
        }, // 23: "!"
        mov(7, 3),                      // 24
        Uop::Call {
            callee: ConstIdx(4),
            nargs: 1,
        }, // 25: utf8_encode = "!"
        mov(4, 7),                      // 26: aux = "!"
        mov(7, 1),                      // 27
        mov(8, 4),                      // 28
        Uop::Call {
            callee: ConstIdx(5),
            nargs: 2,
        }, // 29: concat = "hi!"
        mov(2, 7),                      // 30: c
        mov(7, 2),                      // 31
        kimm(8, 19),                    // 32: index 2
        Uop::Call {
            callee: ConstIdx(3),
            nargs: 2,
        }, // 33: byte_at = [ok, 33]
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 8,
        }, // 34: r = 147
        mov(7, 2),                      // 35
        Uop::Call {
            callee: ConstIdx(6),
            nargs: 1,
        }, // 36: byte_list = [h, i, !]
        mov(3, 7),                      // 37: lit = the list
        mov(7, 3),                      // 38
        kimm(8, 22),                    // 39: the list evidence
        Uop::Callg {
            callee: ConstIdx(13),
            nargs: 1,
        }, // 40: coll_len = 3
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 7,
        }, // 41: r = 150
        mov(7, 2),                      // 42
        mov(8, 4),                      // 43: needle "!"
        Uop::Call {
            callee: ConstIdx(7),
            nargs: 2,
        }, // 44: index_of = [ok, 2]
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 8,
        }, // 45
    ]
}

/// The bytes page's second half: the searches, the sort key and hash,
/// the join, and the utf8 bridges' two arms.
fn bytes_rows_tail() -> Vec<Uop> {
    vec![
        Uop::KstrBorrow {
            dst: 3,
            kidx: ConstIdx(21),
        }, // 46: "z"
        mov(7, 3), // 47
        Uop::Call {
            callee: ConstIdx(4),
            nargs: 1,
        }, // 48: encode = "z"
        mov(4, 7), // 49
        mov(7, 2), // 50
        mov(8, 4), // 51
        Uop::Call {
            callee: ConstIdx(7),
            nargs: 2,
        }, // 52: [none, 0]
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 8,
        }, // 53: r = 152
        mov(7, 1), // 54
        mov(8, 2), // 55
        Uop::Call {
            callee: ConstIdx(8),
            nargs: 2,
        }, // 56: compare = -1
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 7,
        }, // 57: r = 151
        mov(7, 1), // 58
        Uop::Call {
            callee: ConstIdx(9),
            nargs: 1,
        }, // 59: bytes_hash
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 7,
        }, // 60
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 0,
        }, // 61: join parts = []
        mov(3, 7), // 62
        mov(7, 3), // 63
        mov(8, 1), // 64: part b
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }, // 65: push
        mov(3, 7), // 66
        mov(7, 3), // 67
        mov(8, 4), // 68: part "!"
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }, // 69: push
        mov(3, 7), // 70
        mov(7, 3), // 71
        Uop::Call {
            callee: ConstIdx(10),
            nargs: 1,
        }, // 72: join = "hi!"
        mov(4, 7), // 73
        mov(7, 4), // 74
        kimm(8, 18), // 75: index 0
        Uop::Call {
            callee: ConstIdx(3),
            nargs: 2,
        }, // 76: byte_at = [ok, 104]
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 8,
        }, // 77
        mov(7, 1), // 78
        Uop::Call {
            callee: ConstIdx(11),
            nargs: 1,
        }, // 79: decode = [ok, "hi"]
        mov(3, 8), // 80: lit = the payload
        mov(7, 3), // 81
        Uop::Call {
            callee: ConstIdx(12),
            nargs: 1,
        }, // 82: byte_len = 2
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 7,
        }, // 83
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 0,
        }, // 84: the bad list = []
        mov(0, 7), // 85
        mov(7, 0), // 86
        kimm(8, 23), // 87: 255
        Uop::Call {
            callee: ConstIdx(1),
            nargs: 2,
        }, // 88: push
        mov(0, 7), // 89
        mov(7, 0), // 90
        Uop::Call {
            callee: ConstIdx(2),
            nargs: 1,
        }, // 91: bytes_of = [0xff]
        mov(4, 7), // 92
        mov(7, 4), // 93
        Uop::Call {
            callee: ConstIdx(11),
            nargs: 1,
        }, // 94: decode = [utf8_err, msg]
        mov(3, 8), // 95: lit = the rejection
        mov(7, 3), // 96
        Uop::Call {
            callee: ConstIdx(12),
            nargs: 1,
        }, // 97: byte_len = 22
        Uop::AddI64 {
            dst: 5,
            lhs: 5,
            rhs: 7,
        }, // 98
        ret(5),    // 99
    ]
}

/// The bytes family's pure members on one page: the byte list bridge in
/// and back out, the checked indexed read's two arms, the two-payload
/// concat, the checked search's hit and miss, the sort key and the
/// content hash, the multi-chunk join, and the utf8 bridges' ok and
/// err arms — the observations scalars and spans, never a raw object.
#[test]
fn tier_pair_the_bytes_rows_answer_their_pages() {
    // 105 + 9 + 33 + 3 + 2 + 0 - 1 + fnv("hi") + 104 + 2 + 21
    let golden = [NWord::I(278 + 628_919_584_683_901_914)];
    let defs = vec![bytes_rows_page()];
    assert_same(MODULE, &defs, "bytes_rows", &[], Some(&golden), false);
    assert_tier_pair(MODULE, &defs, "bytes_rows", &[], Some(&golden), &[
        "bytes_rows",
    ]);
}

/// The bare trap row's leg: the covered page's call-out raises the Die
/// trap through the HostedTrap stash, both tier states halting with
/// the same trap and the same full backtrace — the shim's report
/// against the interpreted dispatch's own.
#[test]
fn tier_pair_the_bare_trap_row_dies_identically_through_the_page() {
    let dies = fix(
        "dies",
        &[
            SlotType::Ref, // 0: the message
            SlotType::Raw, // 1: overlay head
            SlotType::Raw, // 2
        ],
        0,
        2,
        vec![Pool::Builtin(rows::TRAP), Pool::Str("the trap message")],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 1: the message
            mov(1, 0),                     // 2
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: never answers
            ret(1),                        // 4 (dead: the trap ends the frame)
        ],
    );
    let defs = vec![dies];
    assert_same(MODULE, &defs, "dies", &[], None, true);
    assert_tier_trap_pair(MODULE, &defs, "dies", &[], &["dies"]);
}

/// The never-park platform rows' Total arms on one page: the four
/// idempotent closes over unknown handles (every one a no-op answering
/// the unit word), the local-addr query's empty answer, and the host's
/// own path separator — the local faces the world-op rows' shims
/// enter without ever parking.
#[test]
fn tier_pair_the_never_park_total_rows_answer_their_pages() {
    let page = fix(
        "closers",
        &[
            SlotType::I64, // 0: r
            SlotType::I64, // 1: the handle
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        0,
        2,
        vec![
            Pool::Platform(ds_abi::native::OP_NET_CLOSE), // 0
            Pool::Platform(ds_abi::native::OP_NET_LISTENER_CLOSE), // 1
            Pool::Platform(ds_abi::native::OP_PROC_CLOSE), // 2
            Pool::Platform(ds_abi::native::OP_PROC_CLOSE_IN), // 3
            Pool::Platform(ds_abi::native::OP_CLOSE_RAW), // 4
            Pool::Platform(ds_abi::native::OP_NET_LOCAL_ADDR), // 5
            Pool::Builtin(rows::STR_BYTE_LEN),            // 6
            Pool::Platform(ds_abi::native::OP_FS_SEP),    // 7
            Pool::Int(9),                                 // 8
            Pool::Int(0),                                 // 9
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            kimm(0, 9),                    // 1: r = 0
            kimm(1, 8),                    // 2: the unknown handle
            mov(2, 1),                     // 3
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 4: net_close = 0
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 2,
            }, // 5
            mov(2, 1),                     // 6
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 7: listener close = 0
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 2,
            }, // 8
            mov(2, 1),                     // 9
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 10: proc_close = 0
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 2,
            }, // 11
            mov(2, 1),                     // 12
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 1,
            }, // 13: proc_close_in = 0
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 2,
            }, // 14
            mov(2, 1),                     // 15
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 1,
            }, // 16: close_raw = 0
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 2,
            }, // 17
            mov(2, 1),                     // 18
            Uop::Call {
                callee: ConstIdx(5),
                nargs: 1,
            }, // 19: local_addr = ""
            Uop::Call {
                callee: ConstIdx(6),
                nargs: 1,
            }, // 20: byte_len = 0
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 2,
            }, // 21
            Uop::Call {
                callee: ConstIdx(7),
                nargs: 0,
            }, // 22: fs_sep
            Uop::Call {
                callee: ConstIdx(6),
                nargs: 1,
            }, // 23: byte_len = 1
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 2,
            }, // 24: r = 1
            ret(0),                        // 25
        ],
    );
    let defs = vec![page];
    assert_platform_pair(MODULE, &defs, "closers", &[], Some(&[NWord::I(1)]), &[
        "closers",
    ]);
}

/// The never-park tail shape: a page whose only exit is the trailing
/// transfer to the raw close — the close_file deinit's own shape —
/// lowers whole, the page's tail transfer entering the platform row
/// through its shim and answering the unit word both tiers agree on.
#[test]
fn tier_pair_the_close_raw_tail_transfer_answers_the_unit() {
    let close_tail = fix(
        "close_tail",
        &[
            SlotType::I64, // 0: the handle
            SlotType::Raw, // 1: overlay head
            SlotType::Raw, // 2
        ],
        1,
        2,
        vec![Pool::Platform(ds_abi::native::OP_CLOSE_RAW)],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            mov(1, 0),                     // 1: stage the handle
            Uop::Callt {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2: the tail transfer ends the frame
        ],
    );
    let defs = vec![close_tail];
    assert_platform_pair(
        MODULE,
        &defs,
        "close_tail",
        &[Value::I64(9)],
        Some(&[NWord::I(0)]),
        &["close_tail"],
    );
}

/// The raw file trio's and proc_write's fallible err arms: every call
/// on an unknown handle answers the io_other two-word span, the
/// refusal's own deterministic message riding the payload word —
/// observed through the byte length, the marshal the writer's platform
/// CallSpan arm carries.
#[test]
/// The raw file trio's and proc_write's fallible err arms: every call
/// on an unknown handle answers the io_other two-word span — read_raw's
/// Ref payload observed through the byte length, and the three rows
/// whose own payload words stay the row's own kinds observed through
/// their discriminants alone, the span marshal the writer's platform
/// CallSpan arm carries answering as the page's span.
fn tier_pair_the_raw_io_rows_answer_their_err_spans() {
    let page = fix(
        "io_errs",
        &[
            SlotType::Ref, // 0: b
            SlotType::Ref, // 1: lit
            SlotType::I64, // 2: x
            SlotType::Tag, // 3: t0
            SlotType::Tag, // 4: t1
            SlotType::Tag, // 5: t2
            SlotType::Tag, // 6: t3
            SlotType::I64, // 7: the one observed length
            SlotType::Raw, // 8: overlay head
            SlotType::Raw, // 9
            SlotType::Raw, // 10
        ],
        0,
        3,
        vec![
            Pool::Platform(ds_abi::native::OP_READ_RAW),   // 0
            Pool::Platform(ds_abi::native::OP_WRITE_RAW),  // 1
            Pool::Platform(ds_abi::native::OP_SEEK_RAW),   // 2
            Pool::Platform(ds_abi::native::OP_PROC_WRITE), // 3
            Pool::Builtin(rows::UTF8_ENCODE),              // 4
            Pool::Builtin(rows::STR_BYTE_LEN),             // 5
            Pool::Int(42),                                 // 6
            Pool::Int(4),                                  // 7
            Pool::Int(1),                                  // 8
            Pool::Str("x"),                                // 9
            Pool::Int(0),                                  // 10
        ],
        vec![
            Uop::Funcf { frame_slots: 11 }, // 0
            kimm(7, 10),                    // 1: the length sums
            kimm(2, 6),                     // 2: the unknown handle
            mov(8, 2),                      // 3
            kimm(9, 7),                     // 4: the read length
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 5: read_raw = [io_other, the refusal]
            mov(3, 8),                      // 6: t0 = the discriminant
            mov(1, 9),                      // 7: lit = the refusal
            mov(8, 1),                      // 8
            Uop::Call {
                callee: ConstIdx(5),
                nargs: 1,
            }, // 9: byte_len = 34
            Uop::AddI64 {
                dst: 7,
                lhs: 7,
                rhs: 8,
            }, // 10
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(9),
            }, // 11: "x"
            mov(8, 1),                      // 12
            Uop::Call {
                callee: ConstIdx(4),
                nargs: 1,
            }, // 13: encode = b"x"
            mov(0, 8),                      // 14: b = the bytes
            kimm(2, 6),                     // 15
            mov(8, 2),                      // 16
            mov(9, 0),                      // 17
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 18: write_raw = [io_other, ...]
            mov(4, 8),                      // 19: t1 = the discriminant
            kimm(2, 6),                     // 20
            mov(8, 2),                      // 21
            kimm(9, 8),                     // 22: the seek offset
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 23: seek_raw = [io_other, ...]
            mov(5, 8),                      // 24: t2 = the discriminant
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(9),
            }, // 25: "x"
            kimm(2, 6),                     // 26
            mov(8, 2),                      // 27
            mov(9, 1),                      // 28
            Uop::Call {
                callee: ConstIdx(3),
                nargs: 2,
            }, // 29: proc_write = [io_other, ...]
            mov(6, 8),                      // 30: t3 = the discriminant
            Uop::RetSpan { src: 3, n: 5 },  // 31: the four tags and the length
        ],
    );
    let golden = [
        NWord::T(ds_abi::native::PLATFORM_IO_OTHER),
        NWord::T(ds_abi::native::PLATFORM_IO_OTHER),
        NWord::T(ds_abi::native::PLATFORM_IO_OTHER),
        NWord::T(ds_abi::native::PLATFORM_IO_OTHER),
        NWord::I(34),
    ];
    let defs = vec![page];
    assert_platform_pair(MODULE, &defs, "io_errs", &[], Some(&golden), &["io_errs"]);
}

/// One guarded temp path per tag, cleaned at the test's end.
fn temp_path(tag: &str) -> &'static str {
    let path = std::env::temp_dir().join(format!("ds-jit-diff-io-{tag}-{}", std::process::id()));
    Box::leak(
        path.to_str()
            .expect("the temp path spells in UTF-8")
            .to_owned()
            .into_boxed_str(),
    )
}

/// The raw file trio's ok arms over a real file: the interpreted opener
/// helper hands the compiled page the handle, and write_raw's unit
/// span and seek_raw's offset span marshal through the shim into the
/// page — the content the file holds after both drives the leg also
/// checks, so the write really happened on each tier.
#[test]
fn tier_pair_the_write_raw_ok_span_rides_the_page() {
    let path = temp_path("write");
    let wopen = fix(
        "wopen",
        &[
            SlotType::Ref, // 0: the path
            SlotType::I64, // 1: the handle
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        1,
        2,
        vec![
            Pool::Platform(ds_abi::native::OP_OPEN_WRITE), // 0
            Pool::Str(path),                               // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 1: the path
            mov(2, 0),                     // 2
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: [ok, the handle]
            mov(1, 3),                     // 4
            ret(1),                        // 5
        ],
    );
    let wpage = fix(
        "wpage",
        &[
            SlotType::I64, // 0: the handle
            SlotType::Ref, // 1: lit
            SlotType::Ref, // 2: b
            SlotType::I64, // 3: r
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
            SlotType::Raw, // 6
        ],
        1,
        3,
        vec![
            Pool::Builtin(rows::UTF8_ENCODE),             // 0
            Pool::Platform(ds_abi::native::OP_WRITE_RAW), // 1
            Pool::Platform(ds_abi::native::OP_SEEK_RAW),  // 2
            Pool::Str("hi!"),                             // 3
            Pool::Int(0),                                 // 4
            Pool::Int(1),                                 // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            kimm(3, 4),                    // 1: r = 0
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(3),
            }, // 2: "hi!"
            mov(4, 1),                     // 3
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 4: encode = b"hi!"
            mov(2, 4),                     // 5: b
            mov(4, 0),                     // 6: the handle
            mov(5, 2),                     // 7: the bytes
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 8: write_raw = [ok, 0]
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 5,
            }, // 9: +0
            mov(4, 0),                     // 10
            kimm(5, 5),                    // 11: the offset 1
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 12: seek_raw = [ok, 1]
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 5,
            }, // 13: r = 1
            ret(3),                        // 14
        ],
    );
    let wdrive = fix(
        "wdrive",
        &[
            SlotType::Ref, // 0: the path
            SlotType::I64, // 1: the handle
            SlotType::I64, // 2: r
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
        ],
        0,
        2,
        vec![
            Pool::Str(path),       // 0
            Pool::Callee("wopen"), // 1
            Pool::Callee("wpage"), // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: the path
            mov(3, 0),                     // 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 3: the opener's handle
            mov(1, 3),                     // 4
            mov(3, 1),                     // 5
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 6: the page's answer
            mov(2, 3),                     // 7
            ret(2),                        // 8
        ],
    );
    let defs = vec![wopen, wpage, wdrive];
    assert_platform_pair(MODULE, &defs, "wdrive", &[], Some(&[NWord::I(1)]), &[
        "wpage",
    ]);
    let written = std::fs::read(path).expect("the written file reads back");
    assert_eq!(written, b"hi!", "both drives left the written content");
    std::fs::remove_file(path).ok();
}

/// The read trio's ok arm over a real file: the interpreted read
/// opener hands the compiled page the handle, and read_raw's bytes
/// span marshals through the shim — the payload observed through the
/// covered byte_at, the page answering the content's own bytes.
#[test]
fn tier_pair_the_read_raw_ok_span_rides_the_page() {
    let path = temp_path("read");
    std::fs::write(path, b"hi!").expect("the read fixture writes");
    let ropen = fix(
        "ropen",
        &[
            SlotType::Ref, // 0: the path
            SlotType::I64, // 1: the handle
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        1,
        2,
        vec![
            Pool::Platform(ds_abi::native::OP_OPEN_FILE), // 0
            Pool::Str(path),                              // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 1: the path
            mov(2, 0),                     // 2
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: [ok, the handle]
            mov(1, 3),                     // 4
            ret(1),                        // 5
        ],
    );
    let rpage = fix(
        "rpage",
        &[
            SlotType::I64, // 0: the handle
            SlotType::Ref, // 1: b
            SlotType::I64, // 2: r
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
            SlotType::Raw, // 5
        ],
        1,
        3,
        vec![
            Pool::Platform(ds_abi::native::OP_READ_RAW), // 0
            Pool::NativeCallBuiltin(rows::BYTE_AT, &[SlotType::Tag, SlotType::I64]), // 1
            Pool::Int(3),                                // 2
            Pool::Int(0),                                // 3
            Pool::Int(2),                                // 4
            Pool::Int(0),                                // 5
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            kimm(2, 5),                    // 1: r = 0
            mov(3, 0),                     // 2: the handle
            kimm(4, 2),                    // 3: the length
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4: read_raw = [ok, b"hi!"]
            mov(1, 4),                     // 5: b
            mov(3, 1),                     // 6
            kimm(4, 3),                    // 7: index 0
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 8: byte_at = [ok, 104]
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 4,
            }, // 9
            mov(3, 1),                     // 10
            kimm(4, 4),                    // 11: index 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            }, // 12: byte_at = [ok, 33]
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 4,
            }, // 13: r = 137
            ret(2),                        // 14
        ],
    );
    let rdrive = fix(
        "rdrive",
        &[
            SlotType::Ref, // 0: the path
            SlotType::I64, // 1: the handle
            SlotType::I64, // 2: r
            SlotType::Raw, // 3: overlay head
            SlotType::Raw, // 4
        ],
        0,
        2,
        vec![
            Pool::Str(path),       // 0
            Pool::Callee("ropen"), // 1
            Pool::Callee("rpage"), // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: the path
            mov(3, 0),                     // 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 3: the opener's handle
            mov(1, 3),                     // 4
            mov(3, 1),                     // 5
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 6: the page's answer
            mov(2, 3),                     // 7
            ret(2),                        // 8
        ],
    );
    let defs = vec![ropen, rpage, rdrive];
    assert_platform_pair(MODULE, &defs, "rdrive", &[], Some(&[NWord::I(137)]), &[
        "rpage",
    ]);
    std::fs::remove_file(path).ok();
}

/// The write_raw wrapper's fail side: the ok payload is the unit word
/// (`I64`) and the failure payload the message `Ref`, so the release
/// dec over the answer's payload word types only by the dispatch's
/// fail-side mark — the natural join alone would hand the dec the ok
/// word's `I64` kind and refuse. The unknown handle drives the fail
/// arm on both tiers: the mark-typed dec releases the message's count
/// inside the page, and the re-answered span carries the class tag and
/// the substitute constant identically.
#[test]
fn tier_pair_the_fail_side_payload_types_the_release_dec() {
    let wpage = fix_insts(
        "wpage",
        &[
            SlotType::I64,  // 0: the handle
            SlotType::Ref,  // 1: the bytes
            SlotType::Tag,  // 2: the answer's tag word
            SlotType::I64,  // 3: the answer's constant word
            SlotType::Bool, // 4: t0
            SlotType::Raw,  // 5: overlay head
            SlotType::Raw,  // 6
        ],
        0,
        2,
        vec![
            Pool::Platform(ds_abi::native::OP_WRITE_RAW), // 0
            Pool::Builtin(rows::UTF8_ENCODE),             // 1
            Pool::Str("x"),                               // 2
            Pool::Int(0),                                 // 3
            Pool::Int(42),                                // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 7 }.into(), // 0
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(2),
            }
            .into(), // 1: "x"
            mov(5, 1).into(),                     // 2: stage the string
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }
            .into(), // 3: utf8_encode = the bytes
            mov(1, 5).into(),                     // 4: the bytes
            kimm(0, 4).into(),                    // 5: the unknown handle
            mov(5, 0).into(),                     // 6: stage the handle
            mov(6, 1).into(),                     // 7: stage the bytes
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }
            .into(), // 8: write_raw = [io_other, the message]
            Uop::TagTest {
                dst: 4,
                src: 5,
                tag: ds_abi::native::PLATFORM_IO_OK,
            }
            .into(), // 9
            Uop::Jmpif {
                cond: 4,
                target: 15,
            }
            .into(), // 10
            Inst::Rc(RcOp::Dec { src: 6 }),       // 11: the release dec over the payload word
            mov(2, 5).into(),                     // 12: the class tag
            kimm(3, 3).into(),                    // 13: the substitute constant
            Uop::Jmp { target: 18 }.into(),       // 14
            mov(2, 5).into(),                     // 15: the ok tag
            kimm(3, 4).into(),                    // 16: 42
            Uop::Jmp { target: 18 }.into(),       // 17
            Uop::RetSpan { src: 2, n: 2 }.into(), // 18
        ],
    );
    let defs = vec![wpage];
    assert_platform_pair(
        MODULE,
        &defs,
        "wpage",
        &[],
        Some(&[NWord::T(ds_abi::native::PLATFORM_IO_OTHER), NWord::I(0)]),
        &["wpage"],
    );
}

/// The read_raw wrapper's two fail arms: the ok and failure payloads are
/// both `Ref` (the bytes and the message), so the payload word's kind
/// joins honestly at every dispatch arm, and the bare class's release
/// dec runs inside the page. The unknown handle drives the keep arm (the
/// message rides the answer, its byte length the fold), the opened empty
/// file drives the release arm (the received detail decs, the interned
/// empty string substitutes, the length fold answers zero).
#[test]
fn tier_pair_the_fail_side_arms_answer_their_classes_identically() {
    let rwrap = || {
        fix_insts(
            "rwrap",
            &[
                SlotType::I64,  // 0: the handle
                SlotType::I64,  // 1: the length
                SlotType::Tag,  // 2: the answer's tag word
                SlotType::I64,  // 3: the answer's length fold
                SlotType::Bool, // 4: t0
                SlotType::Bool, // 5: t1
                SlotType::Ref,  // 6: the payload copy
                SlotType::I64,  // 7: the fold word
                SlotType::Raw,  // 8: overlay head
                SlotType::Raw,  // 9
            ],
            1,
            2,
            vec![
                Pool::Platform(ds_abi::native::OP_READ_RAW), // 0
                Pool::Builtin(rows::STR_BYTE_LEN),           // 1
                Pool::Int(4),                                // 2
                Pool::Str(""),                               // 3
            ],
            vec![
                Uop::Funcf { frame_slots: 10 }.into(), // 0
                kimm(1, 2).into(),                     // 1: n = 4
                mov(8, 0).into(),                      // 2: stage the handle
                mov(9, 1).into(),                      // 3: stage the length
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 2,
                }
                .into(), // 4: read_raw = [the class, the payload]
                mov(6, 9).into(),                      // 5: lit = the payload
                Uop::TagTest {
                    dst: 4,
                    src: 8,
                    tag: ds_abi::native::PLATFORM_IO_OK,
                }
                .into(), // 6
                Uop::Jmpif {
                    cond: 4,
                    target: 20,
                }
                .into(), // 7
                Uop::TagTest {
                    dst: 4,
                    src: 8,
                    tag: ds_abi::native::PLATFORM_IO_UNEXPECTED_EOF,
                }
                .into(), // 8
                Uop::Jmpif {
                    cond: 4,
                    target: 14,
                }
                .into(), // 9
                mov(2, 8).into(),                      // 10: the keep arm's class tag
                mov(8, 6).into(),                      // 11: stage the message
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 1,
                }
                .into(), // 12: byte_len = 34
                Uop::Jmp { target: 24 }.into(),        // 13
                Uop::KstrBorrow {
                    dst: 6,
                    kidx: ConstIdx(3),
                }
                .into(), // 14: the interned empty string
                Inst::Rc(RcOp::Dec { src: 9 }),        // 15: the release dec over the payload word
                mov(2, 8).into(),                      // 16: the bare class tag
                mov(8, 6).into(),                      // 17: stage the substitute
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 1,
                }
                .into(), // 18: byte_len = 0
                Uop::Jmp { target: 24 }.into(),        // 19
                mov(2, 8).into(),                      // 20: the ok tag
                mov(8, 6).into(),                      // 21: stage the bytes
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 1,
                }
                .into(), // 22: byte_len
                Uop::Jmp { target: 24 }.into(),        // 23
                mov(3, 8).into(),                      // 24: the fold lands
                Uop::RetSpan { src: 2, n: 2 }.into(),  // 25
            ],
        )
    };
    // the keep arm: the unknown handle's io_other message rides the
    // answer whole, its byte length the golden
    let defs = vec![rwrap()];
    assert_platform_pair(
        MODULE,
        &defs,
        "rwrap",
        &[Value::I64(42)],
        Some(&[NWord::T(ds_abi::native::PLATFORM_IO_OTHER), NWord::I(34)]),
        &["rwrap"],
    );
    // the release arm: the empty file's unexpected-eof detail decs
    // inside the page, the substitute's length the golden
    let path = temp_path("eof");
    std::fs::write(path, b"").expect("the empty read fixture writes");
    let eopen = fix(
        "eopen",
        &[
            SlotType::Ref, // 0: the path
            SlotType::I64, // 1: the handle
            SlotType::Raw, // 2: overlay head
            SlotType::Raw, // 3
        ],
        1,
        2,
        vec![
            Pool::Platform(ds_abi::native::OP_OPEN_FILE), // 0
            Pool::Str(path),                              // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 1: the path
            mov(2, 0),                     // 2
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: [ok, the handle]
            mov(1, 3),                     // 4
            ret(1),                        // 5
        ],
    );
    let edrive = fix(
        "edrive",
        &[
            SlotType::Ref, // 0: the path
            SlotType::I64, // 1: the handle
            SlotType::Tag, // 2: the answer's tag word
            SlotType::I64, // 3: the answer's length fold
            SlotType::Raw, // 4: overlay head
            SlotType::Raw, // 5
        ],
        0,
        2,
        vec![
            Pool::Str(path),       // 0
            Pool::Callee("eopen"), // 1
            Pool::Callee("rwrap"), // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(0),
            }, // 1: the path
            mov(4, 0),                     // 2
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }, // 3: the opener's [ok, handle]
            mov(1, 5),                     // 4: the handle
            mov(4, 1),                     // 5: stage it
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 1,
            }, // 6: the wrapper's [eof, 0]
            mov(2, 4),                     // 7
            mov(3, 5),                     // 8
            Uop::RetSpan { src: 2, n: 2 }, // 9
        ],
    );
    let defs = vec![eopen, rwrap(), edrive];
    assert_platform_pair(
        MODULE,
        &defs,
        "edrive",
        &[],
        Some(&[
            NWord::T(ds_abi::native::PLATFORM_IO_UNEXPECTED_EOF),
            NWord::I(0),
        ]),
        &["rwrap"],
    );
    std::fs::remove_file(path).ok();
}
