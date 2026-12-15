//! The word-1 writer's pins: a covered leaf compiles and answers its
//! scratch-in/word-out contract from a real lowered body, and every
//! uncovered shape refuses without flipping anything.
//!
//! The coverage boundary pins ride the differential harness's tier-pair
//! extension (the same fixtures run interpreted, through the SSA reader,
//! and through the compiled page); this file holds the writer's own
//! seam: the entry contract and the refusal set.

use ds_abi::{ConstIdx, FrameLayout, SlotType, native::BUILTIN_MAX, uop::Uop};
use ds_jit::{
    lower::lower,
    ssa::AnswerShape,
    word1,
    word1::{TRAP_FN_SLOT, TRAP_KIND_SLOT, TRAP_PC_SLOT, TRAP_WORDS, TrapKind},
};
use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};

/// The stand-in install id the writer tests bake into callable-word
/// mints: a compile-facts pin needs no registry, and the pages it runs
/// stage no callable word, so the baked half stays inert.
const TEST_MODULE_ID: u32 = 7;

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

/// The loop-bracket record the gate pins ride: an arena mark, one
/// designated concat, the counter's wrap, the rewind before the back
/// edge, and the whole-frame edge carrying the concat's slot version.
/// `exit_read` moves the read past the edge: `false` exits on the
/// counter (the carried word dead, the shape the strings/maps kernel
/// loops spell), `true` joins the carried slot in the exit block (the
/// stale word a read observes past its defining block).
fn arena_edge_record(exit_read: bool) -> Module {
    let mut body = vec![
        Uop::Funcf { frame_slots: 7 }, // 0
        Uop::Kimm {
            dst: 0,
            kidx: ConstIdx(0),
        }, // 1: i = 0
        Uop::Kimm {
            dst: 5,
            kidx: ConstIdx(0),
        }, // 2: bound = 24
        Uop::Kimm {
            dst: 6,
            kidx: ConstIdx(1),
        }, // 3: one = 1
        Uop::KstrBorrow {
            dst: 4,
            kidx: ConstIdx(2),
        }, // 4
        Uop::ArenaMark { dst: 3 },     // 5: the loop head
        Uop::StrCatArena {
            dst: 2,
            lhs: 4,
            rhs: 4,
        }, // 6: the designated concat
        Uop::WrapAddI64 {
            dst: 0,
            lhs: 0,
            rhs: 6,
        }, // 7: i += 1
        Uop::LtI64 {
            dst: 1,
            lhs: 0,
            rhs: 5,
        }, // 8: t = i < bound
        Uop::ArenaRestore { src: 3 },  // 9: the rewind before the edge
        Uop::Jmpif { cond: 1, target: 5 }, // 10: the back edge carrying slot 2
    ];
    if exit_read {
        body.push(Uop::StrCatArena {
            dst: 2,
            lhs: 2,
            rhs: 2,
        }); // 11: the stale word read past its edge
    }
    body.push(Uop::Ret { src: 0 }); // 12/12: the counter
    let entry = Function::new(
        "arena_edge",
        FrameLayout::new(
            vec![
                SlotType::I64,  // 0: i
                SlotType::Bool, // 1: t
                SlotType::Ref,  // 2: the arena word, dead raw across the edge
                SlotType::I64,  // 3: the mark
                SlotType::Ref,  // 4: lit
                SlotType::I64,  // 5: bound
                SlotType::I64,  // 6: one
            ],
            0,
            0,
        )
        .expect("fixture layout"),
        vec![
            Constant::I64(0),
            Constant::I64(1),
            Constant::Str(";".to_owned()),
        ],
        body,
    )
    .expect("fixture function");
    Module::new("w1pins", TargetClass::Bytecode, Hash128::ZERO).with_function(entry)
}

/// The bracket's edge carry compiles: the restore reclaims before the
/// terminator on both tiers, so the carried slot version is dead raw
/// frame memory the landing move stub moves the way tier 1's frame
/// holds it.
#[test]
fn the_loop_bracket_carries_the_arena_word_across_its_back_edge() {
    if !stencils() {
        return;
    }
    let lowered = lower(&arena_edge_record(false)).expect("the fixture lowers");
    let ssa = lowered.function(0).expect("the function lowered");
    word1::compile(ssa, 0, TEST_MODULE_ID).expect("the edge-carrying bracket compiles");
}

/// A stale word read past its edge keeps the function interpreted: the
/// walk would paste the store domain over the truncated range where
/// tier 1 traps the misuse, so the gate refuses at the read.
#[test]
fn an_arena_word_read_past_its_edge_refuses() {
    if !stencils() {
        return;
    }
    let lowered = lower(&arena_edge_record(true)).expect("the fixture lowers");
    let ssa = lowered.function(0).expect("the function lowered");
    assert_eq!(
        word1::compile(ssa, 0, TEST_MODULE_ID).err(),
        Some(word1::Refused::Instruction),
    );
}

/// The frame-close face: a body whose designated concat no mark/restore
/// pair encloses compiles behind the page-side boundary bracket — the
/// facts name the reserved mark word (the budget's one extra word) so a
/// hop that skips the callee's entry can serve it, and the same body
/// without the unbracketed site carries no bracket at all.
#[test]
fn an_unbracketed_concat_compiles_with_the_boundary_bracket() {
    if !stencils() {
        return;
    }
    let lowered = lower(&frame_close_record()).expect("the fixture lowers");
    let ssa = lowered.function(0).expect("the function lowered");
    let (_body, facts) =
        word1::compile(ssa, 0, TEST_MODULE_ID).expect("the boundary page compiles");
    let boundary = facts.boundary.expect("the facts name the boundary word");
    assert!(
        (TRAP_WORDS + boundary as usize) < facts.scratch,
        "the boundary word rides past the frame's own words"
    );
    // the bracketless twin: the loop-bracket record carries no boundary
    let bracketed = lower(&arena_edge_record(false)).expect("the fixture lowers");
    let ssa = bracketed.function(0).expect("the function lowered");
    let (_body, facts) =
        word1::compile(ssa, 0, TEST_MODULE_ID).expect("the bracketed page compiles");
    assert_eq!(
        facts.boundary, None,
        "a loop-bracketed body names no boundary"
    );
}

/// The frame-close record: two borrowed operands joined by a designated
/// concat no mark/restore pair encloses — the frame-level shape the
/// kernel mains' trailing interpolation spells.
fn frame_close_record() -> Module {
    let leaf = Function::new(
        "frame_close",
        FrameLayout::new(
            vec![
                SlotType::Ref, // 0: lit a
                SlotType::Ref, // 1: lit b
                SlotType::Ref, // 2: the unbracketed arena temporary
                SlotType::I64, // 3: the cursor past it
            ],
            0,
            0,
        )
        .expect("fixture layout"),
        vec![
            Constant::Str("ab".to_owned()),
            Constant::Str("cd".to_owned()),
        ],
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
            Uop::StrCatArena {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: the unbracketed designated concat
            Uop::ArenaMark { dst: 3 },     // 4: the cursor past it
            Uop::Ret { src: 3 },           // 5
        ],
    )
    .expect("fixture function");
    Module::new("w1pins", TargetClass::Bytecode, Hash128::ZERO).with_function(leaf)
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
    let ssa = lowered.function(0).expect("the function lowered");
    let (body, facts) = word1::compile(ssa, 0, TEST_MODULE_ID).expect("the covered leaf compiles");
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
    // the leaf's slot span IS the page's own span now: every slot position
    // anchors a block parameter (the answer word's overlay position
    // included), so the boundary leaf carries PAGE_OWN_WORDS slots and one
    // word past refuses
    let own = word1::SCRATCH_SLOTS - TRAP_WORDS - 1;
    assert!(
        own >= 64,
        "the record rides the budget without narrowing the page's own below 64 words"
    );
    let lowered = lower(&own_word_leaf(own)).expect("the boundary leaf lowers");
    let (body, facts) = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    )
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
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::ScratchOverflow),
        "one word past the budget refuses by name"
    );
}

/// The scratch pool: a body whose fresh vregs outnumber the page's own
/// span many times over, every temporary dying inside its own defining
/// block, folds under the budget — the words a dead temporary frees
/// serve the next definition, where the one-word-per-vreg walk refused
/// wholesale.
#[test]
fn the_scratch_pool_reuses_the_words_a_short_lived_temporary_frees() {
    if !stencils() {
        return;
    }
    // a wrap-add loop whose body mints three fresh vregs per burst pair
    // (the staged constant, its folded sum, the carried accumulator),
    // every one dead inside the loop's own block: sixty pairs demand 180
    // fresh words the one-word-per-vreg walk spent, the pool holds the
    // handful that stay live together
    let pairs = 60usize;
    let mut body = vec![
        Uop::Funcf { frame_slots: 8 }, // 0
        Uop::Kimm {
            dst: 1,
            kidx: ConstIdx(0),
        }, // 1: acc = 0
        Uop::Kimm {
            dst: 5,
            kidx: ConstIdx(1),
        }, // 2: one = 1
        Uop::Kimm {
            dst: 6,
            kidx: ConstIdx(0),
        }, // 3: zero = 0
        Uop::EqI64 {
            dst: 2,
            lhs: 0,
            rhs: 6,
        }, // 4: t = n == 0
        Uop::Jmpif {
            cond: 2,
            target: 0u32,
        }, // 5: the exit target is patched below
    ];
    for _ in 0..pairs {
        body.push(Uop::Kimm {
            dst: 3,
            kidx: ConstIdx(1),
        }); // tmp = one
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
    body.push(Uop::Jmp { target: 4 }); // the loop head
    body.push(Uop::Ret { src: 1 });
    body[5] = Uop::Jmpif {
        cond: 2,
        target: exit,
    };
    let dense = Function::new(
        "dense",
        FrameLayout::new(
            vec![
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
        )
        .expect("fixture layout"),
        vec![Constant::I64(0), Constant::I64(1)],
        body,
    )
    .expect("fixture function");
    let module = Module::new("w1pool", TargetClass::Bytecode, Hash128::ZERO).with_function(dense);
    let lowered = lower(&module).expect("the dense loop lowers");
    let record = lowered.function(0).expect("the function lowered");
    let (body, facts) =
        word1::compile(record, 0, TEST_MODULE_ID).expect("the pooled walk compiles the dense body");
    assert_eq!(facts.answer, SlotType::I64);
    assert!(
        facts.scratch < 64,
        "the pool folds the dense body's demand under the old habit budget, not {}",
        facts.scratch
    );
    let n = 7u64;
    let code = body.code_ptr();
    let answer = 120 * n;
    let mut scratch = vec![0u64; facts.scratch];
    scratch[TRAP_WORDS] = n;
    let mut answered = 0;
    unsafe {
        enter(
            code,
            scratch.as_mut_ptr(),
            scratch.len(),
            std::ptr::from_mut(&mut answered),
        );
    }
    assert_eq!(answered, answer, "the reused words answer the loop's fold");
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
    let (body, facts) = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    )
    .expect("the trapping leaf compiles");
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
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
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
    let compiled = word1::compile_module(&lowered, TEST_MODULE_ID);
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

/// The slot-kind boundary: `Ref` slots compile — locals for the borrow
/// shape, parameters now too (the seam stages the owner-stamped raw
/// word) — while a `Raw` slot still refuses the whole function.
#[test]
fn the_slot_kind_boundary_admits_only_the_borrow_shape() {
    if !stencils() {
        return;
    }
    let holder = |params: usize, kinds: Vec<SlotType>| {
        let name = "holder";
        let f = Function::new(
            name,
            FrameLayout::new(kinds, params, 0).expect("fixture layout"),
            vec![],
            vec![Uop::Funcf { frame_slots: 2 }, Uop::Ret { src: 0 }],
        )
        .expect("fixture function");
        Module::new("w1refslot", TargetClass::Bytecode, Hash128::ZERO).with_function(f)
    };
    // a Ref local over an i64 parameter compiles: the borrow shape's frame
    let lowered =
        lower(&holder(1, vec![SlotType::I64, SlotType::Ref])).expect("the borrow body lowers");
    assert!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .is_ok(),
        "a Ref local compiles for the borrow shape"
    );
    // a Ref-kind parameter slot compiles: the seam stages the raw word
    let lowered =
        lower(&holder(2, vec![SlotType::Ref, SlotType::I64])).expect("the staged body lowers");
    assert!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .is_ok(),
        "a Ref-kind parameter slot compiles over the staged raw word"
    );
    // a Raw slot refuses
    let lowered = lower(&holder(1, vec![SlotType::I64, SlotType::Raw]))
        .expect("the refusing body still lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::SlotKind),
        "a Raw slot refuses"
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
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::JumpToEntry),
        "the jump into the entry block refuses by name"
    );
    assert!(
        word1::compile_module(&lowered, TEST_MODULE_ID)
            .iter()
            .all(Option::is_none),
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
    let compiled = word1::compile_module(&lowered, TEST_MODULE_ID);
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
    let compiled = word1::compile_module(&lowered, TEST_MODULE_ID);
    assert!(
        compiled.iter().all(Option::is_none),
        "the refusal propagates"
    );
}

