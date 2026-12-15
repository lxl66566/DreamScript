//! The compiled page's back-edge stop door over the tier pairs: a loop
//! resident in one page runs none of the interpreter's cadence, so every
//! pasted back edge ticks a counted door and, at its threshold, hands the
//! edge to the interpreter's own observation — the full quanta door
//! family and the fuel and heap charge — and the stop disciplines surface
//! exactly where the interpreted cadence's do. The pins run tier pairs:
//! the interpreted twin stops at its own door, the compiled twin at the
//! back-edge door's observation exit; both stop and agree on the outcome,
//! not the tick count.
//!
//! The door's own cost, named for the overhead pin: per taken back edge,
//! one volatile increment and one equality compare (the increment stores,
//! the counter word's neighbors change under the compiler, so the count
//! never rides a register across the loop body anyway); per
//! [`ds_abi::word1::STOP_DOOR_QUANTA`] edges, one shim call carrying the
//! whole door family — deadline poll walk, shutdown reads, interrupt and
//! cargo loads, the fuel and heap charge. Against a compiled edge's own
//! body the per-edge cost is two memory ops and a branch, noise; the
//! observation divides by the same count.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
use ds_vm::{
    FIBER_ROOT, FrameAnswer, ModuleRegistry, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, I64, Raw, Ref},
        uop::Uop,
    },
    native::{BUILTIN_MODULE, BUILTIN_TIMEOUT, PLATFORM_IO_TIMED_OUT, builtin_module},
    platform::{Capability, Platform},
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

/// A pool word naming a function of the module being built.
fn self_ref(func: u32) -> Constant {
    Constant::FuncRef {
        key: FuncRefKey::Dep(0),
        func,
    }
}

/// The timeout row's pool word: the call site's solved answer span — the
/// deadline's failure tag, the one word the wrapper returns — beside the
/// row index the lowering resolves.
fn timeout_call() -> Constant {
    Constant::NativeCall {
        key: FuncRefKey::Native(BUILTIN_MODULE.to_owned()),
        func: BUILTIN_TIMEOUT,
        answer: vec![SlotType::Tag],
    }
}

fn def(
    name: &str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    pool: Vec<Constant>,
    body: &[Uop],
) -> Function {
    Function::new(
        name,
        FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool,
        body.iter().copied(),
    )
    .expect("fixture record builds")
}

/// `spin`: loop { } — the pure scalar shape the writer covers whole, one
/// taken back edge per iteration and no other op. The never-taken exit
/// exists for the answer path the lowering demands of every body; the
/// interrupt, fuel, and deadline doors are the only exits the drive ever
/// takes.
fn spin() -> Function {
    def("loop", &[Bool], 0, 0, vec![Constant::Bool(false)], &[
        Uop::Funcf { frame_slots: 1 },      // 0
        Uop::Kconst { dst: 0, kidx: k(0) }, // 1: the loop head
        Uop::Jmpif { cond: 0, target: 4 },  // 2: the never-taken exit
        Uop::Jmp { target: 1 },             // 3: the back edge
        Uop::Ret { src: 0 },                // 4: the answer path
    ])
}

/// The self tail spinner: one self tail transfer per iteration — no
/// backward branch anywhere, the hop itself the edge, and no entry runs
/// between hops to reset anything. Its pool word names its own index,
/// and the dead Ret past the hop is the answer path the lowering demands.
fn tspin(index: u32) -> Function {
    def("tspin", &[I64], 0, 1, vec![self_ref(index)], &[
        Uop::Funcf { frame_slots: 1 }, // 0
        Uop::Callt {
            callee: k(0),
            nargs: 0,
        }, // 1: the hop
        Uop::Ret { src: 0 },           // 2: dead, the answer path
    ])
}

/// An interpreted twin frame: the entry function's own body always
/// decodes interpreted — the tier switch flips call sites, not the
/// drive's decoder — and the writer refuses a Halt body, so the caller
/// keeps its descriptor in either tier. The one slot is the outgoing
/// argument area: a callee's answer overlays its first word, so the slot
/// is typed as the callee's answer and the trailing Halt reads it back.
fn caller_of(index: u32, name: &str, answer: SlotType) -> Function {
    def(name, &[answer], 0, 1, vec![self_ref(index)], &[
        Uop::Funcf { frame_slots: 1 },
        Uop::Call {
            callee: k(0),
            nargs: 0,
        },
        Uop::Halt { slot: 0 },
    ])
}

