//! The cross-store fire posts: a claimed box or fact-carrying closure
//! minted in a nursery child, returned through the join answer, and
//! dropped by the joiner dies with its hook fire queued in the MINTING
//! store, while the fire doors read the decing fiber's queue alone. The
//! settle funnel posts the cascade's fires cross-store onto the decing
//! side's queue (the live context store, or the loss-door queue under a
//! walk), so the hook fires exactly once, in order, at the joiner's own
//! boundary — byte-identical to the main-minted twin, in both executor
//! modes. What the fixtures pin:
//!
//! - the box returned by a child and dropped by the joiner fires once in each mode, and the child
//!   heap drains with the parent's.
//! - the same shape for a fact-carrying closure's capture fact.
//! - the nested return: the joiner's dec of the outer box cascades the inner box's death
//!   mid-cascade, and the inner fact still posts.
//! - the failed boundary: a trapped sibling discards the completed child's returned box through the
//!   walk's no-ledger dec, and the discarded death still fires at the joiner's trap teardown.
//! - the store-replace inside the child (its mint store is the draining store) keeps firing in
//!   order, old before new, unchanged.
//! - the main-minted twin stays byte-identical: a box minted in main and dropped by main fires at
//!   the same statement position the child- minted one does.

use ds_vm::{
    Const, ConstFuncRef, FIBER_ROOT, FiberId, FrameAnswer, FunctionDef, ModuleRegistry,
    ModuleVersion, Platform, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, Inst, SlotType,
        native::HOOK_STAMP,
        uop::{Uop, rc::RcOp},
    },
    assemble, native,
    native::{BUILTIN_NURSERY_BOUNDARY, BUILTIN_NURSERY_OPEN, BUILTIN_NURSERY_SPAWN},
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
    body: &[Inst],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool,
        code: assemble(body).expect("fixture body encodes"),
    }
}

fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "builtin".into(),
        func: index,
    })
}

fn local(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "csf".into(),
        func: index,
    })
}