/// The self tail transfer's fixture: `sum(n, acc) = acc` at zero, else
/// `sum(n-1, acc+1)` in tail position. The tail chain rides the
/// x86_64 probe's door, so the fixture shares the probe's gate.
#[cfg(target_arch = "x86_64")]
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
#[cfg(target_arch = "x86_64")]
#[test]
fn a_self_tail_loop_answers_and_does_not_grow_the_host_stack() {
    if !stencils() {
        return;
    }
    let lowered = lower(&self_tail_record()).expect("the fixture lowers");
    let record = lowered.function(0).expect("the function lowered");
    let (body, facts) =
        word1::compile(record, 0, TEST_MODULE_ID).expect("the self tail loop compiles");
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
            // the hop carries the stop door: its observation rides a
            // context whose shim answers the clean continue, the same
            // stamping the seam does
            let ctx = ctx_probe::toy_ctx();
            scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
            let ticks = ctx_probe::door_ticks();
            let mut answer = 0u64;
            unsafe {
                enter(
                    code,
                    scratch.as_mut_ptr(),
                    scratch.len(),
                    std::ptr::from_mut(&mut answer),
                );
            }
            assert!(
                ctx_probe::door_ticks() > ticks,
                "the door served its window inside the loop"
            );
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
            FrameLayout::new(vec![SlotType::Ref, SlotType::Ref], 1, 1).expect("fixture layout"),
            vec![],
            vec![Uop::Funcf { frame_slots: 2 }, Uop::ErrMark, Uop::Ret {
                src: 0,
            }],
        )
        .expect("fixture function");
        let caller = Function::new(
            "caller",
            FrameLayout::new(vec![SlotType::Ref, SlotType::Ref], 1, 1).expect("fixture layout"),
            vec![
                Constant::FuncRef {
                    key: FuncRefKey::Dep(0),
                    func: 0,
                },
                Constant::FuncRef {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: ds_abi::native::BUILTIN_STR_SHOW,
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
        // an uncovered row: no shim slot, no page
        ("w1tailnative", ConstIdx(1), word1::Refused::Instruction),
    ] {
        let lowered = lower(&caller(module, callee)).expect("the fixture lowers");
        assert!(
            word1::compile_module(&lowered, TEST_MODULE_ID)
                .iter()
                .all(Option::is_none),
            "{module}: the refused tail shape flips nothing"
        );
        assert_eq!(
            word1::compile(
                lowered.function(1).expect("the function lowered"),
                1,
                TEST_MODULE_ID
            )
            .err(),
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
        word1::compile_module(&lowered, TEST_MODULE_ID)
            .iter()
            .all(Option::is_none),
        "the mutual tail cycle refuses every direction"
    );
}

/// The plain self cycle compiles guarded: the depth gate and hop take
/// the recursion, each level's scratch a fresh frame below the host
/// stack pointer, so the writer admits what it once refused wholesale.
/// The single-function entry links no callees, so the same body refuses
/// there — the guarded shape is `compile_module`'s cycle walk alone.
#[test]
fn a_plain_self_cycle_compiles_guarded() {
    if !stencils() {
        return;
    }
    let record = || {
        let solo = Function::new(
            "solo",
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
        Module::new("w1selfplain", TargetClass::Bytecode, Hash128::ZERO).with_function(solo)
    };
    let lowered = lower(&record()).expect("the self cycle lowers");
    let compiled = word1::compile_module(&lowered, TEST_MODULE_ID);
    assert!(
        compiled[0].is_some(),
        "the plain self cycle compiles under the guard"
    );
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::Callee),
        "the single-function entry links no callees, the self call included"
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
    let compiled = word1::compile_module(&lowered, TEST_MODULE_ID);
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
        TrapKind::from_code(99),
        None,
        "an unspelled code names no kind"
    );
}

/// The context probes: the record's seventh word — stamped per entry,
/// left standing by the entry, forwarded by the page-to-page call, and
/// read by the heap stencils through a toy shim table. The toy shims
/// preserve the paste's persistent registers exactly like the seam's
/// wrappers do: a plain body would clobber them past the call.
#[cfg(target_arch = "x86_64")]
// the C-ABI toy shims state no safety contract beyond the fixture each
// test drives through them
#[allow(clippy::missing_safety_doc)]
mod ctx_probe {
    use std::cell::Cell;

    use ds_abi::word1::Ctx;
    use ds_jit::word1::TRAP_LINK_SLOT;

    use super::*;

    /// The toy pool: three constants, the first two sharing content —
    /// interning makes them one object.
    const POOL: [&str; 3] = ["abc", "abc", "xyz"];
    /// The toy owner fiber every interned word carries.
    const FIBER: u32 = 7;

    /// The probe state one test drives through the toy shims: the
    /// tallies, the observed context word, and the fail switches the
    /// trap tests arm.
    struct Probe {
        seen_ctx: Cell<usize>,
        intern_calls: Cell<u32>,
        claim_calls: Cell<u32>,
        fail_now: Cell<bool>,
        rc_incs: Cell<u32>,
        rc_decs: Cell<u32>,
        rc_word: Cell<u64>,
        rc_fail: Cell<bool>,
        cat_calls: Cell<u32>,
        cat_a: Cell<u64>,
        cat_b: Cell<u64>,
        cat_fail: Cell<bool>,
        door_ticks: Cell<u64>,
        fires_drains: Cell<u64>,
    }

    impl Probe {
        const fn fresh() -> Self {
            Self {
                seen_ctx: Cell::new(0),
                intern_calls: Cell::new(0),
                claim_calls: Cell::new(0),
                fail_now: Cell::new(false),
                rc_incs: Cell::new(0),
                rc_decs: Cell::new(0),
                rc_word: Cell::new(0),
                rc_fail: Cell::new(false),
                cat_calls: Cell::new(0),
                cat_a: Cell::new(0),
                cat_b: Cell::new(0),
                cat_fail: Cell::new(false),
                door_ticks: Cell::new(0),
                fires_drains: Cell::new(0),
            }
        }
    }

    impl Probe {
        /// Zeroes every tally and disarms every fail switch.
        fn reset(&self) {
            self.seen_ctx.set(0);
            self.intern_calls.set(0);
            self.claim_calls.set(0);
            self.fail_now.set(false);
            self.rc_incs.set(0);
            self.rc_decs.set(0);
            self.rc_word.set(0);
            self.rc_fail.set(false);
            self.cat_calls.set(0);
            self.cat_a.set(0);
            self.cat_b.set(0);
            self.cat_fail.set(false);
            self.door_ticks.set(0);
            self.fires_drains.set(0);
        }
    }

    thread_local! {
        // The shims run on the test's own thread, so one instance per
        // thread is one instance per test: bare `cargo test` runs this
        // binary's tests on parallel in-process threads, and parallel
        // writers on shared statics stepped on each other's tallies and
        // fail switches.
        static PROBE: Probe = const { Probe::fresh() };
    }

    /// The toy intern: one id per distinct content, owner-stamped. A set
    /// `FAIL_NOW` answers `UnknownObject` with a fixed payload, driving
    /// the trap path through the record.
    unsafe extern "C" fn toy_intern_body(ctx: *const Ctx, out: *mut u64, a: u64, _b: u64) -> u64 {
        PROBE.with(|p| p.seen_ctx.set(ctx as usize));
        PROBE.with(|p| p.intern_calls.set(p.intern_calls.get() + 1));
        let kidx = usize::try_from(a).expect("a pool index fits the pointer width");
        let Some(text) = POOL.get(kidx) else {
            unsafe { *out = u64::from(u16::try_from(kidx).expect("the pool index fits u16")) };
            return TrapKind::PoolKind as u64;
        };
        if PROBE.with(|p| p.fail_now.get()) {
            unsafe { *out = 99 };
            return TrapKind::UnknownObject as u64;
        }
        let id = u32::try_from(
            POOL.iter()
                .position(|c| c == text)
                .expect("content is in the pool"),
        )
        .expect("the toy pool fits u32")
            + 1;
        unsafe { *out = (u64::from(FIBER) << 32) | u64::from(id) };
        0
    }

    /// The toy claiming intern: the same canonical word the borrow shape
    /// answers — the claim is the ledger's, never the word's spelling —
    /// with its own tally the claim-shape pins read. A set `FAIL_NOW`
    /// answers `UnknownObject` like the borrow toy's.
    unsafe extern "C" fn toy_claim_body(ctx: *const Ctx, out: *mut u64, a: u64, _b: u64) -> u64 {
        PROBE.with(|p| p.seen_ctx.set(ctx as usize));
        PROBE.with(|p| p.claim_calls.set(p.claim_calls.get() + 1));
        let kidx = usize::try_from(a).expect("a pool index fits the pointer width");
        let Some(text) = POOL.get(kidx) else {
            unsafe { *out = u64::from(u16::try_from(kidx).expect("the pool index fits u16")) };
            return TrapKind::PoolKind as u64;
        };
        if PROBE.with(|p| p.fail_now.get()) {
            unsafe { *out = 99 };
            return TrapKind::UnknownObject as u64;
        }
        let id = u32::try_from(
            POOL.iter()
                .position(|c| c == text)
                .expect("content is in the pool"),
        )
        .expect("the toy pool fits u32")
            + 1;
        unsafe { *out = (u64::from(FIBER) << 32) | u64::from(id) };
        0
    }

    /// `KSTR`'s toy pointer: the wrapper preserving the paste's
    /// persistent registers around the claiming body.
    unsafe extern "C" fn toy_claim(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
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
                body = sym toy_claim_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }

    /// The wrapper: the paste's persistent registers survive the Rust
    /// body, three pushes keeping the SysV alignment.
    unsafe extern "C" fn toy_intern(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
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
                body = sym toy_intern_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }

    /// The toy equality: equal words hold equal content, the rest compare
    /// the pool text behind each owner-stamped word.
    unsafe extern "C" fn toy_str_eq_body(
        _ctx: *const Ctx,
        out: *mut u64,
        a: u64,
        b: u64,
        _r8: u64,
        negate: u64,
    ) -> u64 {
        let content = |word: u64| -> Result<&'static str, u64> {
            let fiber = u32::try_from((word >> 32) as usize).expect("fits");
            let id = (word & 0xffff_ffff) as usize;
            if fiber != FIBER || id == 0 {
                return Err(word & 0xffff_ffff);
            }
            POOL.get(id - 1).copied().ok_or(word & 0xffff_ffff)
        };
        if a == b {
            unsafe { *out = u64::from(negate == 0) };
            return 0;
        }
        match (content(a), content(b)) {
            (Ok(x), Ok(y)) => {
                let mut word = u64::from(x == y);
                if negate != 0 {
                    word ^= 1;
                }
                unsafe { *out = word };
                0
            },
            (Err(code), _) | (_, Err(code)) => {
                unsafe { *out = code };
                TrapKind::UnknownObject as u64
            },
        }
    }

    unsafe extern "C" fn toy_str_eq(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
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
                body = sym toy_str_eq_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                in("r9") 0u64,
                out("rax") code,
            );
        }
        code
    }

    unsafe extern "C" fn toy_str_neq(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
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
                body = sym toy_str_eq_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                in("r9") 1u64,
                out("rax") code,
            );
        }
        code
    }

    /// The toy RC pair: one body over both pointers, the mode word riding
    /// the sixth register. The body records the operand word it served and
    /// can be forced to fail with a fixed payload, driving the trap path.
    unsafe extern "C" fn toy_rc_body(
        _ctx: *const Ctx,
        out: *mut u64,
        a: u64,
        _b: u64,
        _r8: u64,
        _dec: u64,
    ) -> u64 {
        PROBE.with(|p| p.rc_word.set(a));
        if PROBE.with(|p| p.rc_fail.get()) {
            unsafe { *out = 77 };
            return TrapKind::UnknownObject as u64;
        }
        0
    }

    /// The wrapper: the paste's persistent registers survive the Rust
    /// body, three pushes keeping the SysV alignment, the mode word in
    /// the sixth register.
    unsafe extern "C" fn toy_rc_move(
        ctx: *const Ctx,
        out: *mut u64,
        a: u64,
        b: u64,
        dec: u64,
    ) -> u64 {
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
                body = sym toy_rc_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                in("r9") dec,
                out("rax") code,
            );
        }
        code
    }

    unsafe extern "C" fn toy_rc_inc(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
        PROBE.with(|p| p.rc_incs.set(p.rc_incs.get() + 1));
        unsafe { toy_rc_move(ctx, out, a, b, 0) }
    }

    unsafe extern "C" fn toy_rc_dec(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
        PROBE.with(|p| p.rc_decs.set(p.rc_decs.get() + 1));
        unsafe { toy_rc_move(ctx, out, a, b, 1) }
    }

    /// The toy concatenation: it records the two operand words it served
    /// and answers a fixed fresh-row word; a set `CAT_FAIL` answers
    /// `UnknownObject` with a fixed payload, driving the trap path.
    unsafe extern "C" fn toy_str_cat_body(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
        PROBE.with(|p| p.seen_ctx.set(ctx as usize));
        PROBE.with(|p| p.cat_calls.set(p.cat_calls.get() + 1));
        PROBE.with(|p| p.cat_a.set(a));
        PROBE.with(|p| p.cat_b.set(b));
        if PROBE.with(|p| p.cat_fail.get()) {
            unsafe { *out = 42 };
            return TrapKind::UnknownObject as u64;
        }
        unsafe { *out = (u64::from(FIBER) << 32) | 9 };
        0
    }

    /// The wrapper: the paste's persistent registers survive the Rust
    /// body, three pushes keeping the SysV alignment.
    unsafe extern "C" fn toy_str_cat(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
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
                body = sym toy_str_cat_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }

    /// The observation shim: tallies one entry and answers the clean
    /// observation, the page continuing with its counter reset.
    unsafe extern "C" fn toy_stop_body(_ctx: *const Ctx, _out: *mut u64, _a: u64, _b: u64) -> u64 {
        PROBE.with(|p| p.door_ticks.set(p.door_ticks.get() + 1));
        0
    }

    unsafe extern "C" fn toy_stop_door(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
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
                body = sym toy_stop_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }

    /// The tally the observation shim keeps, read by the tail loop's probe.
    pub(super) fn door_ticks() -> u64 {
        PROBE.with(|p| p.door_ticks.get())
    }

    /// The toy fires stamp: the door's tested word, quiet for a harness
    /// whose pages queue no cascade fires.
    static TOY_FIRES_STAMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// The fires drain's toy body: one tally, the clean answer.
    unsafe extern "C" fn toy_fires_body(_ctx: *const Ctx, _out: *mut u64, _a: u64, _b: u64) -> u64 {
        PROBE.with(|p| p.fires_drains.set(p.fires_drains.get() + 1));
        TOY_FIRES_STAMP.store(0, std::sync::atomic::Ordering::Relaxed);
        0
    }

    unsafe extern "C" fn toy_fires_drain(ctx: *const Ctx, out: *mut u64, a: u64, b: u64) -> u64 {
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
                body = sym toy_fires_body,
                in("rdi") ctx,
                in("rsi") out,
                in("rdx") a,
                in("rcx") b,
                out("rax") code,
            );
        }
        code
    }

    /// The toy context, the same word spellings the seam stamps.
    pub(super) fn toy_ctx() -> Ctx {
        Ctx::zeroed()
            .with_shim(ds_abi::word1::ctx::INTERN_BORROW, toy_intern)
            .with_shim(ds_abi::word1::ctx::INTERN, toy_claim)
            .with_shim(ds_abi::word1::ctx::EQ_STR, toy_str_eq)
            .with_shim(ds_abi::word1::ctx::NEQ_STR, toy_str_neq)
            .with_shim(ds_abi::word1::ctx::RC_INC, toy_rc_inc)
            .with_shim(ds_abi::word1::ctx::RC_DEC, toy_rc_dec)
            .with_shim(ds_abi::word1::ctx::STR_CAT, toy_str_cat)
            .with_shim(ds_abi::word1::ctx::STOP_DOOR, toy_stop_door)
            .with_word(
                ds_abi::word1::ctx::FIRES_STAMP,
                std::ptr::from_ref(&TOY_FIRES_STAMP) as usize as u64,
            )
            .with_shim(ds_abi::word1::ctx::FIRES_DRAIN, toy_fires_drain)
    }

    fn reset_probe() {
        PROBE.with(Probe::reset);
    }

    /// A frame: one borrowed load answered raw, the intern map's pinned
    /// canonical word as the answer kind.
    fn borrow_leaf() -> Module {
        let leaf = Function::new(
            "leaf",
            // the one overlay word carries the answer's own kind: an
            // untyped overlay head floors a caller's answer register to
            // the Raw wildcard, which the answer-kind gate refuses
            FrameLayout::new(vec![SlotType::Ref, SlotType::Ref], 0, 1).expect("fixture layout"),
            vec![
                Constant::Str("abc".to_owned()),
                Constant::Str("abc".to_owned()),
                Constant::Str("xyz".to_owned()),
            ],
            vec![
                Uop::Funcf { frame_slots: 2 }, // 0
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                }, // 1
                Uop::Ret { src: 0 },           // 2
            ],
        )
        .expect("fixture function");
        Module::new("w1ctxleaf", TargetClass::Bytecode, Hash128::ZERO).with_function(leaf)
    }

    /// A frame: one claiming load answered raw — the claim shape of the
    /// borrow leaf, the claimed word's count the load's own.
    fn claim_leaf() -> Module {
        let leaf = Function::new(
            "clampleaf",
            // the one overlay word carries the answer's own kind: an
            // untyped overlay head floors a caller's answer register to
            // the Raw wildcard, which the answer-kind gate refuses
            FrameLayout::new(vec![SlotType::Ref, SlotType::Ref], 0, 1).expect("fixture layout"),
            vec![
                Constant::Str("abc".to_owned()),
                Constant::Str("abc".to_owned()),
                Constant::Str("xyz".to_owned()),
            ],
            vec![
                Uop::Funcf { frame_slots: 2 }, // 0
                Uop::Kstr {
                    dst: 0,
                    kidx: ConstIdx(0),
                }, // 1: the claim shape
                Uop::Ret { src: 0 },           // 2
            ],
        )
        .expect("fixture function");
        Module::new("w1claimleaf", TargetClass::Bytecode, Hash128::ZERO).with_function(leaf)
    }

    /// The compare frame: two borrowed loads, the equal/unequal pair, the
    /// bools folded into one answer.
    fn compare_leaf() -> Module {
        let leaf = Function::new(
            "cmp",
            FrameLayout::new(
                vec![
                    SlotType::Ref,  // 0: s0
                    SlotType::Ref,  // 1: s1
                    SlotType::Ref,  // 2: s2
                    SlotType::Bool, // 3: eq
                    SlotType::Bool, // 4: neq
                    SlotType::Bool, // 5: both
                ],
                0,
                1,
            )
            .expect("fixture layout"),
            vec![
                Constant::Str("abc".to_owned()),
                Constant::Str("abc".to_owned()),
                Constant::Str("xyz".to_owned()),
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
                Uop::Ret { src: 5 },           // 7
            ],
        )
        .expect("fixture function");
        Module::new("w1ctxcmp", TargetClass::Bytecode, Hash128::ZERO).with_function(leaf)
    }

    /// A caller over a one-answer callee: the answer overlays the frame's
    /// one outgoing slot, the same kind the callee's answer names.
    fn caller_over(answer: Module) -> Module {
        let entry = Function::new(
            "entry",
            FrameLayout::new(vec![SlotType::Ref, SlotType::Ref], 0, 1).expect("fixture layout"),
            vec![Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 0,
            }],
            vec![
                Uop::Funcf { frame_slots: 2 }, // 0
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 0,
                }, // 1
                Uop::Mov { dst: 0, src: 1 },   // 2
                Uop::Ret { src: 0 },           // 3
            ],
        )
        .expect("fixture function");
        answer.with_function(entry)
    }

    /// The record-growth leg: the manifest check, the writer, and the
    /// seam agree on eight words, the seventh the context the entry
    /// leaves standing and the eighth the edge counter the entry clears —
    /// a marker stamped before the call survives the page, the stale trap
    /// words a previous use could leave do not, and the frame's own back
    /// edges tick the cleared counter (this loop takes six: the body runs
    /// once per i in 0..=5).
    #[test]
    fn the_record_grows_the_context_word_and_the_entry_leaves_it_standing() {
        if !stencils() {
            return;
        }
        assert_eq!(word1::TRAP_CTX_SLOT, 6, "the context word is the seventh");
        assert_eq!(word1::TRAP_EDGES_SLOT, 7, "the edge counter is the eighth");
        assert_eq!(TRAP_WORDS, 8, "the record grew to eight words");
        let lowered = lower(&leaf_record()).expect("the fixture lowers");
        let (body, facts) = word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID,
        )
        .expect("the leaf compiles");
        let mut scratch = vec![0u64; facts.scratch];
        scratch[TRAP_WORDS] = 5;
        scratch[word1::TRAP_CTX_SLOT] = 0x7fee_eedd_1234;
        scratch[TRAP_KIND_SLOT] = 9;
        scratch[TRAP_LINK_SLOT] = 9;
        scratch[word1::TRAP_EDGES_SLOT] = 9;
        let mut answer = 0u64;
        unsafe {
            enter(
                body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(answer.cast_signed(), 15, "the leaf answers");
        assert_eq!(
            scratch[word1::TRAP_CTX_SLOT],
            0x7fee_eedd_1234,
            "the entry leaves the context word standing, like the caller record"
        );
        assert_eq!(
            scratch[word1::TRAP_EDGES_SLOT],
            6,
            "the entry cleared the stale marker and the loop's six taken back edges ticked the \
             frame's own counter"
        );
    }

    /// A borrowed load compiles and answers the intern map's pinned
    /// canonical word through the context: the shim receives the stamped
    /// context, the constant index, and answers the owner-stamped word
    /// the answer kind names a `Ref` of.
    #[test]
    fn a_borrow_load_answers_the_canonical_word_through_the_context() {
        if !stencils() {
            return;
        }
        reset_probe();
        let lowered = lower(&borrow_leaf()).expect("the fixture lowers");
        let (body, facts) = word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID,
        )
        .expect("the leaf compiles");
        assert_eq!(
            facts.answer,
            SlotType::Ref,
            "the answer kind is the borrow Ref"
        );
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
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
            PROBE.with(|p| p.intern_calls.get()),
            1,
            "the shim served the load"
        );
        assert_eq!(
            answer,
            (u64::from(FIBER) << 32) | 1,
            "the canonical word of the first pool content"
        );
        assert_eq!(
            scratch[TRAP_KIND_SLOT], 0,
            "a clean load leaves the record zero"
        );
    }

    /// A claiming load compiles and answers through the claiming intern:
    /// the claim shape's paste bakes the claiming shim's own table slot —
    /// the borrow shim's tally stays at zero while the claim shim serves
    /// the owner-stamped word, the same canonical word the borrow shape
    /// answers, the claim the ledger's business.
    #[test]
    fn a_claiming_load_answers_through_the_claiming_intern() {
        if !stencils() {
            return;
        }
        reset_probe();
        let lowered = lower(&claim_leaf()).expect("the fixture lowers");
        let (body, facts) = word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID,
        )
        .expect("the claim shape compiles");
        assert_eq!(
            facts.answer,
            SlotType::Ref,
            "the answer kind is the claimed Ref"
        );
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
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
            PROBE.with(|p| p.claim_calls.get()),
            1,
            "the claiming shim served the load"
        );
        assert_eq!(
            PROBE.with(|p| p.intern_calls.get()),
            0,
            "the borrow shim's slot stayed cold: the shapes bake different ops"
        );
        assert_eq!(
            answer,
            (u64::from(FIBER) << 32) | 1,
            "the canonical word of the first pool content"
        );
        assert_eq!(
            scratch[TRAP_KIND_SLOT], 0,
            "a clean load leaves the record zero"
        );
    }

    /// The string comparisons ride the same context: equal contents
    /// answer true unequal false, the bools folded into one word.
    #[test]
    fn a_string_compare_answers_through_the_context() {
        if !stencils() {
            return;
        }
        reset_probe();
        let lowered = lower(&compare_leaf()).expect("the fixture lowers");
        let (body, facts) = word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID,
        )
        .expect("the leaf compiles");
        assert_eq!(facts.answer, SlotType::Bool);
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
        let mut answer = 0u64;
        unsafe {
            enter(
                body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(answer, 1, "eq(abc, abc) and neq(abc, xyz) both true");
        assert_eq!(scratch[TRAP_KIND_SLOT], 0);
    }

    /// The page-to-page forward: the seam-stamped word rides the caller's
    /// record, the pasted call copies it beside the staged arguments, and
    /// the callee's shim reads the same context the entry stamped.
    #[test]
    fn a_call_forwards_the_context_word_through_the_page_hop() {
        if !stencils() {
            return;
        }
        reset_probe();
        let lowered = lower(&caller_over(borrow_leaf())).expect("the fixture lowers");
        let bodies = word1::compile_module(&lowered, TEST_MODULE_ID);
        let flipped: Vec<_> = bodies.iter().map(Option::is_some).collect();
        assert_eq!(flipped, vec![true, true], "both pages compile");
        let (caller_body, caller_facts) = bodies[1].as_ref().expect("the caller compiles");
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; caller_facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
        let mut answer = 0u64;
        unsafe {
            enter(
                caller_body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(
            PROBE.with(|p| p.intern_calls.get()),
            1,
            "the callee's shim ran"
        );
        assert_eq!(
            PROBE.with(|p| p.seen_ctx.get()),
            std::ptr::from_ref(&ctx) as usize,
            "the callee read the context the entry stamped"
        );
        assert_eq!(
            answer,
            (u64::from(FIBER) << 32) | 1,
            "the callee's word answers through the hop"
        );
        assert_eq!(scratch[TRAP_KIND_SLOT], 0);
    }

    /// A shim failure traps through the record with its kind code, the
    /// innermost position standing and the payload riding the answer word
    /// the trapped take forwards across the hop.
    #[test]
    fn a_shim_failure_traps_through_the_record_with_its_payload() {
        if !stencils() {
            return;
        }
        reset_probe();
        PROBE.with(|p| p.fail_now.set(true));
        let lowered = lower(&caller_over(borrow_leaf())).expect("the fixture lowers");
        let bodies = word1::compile_module(&lowered, TEST_MODULE_ID);
        let (caller_body, caller_facts) = bodies[1].as_ref().expect("the caller compiles");
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; caller_facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
        let mut answer = 0u64;
        unsafe {
            enter(
                caller_body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(
            scratch[TRAP_KIND_SLOT],
            TrapKind::UnknownObject as u64,
            "the kind code propagated through the take"
        );
        assert_eq!(answer, 99, "the payload rode the forwarded answer word");
        assert_eq!(
            scratch[TRAP_FN_SLOT], 0,
            "the record names the trapping page's function"
        );
        assert_eq!(
            scratch[TRAP_PC_SLOT], 1,
            "the record names the load's word index"
        );
    }

    /// A claiming load compiles: the claim enters the running fiber's
    /// ledger row through the claiming intern shim, the claim shape
    /// riding the same pasted row the borrow shape does — the SHIM hole
    /// naming the op — and the module-level compile flips its page.
    #[test]
    fn a_claiming_load_compiles_and_flips_its_page() {
        if !stencils() {
            return;
        }
        let claiming = Function::new(
            "claim",
            FrameLayout::new(vec![SlotType::Ref, SlotType::Ref], 0, 1).expect("fixture layout"),
            vec![Constant::Str("abc".to_owned())],
            vec![
                Uop::Funcf { frame_slots: 2 }, // 0
                Uop::Kstr {
                    dst: 0,
                    kidx: ConstIdx(0),
                }, // 1: the claim shape
                Uop::Ret { src: 0 },           // 2
            ],
        )
        .expect("fixture function");
        let module =
            Module::new("w1claim", TargetClass::Bytecode, Hash128::ZERO).with_function(claiming);
        let lowered = lower(&module).expect("the claim body lowers");
        let (_, facts) = word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID,
        )
        .expect("the claim shape compiles");
        assert_eq!(
            facts.answer,
            SlotType::Ref,
            "the answer kind is the claimed Ref"
        );
        let flipped: Vec<bool> = word1::compile_module(&lowered, TEST_MODULE_ID)
            .iter()
            .map(Option::is_some)
            .collect();
        assert_eq!(flipped, vec![true], "the claim shape flips its page");
    }

    /// A count-move frame: one borrowed load, the placed RC pair over its
    /// word, a scalar answer. The body mixes uops with placed RC words.
    fn rc_leaf() -> Module {
        let leaf = Function::new(
            "rcleaf",
            FrameLayout::new(vec![SlotType::Ref, SlotType::I64], 0, 1).expect("fixture layout"),
            vec![Constant::Str("abc".to_owned()), Constant::I64(5)],
            vec![
                Uop::Funcf { frame_slots: 2 }.into(), // 0
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                }
                .into(), // 1: the canonical word
                ds_abi::Inst::Rc(ds_abi::uop::RcOp::Inc { src: 0 }), // 2
                ds_abi::Inst::Rc(ds_abi::uop::RcOp::Dec { src: 0 }), // 3
                Uop::Kimm {
                    dst: 1,
                    kidx: ConstIdx(1),
                }
                .into(), // 4
                Uop::Ret { src: 1 }.into(),           // 5
            ],
        )
        .expect("fixture function");
        Module::new("w1rcleaf", TargetClass::Bytecode, Hash128::ZERO).with_function(leaf)
    }

    /// A caller over the count-move leaf: the answer overlays the frame's
    /// one outgoing slot, the same kind the callee's answer names.
    fn rc_caller_over() -> Module {
        let entry = Function::new(
            "entry",
            FrameLayout::new(vec![SlotType::I64, SlotType::I64], 0, 1).expect("fixture layout"),
            vec![Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 0,
            }],
            vec![
                Uop::Funcf { frame_slots: 2 }, // 0
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 0,
                }, // 1
                Uop::Mov { dst: 0, src: 1 },   // 2
                Uop::Ret { src: 0 },           // 3
            ],
        )
        .expect("fixture function");
        rc_leaf().with_function(entry)
    }

    /// The placed RC pair compiles and moves both words through the
    /// context's table: the pair's shims serve the borrowed canonical word
    /// exactly once each (the inc through index 3, the dec through index
    /// 4 — the spellings every earlier page baked stay 0-2), and the body
    /// answers its scalar with the record zero.
    #[test]
    fn an_rc_pair_moves_the_counted_words_through_the_context() {
        if !stencils() {
            return;
        }
        reset_probe();
        assert_eq!(
            ds_abi::word1::ctx::INTERN_BORROW,
            0,
            "the baked string-table offsets stay stable"
        );
        let lowered = lower(&rc_leaf()).expect("the fixture lowers");
        let (body, facts) = word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID,
        )
        .expect("the rc leaf compiles");
        assert_eq!(facts.answer, SlotType::I64);
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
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
            PROBE.with(|p| p.rc_incs.get()),
            1,
            "the increment shim served once, through its table slot"
        );
        assert_eq!(
            PROBE.with(|p| p.rc_decs.get()),
            1,
            "the decrement shim served once, through its table slot"
        );
        assert_eq!(
            PROBE.with(|p| p.rc_word.get()),
            (u64::from(FIBER) << 32) | 1,
            "the shims saw the borrowed canonical word"
        );
        assert_eq!(answer.cast_signed(), 5, "the body answers its scalar");
        assert_eq!(
            scratch[TRAP_KIND_SLOT], 0,
            "a clean pair leaves the record zero"
        );
    }

    /// An RC shim failure traps through the record with its kind and
    /// payload across the page hop: the caller's take forwards the word
    /// the shim left in the answer pointer, the record naming the leaf's
    /// own trapping word.
    #[test]
    fn an_rc_failure_traps_through_the_record_across_the_hop() {
        if !stencils() {
            return;
        }
        reset_probe();
        PROBE.with(|p| p.rc_fail.set(true));
        let lowered = lower(&rc_caller_over()).expect("the fixture lowers");
        let bodies = word1::compile_module(&lowered, TEST_MODULE_ID);
        assert!(bodies.iter().all(Option::is_some), "both pages compile");
        let (caller_body, caller_facts) = bodies[1].as_ref().expect("the caller compiles");
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; caller_facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
        let mut answer = 0u64;
        unsafe {
            enter(
                caller_body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(
            scratch[TRAP_KIND_SLOT],
            TrapKind::UnknownObject as u64,
            "the kind code propagated through the take"
        );
        assert_eq!(answer, 77, "the payload rode the forwarded answer word");
        assert_eq!(
            scratch[TRAP_FN_SLOT], 0,
            "the record names the trapping page's function"
        );
        assert_eq!(
            scratch[TRAP_PC_SLOT], 2,
            "the record names the increment's word index"
        );
    }

    /// The RC operand's kind boundary: a scalar-kind operand register
    /// refuses with the slot kinds (tier 1's strict read would trap the
    /// mismatch at runtime, and the compiled shim carries no kinds to
    /// check the word against); an operand the environment never bound —
    /// a never-written local, or an index past the body span — refuses
    /// the lowering, like every unbound read.
    #[test]
    fn an_rc_operand_outside_the_counted_kinds_refuses_the_writer() {
        if !stencils() {
            return;
        }
        let scalar = Function::new(
            "rcscalar",
            FrameLayout::new(vec![SlotType::I64, SlotType::I64], 0, 1).expect("fixture layout"),
            vec![Constant::I64(1), Constant::I64(0)],
            vec![
                Uop::Funcf { frame_slots: 2 }.into(), // 0
                Uop::Kimm {
                    dst: 0,
                    kidx: ConstIdx(0),
                }
                .into(), // 1
                ds_abi::Inst::Rc(ds_abi::uop::RcOp::Inc { src: 0 }), // 2
                Uop::Ret { src: 0 }.into(),           // 3
            ],
        )
        .expect("fixture function");
        let module =
            Module::new("w1rcscalar", TargetClass::Bytecode, Hash128::ZERO).with_function(scalar);
        let lowered = lower(&module).expect("the scalar rc body lowers");
        assert_eq!(
            word1::compile(
                lowered.function(0).expect("the function lowered"),
                0,
                TEST_MODULE_ID
            )
            .err(),
            Some(word1::Refused::SlotKind),
            "the scalar operand refuses with the slot kinds"
        );

        // a `Raw` slot refuses in the frame gate first (its kind is a
        // runtime fact the strict compiled read cannot carry)
        let raw = Function::new(
            "rcraw",
            FrameLayout::new(vec![SlotType::Raw, SlotType::I64], 0, 1).expect("fixture layout"),
            vec![Constant::I64(0)],
            vec![
                Uop::Funcf { frame_slots: 2 }.into(),                // 0
                ds_abi::Inst::Rc(ds_abi::uop::RcOp::Dec { src: 0 }), // 1
                Uop::Kimm {
                    dst: 1,
                    kidx: ConstIdx(0),
                }
                .into(), // 2
                Uop::Ret { src: 1 }.into(),                          // 3
            ],
        )
        .expect("fixture function");
        let module =
            Module::new("w1rcraw", TargetClass::Bytecode, Hash128::ZERO).with_function(raw);
        let lowered = lower(&module).expect("the raw rc body lowers");
        assert_eq!(
            word1::compile(
                lowered.function(0).expect("the function lowered"),
                0,
                TEST_MODULE_ID
            )
            .err(),
            Some(word1::Refused::SlotKind),
            "the Raw slot refuses in the frame gate"
        );

        let span = Function::new(
            "rcspan",
            FrameLayout::new(vec![SlotType::Ref, SlotType::Ref], 0, 1).expect("fixture layout"),
            vec![Constant::Str("abc".to_owned())],
            vec![
                Uop::Funcf { frame_slots: 2 }.into(), // 0
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                }
                .into(), // 1
                ds_abi::Inst::Rc(ds_abi::uop::RcOp::Inc { src: 1 }), // 2: the outgoing word
                Uop::Ret { src: 0 }.into(),           // 3
            ],
        )
        .expect("fixture function");
        let module =
            Module::new("w1rcspan", TargetClass::Bytecode, Hash128::ZERO).with_function(span);
        assert!(
            matches!(
                lower(&module),
                Err(ds_jit::lower::LowerError::UndefSlotRead { .. })
            ),
            "the out-of-span operand refuses the lowering"
        );
    }

    /// A concat frame: two borrowed loads of distinct contents (the toy
    /// pool's "abc" and "xyz"), the concatenation over them, the fresh
    /// row as the answer kind.
    fn concat_leaf() -> Module {
        let leaf = Function::new(
            "cat",
            // the one overlay word carries the answer's own kind (the
            // answer-kind gate floors a caller over an untyped overlay)
            FrameLayout::new(
                vec![SlotType::Ref, SlotType::Ref, SlotType::Ref, SlotType::Ref],
                0,
                1,
            )
            .expect("fixture layout"),
            vec![
                Constant::Str("ab".to_owned()),
                Constant::Str("cd".to_owned()),
                Constant::Str("xy".to_owned()),
            ],
            vec![
                Uop::Funcf { frame_slots: 4 }, // 0
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(0),
                }, // 1: the toy's first content
                Uop::KstrBorrow {
                    dst: 1,
                    kidx: ConstIdx(2),
                }, // 2: the toy's third content
                Uop::StrCat {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                }, // 3
                Uop::Ret { src: 2 },           // 4
            ],
        )
        .expect("fixture function");
        Module::new("w1cat", TargetClass::Bytecode, Hash128::ZERO).with_function(leaf)
    }

    /// The concatenation compiles and runs through the context's table:
    /// the shim receives both canonical words, the destination takes the
    /// fresh row's word the shim answered, and the record stays zero.
    #[test]
    fn a_concat_compiles_through_the_context() {
        if !stencils() {
            return;
        }
        reset_probe();
        let lowered = lower(&concat_leaf()).expect("the fixture lowers");
        let (body, facts) = word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID,
        )
        .expect("the concat compiles");
        assert_eq!(
            facts.answer,
            SlotType::Ref,
            "the answer kind is the produced Ref"
        );
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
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
            PROBE.with(|p| p.cat_calls.get()),
            1,
            "the concat shim served once, through its table slot"
        );
        assert_eq!(
            PROBE.with(|p| p.cat_a.get()),
            (u64::from(FIBER) << 32) | 1,
            "the first operand rode its canonical word"
        );
        assert_eq!(
            PROBE.with(|p| p.cat_b.get()),
            (u64::from(FIBER) << 32) | 3,
            "the second operand rode its canonical word"
        );
        assert_eq!(
            answer,
            (u64::from(FIBER) << 32) | 9,
            "the destination takes the row the shim produced"
        );
        assert_eq!(
            scratch[TRAP_KIND_SLOT], 0,
            "a clean concat leaves the record zero"
        );
    }

    /// A concat shim failure traps through the record with its kind and
    /// payload across the page hop: the caller's take forwards the word
    /// the shim left in the answer pointer, the record naming the leaf's
    /// own trapping word.
    #[test]
    fn a_concat_failure_traps_through_the_record_across_the_hop() {
        if !stencils() {
            return;
        }
        reset_probe();
        PROBE.with(|p| p.cat_fail.set(true));
        let lowered = lower(&caller_over(concat_leaf())).expect("the fixture lowers");
        let bodies = word1::compile_module(&lowered, TEST_MODULE_ID);
        assert!(bodies.iter().all(Option::is_some), "both pages compile");
        let (caller_body, caller_facts) = bodies[1].as_ref().expect("the caller compiles");
        let ctx = toy_ctx();
        let mut scratch = vec![0u64; caller_facts.scratch];
        scratch[word1::TRAP_CTX_SLOT] = std::ptr::from_ref(&ctx) as u64;
        let mut answer = 0u64;
        unsafe {
            enter(
                caller_body.code_ptr(),
                scratch.as_mut_ptr(),
                scratch.len(),
                std::ptr::from_mut(&mut answer),
            );
        }
        assert_eq!(
            scratch[TRAP_KIND_SLOT],
            TrapKind::UnknownObject as u64,
            "the kind code propagated through the take"
        );
        assert_eq!(answer, 42, "the payload rode the forwarded answer word");
        assert_eq!(
            scratch[TRAP_FN_SLOT], 0,
            "the record names the trapping page's function"
        );
        assert_eq!(
            scratch[TRAP_PC_SLOT], 3,
            "the record names the concatenation's word index"
        );
    }

    /// A claiming operand compiles through the concatenation: the load's
    /// claim enters the ledger row and the concat spends the produced
    /// row's own — both claims drain at the owner's death door, the same
    /// arithmetic the interpreted arm runs.
    #[test]
    fn a_claiming_concat_operand_compiles() {
        if !stencils() {
            return;
        }
        let claiming = Function::new(
            "claimcat",
            FrameLayout::new(vec![SlotType::Ref, SlotType::Ref, SlotType::Ref], 0, 0)
                .expect("fixture layout"),
            vec![
                Constant::Str("ab".to_owned()),
                Constant::Str("cd".to_owned()),
            ],
            vec![
                Uop::Funcf { frame_slots: 3 }, // 0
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
                Uop::Ret { src: 2 },           // 4
            ],
        )
        .expect("fixture function");
        let module =
            Module::new("w1claimcat", TargetClass::Bytecode, Hash128::ZERO).with_function(claiming);
        let lowered = lower(&module).expect("the claim concat body lowers");
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID,
        )
        .expect("the claiming operand compiles");
        let flipped: Vec<bool> = word1::compile_module(&lowered, TEST_MODULE_ID)
            .iter()
            .map(Option::is_some)
            .collect();
        assert_eq!(flipped, vec![true], "the claiming concat flips its page");
    }
}

