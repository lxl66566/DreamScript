//! The word-1 writer's pins: a covered leaf compiles and answers its
//! scratch-in/word-out contract from a real lowered body, and every
//! uncovered shape refuses without flipping anything.
//!
//! The coverage boundary pins ride the differential harness's tier-pair
//! extension (the same fixtures run interpreted, through the SSA reader,
//! and through the compiled page); this file holds the writer's own
//! seam: the entry contract and the refusal set.

use ds_abi::{ConstIdx, FrameLayout, SlotType, uop::Uop};
use ds_jit::{
    lower::lower,
    ssa::AnswerShape,
    word1,
    word1::{TRAP_FN_SLOT, TRAP_KIND_SLOT, TRAP_PC_SLOT, TRAP_WORDS, TrapKind},
};
use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};

/// Whether this target holds a verified stencil build.
fn stencils() -> bool {
    word1::available()
}

/// The verified target ships the whole stencil table: a failed extraction
/// or a shape disagreement fails that target's build, and the build emits
/// one row per manifest row before `AVAILABLE` turns true, so a silently
/// emptied table cannot pass this pin.
#[test]
fn only_the_verified_target_ships_the_stencil_table() {
    let verified = cfg!(target_arch = "x86_64") && cfg!(target_os = "linux");
    assert_eq!(
        word1::available(),
        verified,
        "the table ships on exactly the target that extracts it"
    );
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
/// read the answer word back. The frame's elision counter rides the fifth
/// SysV argument register, so the two words between stay zero.
///
/// # Safety
///
/// The caller owns the `scratch`, `answer`, and counter words and passes a
/// code pointer the compiled page produced.
unsafe extern "C" fn enter(code: usize, scratch: *mut u64, len: usize, answer: *mut u64) {
    let code: unsafe extern "C" fn(*mut u64, *mut u64, u64, u64, *mut u64) =
        unsafe { std::mem::transmute(code) };
    let _ = unsafe { std::slice::from_raw_parts_mut(scratch, len) };
    let mut elided: u64 = 0;
    unsafe { code(scratch, answer, 0, 0, std::ptr::from_mut(&mut elided)) };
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
    let (body, facts) = word1::compile(ssa, 0).expect("the covered leaf compiles");
    assert_eq!(facts.answer, SlotType::I64);
    assert_eq!(ssa.answer, AnswerShape::One);
    for n in [0i64, 1, 2, 10, 100] {
        let mut scratch = vec![0u64; facts.scratch];
        scratch[TRAP_WORDS] = n.cast_unsigned();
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

/// A one-block leaf whose frame body span is `own` i64 words, the first a
/// parameter it answers: every other slot takes the frame-entry zero word,
/// so the page's own scratch map is exactly those words.
fn own_word_leaf(own: usize) -> Module {
    let frame_slots = u16::try_from(own + 1).expect("the fixture frame fits the codec");
    let sum = Function::new(
        "own",
        FrameLayout::new(vec![SlotType::I64; own + 1], 1, 1).expect("fixture layout"),
        vec![],
        vec![Uop::Funcf { frame_slots }, Uop::Ret { src: 0 }],
    )
    .expect("fixture function");
    Module::new("w1budget", TargetClass::Bytecode, Hash128::ZERO).with_function(sum)
}

/// The scratch budget's boundary: the trap record rides the one budget with
/// the page's own words, so a page whose own span fills it compiles and
/// answers through the seam's buffer, and one word past refuses by name
/// instead of overrunning the array.
#[test]
fn the_scratch_budget_admits_its_boundary_and_refuses_one_word_past() {
    if !stencils() {
        return;
    }
    let own = word1::SCRATCH_SLOTS - TRAP_WORDS;
    assert!(
        own >= 64,
        "the record rides the budget without narrowing the page's own below 64 words"
    );
    let lowered = lower(&own_word_leaf(own)).expect("the boundary leaf lowers");
    let (body, facts) = word1::compile(&lowered.functions[0], 0)
        .expect("a page whose own words fill the budget compiles");
    assert_eq!(facts.scratch, word1::SCRATCH_SLOTS);
    let mut scratch = vec![0u64; facts.scratch];
    scratch[TRAP_WORDS] = 7;
    let mut answer = 0;
    unsafe {
        enter(
            body.code_ptr(),
            scratch.as_mut_ptr(),
            scratch.len(),
            std::ptr::from_mut(&mut answer),
        );
    }
    assert_eq!(answer, 7, "the boundary page answers its staged parameter");

    let lowered = lower(&own_word_leaf(own + 1)).expect("the over-budget leaf lowers");
    assert_eq!(
        word1::compile(&lowered.functions[0], 0).err(),
        Some(word1::Refused::ScratchOverflow),
        "one word past the budget refuses by name"
    );
}

/// A trapping arithmetic leaf compiles and reports through its record:
/// the kind code, the trapping word's stream pc, and the owning
/// function's table index — the words the call seam reads to raise the
/// same trap at the same position the dispatch would.
#[test]
fn a_trapping_leaf_compiles_and_reports() {
    if !stencils() {
        return;
    }
    let record = || {
        let add = Function::new(
            "add",
            FrameLayout::new(vec![SlotType::I64; 3], 2, 1).expect("fixture layout"),
            vec![],
            vec![
                Uop::Funcf { frame_slots: 3 }, // 0
                Uop::AddI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                }, // 1: the trapping word's own pc
                Uop::Ret { src: 2 },           // 2
            ],
        )
        .expect("fixture function");
        Module::new("w1trap", TargetClass::Bytecode, Hash128::ZERO).with_function(add)
    };
    let lowered = lower(&record()).expect("the trapping body lowers");
    let (body, facts) =
        word1::compile(&lowered.functions[0], 0).expect("the trapping leaf compiles");
    assert_eq!(facts.answer, SlotType::I64);
    let enter = |x: i64, y: i64| {
        let mut scratch = vec![0u64; facts.scratch];
        scratch[TRAP_WORDS] = x.cast_unsigned();
        scratch[TRAP_WORDS + 1] = y.cast_unsigned();
        let mut answer = 0u64;
        unsafe {
            enter(
                body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        (scratch, answer)
    };
    let (scratch, answer) = enter(3, 4);
    assert_eq!(answer.cast_signed(), 7, "the clean add answers");
    assert_eq!(
        scratch[TRAP_KIND_SLOT], 0,
        "a clean page leaves the trap record zero"
    );
    let (scratch, _answer) = enter(i64::MAX, 1);
    assert_eq!(
        scratch[TRAP_KIND_SLOT],
        TrapKind::IntegerOverflow as u64,
        "overflow reports"
    );
    assert_eq!(
        scratch[TRAP_PC_SLOT], 1,
        "the trap record names the trapping word's pc"
    );
    assert_eq!(
        scratch[TRAP_FN_SLOT], 0,
        "the trap record names its own function"
    );
}

/// A form outside the covered subset still refuses: the error mark has
/// no stencil, so a body holding it stays interpreted whatever its
/// arithmetic.
#[test]
fn an_uncovered_form_refuses() {
    if !stencils() {
        return;
    }
    let record = || {
        let marked = Function::new(
            "marked",
            FrameLayout::new(vec![SlotType::I64, SlotType::I64], 1, 1).expect("fixture layout"),
            vec![],
            vec![Uop::Funcf { frame_slots: 2 }, Uop::ErrMark, Uop::Ret {
                src: 0,
            }],
        )
        .expect("fixture function");
        Module::new("w1ref", TargetClass::Bytecode, Hash128::ZERO).with_function(marked)
    };
    let lowered = lower(&record()).expect("the uncovered body still lowers");
    assert_eq!(
        word1::compile(&lowered.functions[0], 0).err(),
        Some(word1::Refused::Instruction)
    );
}

/// A tag body compiles: the construction writes the discriminant word and
/// both tests answer the 0/1 bool over it, all scalar over the scratch
/// array.
#[test]
fn a_tag_body_compiles_and_answers() {
    if !stencils() {
        return;
    }
    let record = || {
        let probe = |name: &str, body: Vec<Uop>| {
            Function::new(
                name,
                FrameLayout::new(vec![SlotType::Tag, SlotType::Bool, SlotType::Bool], 0, 0)
                    .expect("fixture layout"),
                vec![],
                body,
            )
            .expect("fixture function")
        };
        Module::new("w1tag", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(probe("same", vec![
                Uop::Funcf { frame_slots: 3 },
                Uop::TagNew { dst: 0, tag: 7 },
                Uop::TagTest {
                    dst: 1,
                    src: 0,
                    tag: 7,
                },
                Uop::TagTestNot {
                    dst: 2,
                    src: 0,
                    tag: 7,
                },
                Uop::EqBool {
                    dst: 1,
                    lhs: 1,
                    rhs: 2,
                },
                Uop::Ret { src: 1 },
            ]))
            .with_function(probe("other", vec![
                Uop::Funcf { frame_slots: 3 },
                Uop::TagNew { dst: 0, tag: 7 },
                Uop::TagTestNot {
                    dst: 1,
                    src: 0,
                    tag: 9,
                },
                Uop::Ret { src: 1 },
            ]))
    };
    let lowered = lower(&record()).expect("the tag bodies lower");
    let compiled = word1::compile_module(&lowered);
    for (index, want) in [(0usize, false), (1usize, true)] {
        let (body, facts) = compiled[index].as_ref().expect("the tag body compiles");
        assert_eq!(facts.answer, SlotType::Bool);
        let mut scratch = vec![0u64; facts.scratch];
        let mut answer = 0u64;
        unsafe {
            enter(
                body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(
            answer != 0,
            want,
            "the compiled tag body answers its own test"
        );
    }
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
        word1::compile(&lowered.functions[0], 0).err(),
        Some(word1::Refused::SlotKind)
    );
}

/// A jump into the entry block refuses the whole body: its landing stub
/// would have to sit before the page's first pasted byte, where only the
/// entry lives. The refusal answers by name instead of panicking at the
/// install, so the body stays interpreted.
#[test]
fn a_jump_into_the_entry_block_refuses() {
    if !stencils() {
        return;
    }
    let record = || {
        let loop_to_entry = Function::new(
            "loop_to_entry",
            FrameLayout::new(
                vec![
                    SlotType::I64,  // 0: x
                    SlotType::I64,  // 1: one
                    SlotType::Bool, // 2: t
                    SlotType::I64,  // 3: tmp
                ],
                1,
                0,
            )
            .expect("fixture layout"),
            vec![Constant::I64(1)],
            vec![
                Uop::Funcf { frame_slots: 4 }, // 0
                Uop::Kimm {
                    dst: 1,
                    kidx: ConstIdx(0),
                }, // 1: one = 1
                Uop::SubI64 {
                    dst: 3,
                    lhs: 0,
                    rhs: 1,
                }, // 2: tmp = x - 1
                Uop::Mov { dst: 0, src: 3 },   // 3: x = tmp
                Uop::EqI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                }, // 4: t = x == 1
                Uop::JmpifNot { cond: 2, target: 7 }, // 5: loop while x != 1
                Uop::Ret { src: 0 },           // 6
                Uop::Jmp { target: 0 },        // 7: back into the entry block
            ],
        )
        .expect("fixture function");
        Module::new("w1entry", TargetClass::Bytecode, Hash128::ZERO).with_function(loop_to_entry)
    };
    let lowered = lower(&record()).expect("the fixture lowers");
    assert_eq!(
        word1::compile(&lowered.functions[0], 0).err(),
        Some(word1::Refused::JumpToEntry),
        "the jump into the entry block refuses by name"
    );
    assert!(
        word1::compile_module(&lowered).iter().all(Option::is_none),
        "the refusal flips nothing"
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
        scratch[TRAP_WORDS] = x.cast_unsigned();
        scratch[TRAP_WORDS + 1] = y.cast_unsigned();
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
        let uncovered = Function::new(
            "uncovered",
            FrameLayout::new(vec![SlotType::I64, SlotType::I64], 1, 1).expect("fixture layout"),
            vec![],
            vec![Uop::Funcf { frame_slots: 2 }, Uop::ErrMark, Uop::Ret {
                src: 0,
            }],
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
            .with_function(uncovered)
            .with_function(caller)
    };
    let lowered = lower(&record()).expect("the fixture lowers");
    let compiled = word1::compile_module(&lowered);
    assert!(
        compiled.iter().all(Option::is_none),
        "the refusal propagates"
    );
}

/// The self tail transfer's fixture: `sum(n, acc) = acc` at zero, else
/// `sum(n-1, acc+1)` in tail position.
fn self_tail_record() -> Module {
    let sum = Function::new(
        "sum",
        FrameLayout::new(
            vec![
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
        )
        .expect("fixture layout"),
        vec![Constant::I64(1), Constant::I64(0), Constant::FuncRef {
            key: FuncRefKey::Dep(0), // enclosing module: sum, table index 0
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 7 }, // 0
            Uop::Kimm {
                dst: 2,
                kidx: ConstIdx(0),
            }, // 1: one
            Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(1),
            }, // 2: zero
            Uop::EqI64 {
                dst: 4,
                lhs: 0,
                rhs: 3,
            }, // 3: t = n == 0
            Uop::Jmpif {
                cond: 4,
                target: 11,
            }, // 4
            Uop::Mov { dst: 5, src: 0 },   // 5: o0 = n
            Uop::SubI64 {
                dst: 5,
                lhs: 0,
                rhs: 2,
            }, // 6: o0 = n - 1
            Uop::Mov { dst: 6, src: 1 },   // 7: o1 = acc
            Uop::AddI64 {
                dst: 6,
                lhs: 1,
                rhs: 2,
            }, // 8: o1 = acc + 1
            Uop::Callt {
                callee: ConstIdx(2),
                nargs: 2,
            }, // 9
            Uop::Ret { src: 1 },           // 10 (dead: the tail transfer ends the frame)
            Uop::Ret { src: 1 },           // 11
        ],
    )
    .expect("fixture function");
    Module::new("w1tail", TargetClass::Bytecode, Hash128::ZERO).with_function(sum)
}

/// The tail transfer answers through the entry contract, and the chain
/// runs without the host stack: every hop jumps into the page's own body
/// instead of nesting a frame, so a hundred thousand hops complete on a
/// stack no per-hop frame could fit in.
#[test]
fn a_self_tail_loop_answers_and_does_not_grow_the_host_stack() {
    if !stencils() {
        return;
    }
    let lowered = lower(&self_tail_record()).expect("the fixture lowers");
    let record = &lowered.functions[0];
    let (body, facts) = word1::compile(record, 0).expect("the self tail loop compiles");
    assert_eq!(facts.answer, SlotType::I64);
    let hops = 100_000u64;
    let code = body.code_ptr();
    let answer = std::thread::Builder::new()
        // room for the test's own frame and the page's fixed one, not for
        // a frame per hop (a nested call's return address alone outgrows it)
        .stack_size(128 * 1024)
        .spawn(move || {
            let mut scratch = vec![0u64; facts.scratch];
            scratch[TRAP_WORDS] = hops;
            scratch[TRAP_WORDS + 1] = 0;
            let mut answer = 0u64;
            unsafe {
                enter(
                    code,
                    scratch.as_mut_ptr(),
                    scratch.len(),
                    std::ptr::from_mut(&mut answer),
                );
            }
            answer
        })
        .expect("the probe thread spawns")
        .join()
        .expect("the probe thread finishes");
    assert_eq!(answer, hops, "the loop answers one count per hop");
}

/// A tail transfer naming a page the writer never compiles refuses the
/// function: a refused callee, and a builtin row (no page to enter).
#[test]
fn a_refused_tail_shape_refuses_the_function() {
    if !stencils() {
        return;
    }
    let caller = |module: &str, callee: ConstIdx| {
        let leaf = Function::new(
            "uncovered",
            FrameLayout::new(vec![SlotType::I64, SlotType::I64], 1, 1).expect("fixture layout"),
            vec![],
            vec![Uop::Funcf { frame_slots: 2 }, Uop::ErrMark, Uop::Ret {
                src: 0,
            }],
        )
        .expect("fixture function");
        let caller = Function::new(
            "caller",
            FrameLayout::new(vec![SlotType::I64, SlotType::I64], 1, 1).expect("fixture layout"),
            vec![
                Constant::FuncRef {
                    key: FuncRefKey::Dep(0),
                    func: 0,
                },
                Constant::FuncRef {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: ds_abi::native::BUILTIN_INT_OF_U32,
                },
            ],
            vec![
                Uop::Funcf { frame_slots: 2 },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Callt { callee, nargs: 1 },
                Uop::Ret { src: 1 },
            ],
        )
        .expect("fixture function");
        Module::new(module, TargetClass::Bytecode, Hash128::ZERO)
            .with_function(leaf)
            .with_function(caller)
    };
    for (module, callee, want) in [
        ("w1tailcallee", ConstIdx(0), word1::Refused::Callee),
        ("w1tailnative", ConstIdx(1), word1::Refused::Instruction),
    ] {
        let lowered = lower(&caller(module, callee)).expect("the fixture lowers");
        assert!(
            word1::compile_module(&lowered).iter().all(Option::is_none),
            "{module}: the refused tail shape flips nothing"
        );
        assert_eq!(
            word1::compile(&lowered.functions[1], 1).err(),
            Some(want),
            "{module}: the tail site names the refusal"
        );
    }
}

/// A tail cycle of distinct functions compiles neither: a hop between two
/// pages would need the other's page before either exists. The mutual
/// chain stays interpreted, where tier 1's frame reuse bounds it.
#[test]
fn a_mutual_tail_cycle_compiles_nothing() {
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
                    Uop::Callt {
                        callee: ConstIdx(0),
                        nargs: 1,
                    },
                    Uop::Ret { src: 1 },
                ],
            )
            .expect("fixture function")
        };
        Module::new("w1tailcycle", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(step("even", 1))
            .with_function(step("odd", 0))
    };
    let lowered = lower(&record()).expect("the cycle lowers");
    assert!(
        word1::compile_module(&lowered).iter().all(Option::is_none),
        "the mutual tail cycle refuses every direction"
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

/// The generated trap kinds decode from a kind word and cast back to
/// it: the stencil C, the writer, and the VM seam share one code list,
/// and a code no row spells answers nothing.
#[test]
fn trap_kind_codes_round_trip() {
    for kind in [
        TrapKind::DivideByZero,
        TrapKind::IntegerOverflow,
        TrapKind::OversizedShift,
        TrapKind::CvtOutOfRange,
    ] {
        assert_eq!(
            TrapKind::from_code(kind as u64),
            Some(kind),
            "the kind decodes from its own code"
        );
    }
    assert_eq!(TrapKind::from_code(0), None, "a clean record names no kind");
    assert_eq!(
        TrapKind::from_code(5),
        None,
        "an unspelled code names no kind"
    );
}
