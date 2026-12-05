//! The completion door's exit-drop fires: a fiber whose final scope drops a
//! deinit-carrying container queues that container's hook fact after the last
//! dispatch boundary, so the drive that ends the fiber is the only door the
//! fire has. The root drive's death arm runs it; every other drive that ends a
//! fiber's life — the host face's `resume_fiber`, its bounded pump, and the
//! executor's sentinel-delivery completion — owes the same drain.
//!
//! The fixtures mint one claimed box over a fresh string payload with its
//! `$deinit` hook fact and drop it at the body's exit: the death cascade
//! queues the fact on the decing fiber's own store, holding the payload word
//! back from the plain dec, so a lost fire shows twice — the hook's line never
//! printed, and the held word still live on the fiber's heap. The root twin
//! runs the same body as the run's own entry, the drain the host doors must
//! match.

use ds_vm::{
    Const, ConstFuncRef, FiberState, FrameAnswer, FunctionDef, IoDrive, ModuleRegistry,
    ModuleVersion, Platform, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, Inst, SlotType,
        native::HOOK_STAMP,
        uop::{Uop, rc::RcOp},
    },
    assemble, native,
    native::{BUILTIN_BOX_NEW, BUILTIN_FIBER_RESUME},
    platform::{OP_SLEEP, STD_NAME},
};

/// The pump's budget: generous, never the line either fixture waits on.
const IO_BOUND: std::time::Duration = std::time::Duration::from_secs(30);

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "builtin".into(),
        func: index,
    })
}

