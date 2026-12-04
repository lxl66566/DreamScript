//! The word-1 writer's pins: a covered leaf compiles and answers its
//! scratch-in/word-out contract from a real lowered body, and every
//! uncovered shape refuses without flipping anything.
//!
//! The coverage boundary pins ride the differential harness's tier-pair
//! extension (the same fixtures run interpreted, through the SSA reader,
//! and through the compiled page); this file holds the writer's own
//! seam: the entry contract and the refusal set.

use ds_abi::{ConstIdx, FrameLayout, SlotType, uop::Uop};
use ds_jit::{lower::lower, ssa::AnswerShape, word1};
use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};

/// Whether this target holds a verified stencil build.
fn stencils() -> bool {
    word1::available()
}

fn leaf_record() -> Module {
    // a wrap-add loop summing 1..n: slots n i acc one t tmp, one argument
    let sum = Function::new(
        "sum",
        FrameLayout::new(
            vec![
                SlotType::I64,  // 0: n
                SlotType::I64,  // 1: i
                SlotType::I64,  // 2: acc
                SlotType::I64,  // 3: one
                SlotType::Bool, // 4: t
                SlotType::I64,  // 5: tmp
            ],
            1,
            1,
        )
        .expect("fixture layout"),
        vec![Constant::I64(0), Constant::I64(1)],
        vec![
            Uop::Funcf { frame_slots: 6 }, // 0
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(0),
            }, // 1: i = 0
            Uop::Kimm {
                dst: 2,
                kidx: ConstIdx(0),
            }, // 2: acc = 0
            Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(1),
            }, // 3: one = 1
            Uop::LeI64 {
                dst: 4,
                lhs: 1,
                rhs: 0,
            }, // 4: loop head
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
            Uop::Mov { dst: 5, src: 2 },   // 9: exit
            Uop::Ret { src: 5 },           // 10
        ],
    )
    .expect("fixture function");
    Module::new("w1pins", TargetClass::Bytecode, Hash128::ZERO).with_function(sum)
}

/// The entry contract: stage the argument word, call the code pointer,
/// read the answer word back.
///
/// # Safety
///
/// The caller owns the `scratch` and `answer` pointers and passes a code
/// pointer the compiled page produced.
unsafe extern "C" fn enter(code: usize, scratch: *mut u64, len: usize, answer: *mut u64) {
    let code: unsafe extern "C" fn(*mut u64, *mut u64) = unsafe { std::mem::transmute(code) };
    let _ = unsafe { std::slice::from_raw_parts_mut(scratch, len) };
    unsafe { code(scratch, answer) };
}

/// A covered leaf answers every argument the tier-1 contract would: the
/// loop rides the pasted branch stencils and the edge moves both ways.
#[test]
fn a_covered_leaf_compiles_and_answers() {
    if !stencils() {
        return;
    }
    let lowered = lower(&leaf_record()).expect("the fixture lowers");
    let ssa = &lowered.functions[0];
    let (body, facts) = word1::compile(ssa).expect("the covered leaf compiles");
    assert_eq!(facts.answer, SlotType::I64);
    assert_eq!(ssa.answer, AnswerShape::One);
    for n in [0i64, 1, 2, 10, 100] {
        let mut scratch = vec![0u64; facts.scratch];
        scratch[0] = n.cast_unsigned();
        let mut answer = 0;
        unsafe {
            enter(
                body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(
            answer.cast_signed(),
            n * (n + 1) / 2,
            "the compiled loop answers sum(1..{n})"
        );
    }
}

/// Every trapping arithmetic form refuses: a body tier 1 can trap inside
/// is a body the first writer leaves interpreted.
#[test]
fn a_trapping_leaf_refuses() {
    if !stencils() {
        return;
    }
    let record = || {
        let add = Function::new(
            "add",
            FrameLayout::new(vec![SlotType::I64; 3], 2, 1).expect("fixture layout"),
            vec![],
            vec![
                Uop::Funcf { frame_slots: 3 },
                Uop::AddI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                Uop::Ret { src: 2 },
            ],
        )
        .expect("fixture function");
        Module::new("w1ref", TargetClass::Bytecode, Hash128::ZERO).with_function(add)
    };
    let lowered = lower(&record()).expect("the trapping body still lowers");
    assert_eq!(
        word1::compile(&lowered.functions[0]).err(),
        Some(word1::Refused::Instruction)
    );
}

/// A reference-typed slot refuses the whole function: the scratch words
/// stay value-only.
#[test]
fn a_reference_slot_refuses() {
    if !stencils() {
        return;
    }
    let record = || {
        let f = Function::new(
            "holder",
            FrameLayout::new(vec![SlotType::I64, SlotType::Ref], 1, 1).expect("fixture layout"),
            vec![],
            vec![Uop::Funcf { frame_slots: 2 }, Uop::Ret { src: 0 }],
        )
        .expect("fixture function");
        Module::new("w1refslot", TargetClass::Bytecode, Hash128::ZERO).with_function(f)
    };
    let lowered = lower(&record()).expect("the reference body still lowers");
    assert_eq!(
        word1::compile(&lowered.functions[0]).err(),
        Some(word1::Refused::SlotKind)
    );
}

/// A two-function fixture: a covered leaf and a plain caller over it.
/// `leaf(a, b) = a*b + 1`; `caller(x, y) = leaf(x, y) + x`.
fn call_pair() -> Module {
    let leaf = Function::new(
        "leaf",
        FrameLayout::new(
            vec![
                SlotType::I64, // 0: a
                SlotType::I64, // 1: b
                SlotType::I64, // 2: r
                SlotType::I64, // 3: one
                SlotType::I64, // 4: o0
            ],
            2,
            1,
        )
        .expect("fixture layout"),
        vec![Constant::I64(1)],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(0),
            }, // 1: one = 1
            Uop::WrapMulI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 2: r = a*b
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            }, // 3: r += one
            Uop::Ret { src: 2 },           // 4
        ],
    )
    .expect("fixture function");
    let caller = Function::new(
        "caller",
        FrameLayout::new(
            vec![
                SlotType::I64, // 0: x
                SlotType::I64, // 1: y
                SlotType::I64, // 2: r
                SlotType::I64, // 3: o0
                SlotType::I64, // 4: o1
            ],
            2,
            2,
        )
        .expect("fixture layout"),
        vec![Constant::FuncRef {
            key: FuncRefKey::Dep(0), // enclosing module: leaf, table index 0
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::Mov { dst: 3, src: 0 },   // 1: stage x
            Uop::Mov { dst: 4, src: 1 },   // 2: stage y
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 3
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 3,
                rhs: 0,
            }, // 4: r = the answer + x
            Uop::Ret { src: 2 },           // 5
        ],
    )
    .expect("fixture function");
    Module::new("w1calls", TargetClass::Bytecode, Hash128::ZERO)
        .with_function(leaf)
        .with_function(caller)
}

