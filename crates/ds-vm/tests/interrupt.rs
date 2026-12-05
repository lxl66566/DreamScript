//! The host's interrupt door over the hand-assembled compute shapes:
//!
//! - the quanta cadence doors read the flag the host arms, so a raise ends a never-terminating loop
//!   with [`ds_vm::Trap::Interrupt`] at both observation points — the taken backward branch and the
//!   CALLT tail transfer.
//! - the trap is the ordinary trap discipline: the partial run's frames stay kept for the
//!   backtrace, their deinit hooks fire exactly once at the release door the host closes them with,
//!   nothing latches (no shutdown observation, no nursery flag), and a later drive of the same VM
//!   runs as ever.
//! - with no flag armed the drive keeps today's behavior exactly: the same loop burns its fuel and
//!   answers `OutOfFuel`.
//!
//! The raise comes from another thread — the seam a host's signal helper fills
//! — so no real signal timing runs here. The loop outlives the raise by
//! construction, and a missed observation answers the fuel trap instead of
//! hanging the test.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use ds_vm::{
    Const, ConstFuncRef, FIBER_ROOT, FunctionDef, ModuleRegistry, ModuleVersion, Platform, Trap,
    Value, Vm,
    abi::{ConstIdx, FrameLayout, SlotType, uop::Uop},
    assemble, native,
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn def(
    name: &str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    pool: Vec<Const>,
    body: &[Uop],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool,
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// The host-side seam a signal helper stands behind: raises the flag once the
/// drive has been running for `delay`.
fn arm_after(flag: &Arc<AtomicBool>, delay: Duration) -> thread::JoinHandle<()> {
    let flag = Arc::clone(flag);
    thread::spawn(move || {
        thread::sleep(delay);
        flag.store(true, Ordering::Relaxed);
    })
}

/// The observer hook `res$deinit`: one borrowed `Ref` parameter (the dying
/// value's span), printed through the platform console. The body decs nothing;
/// the fire door spends the drive's hand-off.
fn observer_deinit() -> FunctionDef {
    def(
        "res$deinit",
        &[SlotType::Ref, SlotType::Bool, SlotType::Raw],
        1,
        1,
        vec![
            Const::FuncRef(ConstFuncRef::Named {
                module: "std".into(),
                func: 0,
            }),
            Const::Bool(false),
        ],
        &[
            Uop::Funcf { frame_slots: 3 },
            Uop::Mov { dst: 2, src: 0 },
            Uop::Call {
                callee: k(0),
                nargs: 1,
            },
            Uop::Kconst { dst: 1, kidx: k(1) },
            Uop::Ret { src: 1 },
        ],
    )
}

/// `() -> int`: one claimed deinit-carrying value at slot 1, then a self
/// backward branch that never leaves the loop. The drop shape rides
/// unreachable past the loop — the claim directory's source, the placement
/// pass's emitted shape, so the release's pass finds the site.
fn interruptible() -> FunctionDef {
    def(
        "interruptible",
        &[SlotType::I64, SlotType::Ref, SlotType::Raw],
        0,
        1,
        vec![
            Const::Str("interrupt value".to_owned()),
            Const::FuncRef(ConstFuncRef::Named {
                module: "intr".into(),
                func: 1,
            }),
            Const::I64(0),
        ],
        &[
            Uop::Funcf { frame_slots: 3 },
            Uop::Kstr { dst: 1, kidx: k(0) },
            Uop::Jmp { target: 2 },
            Uop::Mov { dst: 2, src: 1 },
            Uop::Call {
                callee: k(1),
                nargs: 1,
            },
            Uop::Kimm { dst: 0, kidx: k(2) },
            Uop::Ret { src: 0 },
        ],
    )
}

/// `() -> int`: the tail looper — one self tail call per iteration, no
/// backward branch anywhere, so the transfer observation is the only edge it
/// crosses.
fn tail_looper(function_index: u32) -> FunctionDef {
    def(
        "tail_looper",
        &[SlotType::I64, SlotType::Raw],
        0,
        1,
        vec![Const::FuncRef(ConstFuncRef::Named {
            module: "intr".into(),
            func: function_index,
        })],
        &[Uop::Funcf { frame_slots: 2 }, Uop::Callt {
            callee: k(0),
            nargs: 0,
        }],
    )
}

/// A landed scalar fn: the later drive's clean answer.
fn other() -> FunctionDef {
    def("other", &[SlotType::I64], 0, 0, vec![Const::I64(7)], &[
        Uop::Funcf { frame_slots: 1 },
        Uop::Kimm { dst: 0, kidx: k(0) },
        Uop::Ret { src: 0 },
    ])
}

/// The installed `intr` module: back-edge loop (0), its hook (1), the tail
/// looper (2), and the landed fn (3).
fn intr() -> ModuleVersion {
    ModuleVersion::new("intr", vec![
        interruptible(),
        observer_deinit(),
        tail_looper(2),
        other(),
    ])
    .expect("valid fixture module")
}

fn vm(functions: ModuleVersion) -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install_native(native::BUILTIN_MODULE, native::builtin_module());
    reg.install_platform(Platform::std());
    let mut vm = Vm::new(reg);
    vm.capture_output();
    vm.install_module(functions)
        .expect("the fixture version installs");
    vm
}