/// A covered builtin row's plain call compiles into the call-out stencil:
/// the row rides the context's shim slot, the answer word lands in the
/// destination slot, and an uncovered row beside it refuses with the
/// instruction kinds. A covered row's tail transfer refuses with the
/// same kinds — the span-shaped case.
/// The fixed window rows stage their named kinds: a staged word whose
/// static kind disagrees with the row's own operand list refuses with
/// the slot kinds (the same corrupted-module face the generic rows'
/// named check answers), the honest shape compiling whole through the
/// parked window — the checked slice's two-word span answered beside it.
#[test]
fn a_fixed_window_row_stages_its_named_kinds_or_refuses() {
    if !stencils() {
        return;
    }
    let record = |name: &str, honest: bool| {
        let f = Function::new(
            name,
            FrameLayout::new(
                vec![
                    SlotType::Ref,  // 0: s
                    SlotType::Tag,  // 1: the tag word (the Bool's source)
                    SlotType::Bool, // 2: the staged flag and the answer
                    SlotType::Raw,  // 3: overlay head
                    SlotType::Raw,  // 4
                    SlotType::Raw,  // 5
                ],
                1,
                3,
            )
            .expect("fixture layout"),
            vec![
                Constant::NativeCall {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: ds_abi::native::BUILTIN_SUBSTRING,
                    answer: vec![SlotType::Tag, SlotType::Ref],
                },
                Constant::Str("ab".to_owned()),
                Constant::I64(1),
            ],
            if honest {
                vec![
                    Uop::Funcf { frame_slots: 6 }, // 0
                    Uop::KstrBorrow {
                        dst: 0,
                        kidx: ConstIdx(1),
                    }, // 1
                    Uop::TagNew { dst: 1, tag: 5 }, // 2
                    Uop::Mov { dst: 3, src: 0 },   // 3: stage s
                    Uop::Kimm {
                        dst: 4,
                        kidx: ConstIdx(2),
                    }, // 4: start 1
                    Uop::Kimm {
                        dst: 5,
                        kidx: ConstIdx(2),
                    }, // 5: end 1
                    Uop::Call {
                        callee: ConstIdx(0),
                        nargs: 3,
                    }, // 6: the miss answers [none, 0]
                    Uop::TagTest {
                        dst: 2,
                        src: 1,
                        tag: 5,
                    }, // 7: the answer re-typed off the tag word
                    Uop::Ret { src: 2 },           // 8
                ]
            } else {
                vec![
                    Uop::Funcf { frame_slots: 6 }, // 0
                    Uop::KstrBorrow {
                        dst: 0,
                        kidx: ConstIdx(1),
                    }, // 1
                    Uop::TagNew { dst: 1, tag: 5 }, // 2
                    Uop::TagTest {
                        dst: 2,
                        src: 1,
                        tag: 5,
                    }, // 3: the Bool staged word
                    Uop::Mov { dst: 3, src: 0 },   // 4
                    Uop::Kimm {
                        dst: 4,
                        kidx: ConstIdx(2),
                    }, // 5
                    Uop::Mov { dst: 5, src: 2 },   // 6: the Bool where the row names I64
                    Uop::Call {
                        callee: ConstIdx(0),
                        nargs: 3,
                    }, // 7
                    Uop::Ret { src: 2 },           // 8
                ]
            },
        )
        .expect("fixture function");
        Module::new(name, TargetClass::Bytecode, Hash128::ZERO).with_function(f)
    };
    let lowered = lower(&record("w1wrowok", true)).expect("the honest body lowers");
    let compiled = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    );
    assert!(
        compiled.is_ok(),
        "the honest fixed window row compiles: {:?}",
        compiled.err()
    );
    let lowered = lower(&record("w1wrowno", false)).expect("the mismatched body still lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::SlotKind),
        "a fixed window row stages its named kinds or refuses by name"
    );
}

