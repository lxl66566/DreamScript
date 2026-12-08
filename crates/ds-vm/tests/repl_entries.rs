//! The REPL entry protocol's state refusals: each entry needs the root
//! fiber in its own state, and a wrong state answers the dedicated trap
//! naming the entry — never an unknown-callee refusal over a virtual
//! module. The completion door beside them: a submission that lands without
//! parking fires the exit drops its final scope queued, the root drive's own
//! drain; and the session-end teardown runs the idempotent second release
//! over the hooks its passes fired after the drain.

use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
use ds_vm::{
    FIBER_ROOT, FrameAnswer, ModuleRegistry, ReplEntry, ReplOutcome, Trap, Value, Vm,
    abi::{
        CodePc, ConstIdx, FrameLayout, Inst, SlotType,
        native::HOOK_STAMP,
        uop::{Uop, rc::RcOp},
    },
    native,
    native::{BUILTIN_BOX_NEW, BUILTIN_BOX_SET, BUILTIN_REPL_PARK},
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
    let module = Module::new(
        "rfire",
        TargetClass::Bytecode,
        Hash128::compute(b"rline-completion-fires"),
    );
    module
        .with_function(main)
        .with_function(deinit_hook("res$deinit", "fired", &[]))
}

/// One `$deinit` hook of a deinit-carrying box: one borrowed `Ref`
/// parameter (the dying value's span, ignored), a constant line printed
/// through the platform console, a scalar answer — the fire door spends
/// the drive's hand-off, the body decs nothing. `extra` stages further
/// (constant, body) pairs after the print, so a hook can queue the
/// fire a later door owes beside its own line.
fn deinit_hook(name: &str, msg: &'static str, extra: &[(Vec<Constant>, Vec<Uop>)]) -> Function {
    let mut pool = vec![
        Constant::FuncRef {
            key: FuncRefKey::Native("std".to_owned()),
            func: 0,
        },
        Constant::Str(msg.into()),
        Constant::Bool(false),
    ];
    // the frame carries the base body plus the widest extra staging:
    // four overlay words cover the hooked store the extra stages
    let mut code = vec![
        Uop::Funcf { frame_slots: 6 },
        Uop::KstrBorrow {
            dst: 2,
            kidx: ConstIdx(1),
        },
        Uop::Call {
            callee: ConstIdx(0),
            nargs: 1,
        },
        Uop::Kconst {
            dst: 1,
            kidx: ConstIdx(2),
        },
        Uop::Ret { src: 1 },
    ];
    for (constants, body) in extra {
        let base = u16::try_from(pool.len()).expect("pool index fits u16");
        pool.extend(constants.iter().cloned());
        for word in body {
            let mut word = *word;
            if let Uop::KstrBorrow { kidx, .. } | Uop::Kimm { kidx, .. } = &mut word {
                *kidx = ConstIdx(kidx.0 + base);
            }
            if let Uop::Call { callee, .. } = &mut word {
                *callee = ConstIdx(callee.0 + base);
            }
            code.insert(code.len() - 2, word);
        }
    }
    Function::new(
        name.to_owned(),
        FrameLayout::new(
            vec![
                SlotType::Ref,
                SlotType::Bool,
                SlotType::Raw,
                SlotType::Raw,
                SlotType::Raw,
                SlotType::Raw,
            ],
            1,
            4,
        )
        .expect("valid layout"),
        pool,
        code,
    )
    .expect("valid hook")
}

