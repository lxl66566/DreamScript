//! The fair OSR exit's pins: the eligibility-gated turn ceiling of an
//! entry-seam page. A page-resident looper under a contained drive ends
//! its turn at the door's own back edge — the spill run's live set in
//! the standing frame's slots, the resume mid-body interpreted — so the
//! drive owner's bounded pass fires what expired and a standing wait
//! never livelocks the looper (the whole-body restart class the ride-end
//! spellings carry). The pins are tier pairs: the interpreted cadence's
//! own fair arm parks at the same back edge and answers the same batch.
//!
//! The wheel-doored shapes gate on a reactor driver existing (the
//! sleeper's timer park is the standing wait): the rest of the file runs
//! everywhere, these ride the wheel.

use std::{
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
use ds_vm::{
    ChildOutcome, FiberState, FrameAnswer, JoinOutcome, ModuleRegistry, NurseryId, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, I64, Ref},
        Tier,
        uop::Uop,
    },
    platform::{Capability, OP_SLEEP, Platform, STD_NAME},
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn layout(slots: &[SlotType], params: usize, args: usize) -> FrameLayout {
    FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout")
}

/// The sleeper's nap: past every pin's work, inside the elapsed bound.
const NAP: i64 = 50_000_000;

/// Whether this host parks (a reactor driver exists): the wheel-doored
/// pins ride it, the file's rest runs everywhere.
fn parks() -> bool {
    ds_vm::reactor::platform_default().is_some()
}

/// `spin(n)`: `r = n; while i > 0 { r += 10; i -= 1 }` over `i = n` —
/// the answer `11*n`, the loop's back edges the door's face.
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

/// `loop_forever()`: the wrapped counter's unbounded loop — the body
/// never exits on its own.
fn loop_forever() -> Function {
    Function::new(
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
    .expect("valid function")
}

/// `plain(x)`: the instant completion.
fn plain() -> Function {
    Function::new("plain", layout(&[I64], 1, 0), vec![], vec![
        Uop::Funcf { frame_slots: 1 },
        Uop::Ret { src: 0 },
    ])
    .expect("valid function")
}

/// `div_zero()`: the immediate trap — the trap path raises the nursery's
/// cancel flag, the cut the parked looper meets at its next resume.
fn div_zero() -> Function {
    Function::new(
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
    .expect("valid function")
}

/// `sleeper()`: one timer park past every pin's work, then `7` — the
/// standing wait the turn ceiling reads, the wheel its expiry.
fn sleeper() -> Function {
    Function::new(
        "sleeper",
        layout(&[I64, I64, I64], 0, 1), // nanos seven o0
        vec![
            Constant::I64(NAP), // 0
            Constant::I64(7),   // 1
            Constant::FuncRef {
                key: FuncRefKey::Native(STD_NAME.to_owned()),
                func: OP_SLEEP,
            }, // 2
        ],
        vec![
            Uop::Funcf { frame_slots: 3 },    // 0
            Uop::Kimm { dst: 0, kidx: k(0) }, // 1: the nap
            Uop::Mov { dst: 2, src: 0 },      // 2: stage it
            Uop::Call {
                callee: k(2),
                nargs: 1,
            }, // 3: sleep — the unit word lands on the overlay
            Uop::Kimm { dst: 1, kidx: k(1) }, // 4: seven
            Uop::Ret { src: 1 },              // 5
        ],
    )
    .expect("valid function")
}

/// `arena_loop(n)`: a bounded bracketed concat — every iteration marks
/// the loop head, borrows the literal, concatenates into the fiber arena
/// (the designated concat), and rewinds at the restore before the back
/// edge. The answer `n`, the counter spilled live across every park.
fn arena_loop() -> Function {
    Function::new(
        "arena_loop",
        layout(
            &[
                I64,  // 0: n
                I64,  // 1: i
                Bool, // 2: t
                I64,  // 3: one
                I64,  // 4: the mark
                Ref,  // 5: lit
                Ref,  // 6: the arena word, dead raw across the edge
            ],
            1,
            0,
        ),
        vec![Constant::I64(1), Constant::Str("#".to_owned())],
        vec![
            Uop::Funcf { frame_slots: 7 },          // 0
            Uop::Kimm { dst: 3, kidx: k(0) },       // 1: one
            Uop::ArenaMark { dst: 4 },              // 2: the loop head
            Uop::KstrBorrow { dst: 5, kidx: k(1) }, // 3
            Uop::StrCatArena {
                dst: 6,
                lhs: 5,
                rhs: 5,
            }, // 4: the designated concat
            Uop::WrapAddI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            }, // 5: i += 1
            Uop::ArenaRestore { src: 4 },           // 6: the rewind before the edge
            Uop::NeqI64 {
                dst: 2,
                lhs: 1,
                rhs: 0,
            }, // 7: t = i != n
            Uop::Jmpif { cond: 2, target: 2 },      // 8: the back edge
            Uop::Ret { src: 1 },                    // 9: answers n
        ],
    )
    .expect("valid function")
}

fn fair_module() -> Module {
    Module::new(
        "ef",
        TargetClass::Bytecode,
        Hash128::compute(b"fair osr pins"),
    )
    .with_function(spin())
    .with_function(loop_forever())
    .with_function(plain())
    .with_function(div_zero())
    .with_function(sleeper())
    .with_function(arena_loop())
}

/// The two tiers' VMs: the std time platform installed (the sleeper's
/// sleep resolves), the reactor when this host parks one.
fn vm_of(tier2: bool) -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install_platform(Platform::new(STD_NAME, &[Capability::Time]));
    let mut vm = Vm::new(reg);
    if tier2 {
        vm.enable_tier2();
    }
    if let Some(reactor) = ds_vm::reactor::platform_default() {
        vm.install_reactor(reactor);
    }
    vm
}

