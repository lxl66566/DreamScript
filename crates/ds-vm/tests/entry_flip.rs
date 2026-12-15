//! The entry seam's dispatch-hook pins: a spawned fiber's first dispatch
//! consults its entry frame's compiled page (the run door's own compiled
//! path only serves a `run` entry, so every spawned child rides the
//! dispatch hook), the fall-throughs answer interpreted (a refused page,
//! a callable-defaulted closure staged into a `Fn` entry parameter), and
//! a page-resident loop answers the batch pump's stop door the
//! interpreted back edge does — the ride-end park the sweep resolves,
//! byte-identical outcomes.

use std::{
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
use ds_vm::{
    ChildOutcome, FiberState, FrameAnswer, JoinOutcome, ModuleRegistry, NurseryId, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, Fn, I64, Raw, Ref},
        Tier,
        uop::Uop,
    },
    native::PLATFORM_NONE,
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn layout(slots: &[SlotType], params: usize, args: usize) -> FrameLayout {
    FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout")
}

/// `spin(n)`: `r = n; while i > 0 { r += 10; i -= 1 }` over `i = n` — the
/// loop's back edges are the sampled dispatch face, the answer `11*n`.
fn spin() -> Function {
    Function::new(
        "spin",
        layout(
            &[I64, Bool, I64, I64, I64, I64, I64], // n t r k i one zero
            1,
            0,
        ),
        vec![Constant::I64(10), Constant::I64(1), Constant::I64(0)],
        vec![
            Uop::Funcf { frame_slots: 7 },    // 0
            Uop::Mov { dst: 2, src: 0 },      // 1: r = n
            Uop::Kimm { dst: 3, kidx: k(0) }, // 2: k = 10
            Uop::Kimm { dst: 5, kidx: k(1) }, // 3: one = 1
            Uop::Kimm { dst: 6, kidx: k(2) }, // 4: zero = 0
            Uop::Mov { dst: 4, src: 0 },      // 5: i = n
            Uop::Jmp { target: 9 },           // 6
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            }, // 7: r += k
            Uop::WrapSubI64 {
                dst: 4,
                lhs: 4,
                rhs: 5,
            }, // 8: i -= 1
            Uop::LtI64 {
                dst: 1,
                lhs: 6,
                rhs: 4,
            }, // 9: t = 0 < i
            Uop::JmpifNot {
                cond: 1,
                target: 12,
            }, // 10
            Uop::Jmp { target: 7 },           // 11: the back edge
            Uop::Ret { src: 2 },              // 12
        ],
    )
    .expect("valid function")
}

/// The spawn module: the child entry alone.
fn spawn_module() -> Module {
    Module::new(
        "ef",
        TargetClass::Bytecode,
        Hash128::compute(b"spawn entry"),
    )
    .with_function(spin())
}

/// `mkk()`: mints the empty-capture closure over the module's lambda.
/// `lambda(x)`: `x + 1`. `apply(f, x)`: the callable-parameter call site
/// the word-1 page covers (the spanned CALLS over an unminted word).
fn ref_into_fn_module() -> Module {
    let mkk = Function::new(
        "mkk",
        layout(&[Fn, Ref], 0, 0),
        vec![Constant::FuncRef {
            key: FuncRefKey::Dep(0), // the enclosing module: lambda, table index 1
            func: 1,
        }],
        vec![
            Uop::Funcf { frame_slots: 2 },      // 0
            Uop::Kconst { dst: 0, kidx: k(0) }, // 1: the minted callable word
            Uop::ClosureNew {
                dst: 1,
                func: 0,
                n: 0,
            }, // 2: the empty wrapper
            Uop::Ret { src: 1 },                // 3
        ],
    )
    .expect("valid function");
    let lambda = Function::new(
        "lambda",
        layout(&[I64, I64, I64], 1, 1),
        vec![Constant::I64(1)],
        vec![
            Uop::Funcf { frame_slots: 3 },    // 0
            Uop::Kimm { dst: 1, kidx: k(0) }, // 1: one
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 2
            Uop::Ret { src: 2 },              // 3
        ],
    )
    .expect("valid function");
    let apply = Function::new(
        "apply",
        layout(&[Fn, I64, Raw], 2, 1),
        vec![Constant::CallsSpan {
            nargs: 1,
            answer: vec![I64],
        }],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::Mov { dst: 2, src: 1 },   // 1: stage x at the overlay
            Uop::CallsSpan {
                callee_slot: 0,
                span: k(0),
            }, // 2: the answer overlays the staged word
            Uop::Ret { src: 2 },           // 3
        ],
    )
    .expect("valid function");
    Module::new(
        "ef",
        TargetClass::Bytecode,
        Hash128::compute(b"ref into fn entry"),
    )
    .with_function(mkk)
    .with_function(lambda)
    .with_function(apply)
}