#[test]
fn a_covered_native_call_compiles_and_an_uncovered_one_refuses() {
    if !stencils() {
        return;
    }
    let record = |name: &str, row: u32| {
        let f = Function::new(
            name,
            FrameLayout::new(vec![SlotType::Ref, SlotType::Raw], 0, 1).expect("fixture layout"),
            vec![
                Constant::FuncRef {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: row,
                },
                Constant::Str("abc".to_owned()),
            ],
            vec![
                Uop::Funcf { frame_slots: 2 }, // 0
                Uop::KstrBorrow {
                    dst: 0,
                    kidx: ConstIdx(1),
                }, // 1: the pinned canonical word
                Uop::Mov { dst: 1, src: 0 },   // 2: stage it into the overlay
                Uop::Call {
                    callee: ConstIdx(0),
                    nargs: 1,
                }, // 3: the answer overlays the head
                Uop::Ret { src: 1 },           // 4
            ],
        )
        .expect("fixture function");
        Module::new(name, TargetClass::Bytecode, Hash128::ZERO).with_function(f)
    };
    // the covered row compiles: one scratch word past the body span, the
    // answer's kind the solved shape's
    let lowered = lower(&record("w1natok", ds_abi::native::BUILTIN_STR_BYTE_LEN))
        .expect("the covered body lowers");
    let compiled = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    );
    assert!(
        compiled.is_ok(),
        "a covered native call compiles: {:?}",
        compiled.err()
    );
    assert_eq!(
        compiled.expect("covered").1.answer,
        SlotType::I64,
        "the byte length answers an i64 word"
    );
    // the uncovered row refuses: the writer never guesses a shim slot
    // (the quoted render, the recorded borrowed-read leave)
    let lowered = lower(&record("w1natno", ds_abi::native::BUILTIN_STR_SHOW))
        .expect("the uncovered body still lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::Instruction),
        "an uncovered native row refuses"
    );
}