/// A caller over a covered callee compiles to a page whose own pasted
/// call reaches the callee's page: the whole chain runs without the
/// interpreter, entered once through the caller's entry contract.
#[test]
fn a_caller_page_reaches_the_callee_page() {
    if !stencils() {
        return;
    }
    let lowered = lower(&call_pair()).expect("the fixture lowers");
    let compiled = word1::compile_module(&lowered);
    assert_eq!(compiled.len(), 2);
    let (_, leaf_facts) = compiled[0].as_ref().expect("the leaf compiles");
    let (caller_body, caller_facts) = compiled[1].as_ref().expect("the caller compiles");
    assert_eq!(leaf_facts.answer, SlotType::I64);
    assert_eq!(caller_facts.answer, SlotType::I64);
    // the caller's window carries its own words plus the callee's
    // scratch, inside the one seam buffer
    assert!(
        caller_facts.scratch > leaf_facts.scratch,
        "the window carries the callee region"
    );
    assert!(caller_facts.scratch <= word1::SCRATCH_SLOTS);
    for (x, y) in [(3i64, 5i64), (-2i64, 9i64), (0i64, 0i64)] {
        let mut scratch = vec![0u64; caller_facts.scratch];
        scratch[0] = x.cast_unsigned();
        scratch[1] = y.cast_unsigned();
        let mut answer = 0;
        unsafe {
            enter(
                caller_body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(
            answer.cast_signed(),
            x * y + 1 + x,
            "the compiled caller answers leaf({x}, {y}) + {x}"
        );
    }
}

/// A refused callee refuses its plain caller: no page names an entry
/// the interpreter never flips.
#[test]
fn a_refused_callee_refuses_its_caller() {
    if !stencils() {
        return;
    }
    let record = || {
        let trapping = Function::new(
            "trapping",
            FrameLayout::new(vec![SlotType::I64, SlotType::I64, SlotType::I64], 2, 1)
                .expect("fixture layout"),
            vec![],
            vec![
                Uop::Funcf { frame_slots: 3 },
                Uop::AddI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                Uop::Ret { src: 2 },
            ],
        )
        .expect("fixture function");
        let caller = Function::new(
            "caller",
            FrameLayout::new(vec![SlotType::I64, SlotType::I64], 1, 1).expect("fixture layout"),
            vec![Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 0,
            }],
            vec![
                Uop::Funcf { frame_slots: 2 },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 1,
                },
                Uop::Ret { src: 1 },
            ],
        )
        .expect("fixture function");
        Module::new("w1refcalle", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(trapping)
            .with_function(caller)
    };
    let lowered = lower(&record()).expect("the fixture lowers");
    let compiled = word1::compile_module(&lowered);
    assert!(
        compiled.iter().all(Option::is_none),
        "the refusal propagates"
    );
}

/// A call cycle compiles nothing: a compiled cycle would ride the host
/// stack without the interpreter's limit, so both directions stay
/// interpreted and the limit still traps.
#[test]
fn a_call_cycle_compiles_nothing() {
    if !stencils() {
        return;
    }
    let record = || {
        let step = |name: &str, other: u32| {
            Function::new(
                name,
                FrameLayout::new(vec![SlotType::I64, SlotType::I64], 1, 1).expect("fixture layout"),
                vec![Constant::FuncRef {
                    key: FuncRefKey::Dep(0),
                    func: other,
                }],
                vec![
                    Uop::Funcf { frame_slots: 2 },
                    Uop::Mov { dst: 1, src: 0 },
                    Uop::Call {
                        callee: ConstIdx(0),
                        nargs: 1,
                    },
                    Uop::Ret { src: 1 },
                ],
            )
            .expect("fixture function")
        };
        Module::new("w1cycle", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(step("even", 1))
            .with_function(step("odd", 0))
    };
    let lowered = lower(&record()).expect("the cycle lowers");
    let compiled = word1::compile_module(&lowered);
    assert!(
        compiled.iter().all(Option::is_none),
        "the cycle refuses every direction"
    );
}