/// The batch module: a child that traps at its first word, a child whose
/// body is one infinite loop (the ride the stop door ends), and a child
/// that lands (no back edge, no door).
fn batch_module() -> Module {
    let div_zero = Function::new(
        "div_zero",
        layout(&[I64, I64, I64], 0, 0),
        vec![Constant::I64(0)],
        vec![
            Uop::Funcf { frame_slots: 3 },    // 0
            Uop::Kimm { dst: 1, kidx: k(0) }, // 1: zero
            Uop::DivI64 {
                dst: 2,
                lhs: 1,
                rhs: 1,
            }, // 2
            Uop::Ret { src: 2 },              // 3
        ],
    )
    .expect("valid function");
    let loop_forever = Function::new(
        "loop_forever",
        layout(&[I64, Bool, I64, I64], 0, 0), // i t zero one
        vec![Constant::I64(1), Constant::I64(0)],
        vec![
            Uop::Funcf { frame_slots: 4 },    // 0
            Uop::Kimm { dst: 2, kidx: k(1) }, // 1: zero
            Uop::Kimm { dst: 3, kidx: k(0) }, // 2: one
            Uop::WrapAddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 3: i += 1 (wraps)
            Uop::NeqI64 {
                dst: 1,
                lhs: 0,
                rhs: 2,
            }, // 4: t = i != 0
            Uop::Jmpif { cond: 1, target: 3 }, // 5: the back edge
            Uop::Ret { src: 0 },              // 6: reached past the wrap
        ],
    )
    .expect("valid function");
    let plain = Function::new("plain", layout(&[I64], 1, 0), vec![], vec![
        Uop::Funcf { frame_slots: 1 },
        Uop::Ret { src: 0 },
    ])
    .expect("valid function");
    Module::new(
        "ef",
        TargetClass::Bytecode,
        Hash128::compute(b"batch ride end"),
    )
    .with_function(div_zero)
    .with_function(loop_forever)
    .with_function(plain)
    .with_function(str_loop())
    .with_function(str_loop_bounded())
    .with_function(arena_loop_forever())
}

/// The arena-bracket looper child: an unbounded ride whose every
/// iteration opens a bracket (the loop-head mark), concatenates two
/// borrowed operands into the fiber arena (the designated concat), and
/// rewinds at the restore before the back edge — the whole-frame edge
/// carries the concat's dead slot version, and the pasted stop door sits
/// behind the restore, so a stopped ride parks the frame's raw word
/// exactly as tier 1's frame holds it. The counter wraps past every
/// bound, so the body never exits on its own.
fn arena_loop_forever() -> Function {
    Function::new(
        "arena_loop",
        layout(
            &[
                I64,  // 0: i
                Bool, // 1: t
                Ref,  // 2: the arena word, dead raw across the edge
                I64,  // 3: the mark
                Ref,  // 4: lit
                I64,  // 5: zero
                I64,  // 6: one
            ],
            0,
            0,
        ),
        vec![
            Constant::I64(1),
            Constant::I64(0),
            Constant::Str("#".to_owned()),
        ],
        vec![
            Uop::Funcf { frame_slots: 7 },          // 0
            Uop::Kimm { dst: 5, kidx: k(1) },       // 1: zero
            Uop::Kimm { dst: 6, kidx: k(0) },       // 2: one
            Uop::ArenaMark { dst: 3 },              // 3: the loop head
            Uop::KstrBorrow { dst: 4, kidx: k(2) }, // 4
            Uop::StrCatArena {
                dst: 2,
                lhs: 4,
                rhs: 4,
            }, // 5: the designated concat
            Uop::WrapAddI64 {
                dst: 0,
                lhs: 0,
                rhs: 6,
            }, // 6: i += 1 (wraps)
            Uop::NeqI64 {
                dst: 1,
                lhs: 0,
                rhs: 5,
            }, // 7: t = i != 0
            Uop::ArenaRestore { src: 3 },           // 8: the rewind before the edge
            Uop::Jmpif { cond: 1, target: 3 },      // 9: the back edge carrying slot 2
            Uop::Ret { src: 0 },                    // 10: reached past the wrap
        ],
    )
    .expect("valid function")
}