/// The register call-out's staging face: the shim decodes its two
/// pasted words by the row's own parameter list, so an under-staged
/// site or a staged kind the row does not admit refuses by name — the
/// corrupted module tier 1 traps both at its call boundary — while an
/// over-staged site stays legal (tier 1 reads the row's own count) and
/// the platform rows take the same face over their declared params.
#[test]
fn a_register_row_stages_its_named_arities_and_kinds_or_refuses() {
    if !stencils() {
        return;
    }
    let native = |name: &str, slots: Vec<SlotType>, overlay: usize, body: Vec<Uop>| {
        let f = Function::new(
            name,
            FrameLayout::new(slots, 0, overlay).expect("fixture layout"),
            vec![
                Constant::FuncRef {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: ds_abi::native::BUILTIN_STR_BYTE_LEN,
                },
                Constant::Str("abc".to_owned()),
                Constant::I64(7),
            ],
            body,
        )
        .expect("fixture function");
        Module::new(name, TargetClass::Bytecode, Hash128::ZERO).with_function(f)
    };
    // the under-staged site: tier 1's call boundary refuses the staged
    // count under the row's own list
    let lowered = lower(&native(
        "w1regunder",
        vec![SlotType::Ref, SlotType::Raw],
        1,
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 1
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            }, // 2: the row names one word
            Uop::Ret { src: 1 },           // 3
        ],
    ))
    .expect("the under-staged body still lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::Instruction),
        "an under-staged register site refuses"
    );
    // the kind-mismatched site: an i64 word where the row names Ref
    let lowered = lower(&native(
        "w1regkind",
        vec![SlotType::Ref, SlotType::Raw],
        1,
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 1
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(2),
            }, // 2: the staged word the row does not admit
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3
            Uop::Ret { src: 1 },           // 4
        ],
    ))
    .expect("the kind-mismatched body still lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::SlotKind),
        "a kind-mismatched register site refuses"
    );
    // the over-staged site stays legal: tier 1 reads the row's own
    // count, the extra staged word rides the arg area
    let lowered = lower(&native(
        "w1regover",
        vec![SlotType::Ref, SlotType::Raw, SlotType::Raw],
        2,
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::KstrBorrow {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 1
            Uop::Mov { dst: 1, src: 0 },   // 2: the row's word
            Uop::Kimm {
                dst: 2,
                kidx: ConstIdx(2),
            }, // 3: the arg area's extra word
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 4
            Uop::Ret { src: 1 },           // 5
        ],
    ))
    .expect("the over-staged body lowers");
    let compiled = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    );
    assert!(
        compiled.is_ok(),
        "an over-staged register site compiles: {:?}",
        compiled.err()
    );
    // the platform rows take the same face over their declared params
    let platform = |name: &str, body: Vec<Uop>| {
        let f = Function::new(
            name,
            FrameLayout::new(vec![SlotType::Ref, SlotType::Raw], 0, 1).expect("fixture layout"),
            vec![
                Constant::FuncRef {
                    key: FuncRefKey::Native("std".to_owned()),
                    func: ds_abi::native::OP_PRINT,
                },
                Constant::I64(7),
            ],
            body,
        )
        .expect("fixture function");
        Module::new(name, TargetClass::Bytecode, Hash128::ZERO).with_function(f)
    };
    let lowered = lower(&platform("w1platunder", vec![
        Uop::Funcf { frame_slots: 2 }, // 0
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 0,
        }, // 1: println names one Ref
        Uop::Ret { src: 1 },           // 2
    ]))
    .expect("the under-staged platform body still lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::Instruction),
        "an under-staged platform site refuses"
    );
    // the kind-mismatched site stages over Raw body slots, so the
    // lowering's own slot-kind walk admits it and the writer's row check
    // names it: the i64 word where println names Ref
    let f = Function::new(
        "w1platkind",
        FrameLayout::new(vec![SlotType::Raw, SlotType::Raw], 0, 1).expect("fixture layout"),
        vec![
            Constant::FuncRef {
                key: FuncRefKey::Native("std".to_owned()),
                func: ds_abi::native::OP_PRINT,
            },
            Constant::I64(7),
        ],
        vec![
            Uop::Funcf { frame_slots: 2 }, // 0
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(1),
            }, /* 1: the i64 word on the overlay head where println
                                            * names Ref */
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 2
            Uop::Ret { src: 1 }, // 3
        ],
    )
    .expect("fixture function");
    let lowered =
        lower(&Module::new("w1platkind", TargetClass::Bytecode, Hash128::ZERO).with_function(f))
            .expect("the kind-mismatched platform body still lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::SlotKind),
        "a kind-mismatched platform site refuses"
    );
}
/// The nursery boundary row: the seam's record carries the site's solved
/// answer span, so the boundary site lowers whole — and the writer
/// refuses it by name, the row parking its caller and no call-out row
/// serving it, so the parking row's frame stays interpreted (the
/// parking call-out's own slice).
#[test]
fn the_boundary_row_lowers_whole_and_refuses_the_writer_by_name() {
    if !stencils() {
        return;
    }
    let f = Function::new(
        "w1boundary",
        FrameLayout::new(
            vec![
                SlotType::I64, // 0: the nursery id
                SlotType::I64, // 1: the containment mask
                SlotType::Raw, // 2: overlay head (the staged pair, then the answer)
                SlotType::Raw, // 3
            ],
            0,
            2,
        )
        .expect("fixture layout"),
        vec![
            Constant::NativeCall {
                key: FuncRefKey::Native("builtin".to_owned()),
                func: ds_abi::native::BUILTIN_NURSERY_BOUNDARY,
                answer: vec![SlotType::Tag, SlotType::Ref],
            },
            Constant::I64(1),
            Constant::I64(0),
        ],
        vec![
            Uop::Funcf { frame_slots: 4 }, // 0
            Uop::Kimm {
                dst: 0,
                kidx: ConstIdx(1),
            }, // 1: the id word
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(2),
            }, // 2: the mask word
            Uop::Mov { dst: 2, src: 0 },   // 3: stage the id
            Uop::Mov { dst: 3, src: 1 },   // 4: stage the mask
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 2,
            }, // 5: the boundary answers [Tag, Ref]
            Uop::Ret { src: 0 },           // 6
        ],
    )
    .expect("fixture function");
    let record = Module::new("w1boundary", TargetClass::Bytecode, Hash128::ZERO).with_function(f);
    let lowered = lower(&record).expect("the carried span lowers whole");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::Instruction),
        "the parking boundary row refuses the writer by name"
    );
}