/// The finite loop's interpreted caller: the one slot is the outgoing-arg
/// word the callee's answer overlays, and the entry Halt reads it back, so
/// both tiers answer through the same caller frame — the writer refuses
/// the Halt body, keeping the caller interpreted in either tier.
fn count_caller() -> Function {
    def("run_count", &[I64], 0, 1, vec![self_ref(7)], &[
        Uop::Funcf { frame_slots: 1 },
        Uop::Call {
            callee: k(0),
            nargs: 0,
        }, // 0: the page or the twin
        Uop::Halt { slot: 0 }, // 1: the overlaid answer
    ])
}

/// `acc = "a" ^ "b"; loop { acc = acc ^ "x" }`: one fresh row per
/// iteration, the old row's claim released on the overwrite, the heap
/// growing unboundedly — the allocating loop the cap answers. Every word
/// is borrowed or produced in-page, so the whole body compiles; the
/// never-taken exit exists for the answer path the lowering demands.
fn cat_loop() -> Function {
    def(
        "cat_loop",
        &[Ref, Ref, Bool],
        0,
        0,
        vec![
            Constant::Str("a".to_owned()),
            Constant::Str("b".to_owned()),
            Constant::Str("x".to_owned()),
            Constant::Bool(false),
        ],
        &[
            Uop::Funcf { frame_slots: 3 },          // 0
            Uop::KstrBorrow { dst: 0, kidx: k(0) }, // 1
            Uop::KstrBorrow { dst: 1, kidx: k(1) }, // 2
            Uop::StrCat {
                dst: 0,
                lhs: 0,
                rhs: 1,
            }, // 3: the claimed seed
            Uop::Kconst { dst: 2, kidx: k(3) },     // 4: the loop head
            Uop::StrCat {
                dst: 0,
                lhs: 0,
                rhs: 1,
            }, // 5
            Uop::Jmpif { cond: 2, target: 8 },      // 6: the never-taken exit
            Uop::Jmp { target: 4 },                 // 7: the back edge
            Uop::Ret { src: 0 },                    // 8: the answer path
        ],
    )
}

/// `count(n)`: acc = 0; for i = 0; i <= n; i += 1 { acc += i }; acc — the
/// finite tight loop the overhead pin drives (the step budget suite's own
/// stream), one taken back edge per iteration and a bound.
fn count_fn(limit: i64) -> Function {
    def(
        "count",
        &[I64, I64, Bool, I64, I64],
        0,
        0,
        vec![Constant::I64(0), Constant::I64(1), Constant::I64(limit)],
        &[
            Uop::Funcf { frame_slots: 5 },    // 0
            Uop::Kimm { dst: 0, kidx: k(0) }, // 1: i = 0
            Uop::Kimm { dst: 1, kidx: k(0) }, // 2: acc = 0
            Uop::Kimm { dst: 3, kidx: k(1) }, // 3: one
            Uop::Kimm { dst: 4, kidx: k(2) }, // 4: n
            Uop::LtI64 {
                dst: 2,
                lhs: 4,
                rhs: 0,
            }, // 5: n < i, the loop head
            Uop::Jmpif {
                cond: 2,
                target: 10,
            }, // 6: the exit
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 0,
            }, // 7: acc += i
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 3,
            }, // 8: i += 1
            Uop::Jmp { target: 5 },           // 9: the back edge
            Uop::Ret { src: 1 },              // 10
        ],
    )
}

/// The stop module: loop (0), tspin (1), their callers, the allocating
/// loop and its caller, and the finite counter with its caller.
fn stop_module() -> Module {
    let mut module = Module::new("stop", TargetClass::Bytecode, Hash128::ZERO);
    for function in [
        spin(),
        tspin(1),
        caller_of(0, "run_spin", Bool),
        caller_of(1, "run_tspin", I64),
        cat_loop(),
        caller_of(4, "run_cat", Ref),
        count_caller(),
        count_fn(100_000),
    ] {
        module = module.with_function(function);
    }
    module
}

fn stop_vm(tier2: bool) -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install_native(BUILTIN_MODULE, builtin_module());
    reg.install_platform(Platform::std());
    let mut vm = Vm::new(reg);
    if tier2 {
        vm.enable_tier2();
    }
    vm.install_dsmod(stop_module())
        .expect("the fixture module installs");
    vm
}

/// The fuel a drive that misses its door burns before the test fails: a
/// clear trap instead of a hang.
const FUEL: u64 = 50_000_000;

/// The host-side seam a signal helper stands behind: raises the flag once
/// the drive has been running for `delay`.
fn arm_after(flag: &Arc<AtomicBool>, delay: Duration) -> thread::JoinHandle<()> {
    let flag = Arc::clone(flag);
    thread::spawn(move || {
        thread::sleep(delay);
        flag.store(true, Ordering::Relaxed);
    })
}