/// The str-building loop child: an unbounded ride whose every
/// iteration borrows the separator, converts the wrapped counter through
/// the covered `str_int` row, concatenates, and folds the joined
/// length — the back edges carry the pasted stop door, and a stopped
/// window parks the fiber the interpreted back edge would. The counter
/// wraps past every bound, so the body never exits on its own.
fn str_loop() -> Function {
    Function::new(
        "str_loop",
        layout(
            &[
                I64,  // 0: i
                Bool, // 1: t
                I64,  // 2: zero
                I64,  // 3: one
                Ref,  // 4: lit
                Ref,  // 5: word
                Ref,  // 6: part
                I64,  // 7: acc
                Raw,  // 8: o0, the staged word, then the answer
            ],
            0,
            1,
        ),
        vec![
            Constant::I64(1),              // 0: one
            Constant::I64(0),              // 1: zero
            Constant::Str("#".to_owned()), // 2: the separator
            Constant::FuncRef {
                key: FuncRefKey::Native("builtin".to_owned()),
                func: ds_vm::abi::native::BUILTIN_STR_INT,
            }, // 3
            Constant::FuncRef {
                key: FuncRefKey::Native("builtin".to_owned()),
                func: ds_vm::abi::native::BUILTIN_STR_BYTE_LEN,
            }, // 4
        ],
        vec![
            Uop::Funcf { frame_slots: 9 },    // 0
            Uop::Kimm { dst: 2, kidx: k(1) }, // 1: zero
            Uop::Kimm { dst: 3, kidx: k(0) }, // 2: one
            Uop::WrapAddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 3: i += 1
            Uop::KstrBorrow { dst: 4, kidx: k(2) }, // 4: the separator
            Uop::Mov { dst: 8, src: 0 },      // 5: stage the counter
            Uop::Call {
                callee: k(3),
                nargs: 1,
            }, // 6: str_int(i)
            Uop::Mov { dst: 5, src: 8 },      // 7: the word
            Uop::StrCat {
                dst: 6,
                lhs: 4,
                rhs: 5,
            }, // 8: the join
            Uop::Mov { dst: 8, src: 6 },      // 9: stage the join
            Uop::Call {
                callee: k(4),
                nargs: 1,
            }, // 10: byte_len
            Uop::WrapAddI64 {
                dst: 7,
                lhs: 7,
                rhs: 8,
            }, // 11: acc += len
            Uop::NeqI64 {
                dst: 1,
                lhs: 0,
                rhs: 2,
            }, // 12: t = i != 0 (the wrap keeps it nonzero)
            Uop::Jmpif { cond: 1, target: 3 }, // 13: the back edge
            Uop::Ret { src: 7 },              // 14: reached past the wrap
        ],
    )
    .expect("valid function")
}

/// The bounded twin: the same body, exiting at 200 iterations with the
/// fold (690: the joins' digit counts growing at 10 and 100).
fn str_loop_bounded() -> Function {
    Function::new(
        "str_loop_bounded",
        layout(
            &[
                I64,  // 0: i
                Bool, // 1: t
                I64,  // 2: zero
                I64,  // 3: one
                Ref,  // 4: lit
                Ref,  // 5: word
                Ref,  // 6: part
                I64,  // 7: acc
                I64,  // 8: bound
                Raw,  // 9: o0
            ],
            0,
            1,
        ),
        vec![
            Constant::I64(1),              // 0: one
            Constant::I64(0),              // 1: zero
            Constant::Str("#".to_owned()), // 2
            Constant::FuncRef {
                key: FuncRefKey::Native("builtin".to_owned()),
                func: ds_vm::abi::native::BUILTIN_STR_INT,
            }, // 3
            Constant::FuncRef {
                key: FuncRefKey::Native("builtin".to_owned()),
                func: ds_vm::abi::native::BUILTIN_STR_BYTE_LEN,
            }, // 4
            Constant::I64(200),            // 5: the bound
        ],
        vec![
            Uop::Funcf { frame_slots: 10 },   // 0
            Uop::Kimm { dst: 2, kidx: k(1) }, // 1: zero
            Uop::Kimm { dst: 3, kidx: k(0) }, // 2: one
            Uop::Kimm { dst: 8, kidx: k(5) }, // 3: the bound
            Uop::LeI64 {
                dst: 1,
                lhs: 8,
                rhs: 0,
            }, // 4: head: t = bound <= i (the exit test)
            Uop::Jmpif {
                cond: 1,
                target: 16,
            }, // 5: exit, the fold
            Uop::KstrBorrow { dst: 4, kidx: k(2) }, // 6
            Uop::Mov { dst: 9, src: 0 },      // 7: stage the counter
            Uop::Call {
                callee: k(3),
                nargs: 1,
            }, // 8: str_int(i)
            Uop::Mov { dst: 5, src: 9 },      // 9: the word
            Uop::StrCat {
                dst: 6,
                lhs: 4,
                rhs: 5,
            }, // 10: the join
            Uop::Mov { dst: 9, src: 6 },      // 11: stage the join
            Uop::Call {
                callee: k(4),
                nargs: 1,
            }, // 12: byte_len
            Uop::WrapAddI64 {
                dst: 7,
                lhs: 7,
                rhs: 9,
            }, // 13: acc += len
            Uop::WrapAddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 14: i += 1
            Uop::Jmp { target: 4 },           // 15: the back edge
            Uop::Ret { src: 7 },              // 16
        ],
    )
    .expect("valid function")
}