fn def(
    name: &str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    pool: Vec<Const>,
    body: &[Inst],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool,
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// The observer hook `res$deinit`: one borrowed `Ref` parameter (the dying
/// value's span, ignored), a constant line printed through the platform
/// console, a scalar answer — the fire door spends the drive's hand-off, the
/// body decs nothing.
fn hook(msg: &'static str) -> FunctionDef {
    let mut hook = def(
        "hook0",
        &[SlotType::Ref, SlotType::Bool, SlotType::Raw],
        1,
        1,
        vec![
            Const::FuncRef(ConstFuncRef::Named {
                module: "std".into(),
                func: 0,
            }),
            Const::Str(msg.into()),
            Const::Bool(false),
        ],
        &[
            Uop::Funcf { frame_slots: 3 }.into(),
            Uop::KstrBorrow { dst: 2, kidx: k(1) }.into(),
            Uop::Call {
                callee: k(0),
                nargs: 1,
            }
            .into(),
            Uop::Kconst { dst: 1, kidx: k(2) }.into(),
            Uop::Ret { src: 1 }.into(),
        ],
    );
    hook.name = "res$deinit".into();
    hook
}

/// The minting fiber: one claimed box over a fresh string payload carrying the
/// hook fact, dropped at the exit — the death cascade queues the fire in this
/// fiber's store, and the answer is one.
fn mint_box_def() -> FunctionDef {
    def(
        "mint_box",
        &[
            SlotType::I64,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        3,
        vec![
            builtin(BUILTIN_BOX_NEW),     // k0
            Const::Str("payload".into()), // k1
            Const::I64(1),                // k2: the hook's function-table index
            Const::I64(1),                // k3: the answer
        ],
        &[
            Uop::Funcf { frame_slots: 5 }.into(),
            Uop::KstrBorrow { dst: 2, kidx: k(1) }.into(),
            Uop::Kimm { dst: 3, kidx: k(2) }.into(),
            Uop::TagNew {
                dst: 4,
                tag: HOOK_STAMP,
            }
            .into(),
            Uop::Call {
                callee: k(0),
                nargs: 3,
            }
            .into(),
            // the exit drop: the box's death queues the hook fact
            Inst::Rc(RcOp::Dec { src: 2 }),
            Uop::Kimm { dst: 0, kidx: k(3) }.into(),
            Uop::Ret { src: 0 }.into(),
        ],
    )
}

/// The same mint, then the entry frame's own tail park on a due sleep: the
/// park pops the frame with the final-delivery sentinel, so the wake completes
/// the fiber without resuming it — the fire queued by the drop rides into the
/// executor's completion door (the call-transfer arm runs no pending drain).
fn mint_tail_def() -> FunctionDef {
    def(
        "mint_tail",
        &[
            SlotType::I64,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        4,
        vec![
            builtin(BUILTIN_BOX_NEW),     // k0
            Const::Str("payload".into()), // k1
            Const::I64(1),                // k2: the hook's function-table index
            Const::FuncRef(ConstFuncRef::Named {
                module: STD_NAME.into(),
                func: OP_SLEEP,
            }), // k3: the tail-parked sleep
            Const::I64(0),                // k4: a due span, no clock wait
        ],
        &[
            Uop::Funcf { frame_slots: 6 }.into(),
            Uop::KstrBorrow { dst: 2, kidx: k(1) }.into(),
            Uop::Kimm { dst: 3, kidx: k(2) }.into(),
            Uop::TagNew {
                dst: 4,
                tag: HOOK_STAMP,
            }
            .into(),
            Uop::Call {
                callee: k(0),
                nargs: 3,
            }
            .into(),
            // the exit drop before the tail park: no dispatch boundary follows
            Inst::Rc(RcOp::Dec { src: 2 }),
            Uop::Kimm { dst: 2, kidx: k(4) }.into(),
            Uop::Callt {
                callee: k(3),
                nargs: 1,
            }
            .into(),
            Uop::Kimm { dst: 0, kidx: k(4) }.into(),
            Uop::Ret { src: 0 }.into(),
        ],
    )
}

/// `() -> int`: resume fiber 1 (the tail-parked minter) with 0 and answer
/// its delivered word — the resumer stands parked at the resume call while
/// the sentinel delivery completes the minter back into it.
fn resume_main_def() -> FunctionDef {
    def(
        "resume_main",
        &[SlotType::Raw, SlotType::Raw],
        0,
        2,
        vec![
            Const::I64(0),                 // k0 the resume payload
            Const::I64(1),                 // k1 the minting fiber's id
            builtin(BUILTIN_FIBER_RESUME), // k2
        ],
        &[
            Uop::Funcf { frame_slots: 2 }.into(),
            Uop::Kimm { dst: 0, kidx: k(1) }.into(),
            Uop::Kimm { dst: 1, kidx: k(0) }.into(),
            Uop::Call {
                callee: k(2),
                nargs: 2,
            }
            .into(),
            Uop::Ret { src: 0 }.into(),
        ],
    )
}

/// The fixture module: the minting fiber, the tail-parked twin, the hook
/// they stage by index, and the resumer driver that enters the twin through
/// the debug control switch (a bare spawn under no root nursery is detached,
/// so the host owns its drive).
fn registry() -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install_native(native::BUILTIN_MODULE, native::builtin_module());
    reg.install_platform(Platform::std());
    reg.install(
        ModuleVersion::new("cf", vec![
            mint_box_def(),
            hook("fired"),
            mint_tail_def(),
            resume_main_def(),
        ])
        .expect("valid fixture module"),
    );
    reg
}

#[test]
fn the_root_twin_fires_its_exit_drop() {
    let mut vm = Vm::new(registry());
    vm.capture_output();
    assert_eq!(
        vm.run("cf", "mint_box", &[]),
        Ok(FrameAnswer::one(Value::I64(1)))
    );
    assert_eq!(vm.captured_output(), b"fired\n");
}

#[test]
fn the_pumps_fibers_completion_fires_its_exit_drop() {
    let mut vm = Vm::new(registry());
    vm.capture_output();
    let fiber = vm
        .spawn_fiber("cf", "mint_box", &[])
        .expect("spawn the minting fiber");
    // the bounded pump answers the same death the blocking resume does
    match vm.resume_fiber_io(fiber, Value::I64(0), Some(IO_BOUND)) {
        Ok(IoDrive::Answer(answer)) => {
            assert_eq!(answer, FrameAnswer::one(Value::I64(1)));
        },
        other => panic!("the pump answers the completion, got {other:?}"),
    }
    assert_eq!(vm.captured_output(), b"fired\n");
    assert!(
        vm.objects_at(fiber).is_empty(),
        "the fire released the payload's held word: the fiber's store drains"
    );
}

#[test]
fn a_sentinel_delivered_completion_fires_its_exit_drop() {
    let mut vm = Vm::new(registry());
    vm.capture_output();
    let fiber = vm
        .spawn_fiber("cf", "mint_tail", &[])
        .expect("spawn the tail-parked fiber");
    // the entry frame's tail park registers a due sleep; the executor's next
    // pass wakes it and the sentinel delivery completes the fiber in place
    match vm.resume_fiber_io(fiber, Value::I64(0), Some(IO_BOUND)) {
        Ok(IoDrive::Answer(answer)) => {
            assert_eq!(answer, FrameAnswer::one(Value::I64(0)));
        },
        other => panic!("the sentinel delivery answers the completion, got {other:?}"),
    }
    assert_eq!(vm.captured_output(), b"fired\n");
    assert!(
        vm.objects_at(fiber).is_empty(),
        "the fire released the payload's held word: the fiber's store drains"
    );
}

#[test]
fn a_live_resumers_sentinel_delivery_fires_its_exit_drop() {
    let mut vm = Vm::new(registry());
    vm.capture_output();
    let fiber = vm
        .spawn_fiber("cf", "mint_tail", &[])
        .expect("spawn the tail-parked fiber");
    // the resumer's call enters the minter and parks at the resume site;
    // the minter's entry frame tail-parks on the due sleep, and the
    // sentinel delivery completes it back into the live resumer — the
    // fires drain at the delivery whatever the resumer's liveness
    assert_eq!(
        vm.run("cf", "resume_main", &[]),
        Ok(FrameAnswer::one(Value::I64(0)))
    );
    assert_eq!(vm.fiber_state(fiber), Some(FiberState::Dead));
    assert_eq!(vm.captured_output(), b"fired\n");
    assert!(
        vm.objects_at(fiber).is_empty(),
        "the fire released the payload's held word: the fiber's store drains"
    );
}

#[test]
fn a_host_resumed_fibers_completion_fires_its_exit_drop() {
    let mut vm = Vm::new(registry());
    vm.capture_output();
    let fiber = vm
        .spawn_fiber("cf", "mint_box", &[])
        .expect("spawn the minting fiber");
    assert_eq!(
        vm.resume_fiber(fiber, Value::I64(0)),
        Ok(FrameAnswer::one(Value::I64(1)))
    );
    assert_eq!(vm.captured_output(), b"fired\n");
    assert!(
        vm.objects_at(fiber).is_empty(),
        "the fire released the payload's held word: the fiber's store drains"
    );
}