fn tier_of(vm: &Vm, row: ds_vm::VersionIdx, name: &str) -> Tier {
    let version = vm
        .registry()
        .version(row)
        .expect("the module's row is live");
    version
        .functions()
        .iter()
        .find(|f| f.name == name)
        .expect("the fixture function is in the table")
        .entry
        .tier()
}

/// P1, the livelock killer: a nursery of [the sleeper driven first (its
/// timer the standing wait), the loop_forever child whose page flips,
/// and the trapping third] resolves — the looper's page hands the turn
/// to the interpreted cadence at its first stop-door window, the owner's
/// bounded pass runs, the trap raises the cancel flag, and the parked
/// looper cuts at its next resume. Bounded by the parked turn and the
/// sleeper's nap, never by the looper's length: without the exit the
/// page monopolizes the drive step and the third child never runs.
#[test]
fn a_page_resident_looper_yields_the_owners_pass_and_the_batch_resolves() {
    if !parks() {
        return;
    }
    let program = |vm: &mut Vm| -> (Vec<ChildOutcome>, NurseryId, Duration) {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "sleeper", &[]).expect("spawn");
        let looper = vm
            .spawn_fiber_in(n, "ef", "loop_forever", &[])
            .expect("spawn");
        vm.spawn_fiber_in(n, "ef", "div_zero", &[]).expect("spawn");
        let started = Instant::now();
        let outcome = match vm.join_nursery(n).expect("the join resolves") {
            JoinOutcome::Failed(outcomes) => outcomes,
            outcome @ JoinOutcome::Joined(_) => panic!("the trap fails the batch: {outcome:?}"),
        };
        assert_eq!(
            vm.fiber_state(looper),
            Some(FiberState::Dead),
            "the parked looper cuts at its resume"
        );
        (outcome, n, started.elapsed())
    };

    let mut off = vm_of(false);
    off.install_dsmod(fair_module()).expect("module installs");
    let (off_outcomes, _, off_elapsed) = program(&mut off);
    assert!(
        off_elapsed < Duration::from_secs(10),
        "the interpreted ceiling bounds the batch: {off_elapsed:?}"
    );

    let mut on = vm_of(true);
    let row = on.install_dsmod(fair_module()).expect("module installs");
    assert_eq!(
        tier_of(&on, row, "loop_forever"),
        Tier::Compiled,
        "the looper's page flips"
    );
    let (on_outcomes, n_on, on_elapsed) = program(&mut on);
    assert!(
        on_elapsed < Duration::from_secs(10),
        "the OSR exit bounds the batch: {on_elapsed:?}"
    );
    assert_eq!(on_outcomes, off_outcomes, "the batch answers tier 1");
    // the trap's cancel takes the parked sleeper with the looper (the
    // first failure cancels siblings, the parked ones at their next
    // sweep), the trap riding the ledger third
    assert_eq!(on_outcomes, vec![
        ChildOutcome::Cancelled,
        ChildOutcome::Cancelled,
        ChildOutcome::Trapped(Trap::DivideByZero),
    ]);
    assert_eq!(on.nursery_cancelled(n_on), Some(true), "the flag stays up");
}