/// The nursery boundary's ERR dispatch: the delivered member's flat span
/// heads with the member's tag — the drive's containment check reads
/// that word a tag — so the ERR exit's re-spanned union word types
/// Tag by the dispatch's mark and the ret paths join per position with
/// the ok arm's own TagNew. The boundary row itself still refuses the
/// writer (the parking call-out's own slice), so the joined fold names
/// the parking row's face instead of the answer-kind conflict. The twin
/// whose payload slot is rewritten between the call and the dispatch
/// keeps the unmarked join and refuses by the conflict's own name.
#[test]
fn the_boundary_err_exit_types_by_the_dispatch_mark() {
    if !stencils() {
        return;
    }
    let record = |name: &str, rewrite: bool| {
        let constants = vec![
            Constant::NativeCall {
                key: FuncRefKey::Native("builtin".to_owned()),
                func: ds_abi::native::BUILTIN_NURSERY_BOUNDARY,
                answer: vec![SlotType::Tag, SlotType::Ref],
            },
            Constant::I64(7),   // the nursery id
            Constant::I64(120), // the containment mask
            Constant::Str(String::new()),
            Constant::I64(0),
        ];
        let f = Function::new(
            name,
            FrameLayout::new(
                vec![
                    SlotType::I64,  // 0: the nursery id
                    SlotType::I64,  // 1: the containment mask
                    SlotType::Tag,  // 2: the union's tag word
                    SlotType::I64,  // 3: the union's scalar word
                    SlotType::Ref,  // 4: the union's ref word
                    SlotType::Bool, // 5: the dispatch's test answer
                    SlotType::Raw,  // 6: overlay head (the staged pair, then the answer)
                    SlotType::Raw,  // 7: the boundary's payload word
                ],
                0,
                2,
            )
            .expect("fixture layout"),
            constants,
            if rewrite {
                vec![
                    Uop::Funcf { frame_slots: 8 }, // 0
                    Uop::Kimm {
                        dst: 0,
                        kidx: ConstIdx(1),
                    }, // 1: the nursery id
                    Uop::Kimm {
                        dst: 1,
                        kidx: ConstIdx(2),
                    }, // 2: the containment mask
                    Uop::Mov { dst: 6, src: 0 },   // 3: stage the id
                    Uop::Mov { dst: 7, src: 1 },   // 4: stage the mask
                    Uop::Call {
                        callee: ConstIdx(0),
                        nargs: 2,
                    }, // 5: the boundary answers [Tag, Ref]
                    Uop::KstrBorrow {
                        dst: 7,
                        kidx: ConstIdx(3),
                    }, /* 6: the payload slot rewritten before the
                                                    * dispatch */
                    Uop::TagTest {
                        dst: 5,
                        src: 6,
                        tag: ds_abi::native::NURSERY_BOUNDARY_ERR,
                    }, // 7: the mark's validation keeps the join unmarked
                    Uop::Jmpif {
                        cond: 5,
                        target: 14,
                    }, // 8: the ERR arm
                    Uop::Jmp { target: 10 },         // 9
                    Uop::TagNew { dst: 2, tag: 17 }, // 10: the ok member's tag
                    Uop::Kimm {
                        dst: 3,
                        kidx: ConstIdx(4),
                    }, // 11: the scalar word
                    Uop::Kstr {
                        dst: 4,
                        kidx: ConstIdx(3),
                    }, // 12: the ref word
                    Uop::RetSpan { src: 2, n: 3 },   // 13: the ok arm (Tag, I64, Ref)
                    Uop::Mov { dst: 2, src: 7 },     // 14: the delivered word re-spanned
                    Uop::Kimm {
                        dst: 3,
                        kidx: ConstIdx(4),
                    }, // 15
                    Uop::Kstr {
                        dst: 4,
                        kidx: ConstIdx(3),
                    }, // 16
                    Uop::RetSpan { src: 2, n: 3 },   // 17: the ERR arm, the head unmarked
                ]
            } else {
                vec![
                    Uop::Funcf { frame_slots: 8 }, // 0
                    Uop::Kimm {
                        dst: 0,
                        kidx: ConstIdx(1),
                    }, // 1: the nursery id
                    Uop::Kimm {
                        dst: 1,
                        kidx: ConstIdx(2),
                    }, // 2: the containment mask
                    Uop::Mov { dst: 6, src: 0 },   // 3: stage the id
                    Uop::Mov { dst: 7, src: 1 },   // 4: stage the mask
                    Uop::Call {
                        callee: ConstIdx(0),
                        nargs: 2,
                    }, // 5: the boundary answers [Tag, Ref]
                    Uop::TagTest {
                        dst: 5,
                        src: 6,
                        tag: ds_abi::native::NURSERY_BOUNDARY_ERR,
                    }, // 6: the ERR dispatch the mark rides
                    Uop::Jmpif {
                        cond: 5,
                        target: 13,
                    }, // 7: the ERR arm
                    Uop::Jmp { target: 9 },        // 8
                    Uop::TagNew { dst: 2, tag: 17 }, // 9: the ok member's tag
                    Uop::Kimm {
                        dst: 3,
                        kidx: ConstIdx(4),
                    }, // 10: the scalar word
                    Uop::Kstr {
                        dst: 4,
                        kidx: ConstIdx(3),
                    }, // 11: the ref word
                    Uop::RetSpan { src: 2, n: 3 }, // 12: the ok arm (Tag, I64, Ref)
                    Uop::Mov { dst: 2, src: 7 },   // 13: the delivered member's tag re-spanned
                    Uop::Kimm {
                        dst: 3,
                        kidx: ConstIdx(4),
                    }, // 14
                    Uop::Kstr {
                        dst: 4,
                        kidx: ConstIdx(3),
                    }, // 15
                    Uop::RetSpan { src: 2, n: 3 }, // 16: the ERR arm, the head typed Tag
                ]
            },
        )
        .expect("fixture function");
        Module::new(name, TargetClass::Bytecode, Hash128::ZERO).with_function(f)
    };
    let lowered = lower(&record("w1bderr", false)).expect("the marked body lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::Instruction),
        "the ERR exit's mark joins the ret paths; the parking row names the face"
    );
    let lowered = lower(&record("w1bderrrw", true)).expect("the rewritten body still lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::AnswerKindConflict),
        "a payload slot rewritten before the dispatch keeps the conflict"
    );
}

/// The answer-kind gate: a function whose answer register is the `Raw`
/// wildcard — a `TotalByInstance` row's runtime-kind answer returned
/// directly — refuses by name, the seam spelling the boundary's raw
/// answer word by this one derivation and decoding only the scalar
/// kinds; the same site folding the answer through a typed op compiles
/// with the op's own kind. The ret slot's declared kind is irrelevant to
/// the gate: the register the return names is what the boundary spells.
#[test]
fn an_unspelled_answer_register_refuses_and_the_folded_shape_compiles() {
    if !stencils() {
        return;
    }
    let record = |name: &str, fold: bool| {
        let slots = vec![
            SlotType::I64, // 0: the int argument / the folded answer
            SlotType::Raw, // 1: overlay head: stages the argument, answers
            SlotType::Raw, // 2: the evidence word
        ];
        let mut body = vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::Mov { dst: 1, src: 0 },   // 1: stage the argument
            Uop::Kimm {
                dst: 2,
                kidx: ConstIdx(1),
            }, // 2: evidence = Int
            Uop::Callg {
                callee: ConstIdx(0),
                nargs: 1,
            }, // 3: the runtime-kind answer overlays the head
        ];
        if fold {
            body.push(Uop::Kimm {
                dst: 0,
                kidx: ConstIdx(2),
            }); // 4: the 1 word
            body.push(Uop::AddI64 {
                dst: 0,
                lhs: 1,
                rhs: 0,
            }); // 5: the folded word, its own I64 register
            body.push(Uop::Ret { src: 0 }); // 6
        } else {
            // the answer register is the whole answer: the typed argument
            // slot takes the word (the lowering admits the wildcard), and
            // the return still names the Raw register
            body.push(Uop::Mov { dst: 0, src: 1 }); // 4
            body.push(Uop::Ret { src: 0 }); // 5
        }
        Function::new(
            name,
            FrameLayout::new(slots, 1, 2).expect("fixture layout"),
            vec![
                Constant::FuncRef {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: ds_abi::native::BUILTIN_ABS,
                },
                Constant::I64(ds_abi::BuiltinInstance::Int as i64),
                Constant::I64(1),
            ],
            body,
        )
        .expect("fixture function")
    };
    // the returned wildcard refuses: the seam would have no kind to
    // decode the boundary's answer word with
    let lowered = lower(
        &Module::new("w1absret", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(record("absret", false)),
    )
    .expect("the raw-answer body lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::AnswerKindUnspelled),
        "the returned runtime-kind register refuses"
    );
    assert!(
        word1::compile_module(&lowered, TEST_MODULE_ID)
            .iter()
            .all(Option::is_none),
        "the refusal flips nothing"
    );
    // the same site folding the answer through a typed op compiles: the
    // facts name the op's own kind, the only spelling the seam decodes
    let lowered = lower(
        &Module::new("w1absfold", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(record("absfold", true)),
    )
    .expect("the folded body lowers");
    let compiled = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    );
    assert!(
        compiled.is_ok(),
        "the folded shape compiles: {:?}",
        compiled.err()
    );
    assert_eq!(
        compiled.expect("covered").1.answer,
        SlotType::I64,
        "the folded answer's kind is the fold's own"
    );
}