/// The interrupt pulse ends a never-terminating loop in both tiers with
/// the same trap: the interpreted twin at its own back edge, the
/// compiled twin at the back-edge door's observation exit. A self tail
/// loop — no backward branch anywhere, the hop itself the edge — answers
/// through the door the transfer carries.
#[test]
fn an_interrupt_pulse_stops_the_page_resident_loops_and_their_twins() {
    for (entry, tier2) in [
        ("run_spin", false),
        ("run_spin", true),
        ("run_tspin", false),
        ("run_tspin", true),
    ] {
        let mut vm = stop_vm(tier2);
        let flag = Arc::new(AtomicBool::new(false));
        vm.set_interrupt_flag(Arc::clone(&flag));
        let setter = arm_after(&flag, Duration::from_millis(20));
        let started = Instant::now();
        let outcome = vm.run_with_budget("stop", entry, &[], FUEL, 0);
        let elapsed = started.elapsed();
        setter.join().expect("the flag's setter lands");
        assert!(
            matches!(&outcome, Err(Trap::Interrupt)),
            "{entry} (tier2: {tier2}) answers the pulse with its trap, got {outcome:?} after \
             {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_secs(10),
            "{entry} (tier2: {tier2}) answers within one window of the raise: {elapsed:?}"
        );
        assert!(
            vm.release_interrupted(FIBER_ROOT),
            "the kept frames release"
        );
    }
}

/// The budget answers `OutOfFuel` for a page-resident loop: the door
/// charges its elided window at each observation, so the page burns its
/// budget at the interpreted rate's own order and answers the same trap
/// the interpreted twin does.
#[test]
fn the_fueled_budget_answers_out_of_fuel_for_a_page_resident_loop() {
    for tier2 in [false, true] {
        let mut vm = stop_vm(tier2);
        let outcome = vm.run_with_budget("stop", "run_spin", &[], 200_000, 0);
        assert!(
            matches!(&outcome, Err(Trap::OutOfFuel)),
            "tier2: {tier2} answers the exhausted budget, got {outcome:?}"
        );
        assert!(
            vm.release_interrupted(FIBER_ROOT),
            "the kept frames release"
        );
    }
}

/// The heap cap catches a page-resident allocating loop: the
/// concatenation's fresh row rides the shim, uncharged between
/// observations until the door's window charge reads the store against
/// the cap — the same `OutOfHeap` the interpreted twin answers, whose
/// charge point is every decoded instruction.
#[test]
fn the_heap_cap_catches_a_page_resident_allocating_loop() {
    for tier2 in [false, true] {
        let mut vm = stop_vm(tier2);
        let outcome = vm.run_with_budget("stop", "run_cat", &[], FUEL, 4_096);
        assert!(
            matches!(&outcome, Err(Trap::OutOfHeap { .. })),
            "tier2: {tier2} answers the exhausted cap, got {outcome:?}"
        );
        assert!(
            vm.release_interrupted(FIBER_ROOT),
            "the kept frames release"
        );
    }
}

/// A finite tight loop answers unchanged in both tiers — through the
/// caller that rides it, the entry body decoding interpreted either way
/// and the tier-2 leg's CALL entering the compiled page — the tick door's
/// cost the noise its comment names: one increment and one compare per
/// taken back edge, one observation per window.
#[test]
fn a_finite_tight_loop_answers_unchanged_in_both_tiers() {
    let mut answers = Vec::new();
    for tier2 in [false, true] {
        let mut vm = stop_vm(tier2);
        let started = Instant::now();
        let outcome = vm.run("stop", "run_count", &[]);
        let elapsed = started.elapsed();
        assert_eq!(
            outcome,
            Ok(FrameAnswer::one(Value::I64(5_000_050_000))),
            "tier2: {tier2} answers the same sum"
        );
        assert!(
            elapsed < Duration::from_secs(30),
            "tier2: {tier2} finishes the bound loop, the door noise never dominating: {elapsed:?}"
        );
        answers.push(outcome);
    }
    assert_eq!(answers[0], answers[1], "the tiers agree");

    // The residency proof: a budget the interpreted twin cannot survive
    // (its per-instruction charge spends it long before the bound) is
    // enough for the page, whose door charges only its windows — so the
    // tier-2 leg answering under it is the compiled page's own answer,
    // the door's windowed charge carrying the run to the bound.
    let mut twin = stop_vm(false);
    assert!(
        matches!(
            twin.run_with_budget("stop", "run_count", &[], 200_000, 0),
            Err(Trap::OutOfFuel)
        ),
        "the interpreted twin cannot survive the proof budget"
    );
    assert!(
        twin.release_interrupted(FIBER_ROOT),
        "the trapped twin's frames release"
    );
    let mut page = stop_vm(true);
    assert_eq!(
        page.run_with_budget("stop", "run_count", &[], 200_000, 0),
        Ok(FrameAnswer::one(Value::I64(5_000_050_000))),
        "the compiled page answers within the proof budget"
    );
}