/// A session module whose `main` mints one claimed box over a fresh
/// string payload and parks holding it: the establishment band stands
/// set in the parked frame, the body's own lowered drop (`CALL $deinit`
/// beside its staging and the band clear) unreached past the park — the
/// session-end teardown's surviving claim. The claim's hook prints its
/// own line and then stores a hooked string into a fresh box beside a
/// plain one: the displaced value's fact queues into the store's fire
/// queue under the hook's own drive, and only the pass behind the
/// claims drain can fire it — its hook pins a fresh canonical copy of
/// its literal after the drain's release ran.
fn holding_session() -> Module {
    // body slots: 0 the answer, 1 the establishment band, 2 the held box;
    // the overlay stages (payload, hook index, stamp) for the mint
    let main = Function::new(
        "main".to_owned(),
        FrameLayout::new(
            vec![
                SlotType::Raw,
                SlotType::Raw,
                SlotType::Raw,
                SlotType::Raw,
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
            Constant::FuncRef {
                key: FuncRefKey::Dep(0),
                func: 1,
            },
            Constant::Str("payload".into()),
            Constant::I64(1),
            Constant::I64(1),
        ],
        vec![
            Inst::from(Uop::Funcf { frame_slots: 8 }),
            // the claimed box over its payload
            Inst::from(Uop::KstrBorrow {
                dst: 5,
                kidx: ConstIdx(2),
            }),
            Inst::from(Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            }),
            Inst::from(Uop::Mov { dst: 2, src: 5 }),
            // the claim's establishment band: set while the claim lives
            Inst::from(Uop::TagNew {
                dst: 1,
                tag: u8::MAX - 8,
            }),
            Inst::from(Uop::Kimm {
                dst: 0,
                kidx: ConstIdx(4),
            }),
            // the body's own drop, dead code past the park: the staging
            // run, the hook call, the band clear
            Inst::from(Uop::Mov { dst: 5, src: 2 }),
            Inst::from(Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            }),
            Inst::from(Uop::TagNew {
                dst: 1,
                tag: u8::MAX - 9,
            }),
            Inst::from(Uop::Kimm {
                dst: 0,
                kidx: ConstIdx(4),
            }),
            Inst::from(Uop::Ret { src: 0 }),
        ],
    )
    .expect("valid entry");
    // the box's hook: its own line, then a hooked store displacing a
    // hooked value — the displaced fact queues under this drive
    let displacing = (
        vec![
            Constant::FuncRef {
                key: FuncRefKey::Native(native::BUILTIN_MODULE.to_owned()),
                func: BUILTIN_BOX_NEW,
            },
            Constant::FuncRef {
                key: FuncRefKey::Native(native::BUILTIN_MODULE.to_owned()),
                func: BUILTIN_BOX_SET,
            },
            Constant::Str("seed".into()),
            Constant::Str("gone".into()),
            Constant::I64(2),
        ],
        vec![
            // a fresh box over "seed": the store's answer re-stages the
            // receiver word at the head of the overlay, so both stores
            // stage beside it
            Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(2),
            },
            Uop::Call {
                callee: ConstIdx(0),
                nargs: 1,
            },
            // box := "gone" with its own `$deinit` fact
            Uop::KstrBorrow {
                dst: 3,
                kidx: ConstIdx(3),
            },
            Uop::Kimm {
                dst: 4,
                kidx: ConstIdx(4),
            },
            Uop::TagNew {
                dst: 5,
                tag: HOOK_STAMP,
            },
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 4,
            },
            // box := "seed" plain: the displaced "gone" fact queues
            Uop::KstrBorrow {
                dst: 3,
                kidx: ConstIdx(2),
            },
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 2,
            },
        ],
    );
    let module = Module::new(
        "rpin",
        TargetClass::Bytecode,
        Hash128::compute(b"rline-teardown-pins"),
    );
    // the park splices ahead of the drop's staging run: the staging run
    // and hook call stand dead past it, the band still set in the parked
    // frame, and the directory's contiguous-staging shape stays whole
    splice_park(
        module
            .with_function(main)
            .with_function(deinit_hook("res$deinit", "fired", &[displacing]))
            .with_function(deinit_hook("val$deinit", "gone", &[])),
        "main",
        6,
    )
    .expect("the splice lands")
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

/// The session-end teardown fires the parked claim's hook, and the pass
/// behind the claims drain fires what that hook queued — the displaced
/// value's fact, whose hook pins a fresh canonical copy of its literal
/// after the drain's release ran. The teardown owes that pass the
/// completion door's idempotent second release: the pinned copy dies
/// here, and only the run's legitimate survivors stay in the root's
/// store (the parked box over its payload, and the hook's own box over
/// its final content — hand-assembled shapes whose counts ride no claim
/// ledger row, so no death door decs them).
#[test]
fn a_sessions_teardown_releases_the_passes_its_hooks_repinned() {
    let mut vm = vm();
    vm.install_dsmod(holding_session())
        .expect("the session installs");
    assert!(matches!(
        vm.repl_start("rpin", "main"),
        Ok(ReplOutcome::Parked(_))
    ));
    assert_eq!(
        vm.captured_output(),
        b"",
        "nothing fires at the park: the drop is dead code past it"
    );
    vm.repl_teardown();
    assert_eq!(
        vm.captured_output(),
        b"fired\ngone\n",
        "the parked claim's hook fires, and the fact it queued fires at the pass behind the drain"
    );
    // the "gone" literal's canonical copy: pinned by the pass behind the
    // drain, released with it — the root's store drains whole once every
    // door released (the drive frames died their own deaths inside the
    // passes)
    assert!(
        vm.objects_at(FIBER_ROOT).is_empty(),
        "the teardown's second release reclaims the repinned literal"
    );
    // the scope exit is idempotent: a second pass fires nothing and
    // releases nothing new
    vm.repl_teardown();
    assert_eq!(vm.captured_output(), b"fired\ngone\n");
    assert!(vm.objects_at(FIBER_ROOT).is_empty());
}