/// The ret-path join's demotion: a callee whose two return paths spell
/// different slot kinds answers the one position Raw, so the caller's
/// answer register types Raw and its own ret of that register refuses by
/// the answer-kind gate — the same name the unspelled answer carried
/// before the join landed. The disagreeing callee keeps its own refusal:
/// the paths' registers spell different kinds, a boundary no one static
/// kind spells.
#[test]
fn disagreeing_ret_paths_join_raw_and_the_caller_refuses() {
    if !stencils() {
        return;
    }
    let record = |name: &str| {
        let disagree = Function::new(
            "disagree",
            FrameLayout::new(
                vec![
                    SlotType::I64,  // 0: n, the parameter
                    SlotType::Ref,  // 1: r, the pinned word
                    SlotType::I64,  // 2: k, the zero word
                    SlotType::Bool, // 3: t, the branch's test
                ],
                1,
                0,
            )
            .expect("fixture layout"),
            vec![Constant::I64(0), Constant::Str("v".to_owned())],
            vec![
                Uop::Funcf { frame_slots: 4 }, // 0
                Uop::KstrBorrow {
                    dst: 1,
                    kidx: ConstIdx(1),
                }, // 1: r = the pinned word
                Uop::Kimm {
                    dst: 2,
                    kidx: ConstIdx(0),
                }, // 2: k = 0
                Uop::NeqI64 {
                    dst: 3,
                    lhs: 0,
                    rhs: 2,
                }, // 3: t = n != 0
                Uop::Jmpif { cond: 3, target: 6 }, // 4
                Uop::Jmp { target: 7 },        // 5
                Uop::Ret { src: 1 },           // 6: the Ref path
                Uop::Ret { src: 2 },           // 7: the I64 path
            ],
        )
        .expect("fixture function");
        let caller = Function::new(
            "caller",
            FrameLayout::new(vec![SlotType::Raw], 0, 1).expect("fixture layout"),
            vec![Constant::I64(0), Constant::FuncRef {
                key: FuncRefKey::Dep(0), // enclosing module: disagree, table index 0
                func: 0,
            }],
            vec![
                Uop::Funcf { frame_slots: 1 }, // 0
                Uop::Kimm {
                    dst: 0,
                    kidx: ConstIdx(0),
                }, // 1: stage n = 0
                Uop::Call {
                    callee: ConstIdx(1),
                    nargs: 1,
                }, // 2: the demoted answer overlays the word
                Uop::Ret { src: 0 },           // 3: the answer register retted
            ],
        )
        .expect("fixture function");
        Module::new(name, TargetClass::Bytecode, Hash128::ZERO)
            .with_function(disagree)
            .with_function(caller)
    };
    let lowered = lower(&record("w1disagree")).expect("the disagreeing module lowers");
    // the callee's own refusal: the paths spell different kinds
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the callee lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::AnswerKindConflict),
        "the disagreeing callee refuses"
    );
    // the caller's answer register types Raw — the join's demotion — and
    // the ret of it refuses by the unspelled-answer name
    assert_eq!(
        word1::compile(
            lowered.function(1).expect("the caller lowered"),
            1,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::AnswerKindUnspelled),
        "the caller over the demoted answer refuses"
    );
    assert!(
        word1::compile_module(&lowered, TEST_MODULE_ID)
            .iter()
            .all(Option::is_none),
        "the refusals flip nothing"
    );
}

/// The ret-path join's agreement: two return paths over Ref slots spell
/// one boundary kind, the join keeps it, and the page compiles with the
/// seam's answer spelled Ref — the kind the caller's strict reads and
/// staged windows read.
#[test]
fn agreeing_ref_ret_paths_compile_with_the_ref_boundary_kind() {
    if !stencils() {
        return;
    }
    let record = Function::new(
        "agree",
        FrameLayout::new(
            vec![
                SlotType::I64,  // 0: n, the parameter
                SlotType::Ref,  // 1: r, the first pinned word
                SlotType::Ref,  // 2: s, the second pinned word
                SlotType::I64,  // 3: k, the zero word
                SlotType::Bool, // 4: t, the branch's test
            ],
            1,
            0,
        )
        .expect("fixture layout"),
        vec![Constant::I64(0), Constant::Str("v".to_owned())],
        vec![
            Uop::Funcf { frame_slots: 5 }, // 0
            Uop::KstrBorrow {
                dst: 1,
                kidx: ConstIdx(1),
            }, // 1: r = the pinned word
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(1),
            }, // 2: s = the same pinned word
            Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(0),
            }, // 3: k = 0
            Uop::NeqI64 {
                dst: 4,
                lhs: 0,
                rhs: 3,
            }, // 4: t = n != 0
            Uop::Jmpif { cond: 4, target: 7 }, // 5
            Uop::Jmp { target: 8 },        // 6
            Uop::Ret { src: 1 },           // 7: the first Ref path
            Uop::Ret { src: 2 },           // 8: the second Ref path
        ],
    )
    .expect("fixture function");
    let lowered =
        lower(&Module::new("w1agree", TargetClass::Bytecode, Hash128::ZERO).with_function(record))
            .expect("the agreeing module lowers");
    let compiled = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    );
    let (.., facts) = compiled.as_ref().expect("the agreeing rets compile");
    assert_eq!(
        facts.answer,
        SlotType::Ref,
        "the boundary kind is the joined Ref"
    );
    assert_eq!(facts.words, 1, "the one-word answer the paths agree on");
    assert_eq!(
        word1::compile_module(&lowered, TEST_MODULE_ID)
            .iter()
            .map(Option::is_some)
            .collect::<Vec<_>>(),
        vec![true],
        "the agreeing page flips its descriptor"
    );
}

/// The callable rows' writer face: the ord pair's evidence-free site
/// lowers to `Ins::Call` (one answer word, no evidence), the staged
/// comparator riding the body's own baked mint — the page compiles. The
/// twin whose staged callable word rides a `Fn`-kind parameter slot
/// refuses at the slot kinds: the parameter's runtime word may be a
/// closure `Ref`, a shape the kinds word cannot spell, so the body stays
/// the interpreter's.
#[test]
fn a_callable_mint_compiles_and_the_parameter_word_refuses() {
    if !stencils() {
        return;
    }
    let record = || {
        let pick = Function::new(
            "pick",
            FrameLayout::new(
                vec![
                    SlotType::I64, // 0: a
                    SlotType::I64, // 1: b
                    SlotType::I64, // 2: r
                    SlotType::Raw, // 3: overlay head, answers
                    SlotType::Raw, // 4
                    SlotType::Raw, // 5
                ],
                2,
                3,
            )
            .expect("fixture layout"),
            vec![
                Constant::NativeCall {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: BUILTIN_MAX,
                    answer: vec![SlotType::I64],
                },
                Constant::FuncRef {
                    key: FuncRefKey::Dep(0),
                    func: 1,
                },
            ],
            vec![
                Uop::Funcf { frame_slots: 6 }, // 0
                Uop::Mov { dst: 3, src: 0 },   // 1: stage a
                Uop::Mov { dst: 4, src: 1 },   // 2: stage b
                Uop::Kconst {
                    dst: 5,
                    kidx: ConstIdx(1),
                }, // 3: the minted comparator word
                Uop::Callg {
                    callee: ConstIdx(0),
                    nargs: 3,
                }, // 4: the ord row re-enters through the hosted seam
                Uop::Mov { dst: 2, src: 3 },   // 5: r takes the raw answer
                Uop::AddI64 {
                    dst: 2,
                    lhs: 2,
                    rhs: 2,
                }, // 6: the fold re-types the register
                Uop::Ret { src: 2 },           // 7
            ],
        )
        .expect("fixture function");
        let holder = Function::new(
            "holder",
            FrameLayout::new(
                vec![
                    SlotType::I64, // 0: a
                    SlotType::I64, // 1: b
                    SlotType::Fn,  // 2: f — the parameter's word
                    SlotType::I64, // 3: r
                    SlotType::Raw, // 4: overlay head, answers
                    SlotType::Raw, // 5
                    SlotType::Raw, // 6
                ],
                3,
                3,
            )
            .expect("fixture layout"),
            vec![
                Constant::NativeCall {
                    key: FuncRefKey::Native("builtin".to_owned()),
                    func: BUILTIN_MAX,
                    answer: vec![SlotType::I64],
                },
                Constant::I64(0),
            ],
            vec![
                Uop::Funcf { frame_slots: 7 }, // 0
                Uop::Mov { dst: 4, src: 0 },   // 1: stage a
                Uop::Mov { dst: 5, src: 1 },   // 2: stage b
                Uop::Mov { dst: 6, src: 2 },   // 3: stage the parameter's word
                Uop::Callg {
                    callee: ConstIdx(0),
                    nargs: 3,
                }, // 4: the site the body cannot spell
                Uop::Mov { dst: 3, src: 4 },   // 5
                Uop::Kimm {
                    dst: 3,
                    kidx: ConstIdx(1),
                }, // 6: the answer's own kind
                Uop::Ret { src: 3 },           // 7
            ],
        )
        .expect("fixture function");
        Module::new("w1ord", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(pick)
            .with_function(holder)
    };
    let lowered = lower(&record()).expect("the fixture lowers");
    let compiled = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    );
    assert!(
        compiled.is_ok(),
        "the minted callable site compiles: {:?}",
        compiled.err()
    );
    assert_eq!(
        word1::compile(
            lowered.function(1).expect("the function lowered"),
            1,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::Instruction),
        "the parameter's callable word refuses at the staging face: its runtime shape may be a \
         closure Ref, a shape the kinds word cannot spell"
    );
}

/// The spanned callable site's answer boundary: the trip shim's marshal
/// spells scalar, `Ref`, and span words back into the page, but a
/// callable answer word cannot ride it (the callee's mint resolution is
/// the entry seam's own face, not a word the shim could bake), so the
/// site's `Fn`-kind answer word refuses at the slot kinds and the
/// function stays the interpreter's.
#[test]
fn a_callable_answer_word_refuses_the_writer() {
    if !stencils() {
        return;
    }
    let record = Function::new(
        "canswer",
        FrameLayout::new(vec![SlotType::Fn, SlotType::I64, SlotType::Fn], 1, 1)
            .expect("fixture layout"),
        vec![Constant::I64(5), Constant::CallsSpan {
            nargs: 0,
            answer: vec![SlotType::Fn],
        }],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::CallsSpan {
                callee_slot: 0,
                span: ConstIdx(1),
            }, // 1: the site whose answered word is callable-kind
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(0),
            }, // 2
            Uop::Ret { src: 1 },           // 3
        ],
    )
    .expect("fixture function");
    let lowered = lower(
        &Module::new("w1canswer", TargetClass::Bytecode, Hash128::ZERO).with_function(record),
    )
    .expect("the spanned site lowers: the entry's answer span is a record fact");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::SlotKind),
        "the callable answer word refuses the writer"
    );
}

/// The staged callable word's own gate: the trip shim decodes the
/// window's nibble by the slot's static kind, and a `Fn`-kind slot's
/// runtime word may be a closure `Ref` (the callable-defaulted staging
/// the entry checks admit) whose raw bits would decode as a
/// module-and-index mint — the wrong-callee class a real module drove
/// into a zero-arity arity trap. Only a word the body minted proves the
/// `Fn` spelling, so a spanned dynamic call whose callee the body did
/// not mint keeps the function the interpreter's, named at the slot
/// kinds.
#[test]
fn a_calls_site_keeps_a_non_minted_fn_callee_interpreted() {
    if !stencils() {
        return;
    }
    let record = Function::new(
        "cmint",
        FrameLayout::new(
            vec![
                SlotType::Fn,  // 0: the staged callable word
                SlotType::I64, // 1: the argument
                SlotType::Raw, // 2: overlay head (the staged arg, then the answer)
            ],
            1,
            1,
        )
        .expect("fixture layout"),
        vec![Constant::I64(7), Constant::CallsSpan {
            nargs: 1,
            answer: vec![SlotType::I64],
        }],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(0),
            }, // 1: the argument word
            Uop::Mov { dst: 2, src: 1 },   // 2: stage the argument at the overlay head
            Uop::CallsSpan {
                callee_slot: 0,
                span: ConstIdx(1),
            }, // 3: the dynamic call over the parameter's word
            Uop::Ret { src: 2 },           // 4: the answer word
        ],
    )
    .expect("fixture function");
    let lowered =
        lower(&Module::new("w1cmint", TargetClass::Bytecode, Hash128::ZERO).with_function(record))
            .expect("the fixture lowers whole: the gate is the writer's alone");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::SlotKind),
        "the non-minted Fn-kind callee keeps the function interpreted: the nibble cannot          \
         spell its runtime shape"
    );
}