/// The race fixture: the racer reaches the loop through a CALL (an entry
/// function's own body decodes interpreted whatever the switch), the
/// race wrapper stages the deadline and the racer's word for the
/// timeout builtin, and the failure span answers at the parked call.
/// The race module: the racer (0) drives the loop (1) through a CALL,
/// and the race wrapper (2) stages the deadline and the racer's word for
/// the timeout builtin. The racer and the wrapper end on Halt/Ret paths
/// the writer refuses, so only the loop's descriptor flips behind the
/// switch — the racer reaches the loop's page as the interpreted twin.
fn race_module() -> Module {
    let racer = def("spin_racer", &[Bool], 0, 1, vec![self_ref(1)], &[
        Uop::Funcf { frame_slots: 1 }, // 0
        Uop::Call {
            callee: k(0),
            nargs: 0,
        }, // 1: the loop, resident or not
        Uop::Halt { slot: 0 },         // 2: never reached while spinning
    ]);
    let race = def(
        "race_spin",
        &[I64, Raw, Raw],
        1,
        2,
        vec![timeout_call(), self_ref(0)],
        &[
            Uop::Funcf { frame_slots: 3 },      // 0
            Uop::Mov { dst: 1, src: 0 },        // 1
            Uop::Kconst { dst: 2, kidx: k(1) }, // 2
            Uop::Call {
                callee: k(0),
                nargs: 2,
            }, // 3
            Uop::Ret { src: 1 },                // 4
        ],
    );
    Module::new("to", TargetClass::Bytecode, Hash128::ZERO)
        .with_function(racer)
        .with_function(spin())
        .with_function(race)
}

fn race_vm(tier2: bool) -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install_platform(Platform::new("std", &[Capability::Time]));
    let mut vm = Vm::new(reg);
    if tier2 {
        vm.enable_tier2();
    }
    vm.install_native_module(BUILTIN_MODULE, builtin_module());
    vm.install_dsmod(race_module())
        .expect("the fixture module installs");
    vm
}

/// A deadline far inside the loop's run.
const SOON: i64 = 20_000_000;

/// The race deadline over a page-resident loop: the wheel fires between
/// drives, so the never-parking racer's door is the poll — the door's
/// observation raises the same nursery flags a user cancel does and the
/// same adjudication cuts — and both tiers answer the failure span. This
/// is also the user-cancel pin: the cut the deadline raises is
/// `cancel_current`'s own, the flag path a nursery cancel feeds.
#[test]
fn a_race_deadline_cuts_a_page_resident_loop_at_the_same_adjudication() {
    for tier2 in [false, true] {
        let mut vm = race_vm(tier2);
        let started = Instant::now();
        let outcome = vm.run("to", "race_spin", &[Value::I64(SOON)]);
        let elapsed = started.elapsed();
        assert_eq!(
            outcome,
            Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_TIMED_OUT))),
            "tier2: {tier2} answers the failure span"
        );
        assert!(
            elapsed >= Duration::from_millis(15),
            "tier2: {tier2} waited the deadline out"
        );
        assert!(
            elapsed < Duration::from_secs(5),
            "tier2: {tier2} was cut at its door, the loop never run out: {elapsed:?}"
        );
    }
}

/// The dev host's suspension request rides the callee page's door: the
/// armed request over the root driving the page-resident counter ends
/// the page's first window, the call arm parks the ride at the call
/// site, and the run boundary's re-drive re-enters the page whole (the
/// request consumed) — both tiers answer the same count, the interpreted
/// twin having parked at the callee's own first branch.
#[test]
fn a_suspension_request_over_a_page_resident_callee_answers_identically() {
    for tier2 in [false, true] {
        let mut vm = stop_vm(tier2);
        vm.request_suspend(FIBER_ROOT);
        let outcome = vm.run("stop", "run_count", &[]);
        assert_eq!(
            outcome,
            Ok(FrameAnswer::one(Value::I64(5_000_050_000))),
            "tier2: {tier2} answers the count through the suspension restart"
        );
    }
}