/// The fuel a drive that misses its door burns before the test fails: a
/// clear trap instead of a hang.
const FUEL: u64 = 50_000_000;

/// The armed door ends the never-terminating back-edge loop with the interrupt
/// trap: the kept frame stays readable for the report, the release fires its
/// deinit hook exactly once, the drive latched no shutdown, and the same VM
/// drives the next entry clean.
#[test]
fn an_armed_interrupt_flag_ends_the_compute_loop_with_its_trap() {
    let mut vm = vm(intr());
    let flag = Arc::new(AtomicBool::new(false));
    vm.set_interrupt_flag(Arc::clone(&flag));
    let setter = arm_after(&flag, Duration::from_millis(20));
    let started = Instant::now();
    let outcome = vm.run_with_budget("intr", "interruptible", &[], FUEL, 0);
    let elapsed = started.elapsed();
    setter.join().expect("the flag's setter lands");
    match outcome {
        Err(Trap::Interrupt) => {},
        other => panic!("the armed door answers its trap, got {other:?} after {elapsed:?}"),
    }
    assert!(
        elapsed < Duration::from_secs(10),
        "the door answers within one quanta of the raise: {elapsed:?}"
    );
    assert!(
        !vm.shutdown_observed(),
        "an interrupt is not the shutdown event"
    );
    assert!(
        vm.backtrace()
            .iter()
            .any(|frame| frame.func == "interruptible"),
        "the interrupted drive keeps its frames for the report"
    );
    assert!(
        vm.release_interrupted(FIBER_ROOT),
        "the kept frames release"
    );
    assert_eq!(
        vm.captured_output(),
        b"interrupt value\n",
        "the release fired the kept frame's deinit exactly once"
    );
    assert!(
        vm.objects_at(FIBER_ROOT).is_empty(),
        "the drained claim freed the value with the slot's store"
    );
    assert_eq!(
        vm.run("intr", "other", &[]),
        Ok(ds_vm::FrameAnswer::one(Value::I64(7))),
        "a later drive of the same VM runs as ever"
    );
}

/// The transfer observation reads the same door: a self tail call crosses no
/// backward branch, so the CALLT tick is the loop's only edge and answers the
/// same trap.
#[test]
fn the_interrupt_door_rides_the_tail_transfer() {
    let mut vm = vm(intr());
    let flag = Arc::new(AtomicBool::new(false));
    vm.set_interrupt_flag(Arc::clone(&flag));
    let setter = arm_after(&flag, Duration::from_millis(20));
    let started = Instant::now();
    let outcome = vm.run_with_budget("intr", "tail_looper", &[], FUEL, 0);
    let elapsed = started.elapsed();
    setter.join().expect("the flag's setter lands");
    match outcome {
        Err(Trap::Interrupt) => {},
        other => panic!(
            "the armed door answers its trap at the transfer, got {other:?} after {elapsed:?}"
        ),
    }
    assert!(
        elapsed < Duration::from_secs(10),
        "the transfer door answers within one quanta of the raise: {elapsed:?}"
    );
    assert!(
        !vm.shutdown_observed(),
        "an interrupt is not the shutdown event"
    );
}

/// A drive that arms nothing keeps today's behavior exactly: the same loop
/// runs past its budget and answers the fuel trap, so the door costs no
/// behavior where no host arms it.
#[test]
fn an_unarmed_door_leaves_the_drive_as_ever() {
    let mut vm = vm(intr());
    let outcome = vm.run_with_budget("intr", "interruptible", &[], 1_000, 0);
    assert_eq!(
        outcome,
        Err(Trap::OutOfFuel),
        "the unarmed drive burns its budget as ever"
    );
    assert!(!vm.shutdown_observed(), "no door was armed to answer");
}