// ---- the span answer's boundary (the delimited end section) ----

/// Records one span-answer body in the shape the pin names: `arms`
/// spells the two branch arms' terminators (a clean span, a word beside
/// a span, span widths apart), `halt` ends the body in the halt exit.
fn span_shape_record(
    name: &str,
    then_span: Option<u8>,
    else_span: Option<u8>,
    halt: bool,
) -> Function {
    let slots = vec![
        SlotType::I64,  // 0: n
        SlotType::I64,  // 1: a
        SlotType::I64,  // 2: b
        SlotType::Bool, // 3: t
        SlotType::I64,  // 4: o0
        SlotType::I64,  // 5: o1
    ];
    let mut body = vec![
        Uop::Funcf { frame_slots: 6 }, // 0
        kimm_word1(1),                 // 1: a = 10
        Uop::LeI64 {
            dst: 3,
            lhs: 0,
            rhs: 0,
        }, // 2: t = n <= 0
        Uop::JmpifNot { cond: 3, target: 5 }, // 3
    ];
    // the then arm: the span terminator
    match then_span {
        Some(n) => body.push(Uop::RetSpan { src: 1, n }), // 4
        None => body.push(Uop::Ret { src: 1 }),           // 4
    }
    // the else arm at 5
    if halt {
        body.push(Uop::Halt { slot: 1 }); // 5
    } else if let Some(n) = else_span {
        body.push(Uop::RetSpan { src: 1, n }); // 5
    } else {
        body.push(Uop::Ret { src: 1 }); // 5
    }
    Function::new(
        name,
        FrameLayout::new(slots, 1, 2).expect("fixture layout"),
        vec![Constant::I64(10)],
        body,
    )
    .expect("fixture function")
}

/// The kimm helper over the pin's own one-constant pool spelling.
fn kimm_word1(dst: u8) -> Uop {
    Uop::Kimm {
        dst,
        kidx: ConstIdx(0),
    }
}

/// The uniform span answer compiles: the facts name the span boundary —
/// the width the page answers through the entry pair's address.
#[test]
fn a_uniform_span_answer_compiles_and_names_its_width() {
    if !stencils() {
        return;
    }
    let lowered = lower(
        &Module::new("w1span", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(span_shape_record("span", Some(2), Some(2), false)),
    )
    .expect("the span body lowers");
    let compiled = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    );
    let facts = compiled.expect("the span shape compiles").1;
    assert_eq!(facts.words, 2, "the facts name the span boundary");
    assert_eq!(facts.answer, SlotType::I64, "the head kind rides the row");
    // a word answer beside the facts row: the word boundary names 1
    let lowered = lower(
        &Module::new("w1word", TargetClass::Bytecode, Hash128::ZERO).with_function(
            Function::new(
                "word",
                FrameLayout::new(vec![SlotType::I64, SlotType::I64], 1, 1).expect("fixture layout"),
                vec![],
                vec![
                    Uop::Funcf { frame_slots: 2 }, // 0
                    Uop::Mov { dst: 1, src: 0 },   // 1
                    Uop::Ret { src: 1 },           // 2
                ],
            )
            .expect("fixture function"),
        ),
    )
    .expect("the word body lowers");
    let facts = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    )
    .expect("the word shape compiles")
    .1;
    assert_eq!(facts.words, 1, "the word boundary names one word");
}

/// The shapes the boundary refuses: a word beside a span and span widths
/// apart conflict at the lowering's own shape pass (the same face the
/// writer's gate re-checks), and the halting body — which the lowering's
/// shape admits beside a word — refuses at the writer.
#[test]
fn the_disagreeing_answer_shapes_refuse() {
    for (name, then_span, else_span, halt, why) in [
        ("mixed", Some(2u8), None, false, "a word beside a span"),
        ("drift", Some(2u8), Some(1u8), false, "span widths apart"),
        (
            "haltpair",
            Some(2u8),
            Some(2u8),
            true,
            "the halt beside a span",
        ),
    ] {
        let error = lower(
            &Module::new("w1shape", TargetClass::Bytecode, Hash128::ZERO)
                .with_function(span_shape_record(name, then_span, else_span, halt)),
        )
        .expect_err("{why} conflicts at the lowering");
        assert!(
            matches!(error, ds_jit::LowerError::AnswerShapeConflict { .. }),
            "{why}: the lowering's shape pass refuses: {error:?}"
        );
    }
    if !stencils() {
        return;
    }
    let lowered = lower(
        &Module::new("w1shape", TargetClass::Bytecode, Hash128::ZERO)
            .with_function(span_shape_record("halts", None, None, true)),
    )
    .expect("the halting body lowers");
    assert_eq!(
        word1::compile(
            lowered.function(0).expect("the function lowered"),
            0,
            TEST_MODULE_ID
        )
        .err(),
        Some(word1::Refused::AnswerShape),
        "the halt exit refuses the function"
    );
}

/// The span answer's facts row spells the words' kinds: the ret words'
/// own kinds packed one nibble per word, so the seam's decode names the
/// facts row and never a layout window. The mixed-kind span packs both
/// positions, and the word boundary's row names the one word.
#[test]
fn the_span_facts_row_spells_the_answer_words_kinds() {
    if !stencils() {
        return;
    }
    let slots = vec![
        SlotType::I64,  // 0: n
        SlotType::Bool, // 1: flag
        SlotType::I64,  // 2: sum
    ];
    let lowered = lower(
        &Module::new("w1spankinds", TargetClass::Bytecode, Hash128::ZERO).with_function(
            Function::new(
                "mixed",
                FrameLayout::new(slots, 1, 1).expect("fixture layout"),
                vec![Constant::I64(0)],
                vec![
                    Uop::Funcf { frame_slots: 3 }, // 0
                    Uop::Kimm {
                        dst: 2,
                        kidx: ConstIdx(0),
                    }, // 1
                    Uop::RetSpan { src: 1, n: 2 }, // 2: (flag, sum)
                ],
            )
            .expect("fixture function"),
        ),
    )
    .expect("the mixed-kind span lowers");
    let facts = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    )
    .expect("the mixed-kind span compiles")
    .1;
    assert_eq!(facts.words, 2, "the facts name the span boundary");
    assert_eq!(
        facts.span_kind(0),
        Some(SlotType::Bool),
        "the head word's kind rides the row"
    );
    assert_eq!(
        facts.span_kind(1),
        Some(SlotType::I64),
        "the second word's kind rides the row"
    );
    assert_eq!(
        facts.span_kind(2),
        None,
        "positions past the width name no kind"
    );
    // a word answer's row names its one kind beside the width
    let lowered = lower(
        &Module::new("w1wordkind", TargetClass::Bytecode, Hash128::ZERO).with_function(
            Function::new(
                "word",
                FrameLayout::new(vec![SlotType::I64, SlotType::I64], 1, 1).expect("fixture layout"),
                vec![],
                vec![
                    Uop::Funcf { frame_slots: 2 }, // 0
                    Uop::Mov { dst: 1, src: 0 },   // 1
                    Uop::Ret { src: 1 },           // 2
                ],
            )
            .expect("fixture function"),
        ),
    )
    .expect("the word body lowers");
    let facts = word1::compile(
        lowered.function(0).expect("the function lowered"),
        0,
        TEST_MODULE_ID,
    )
    .expect("the word shape compiles")
    .1;
    assert_eq!(
        facts.span_kind(0),
        Some(SlotType::I64),
        "the word answer spells its kind"
    );
}

/// The span positions' kinds join across the return paths: two
/// same-width `RetSpan` sites whose kinds disagree at a position name no
/// kind the seam can decode — the function refuses, the shape stays
/// interpreted. The agreeing pair compiles.
#[test]
fn the_span_positions_kinds_join_across_paths() {
    let slots = vec![
        SlotType::I64,  // 0: n
        SlotType::I64,  // 1: a
        SlotType::I64,  // 2: b
        SlotType::Bool, // 3: t
        SlotType::Bool, // 4: flag
        SlotType::I64,  // 5: sum
    ];
    // the agreeing paths: both arms ret the same (i64, i64) slots
    let agree = vec![
        Uop::Funcf { frame_slots: 6 }, // 0
        Uop::Kimm {
            dst: 1,
            kidx: ConstIdx(0),
        }, // 1
        Uop::Kimm {
            dst: 2,
            kidx: ConstIdx(0),
        }, // 2
        Uop::LeI64 {
            dst: 3,
            lhs: 0,
            rhs: 0,
        }, // 3: t = n <= 0
        Uop::JmpifNot { cond: 3, target: 6 }, // 4
        Uop::RetSpan { src: 1, n: 2 }, // 5: the then arm
        Uop::RetSpan { src: 1, n: 2 }, // 6: the else arm
    ];
    let lowered = lower(
        &Module::new("w1spanjoin", TargetClass::Bytecode, Hash128::ZERO).with_function(
            Function::new(
                "agree",
                FrameLayout::new(slots.clone(), 1, 1).expect("fixture layout"),
                vec![Constant::I64(0)],
                agree,
            )
            .expect("fixture function"),
        ),
    )
    .expect("the agreeing paths lower");
    if stencils() {
        assert!(
            word1::compile(
                lowered.function(0).expect("the function lowered"),
                0,
                TEST_MODULE_ID
            )
            .is_ok(),
            "the agreeing span paths compile"
        );
    }
    // the disagreeing paths: the else arm rets the (flag, sum) pair,
    // the head position's kind disagreeing with the then arm's — no
    // decoded kind exists for it
    let drift = vec![
        Uop::Funcf { frame_slots: 6 }, // 0
        Uop::Kimm {
            dst: 1,
            kidx: ConstIdx(0),
        }, // 1
        Uop::Kimm {
            dst: 2,
            kidx: ConstIdx(0),
        }, // 2
        Uop::LeI64 {
            dst: 3,
            lhs: 0,
            rhs: 0,
        }, // 3: t = n <= 0
        Uop::JmpifNot { cond: 3, target: 6 }, // 4
        Uop::RetSpan { src: 1, n: 2 }, // 5: the then arm (i64, i64)
        Uop::LeI64 {
            dst: 4,
            lhs: 0,
            rhs: 0,
        }, // 6: the else arm's flag word
        Uop::Kimm {
            dst: 5,
            kidx: ConstIdx(0),
        }, // 7: the else arm's sum word
        Uop::RetSpan { src: 4, n: 2 }, // 8: the else arm (bool, i64)
    ];
    let lowered = lower(
        &Module::new("w1spanjoin2", TargetClass::Bytecode, Hash128::ZERO).with_function(
            Function::new(
                "drift",
                FrameLayout::new(slots, 1, 1).expect("fixture layout"),
                vec![Constant::I64(0)],
                drift,
            )
            .expect("fixture function"),
        ),
    )
    .expect("the disagreeing paths lower");
    if stencils() {
        assert_eq!(
            word1::compile(
                lowered.function(0).expect("the function lowered"),
                0,
                TEST_MODULE_ID
            )
            .err(),
            Some(word1::Refused::AnswerKindConflict),
            "the disagreeing span positions refuse the function"
        );
    }
}

/// A span word whose kind the seam cannot decode refuses the function —
/// the same face the word answer's gate runs. The fixture rets a span
/// whose second word is a minted callable: the boundary moves the words
/// raw, and one static kind must spell each of them.
#[test]
fn a_span_word_outside_the_decodable_kinds_refuses() {
    let slots = vec![
        SlotType::I64, // 0: n
        SlotType::Fn,  // 1: callable
        SlotType::I64, // 2: spare
    ];
    let lowered = lower(
        &Module::new("w1spanfn", TargetClass::Bytecode, Hash128::ZERO).with_function(
            Function::new(
                "callret",
                FrameLayout::new(slots, 1, 1).expect("fixture layout"),
                vec![Constant::FuncRef {
                    key: FuncRefKey::Dep(0),
                    func: 0,
                }],
                vec![
                    Uop::Funcf { frame_slots: 3 }, // 0
                    Uop::Kconst {
                        dst: 1,
                        kidx: ConstIdx(0),
                    }, // 1: mint the callable
                    Uop::RetSpan { src: 0, n: 2 }, // 2: (n, callable)
                ],
            )
            .expect("fixture function"),
        ),
    )
    .expect("the callable-span body lowers");
    if stencils() {
        assert_eq!(
            word1::compile(
                lowered.function(0).expect("the function lowered"),
                0,
                TEST_MODULE_ID
            )
            .err(),
            Some(word1::Refused::AnswerKindUnspelled),
            "the callable span word refuses the function"
        );
    }
}