/// The observer hook `res$deinit`: one borrowed `Ref` parameter (the
/// dying value's span, ignored), a constant line printed through the
/// platform console, a scalar answer — the fire door spends the drive's
/// hand-off, the body decs nothing.
fn hook(index: usize, msg: &'static str) -> FunctionDef {
    let mut hook = def(
        "res$deinit",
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
    hook.name = format!("hook{index}");
    hook
}

/// The minting child: one claimed box over a fresh string payload, the
/// box the child's whole answer — the count transfers with the
/// completion, the hook fact rides the box object.
fn box_child(hook_index: usize) -> FunctionDef {
    def(
        "box_child",
        &[
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        3,
        vec![
            builtin(native::BUILTIN_BOX_NEW), // k0
            Const::Str("payload".into()),     // k1
            Const::I64(i64::try_from(hook_index).expect("hook index fits i64")), /* k2: the deinit index */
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
            Uop::Ret { src: 2 }.into(),
        ],
    )
}

/// The boundary join: the parent opens a nursery, spawns one child, and
/// joins at the boundary — the collected list lands at overlay word 1
/// (slot 4), and the hand parent takes the channel's discard discipline:
/// one dec of the delivered list, the joiner's own drop of the child's
/// returned word.
fn boundary_parent(child_index: u32) -> FunctionDef {
    def(
        "boundary_parent",
        &[
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        2,
        vec![
            builtin(BUILTIN_NURSERY_OPEN),     // k0
            builtin(BUILTIN_NURSERY_SPAWN),    // k1
            builtin(BUILTIN_NURSERY_BOUNDARY), // k2
            local(child_index),                // k3: the child
            Const::I64(0),                     // k4: the containment mask
        ],
        &[
            Uop::Funcf { frame_slots: 5 }.into(),
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }
            .into(),
            Uop::Mov { dst: 0, src: 3 }.into(),
            Uop::Mov { dst: 3, src: 0 }.into(),
            Uop::Kconst { dst: 4, kidx: k(3) }.into(),
            Uop::Call {
                callee: k(1),
                nargs: 2,
            }
            .into(),
            Uop::Mov { dst: 3, src: 0 }.into(),
            Uop::Kimm { dst: 4, kidx: k(4) }.into(),
            Uop::Call {
                callee: k(2),
                nargs: 2,
            }
            .into(),
            Inst::Rc(RcOp::Dec { src: 4 }),
            Uop::Kimm { dst: 4, kidx: k(4) }.into(),
            Uop::Ret { src: 4 }.into(),
        ],
    )
}

/// The two-child boundary: the parent spawns both children and joins at
/// the boundary — a trapped sibling fails the join, the completed
/// sibling's returned span discards through the walk's no-ledger dec.
fn boundary_parent2(first: u32, second: u32) -> FunctionDef {
    def(
        "boundary_parent",
        &[
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        2,
        vec![
            builtin(BUILTIN_NURSERY_OPEN),     // k0
            builtin(BUILTIN_NURSERY_SPAWN),    // k1
            builtin(BUILTIN_NURSERY_BOUNDARY), // k2
            local(first),                      // k3
            local(second),                     // k4
            Const::I64(0),                     // k5: the containment mask
        ],
        &[
            Uop::Funcf { frame_slots: 5 }.into(),
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }
            .into(),
            Uop::Mov { dst: 0, src: 3 }.into(),
            Uop::Mov { dst: 3, src: 0 }.into(),
            Uop::Kconst { dst: 4, kidx: k(3) }.into(),
            Uop::Call {
                callee: k(1),
                nargs: 2,
            }
            .into(),
            Uop::Mov { dst: 3, src: 0 }.into(),
            Uop::Kconst { dst: 4, kidx: k(4) }.into(),
            Uop::Call {
                callee: k(1),
                nargs: 2,
            }
            .into(),
            Uop::Mov { dst: 3, src: 0 }.into(),
            Uop::Kimm { dst: 4, kidx: k(5) }.into(),
            Uop::Call {
                callee: k(2),
                nargs: 2,
            }
            .into(),
            Inst::Rc(RcOp::Dec { src: 4 }),
            Uop::Kimm { dst: 4, kidx: k(5) }.into(),
            Uop::Ret { src: 4 }.into(),
        ],
    )
}

/// The main-minted twin: the same mint sequence in main, one dec of the
/// box — the fire queues in the minting store the drop's drive owns, and
/// the boundary fires it at the same statement position.
fn twin_parent(hook_index: usize) -> FunctionDef {
    def(
        "twin_parent",
        &[
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        3,
        vec![
            builtin(native::BUILTIN_BOX_NEW), // k0
            Const::Str("payload".into()),     // k1
            Const::I64(i64::try_from(hook_index).expect("hook index fits i64")), /* k2: the deinit index */
            Const::I64(0),                                                       // k3: the answer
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
            Inst::Rc(RcOp::Dec { src: 2 }),
            Uop::Kimm { dst: 2, kidx: k(3) }.into(),
            Uop::Ret { src: 2 }.into(),
        ],
    )
}

/// The closure child: a fact-free claimed cell captured under the
/// capture fact's stamp pair, the closure the child's whole answer — the
/// fact fires at the closure's death cascade, wherever that death lands.
fn closure_child(hook_index: usize) -> FunctionDef {
    def(
        "closure_child",
        &[
            SlotType::Raw,
            SlotType::Fn,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        3,
        vec![
            builtin(native::BUILTIN_BOX_NEW), // k0
            Const::Str("payload".into()),     // k1
            Const::I64(i64::try_from(hook_index).expect("hook index fits i64")), /* k2: the deinit index */
            local(2), // k3: the closure body
        ],
        &[
            Uop::Funcf { frame_slots: 6 }.into(),
            Uop::KstrBorrow { dst: 3, kidx: k(1) }.into(),
            Uop::Call {
                callee: k(0),
                nargs: 1,
            }
            .into(),
            Uop::Mov { dst: 0, src: 3 }.into(),
            Uop::Mov { dst: 3, src: 0 }.into(),
            Uop::Kimm { dst: 4, kidx: k(2) }.into(),
            Uop::TagNew {
                dst: 5,
                tag: HOOK_STAMP,
            }
            .into(),
            Uop::Kconst { dst: 1, kidx: k(3) }.into(),
            Uop::ClosureNew {
                dst: 2,
                func: 1,
                n: 3,
            }
            .into(),
            // the captured cell's claim spends at the window's flush
            Inst::Rc(RcOp::Dec { src: 0 }),
            Uop::Ret { src: 2 }.into(),
        ],
    )
}

/// The closure body: never called — the fact dies with the closure
/// object, not with a call.
fn closure_body() -> FunctionDef {
    def(
        "closure_body",
        &[SlotType::Raw],
        0,
        0,
        vec![Const::I64(0)],
        &[
            Uop::Funcf { frame_slots: 1 }.into(),
            Uop::Kimm { dst: 0, kidx: k(0) }.into(),
            Uop::Ret { src: 0 }.into(),
        ],
    )
}

/// The nested child: a claimed inner box minted first, then a fact-free
/// outer box adopting it as its held span — the joiner's dec of the
/// outer cascades the inner's death mid-cascade.
fn nested_child(hook_index: usize) -> FunctionDef {
    def(
        "nested_child",
        &[
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        3,
        vec![
            builtin(native::BUILTIN_BOX_NEW), // k0
            Const::Str("inner".into()),       // k1
            Const::I64(i64::try_from(hook_index).expect("hook index fits i64")), /* k2: the deinit index */
        ],
        &[
            Uop::Funcf { frame_slots: 6 }.into(),
            Uop::KstrBorrow { dst: 3, kidx: k(1) }.into(),
            Uop::Kimm { dst: 4, kidx: k(2) }.into(),
            Uop::TagNew {
                dst: 5,
                tag: HOOK_STAMP,
            }
            .into(),
            Uop::Call {
                callee: k(0),
                nargs: 3,
            }
            .into(),
            Uop::Mov { dst: 0, src: 3 }.into(),
            Uop::Mov { dst: 3, src: 0 }.into(),
            Uop::Call {
                callee: k(0),
                nargs: 1,
            }
            .into(),
            // the staged inner's claim spends at the window's flush
            // (the flush's bare dec: the count and the ledger row leave
            // together, the outer's edge the only count left)
            Inst::Rc(RcOp::Dec { src: 0 }),
            Uop::Ret { src: 3 }.into(),
        ],
    )
}

/// The store-replace child: the first box's binding re-stored to a
/// second — the first death queues its fire in the child's own store and
/// fires at the child's exit boundary, the second rides the join answer.
fn replace_child(old_hook: usize, new_hook: usize) -> FunctionDef {
    def(
        "replace_child",
        &[
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
            SlotType::Raw,
        ],
        0,
        3,
        vec![
            builtin(native::BUILTIN_BOX_NEW), // k0
            Const::Str("payload".into()),     // k1
            Const::I64(i64::try_from(old_hook).expect("hook index fits i64")), /* k2: the first deinit index */
            Const::I64(i64::try_from(new_hook).expect("hook index fits i64")), /* k3: the second deinit index */
        ],
        &[
            Uop::Funcf { frame_slots: 5 }.into(),
            // the first mint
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
            Uop::Mov { dst: 0, src: 2 }.into(),
            Uop::Mov { dst: 2, src: 1 }.into(),
            // the second mint over the same borrow literal
            Uop::Kimm { dst: 3, kidx: k(3) }.into(),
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
            Uop::Mov { dst: 1, src: 2 }.into(),
            // the re-store: the first box dies inside the child
            Inst::Rc(RcOp::Dec { src: 0 }),
            Uop::Ret { src: 1 }.into(),
        ],
    )
}

/// The trapping sibling: one console line (a bounce the multithread
/// executor answers host-side, so the trap surfaces on the host drive
/// after the first sibling completed), then a divide by zero.
fn trapper() -> FunctionDef {
    def(
        "trapper",
        &[SlotType::Raw, SlotType::Raw, SlotType::Raw, SlotType::Raw],
        0,
        2,
        vec![
            Const::FuncRef(ConstFuncRef::Named {
                module: "std".into(),
                func: 0,
            }), // k0: println
            Const::Str("child b".into()), // k1
            Const::I64(0),                // k2
            Const::I64(1),                // k3
        ],
        &[
            Uop::Funcf { frame_slots: 4 }.into(),
            Uop::KstrBorrow { dst: 2, kidx: k(1) }.into(),
            Uop::Call {
                callee: k(0),
                nargs: 1,
            }
            .into(),
            Uop::Kimm { dst: 2, kidx: k(2) }.into(),
            Uop::Kimm { dst: 3, kidx: k(3) }.into(),
            Uop::DivI64 {
                dst: 3,
                lhs: 3,
                rhs: 2,
            }
            .into(),
            Uop::Ret { src: 3 }.into(),
        ],
    )
}

fn registry(version: ModuleVersion) -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install_native(native::BUILTIN_MODULE, native::builtin_module());
    reg.install_platform(Platform::std());
    reg.install(version);
    let mut vm = Vm::new(reg);
    vm.capture_output();
    vm
}

fn module(defs: Vec<FunctionDef>) -> ModuleVersion {
    ModuleVersion::new("csf", defs).expect("valid module")
}

fn run_plain(defs: Vec<FunctionDef>, entry: &str) -> (Vm, Result<FrameAnswer, Trap>) {
    let mut vm = registry(module(defs));
    let answer = vm.run("csf", entry, &[]);
    (vm, answer)
}

fn run_multithread(defs: Vec<FunctionDef>, entry: &str) -> (Vm, Result<FrameAnswer, Trap>) {
    let mut vm = registry(module(defs));
    vm.enable_multithread_executor();
    let answer = vm.run("csf", entry, &[]);
    (vm, answer)
}

/// The box returned by the child and dropped by the joiner fires exactly
/// once at the joiner's boundary, in both executor modes, and both heaps
/// drain.
#[test]
fn a_box_returned_by_a_child_fires_at_the_joiners_boundary() {
    let defs = || vec![boundary_parent(1), box_child(2), hook(2, "res 4 gone")];
    for (mode, (vm, answer)) in [
        ("plain", run_plain(defs(), "boundary_parent")),
        ("mt", run_multithread(defs(), "boundary_parent")),
    ] {
        assert_eq!(
            answer,
            Ok(FrameAnswer::one(Value::I64(0))),
            "{mode}: the boundary joins clean and the parent lands"
        );
        assert_eq!(
            vm.captured_output(),
            b"res 4 gone\n",
            "{mode}: the returned box's hook fires exactly once"
        );
        assert!(
            vm.objects_at(FIBER_ROOT).is_empty(),
            "{mode}: the parent's heap drains"
        );
        assert!(
            vm.objects_at(FiberId(1)).is_empty(),
            "{mode}: the minting child's heap drains"
        );
    }
}

/// The closure returned by the child fires its capture fact at the
/// joiner's boundary, in both executor modes.
#[test]
fn a_closure_returned_by_a_child_fires_its_capture_fact_at_the_joiner() {
    let defs = || {
        vec![
            boundary_parent(1),
            closure_child(3),
            closure_body(),
            hook(3, "captured 4 gone"),
        ]
    };
    for (mode, (vm, answer)) in [
        ("plain", run_plain(defs(), "boundary_parent")),
        ("mt", run_multithread(defs(), "boundary_parent")),
    ] {
        assert_eq!(
            answer,
            Ok(FrameAnswer::one(Value::I64(0))),
            "{mode}: the boundary joins clean and the parent lands"
        );
        assert_eq!(
            vm.captured_output(),
            b"captured 4 gone\n",
            "{mode}: the capture fact fires exactly once at the closure's death"
        );
        assert!(
            vm.objects_at(FIBER_ROOT).is_empty(),
            "{mode}: the parent's heap drains"
        );
        assert!(
            vm.objects_at(FiberId(1)).is_empty(),
            "{mode}: the minting child's heap drains"
        );
    }
}

/// The nested return: the joiner's dec of the outer box cascades the
/// inner box's death, and the inner fact posts mid-cascade, in both
/// executor modes.
#[test]
fn a_nested_box_return_fires_the_inner_fact_at_the_joiners_boundary() {
    let defs = || vec![boundary_parent(1), nested_child(2), hook(2, "inner 7 gone")];
    for (mode, (vm, answer)) in [
        ("plain", run_plain(defs(), "boundary_parent")),
        ("mt", run_multithread(defs(), "boundary_parent")),
    ] {
        assert_eq!(
            answer,
            Ok(FrameAnswer::one(Value::I64(0))),
            "{mode}: the boundary joins clean and the parent lands"
        );
        assert_eq!(
            vm.captured_output(),
            b"inner 7 gone\n",
            "{mode}: the inner box's fact fires exactly once"
        );
        assert!(
            vm.objects_at(FIBER_ROOT).is_empty(),
            "{mode}: the parent's heap drains"
        );
        assert!(
            vm.objects_at(FiberId(1)).is_empty(),
            "{mode}: the minting child's heap drains"
        );
    }
}

/// The failed boundary: a trapped sibling discards the completed child's
/// returned box through the walk's no-ledger dec, and the discarded
/// death still fires at the joiner's trap teardown, in both executor
/// modes.
#[test]
fn a_failed_boundary_fires_the_discarded_completed_box() {
    let defs = || {
        vec![
            boundary_parent2(1, 2),
            box_child(3),
            trapper(),
            hook(3, "res 4 gone"),
        ]
    };
    for (mode, (mut vm, answer)) in [
        ("plain", run_plain(defs(), "boundary_parent")),
        ("mt", run_multithread(defs(), "boundary_parent")),
    ] {
        assert_eq!(
            answer,
            Err(Trap::DivideByZero),
            "{mode}: the trapped sibling surfaces at the boundary"
        );
        // the host's release door: the kept frames' teardown, whose chan
        // passes fire the posted fact
        assert!(
            vm.release_interrupted(FIBER_ROOT),
            "{mode}: the trapped root releases"
        );
        assert_eq!(
            vm.captured_output(),
            b"child b\nres 4 gone\n",
            "{mode}: the discarded box's hook fires exactly once, after the trapper's line"
        );
        assert!(
            vm.objects_at(FiberId(1)).is_empty(),
            "{mode}: the minting child's heap drains"
        );
        assert!(
            vm.objects_at(FiberId(2)).is_empty(),
            "{mode}: the trapping child's heap drains"
        );
    }
}

/// The store-replace inside the child keeps its old mint store firing:
/// the first box dies inside the child (its fire drains at the child's
/// exit boundary), the second rides the join answer — old before new, in
/// both executor modes.
#[test]
fn a_store_replace_inside_the_child_keeps_firing_in_order() {
    let defs = || {
        vec![
            boundary_parent(1),
            replace_child(2, 3),
            hook(2, "old 1 gone"),
            hook(3, "new 2 gone"),
        ]
    };
    for (mode, (vm, answer)) in [
        ("plain", run_plain(defs(), "boundary_parent")),
        ("mt", run_multithread(defs(), "boundary_parent")),
    ] {
        assert_eq!(
            answer,
            Ok(FrameAnswer::one(Value::I64(0))),
            "{mode}: the boundary joins clean and the parent lands"
        );
        assert_eq!(
            vm.captured_output(),
            b"old 1 gone\nnew 2 gone\n",
            "{mode}: the child-side fire keeps its store, the answer-side fire posts, old before \
             new"
        );
        assert!(
            vm.objects_at(FIBER_ROOT).is_empty(),
            "{mode}: the parent's heap drains"
        );
        assert!(
            vm.objects_at(FiberId(1)).is_empty(),
            "{mode}: the minting child's heap drains"
        );
    }
}

/// The main-minted twin stays byte-identical: a box minted in main and
/// dropped by main fires at the same statement position the child-minted
/// one does, in both executor modes.
#[test]
fn the_main_minted_twin_stays_byte_identical() {
    let defs = || {
        vec![
            boundary_parent(1),
            box_child(3),
            twin_parent(3),
            hook(3, "res 4 gone"),
        ]
    };
    let mut outputs = Vec::new();
    for (mode, entry) in [
        ("plain nursery", ("boundary_parent", false)),
        ("plain twin", ("twin_parent", false)),
        ("mt nursery", ("boundary_parent", true)),
        ("mt twin", ("twin_parent", true)),
    ] {
        let (vm, answer) =
            if entry.1 { run_multithread(defs(), entry.0) } else { run_plain(defs(), entry.0) };
        assert!(answer.is_ok(), "{mode}: the entry lands");
        outputs.push((mode, vm.captured_output().to_vec()));
    }
    for (mode, out) in &outputs {
        assert_eq!(
            out.as_slice(),
            b"res 4 gone\n",
            "{mode}: the fire lands at the same statement position"
        );
    }
}