/// P2, the resolution leg: the same shape with the bounded looper —
/// `spin(20000)` parks at its first window (the sleeper's wait stands),
/// resumes mid-body interpreted, and completes tier 1's answer; the
/// batch joins [7, 220000, 7] identically both tiers.
#[test]
fn a_bounded_looper_osr_exits_and_the_batch_answers_identically() {
    if !parks() {
        return;
    }
    let program = |vm: &mut Vm| -> JoinOutcome {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "sleeper", &[]).expect("spawn");
        vm.spawn_fiber_in(n, "ef", "spin", &[Value::I64(20_000)])
            .expect("spawn");
        vm.spawn_fiber_in(n, "ef", "plain", &[Value::I64(7)])
            .expect("spawn");
        let started = Instant::now();
        let outcome = vm.join_nursery(n).expect("the join joins");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the nap bounds the join: {:?}",
            started.elapsed()
        );
        outcome
    };

    let mut off = vm_of(false);
    off.install_dsmod(fair_module()).expect("module installs");
    let off_outcome = program(&mut off);

    let mut on = vm_of(true);
    let row = on.install_dsmod(fair_module()).expect("module installs");
    assert_eq!(
        tier_of(&on, row, "spin"),
        Tier::Compiled,
        "the looper's page flips"
    );
    let on_outcome = program(&mut on);
    assert_eq!(on_outcome, off_outcome, "the batch answers tier 1");
    assert_eq!(
        on_outcome,
        JoinOutcome::Joined(vec![
            FrameAnswer::one(Value::I64(7)),
            FrameAnswer::one(Value::I64(220_000)),
            FrameAnswer::one(Value::I64(7)),
        ]),
        "the OSR-exited looper's answer lands in the ledger"
    );
}

/// P3, the rank leg: a standing shutdown outranks the fair exit — the
/// door's fair arm skips under the cut (the interpreted cadence's own
/// order), the cancel arm cuts the looper at its first window, and both
/// tiers resolve the batch the same. The ceiling never masks the cut;
/// the parked sleeper rides the same standing cut.
#[test]
fn a_standing_shutdown_outranks_the_fair_exit_and_cuts_both_tiers() {
    if !parks() {
        return;
    }
    let program = |vm: &mut Vm| -> Vec<ChildOutcome> {
        vm.set_shutdown_flag(Arc::new(AtomicBool::new(true)));
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "sleeper", &[]).expect("spawn");
        let looper = vm
            .spawn_fiber_in(n, "ef", "loop_forever", &[])
            .expect("spawn");
        vm.spawn_fiber_in(n, "ef", "plain", &[Value::I64(7)])
            .expect("spawn");
        let outcome = match vm.join_nursery(n).expect("the join resolves") {
            JoinOutcome::Failed(outcomes) => outcomes,
            outcome @ JoinOutcome::Joined(_) => panic!("the cut fails the batch: {outcome:?}"),
        };
        assert_eq!(vm.fiber_state(looper), Some(FiberState::Dead));
        outcome
    };

    let mut off = vm_of(false);
    off.install_dsmod(fair_module()).expect("module installs");
    let off_outcomes = program(&mut off);

    let mut on = vm_of(true);
    let row = on.install_dsmod(fair_module()).expect("module installs");
    assert_eq!(
        tier_of(&on, row, "loop_forever"),
        Tier::Compiled,
        "the looper's page flips"
    );
    let on_outcomes = program(&mut on);
    assert_eq!(
        on_outcomes, off_outcomes,
        "the cut outranks the ceiling in both tiers"
    );
    // the standing cut takes the parked sleeper too (the parked
    // siblings' cut under the standing discipline, both tiers), the
    // plain child lands its answer
    assert_eq!(on_outcomes, vec![
        ChildOutcome::Cancelled,
        ChildOutcome::Cancelled,
        ChildOutcome::Completed(FrameAnswer::one(Value::I64(7))),
    ]);
}

/// P5, the arena leg: a bracketed arena-concat looper OSR-exits — the
/// door sits behind the restore, the cursor at the loop-head mark, the
/// resumed interpreted iteration re-marks at the head — and answers
/// tier 1, the batch joining [7, n] identically both tiers.
#[test]
fn an_arena_bracket_looper_osr_exits_and_answers_identically() {
    if !parks() {
        return;
    }
    let program = |vm: &mut Vm| -> JoinOutcome {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "ef", "sleeper", &[]).expect("spawn");
        vm.spawn_fiber_in(n, "ef", "arena_loop", &[Value::I64(20_000)])
            .expect("spawn");
        vm.join_nursery(n).expect("the join joins")
    };

    let mut off = vm_of(false);
    off.install_dsmod(fair_module()).expect("module installs");
    let off_outcome = program(&mut off);

    let mut on = vm_of(true);
    let row = on.install_dsmod(fair_module()).expect("module installs");
    assert_eq!(
        tier_of(&on, row, "arena_loop"),
        Tier::Compiled,
        "the looper's page flips"
    );
    let on_outcome = program(&mut on);
    assert_eq!(on_outcome, off_outcome, "the batch answers tier 1");
    assert_eq!(
        on_outcome,
        JoinOutcome::Joined(vec![
            FrameAnswer::one(Value::I64(7)),
            FrameAnswer::one(Value::I64(20_000)),
        ]),
        "the bracketed looper's answer lands in the ledger"
    );
}