/// A spawned child's first dispatch consults its entry page: the loop's
/// back edges leave the interpreted dispatch (the sampling histogram
/// empties) and the answer stays tier 1's. The loop's 200 taken back
/// edges sit under one stop-door window, so the door never samples and
/// the emptiness stays the dispatch-residency proof.
#[test]
fn a_spawned_child_entry_answers_tier1_and_the_loop_leaves_the_dispatch() {
    let program = |vm: &mut Vm| -> FrameAnswer {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "spin", &[Value::I64(200)])
            .expect("spawn");
        match vm.join_nursery(n).expect("the join joins") {
            JoinOutcome::Joined(spans) => spans.into_iter().next().expect("the child answers"),
            outcome @ JoinOutcome::Failed(_) => panic!("the child completes: {outcome:?}"),
        }
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(spawn_module()).expect("module installs");
    off.arm_sampling(1);
    let off_answer = program(&mut off);
    let off_samples = off.sampling_report();
    assert!(
        !off_samples.is_empty(),
        "the interpreted loop takes sampled back edges"
    );

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(spawn_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let flipped = version.functions()[0].entry.tier();
    assert_eq!(flipped, Tier::Compiled, "the child entry's page flips");
    assert!(version.word1(0).is_some(), "the facts row stands");
    on.arm_sampling(1);
    let on_answer = program(&mut on);
    assert_eq!(
        on.sampling_report(),
        Vec::new(),
        "the loop's back edges ran in the page: no sampled dispatch"
    );
    assert_eq!(on_answer, off_answer);
    assert_eq!(on_answer, FrameAnswer::one(Value::I64(2200)));
}

/// A page-resident loop spanning whole door windows samples from the
/// door: the histogram rows name the back edge's own position (the
/// shim argument pair's pc/fn, the context's version) and carry the
/// window's edge volume, so the weights agree with the interpreted
/// run — a loop whose taken back edges are a whole window multiple
/// (spin(8192): 8192 back edges, exactly two stop-door windows)
/// accrues the identical histogram both tiers, byte for byte.
#[test]
fn a_page_resident_loop_samples_the_door_rows_at_the_interpreted_weight() {
    let program = |vm: &mut Vm| -> FrameAnswer {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "spin", &[Value::I64(8192)])
            .expect("spawn");
        match vm.join_nursery(n).expect("the join joins") {
            JoinOutcome::Joined(spans) => spans.into_iter().next().expect("the child answers"),
            outcome @ JoinOutcome::Failed(_) => panic!("the child completes: {outcome:?}"),
        }
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(spawn_module()).expect("module installs");
    off.arm_sampling(1);
    let off_answer = program(&mut off);
    let off_report = off.sampling_report();
    assert!(
        !off_report.is_empty(),
        "the interpreted loop takes sampled back edges"
    );

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(spawn_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let flipped = version.functions()[0].entry.tier();
    assert_eq!(flipped, Tier::Compiled, "the child entry's page flips");
    on.arm_sampling(1);
    let on_answer = program(&mut on);
    assert_eq!(on_answer, off_answer, "the loop answers tier 1");
    assert_eq!(
        on.sampling_report(),
        off_report,
        "the door's sampling rows name the same positions at the same weight"
    );
    assert_eq!(on_answer, FrameAnswer::one(Value::I64(90112)));
}

/// `hop()`: borrows the module pool's two strings and answers their
/// equality — the KstrBorrow-holding hop-callee the version-wide pool
/// serves.
fn hop() -> Function {
    Function::new(
        "hop",
        layout(&[Ref, Ref, Bool], 0, 0),
        vec![
            Constant::Str("ab".to_owned()), // 0
            Constant::Str("ab".to_owned()), // 1
        ],
        vec![
            Uop::Funcf { frame_slots: 3 },          // 0
            Uop::KstrBorrow { dst: 0, kidx: k(0) }, // 1
            Uop::KstrBorrow { dst: 1, kidx: k(1) }, // 2
            Uop::EqStr {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 3: T
            Uop::Ret { src: 2 },                    // 4
        ],
    )
    .expect("valid function")
}

/// `str_hop(n)`: calls `hop()` once per iteration while `i > 0`, folding
/// one per true answer — the loop lives in the child's own page, whose
/// every iteration hops to the borrow-holding callee. The answer `n`.
fn str_hop() -> Function {
    Function::new(
        "str_hop",
        layout(&[I64, Bool, I64, I64, I64, I64, Bool], 1, 1),
        vec![
            Constant::FuncRef {
                key: FuncRefKey::Dep(0), // the enclosing module: hop, table index 0
                func: 0,
            }, // 0
            Constant::I64(1), // 1: one
            Constant::I64(0), // 2: zero
        ],
        vec![
            Uop::Funcf { frame_slots: 7 },    // 0
            Uop::Kimm { dst: 4, kidx: k(1) }, // 1: one
            Uop::Kimm { dst: 5, kidx: k(2) }, // 2: zero
            Uop::Mov { dst: 3, src: 0 },      // 3: i = n
            Uop::Kimm { dst: 2, kidx: k(2) }, // 4: r = 0
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // 5: hop() -> Bool at the overlay
            Uop::JmpifNot {
                cond: 6,
                target: 11,
            }, // 6: a false hop ends the fold
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 4,
            }, // 7: r += one
            Uop::WrapSubI64 {
                dst: 3,
                lhs: 3,
                rhs: 4,
            }, // 8: i -= 1
            Uop::LtI64 {
                dst: 1,
                lhs: 5,
                rhs: 3,
            }, // 9: t = 0 < i
            Uop::Jmpif { cond: 1, target: 5 }, // 10: the back edge
            Uop::Ret { src: 2 },              // 11
        ],
    )
    .expect("valid function")
}

/// The hop module: the borrow callee, then the hopping main.
fn hop_module() -> Module {
    Module::new("ef", TargetClass::Bytecode, Hash128::compute(b"hop entry"))
        .with_function(hop())
        .with_function(str_hop())
}

/// A string-hopping main flips through the entry seam: the page calls the
/// KstrBorrow-holding `hop` every iteration — the borrowed loads read the
/// version-wide pool through the forwarded context, the shape that red
/// `PoolKind` while the context carried the entered function's pool — and
/// the loop's back edges leave the interpreted dispatch. The answer stays
/// tier 1's. The 200 taken back edges sit under one stop-door window, so
/// the emptiness stays the dispatch-residency proof.
#[test]
fn a_string_hopping_entry_answers_tier1_and_the_hop_leaves_the_dispatch() {
    let program = |vm: &mut Vm| -> FrameAnswer {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "str_hop", &[Value::I64(200)])
            .expect("spawn");
        match vm.join_nursery(n).expect("the join joins") {
            JoinOutcome::Joined(spans) => spans.into_iter().next().expect("the child answers"),
            outcome @ JoinOutcome::Failed(_) => panic!("the child completes: {outcome:?}"),
        }
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(hop_module()).expect("module installs");
    off.arm_sampling(1);
    let off_answer = program(&mut off);
    assert!(
        !off.sampling_report().is_empty(),
        "the interpreted loop takes sampled back edges"
    );

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(hop_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let tier_of = |name: &str| {
        version
            .functions()
            .iter()
            .find(|f| f.name == name)
            .expect("the fixture function is in the table")
            .entry
            .tier()
    };
    assert_eq!(tier_of("str_hop"), Tier::Compiled, "the hopping main flips");
    assert_eq!(tier_of("hop"), Tier::Compiled, "the borrow callee flips");
    on.arm_sampling(1);
    let on_answer = program(&mut on);
    assert!(
        on.sampling_report().is_empty(),
        "the hopping loop ran in the page: no sampled dispatch"
    );
    assert_eq!(on_answer, off_answer, "the hopping entry answers tier 1");
    assert_eq!(on_answer, FrameAnswer::one(Value::I64(200)));
}

/// A callable-defaulted closure staged into a `Fn` entry parameter: the
/// raw word cannot carry the shape, so the dynamic call site keeps the
/// body the interpreter's (the writer's mint gate — the trip shim's
/// nibble decodes by the static kind alone) and tier 1's own CALLS
/// dispatch answers the call by the word's runtime kind.
#[test]
fn a_ref_into_fn_entry_falls_through() {
    let program = |vm: &mut Vm| -> FrameAnswer {
        let mkk = vm.run("ef", "mkk", &[]).expect("the factory answers");
        let word = mkk.as_slice()[0];
        let Value::Ref(_) = word else {
            panic!("the factory answers the closure word: {word:?}")
        };
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "apply", &[word, Value::I64(5)])
            .expect("spawn");
        match vm.join_nursery(n).expect("the join joins") {
            JoinOutcome::Joined(spans) => spans.into_iter().next().expect("the child answers"),
            outcome @ JoinOutcome::Failed(_) => panic!("the child completes: {outcome:?}"),
        }
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(ref_into_fn_module())
        .expect("module installs");
    let off_answer = program(&mut off);
    assert_eq!(off_answer, FrameAnswer::one(Value::I64(6)));

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(ref_into_fn_module())
        .expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let tier_of = |name: &str| {
        version
            .functions()
            .iter()
            .find(|f| f.name == name)
            .expect("the fixture function is in the table")
            .entry
            .tier()
    };
    assert_eq!(
        tier_of("apply"),
        Tier::Interpreted,
        "the callable site's page keeps the interpreter: its staged callee word's runtime          shape the body cannot prove"
    );
    let on_answer = program(&mut on);
    assert_eq!(on_answer, off_answer, "the fall-through answers tier 1");
}

/// A page-resident loop answers the batch pump's stop door: the trapped
/// sibling raises every cargo's stop bit, the looper's page parks
/// Preempted at its next stop-door window (the interpreted back edge
/// never runs — its body is page-resident), and the batch resolves to the
/// first failure exactly the interpreted ride's shape.
#[test]
fn a_spawned_entry_parks_at_the_cargo_ride_end_and_the_batch_resolves() {
    let program = |vm: &mut Vm| -> (Vec<ChildOutcome>, NurseryId) {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "div_zero", &[]).expect("spawn");
        let looper = vm
            .spawn_fiber_in(n, "ef", "loop_forever", &[])
            .expect("spawn");
        vm.spawn_fiber_in(n, "ef", "plain", &[Value::I64(7)])
            .expect("spawn");
        let started = Instant::now();
        let outcome = match vm.join_nursery(n).expect("the join resolves") {
            JoinOutcome::Failed(outcomes) => outcomes,
            outcome @ JoinOutcome::Joined(_) => panic!("the batch fails: {outcome:?}"),
        };
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the pump bounds the trapped batch: {:?}",
            started.elapsed()
        );
        assert_eq!(vm.fiber_state(looper), Some(FiberState::Dead));
        assert_eq!(vm.nursery_cancelled(n), Some(true), "the flag stays up");
        (outcome, n)
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.enable_multithread_executor();
    off.install_dsmod(batch_module()).expect("module installs");
    let (off_outcomes, _) = program(&mut off);

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_multithread_executor();
    on.enable_tier2();
    let row = on.install_dsmod(batch_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let flipped = version.functions()[1].entry.tier();
    assert_eq!(flipped, Tier::Compiled, "the looper's page flips");
    let (on_outcomes, batch_nursery) = program(&mut on);
    assert_eq!(
        on.worker_owned_drives(),
        3,
        "the whole frame rode one batch"
    );
    assert_eq!(on_outcomes, off_outcomes);
    assert_eq!(on_outcomes, vec![
        ChildOutcome::Trapped(Trap::DivideByZero),
        ChildOutcome::Cancelled,
        ChildOutcome::Completed(FrameAnswer::one(Value::I64(7))),
    ]);
    let _ = batch_nursery;
}

/// The arena-bracket looper answers the same ride-end stop through the
/// relaxed edge carry: its page flips (the loop carries the designated
/// concat's slot version across its back edge, the restore reclaims
/// before the terminator, and no admitted read observes the stale word),
/// the trapped sibling cuts the ride at the back edge's stop door, the
/// parked frame holds the dead raw word tier 1's frame holds, and the
/// batch resolves to the interpreted ride's outcomes.
#[test]
fn an_arena_bracket_loop_parks_at_the_cargo_ride_end_identically() {
    let program = |vm: &mut Vm| -> Vec<ChildOutcome> {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "div_zero", &[]).expect("spawn");
        let looper = vm
            .spawn_fiber_in(n, "ef", "arena_loop", &[])
            .expect("spawn");
        vm.spawn_fiber_in(n, "ef", "plain", &[Value::I64(7)])
            .expect("spawn");
        let started = Instant::now();
        let outcome = match vm.join_nursery(n).expect("the join resolves") {
            JoinOutcome::Failed(outcomes) => outcomes,
            outcome @ JoinOutcome::Joined(_) => panic!("the batch fails: {outcome:?}"),
        };
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the pump bounds the trapped batch: {:?}",
            started.elapsed()
        );
        assert_eq!(vm.fiber_state(looper), Some(FiberState::Dead));
        outcome
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.enable_multithread_executor();
    off.install_dsmod(batch_module()).expect("module installs");
    let off_outcomes = program(&mut off);

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_multithread_executor();
    on.enable_tier2();
    let row = on.install_dsmod(batch_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let tier_of = |name: &str| {
        version
            .functions()
            .iter()
            .find(|f| f.name == name)
            .expect("the fixture function is in the table")
            .entry
            .tier()
    };
    if version.word1(5).is_some() {
        assert_eq!(
            tier_of("arena_loop"),
            Tier::Compiled,
            "the arena-bracket looper's page flips"
        );
    }
    let on_outcomes = program(&mut on);
    assert_eq!(on_outcomes, off_outcomes, "the park answers tier 1");
    assert_eq!(on_outcomes, vec![
        ChildOutcome::Trapped(Trap::DivideByZero),
        ChildOutcome::Cancelled,
        ChildOutcome::Completed(FrameAnswer::one(Value::I64(7))),
    ]);
}

/// The host's shutdown door standing cuts a page-resident child at the
/// interpreted sentinel: the raised flag rides `cancel_requested`'s
/// shutdown half, so the page's stop-door window answers the cut the
/// interpreted back edge does — the dispatch hook's Cancel arm hands the
/// fiber to `cancel_current`, the join resolves the same cancellation,
/// and both tiers answer the same outcome vector.
#[test]
fn a_shutdown_standing_cuts_the_entry_page_at_the_interpreted_sentinel() {
    let program = |vm: &mut Vm| -> Vec<ChildOutcome> {
        vm.set_shutdown_flag(Arc::new(AtomicBool::new(true)));
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "loop_forever", &[])
            .expect("spawn");
        vm.spawn_fiber_in(n, "ef", "plain", &[Value::I64(7)])
            .expect("spawn");
        match vm.join_nursery(n).expect("the join resolves") {
            JoinOutcome::Failed(outcomes) => outcomes,
            outcome @ JoinOutcome::Joined(_) => panic!("the cut fails the batch: {outcome:?}"),
        }
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(batch_module()).expect("module installs");
    let off_outcomes = program(&mut off);
    assert!(
        off.shutdown_observed(),
        "the interpreted cut latches the door"
    );

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(batch_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let flipped = version.functions()[1].entry.tier();
    assert_eq!(flipped, Tier::Compiled, "the looper's page flips");
    let on_outcomes = program(&mut on);
    assert_eq!(on_outcomes, off_outcomes, "the cut answers tier 1");
    assert_eq!(on_outcomes, vec![
        ChildOutcome::Cancelled,
        ChildOutcome::Completed(FrameAnswer::one(Value::I64(7))),
    ]);
}

/// The str-building loop's bounded drive answers the entry seam: the
/// child's page flips, the rows' calls ride the page across every back
/// edge, and both tiers answer the same fold — 200 two-char joins, 400.
#[test]
fn a_str_building_loop_child_answers_identically_through_the_entry() {
    let program = |vm: &mut Vm| -> FrameAnswer {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "str_loop_bounded", &[])
            .expect("spawn");
        match vm.join_nursery(n).expect("the join joins") {
            JoinOutcome::Joined(spans) => spans.into_iter().next().expect("the child answers"),
            outcome @ JoinOutcome::Failed(_) => panic!("the child completes: {outcome:?}"),
        }
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(batch_module()).expect("module installs");
    let off_answer = program(&mut off);

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(batch_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let tier_of = |name: &str| {
        version
            .functions()
            .iter()
            .find(|f| f.name == name)
            .expect("the fixture function is in the table")
            .entry
            .tier()
    };
    if version.word1(3).is_some() {
        assert_eq!(
            tier_of("str_loop_bounded"),
            Tier::Compiled,
            "the str-building loop's page flips"
        );
    }
    let on_answer = program(&mut on);
    assert_eq!(
        on_answer, off_answer,
        "the str-building loop answers tier 1"
    );
    // 200 iterations (i in 0..=199): ten two-char joins, ninety
    // three-char ones, a hundred four-char ones
    assert_eq!(on_answer, FrameAnswer::one(Value::I64(690)));
}

/// The str-building loop's ride-end park: the trapped sibling raises
/// every cargo's stop bit, the looper's page parks at its next
/// stop-door window mid-build, and the batch resolves to the first
/// failure exactly the interpreted ride's shape — the rows' calls and
/// fresh claims having run inside the page the whole way.
#[test]
fn a_str_building_loop_parks_at_the_cargo_ride_end_identically() {
    let program = |vm: &mut Vm| -> Vec<ChildOutcome> {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "div_zero", &[]).expect("spawn");
        let looper = vm.spawn_fiber_in(n, "ef", "str_loop", &[]).expect("spawn");
        vm.spawn_fiber_in(n, "ef", "plain", &[Value::I64(7)])
            .expect("spawn");
        let started = Instant::now();
        let outcome = match vm.join_nursery(n).expect("the join resolves") {
            JoinOutcome::Failed(outcomes) => outcomes,
            outcome @ JoinOutcome::Joined(_) => panic!("the batch fails: {outcome:?}"),
        };
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the pump bounds the trapped batch: {:?}",
            started.elapsed()
        );
        assert_eq!(vm.fiber_state(looper), Some(FiberState::Dead));
        outcome
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.enable_multithread_executor();
    off.install_dsmod(batch_module()).expect("module installs");
    let off_outcomes = program(&mut off);

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_multithread_executor();
    on.enable_tier2();
    let row = on.install_dsmod(batch_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let tier_of = |name: &str| {
        version
            .functions()
            .iter()
            .find(|f| f.name == name)
            .expect("the fixture function is in the table")
            .entry
            .tier()
    };
    if version.word1(3).is_some() {
        assert_eq!(
            tier_of("str_loop"),
            Tier::Compiled,
            "the str-building looper's page flips"
        );
    }
    let on_outcomes = program(&mut on);
    assert_eq!(on_outcomes, off_outcomes, "the park answers tier 1");
    assert_eq!(on_outcomes, vec![
        ChildOutcome::Trapped(Trap::DivideByZero),
        ChildOutcome::Cancelled,
        ChildOutcome::Completed(FrameAnswer::one(Value::I64(7))),
    ]);
}

/// The dev host's suspension request parks a page-resident child exactly
/// where tier 1 parks: the armed request ends the child's first drive
/// with the bare bounce tag — the entry seam's ride-end park at the
/// first stop-door window, the interpreted twin at its own back edge —
/// the fiber sits Preempted, and the disarmed resume completes the body
/// whole to the same answer.
#[test]
fn a_suspension_request_parks_the_page_resident_child_identically() {
    let program = |vm: &mut Vm| -> (FrameAnswer, FrameAnswer) {
        let fiber = vm
            .spawn_fiber("ef", "spin", &[Value::I64(20_000)])
            .expect("spawn the looper");
        vm.request_suspend(fiber);
        let parked = vm
            .resume_fiber(fiber, Value::I64(0))
            .expect("the drive parks");
        assert_eq!(vm.fiber_state(fiber), Some(FiberState::Preempted));
        let done = vm
            .resume_fiber(fiber, Value::I64(0))
            .expect("the resume completes");
        assert_eq!(vm.fiber_state(fiber), Some(FiberState::Dead));
        (parked, done)
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(spawn_module()).expect("module installs");
    let (off_parked, off_done) = program(&mut off);
    assert_eq!(off_parked, FrameAnswer::one(Value::Tag(PLATFORM_NONE)));

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(spawn_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let flipped = version.functions()[0].entry.tier();
    assert_eq!(flipped, Tier::Compiled, "the looper's page flips");
    let (on_parked, on_done) = program(&mut on);
    assert_eq!(on_parked, off_parked, "the park answers tier 1's tag");
    assert_eq!(on_done, off_done, "the resume answers tier 1");
    assert_eq!(on_done, FrameAnswer::one(Value::I64(220_000)));
}

/// A standing cancel outranks a standing suspension request: the raised
/// shutdown flag cuts the page-resident child through the door's cancel
/// arm, which sits ahead of the suspension check (the interpreted
/// cadence's own order), and both tiers resolve the batch to the same
/// cut — the request never masks the cut.
#[test]
fn a_standing_cancel_outranks_a_standing_suspension_request() {
    let program = |vm: &mut Vm| -> Vec<ChildOutcome> {
        vm.set_shutdown_flag(Arc::new(AtomicBool::new(true)));
        let n = vm.open_root_nursery();
        let looper = vm
            .spawn_fiber_in(n, "ef", "loop_forever", &[])
            .expect("spawn");
        vm.request_suspend(looper);
        vm.spawn_fiber_in(n, "ef", "plain", &[Value::I64(7)])
            .expect("spawn");
        match vm.join_nursery(n).expect("the join resolves") {
            JoinOutcome::Failed(outcomes) => outcomes,
            outcome @ JoinOutcome::Joined(_) => panic!("the cut fails the batch: {outcome:?}"),
        }
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(batch_module()).expect("module installs");
    let off_outcomes = program(&mut off);

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(batch_module()).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let flipped = version.functions()[1].entry.tier();
    assert_eq!(flipped, Tier::Compiled, "the looper's page flips");
    let on_outcomes = program(&mut on);
    assert_eq!(
        on_outcomes, off_outcomes,
        "the cut outranks the request in both tiers"
    );
    assert_eq!(on_outcomes, vec![
        ChildOutcome::Cancelled,
        ChildOutcome::Completed(FrameAnswer::one(Value::I64(7))),
    ]);
}

/// The ride-end park's batch-resolution face: the host's requested park
/// leaves the looper Preempted (the entry seam's park at pc 0 with the
/// guard re-armed, the interpreted twin at its first branch with the
/// skip marker), and the join sweep over [the parked looper, plain]
/// resolves the park through the sweep bottom — the preempted encounter
/// yields to the bottom, whose bounded pass runs without blocking and
/// whose marker turns the re-sweep's encounter into the delivery-less
/// resume, the restart completing the body whole — and the batch ledger
/// holds the completion beside the plain child's. The cut is not the
/// only batch face a parked sibling takes.
#[test]
fn a_suspension_ride_end_park_resolves_through_the_batch_sweep() {
    let plain = Function::new("plain", layout(&[I64], 1, 0), vec![], vec![
        Uop::Funcf { frame_slots: 1 },
        Uop::Ret { src: 0 },
    ])
    .expect("valid function");
    let module = Module::new(
        "ef",
        TargetClass::Bytecode,
        Hash128::compute(b"batch ride end resolution"),
    )
    .with_function(spin())
    .with_function(plain);
    let program = |vm: &mut Vm| -> JoinOutcome {
        let n = vm.open_root_nursery();
        let looper = vm
            .spawn_fiber_in(n, "ef", "spin", &[Value::I64(20_000)])
            .expect("spawn the looper");
        vm.spawn_fiber_in(n, "ef", "plain", &[Value::I64(7)])
            .expect("spawn the plain child");
        vm.request_suspend(looper);
        let parked = vm
            .resume_fiber(looper, Value::I64(0))
            .expect("the requested park rides");
        assert_eq!(parked, FrameAnswer::one(Value::Tag(PLATFORM_NONE)));
        assert_eq!(vm.fiber_state(looper), Some(FiberState::Preempted));
        vm.join_nursery(n).expect("the join resolves")
    };

    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(module.clone()).expect("module installs");
    let off_outcome = program(&mut off);

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on.install_dsmod(module).expect("module installs");
    let version = on.registry().version(row).expect("the row is live");
    let flipped = version.functions()[0].entry.tier();
    assert_eq!(flipped, Tier::Compiled, "the looper's page flips");
    let on_outcome = program(&mut on);
    assert_eq!(on_outcome, off_outcome, "the batch answers tier 1");
    assert_eq!(
        on_outcome,
        JoinOutcome::Joined(vec![
            FrameAnswer::one(Value::I64(220_000)),
            FrameAnswer::one(Value::I64(7)),
        ]),
        "the parked sibling's restart lands in the ledger"
    );
}
