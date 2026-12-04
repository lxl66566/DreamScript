//! The REPL entry protocol's state refusals: each entry needs the root
//! fiber in its own state, and a wrong state answers the dedicated trap
//! naming the entry — never an unknown-callee refusal over a virtual
//! module. The completion door beside them: a submission that lands without
//! parking fires the exit drops its final scope queued, the root drive's own
//! drain.

use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
use ds_vm::{
    FrameAnswer, ModuleRegistry, ReplEntry, ReplOutcome, Trap, Value, Vm,
    abi::{
        CodePc, ConstIdx, FrameLayout, Inst, SlotType,
        native::HOOK_STAMP,
        uop::{Uop, rc::RcOp},
    },
    native,
    native::{BUILTIN_BOX_NEW, BUILTIN_REPL_PARK},
    platform::Platform,
    splice_park,
};

/// A session module whose `main` parks at the seam at once: the minimum
/// drive that leaves the root parked.
fn parking_session() -> Module {
    let main = Function::new(
        "main".to_owned(),
        FrameLayout::new(vec![SlotType::Raw, SlotType::Raw], 0, 1).expect("valid layout"),
        vec![Constant::FuncRef {
            key: FuncRefKey::Native(native::BUILTIN_MODULE.to_owned()),
            func: BUILTIN_REPL_PARK,
        }],
        vec![
            Uop::Funcf { frame_slots: 2 },
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 0,
            },
            Uop::Ret { src: 0 },
        ],
    )
    .expect("valid entry");
    let module = Module::new(
        "rline",
        TargetClass::Bytecode,
        Hash128::compute(b"rline-entry-refusals"),
    );
    splice_park(module.with_function(main), "main", 1).expect("the splice lands")
}

/// A session module whose `main` mints one claimed box over a fresh string
/// payload with its `$deinit` hook fact, drops it at the exit, and lands — no
/// park, so the submission's own death is the drive's end.
fn firing_session() -> Module {
    let main = Function::new(
        "main".to_owned(),
        FrameLayout::new(
            vec![
                SlotType::I64,
                SlotType::Raw,
                SlotType::Raw,
                SlotType::Raw,
                SlotType::Raw,
            ],
            0,
            3,
        )
        .expect("valid layout"),
        vec![
            Constant::FuncRef {
                key: FuncRefKey::Native(native::BUILTIN_MODULE.to_owned()),
                func: BUILTIN_BOX_NEW,
            },
            Constant::Str("payload".into()),
            Constant::I64(1),
            Constant::I64(1),
        ],
        vec![
            Inst::from(Uop::Funcf { frame_slots: 5 }),
            Inst::from(Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(1),
            }),
            Inst::from(Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(2),
            }),
            Inst::from(Uop::TagNew {
                dst: 4,
                tag: HOOK_STAMP,
            }),
            Inst::from(Uop::Call {
                callee: ConstIdx(0),
                nargs: 3,
            }),
            Inst::from(RcOp::Dec { src: 2 }),
            Inst::from(Uop::Kimm {
                dst: 0,
                kidx: ConstIdx(3),
            }),
            Inst::from(Uop::Ret { src: 0 }),
        ],
    )
    .expect("valid entry");
    let hook = Function::new(
        "res$deinit".to_owned(),
        FrameLayout::new(vec![SlotType::Ref, SlotType::Bool, SlotType::Raw], 1, 1)
            .expect("valid layout"),
        vec![
            Constant::FuncRef {
                key: FuncRefKey::Native("std".to_owned()),
                func: 0,
            },
            Constant::Str("fired".into()),
            Constant::Bool(false),
        ],
        vec![
            Inst::from(Uop::Funcf { frame_slots: 3 }),
            Inst::from(Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(1),
            }),
            Inst::from(Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }),
            Inst::from(Uop::Kconst {
                dst: 1,
                kidx: ConstIdx(2),
            }),
            Inst::from(Uop::Ret { src: 1 }),
        ],
    )
    .expect("valid hook");
    let module = Module::new(
        "rfire",
        TargetClass::Bytecode,
        Hash128::compute(b"rline-completion-fires"),
    );
    module.with_function(main).with_function(hook)
}

fn vm() -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install_native(native::BUILTIN_MODULE, native::builtin_module());
    reg.install_platform(Platform::std());
    let mut vm = Vm::new(reg);
    vm.capture_output();
    vm
}

#[test]
fn repl_entries_refuse_on_the_wrong_session_state() {
    let mut vm = vm();
    vm.install_dsmod(parking_session())
        .expect("the session installs");
    // an empty root: resume and drop answer their own refusal, the
    // start entry being that state's entry
    assert_eq!(
        vm.repl_resume("rline", "main", CodePc(1)),
        Err(Trap::ReplState {
            entry: ReplEntry::Resume
        })
    );
    assert_eq!(
        vm.repl_drop_binding("rline", "main", &[]),
        Err(Trap::ReplState {
            entry: ReplEntry::DropBinding
        })
    );
    // the first submission parks at the seam
    assert!(matches!(
        vm.repl_start("rline", "main"),
        Ok(ReplOutcome::Parked(_))
    ));
    // a live session never starts over its parked root
    assert_eq!(
        vm.repl_start("rline", "main"),
        Err(Trap::ReplState {
            entry: ReplEntry::Start
        })
    );
}

#[test]
fn a_landing_submission_fires_its_exit_drop() {
    let mut vm = vm();
    vm.install_dsmod(firing_session())
        .expect("the session installs");
    assert_eq!(
        vm.repl_start("rfire", "main"),
        Ok(ReplOutcome::Died(FrameAnswer::one(Value::I64(1))))
    );
    assert_eq!(
        vm.captured_output(),
        b"fired\n",
        "the submission's exit-drop hook fires at the drive's death"
    );
}
