//! The retirement sweep's fact-row judge: a container element's hook fact
//! names the minting version row, and the sweep must keep that row standing
//! for as long as the fact stands. A swap that detaches the minting row
//! while the fact rides a live container would otherwise retire the row,
//! and the fire the container's death stages later resolves through the
//! freed row — the `pinned` tripwire panics here, and a later install that
//! reuses the row would drive the wrong module's hook instead. What the
//! fixtures pin:
//!
//! - the parked session's swap keeps the minting row while its frame names it.
//! - the re-pointed session loses the frame namer, and the next swap must still keep the row: the
//!   list element's fact judges it.
//! - the session-end teardown fires the element's hook exactly once, under the row it names.

use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
use ds_vm::{
    ModuleRegistry, ReplOutcome, Vm,
    abi::{
        CodePc, ConstIdx, FrameLayout, Inst, SlotType,
        native::HOOK_STAMP,
        uop::{Uop, rc::RcOp},
    },
    native,
    native::{BUILTIN_BOX_NEW, BUILTIN_LIST_NEW, BUILTIN_LIST_PUSH},
    platform::Platform,
    splice_park,
};

fn call(idx: u16, nargs: u8) -> Inst {
    Inst::from(Uop::Call {
        callee: ConstIdx(idx),
        nargs,
    })
}

fn native_ref(func: u32) -> Constant {
    Constant::FuncRef {
        key: FuncRefKey::Native(native::BUILTIN_MODULE.to_owned()),
        func,
    }
}

/// The observer hook `res$deinit`: one borrowed `Ref` parameter, a constant
/// line through the platform console, a scalar answer.
fn hook() -> Function {
    Function::new(
        "res$deinit".to_owned(),
        FrameLayout::new(vec![SlotType::Ref, SlotType::Bool, SlotType::Raw], 1, 1)
            .expect("valid layout"),
        vec![
            Constant::FuncRef {
                key: FuncRefKey::Native("std".to_owned()),
                func: 0,
            },
            Constant::Str("element gone".into()),
            Constant::Bool(false),
        ],
        vec![
            Inst::from(Uop::Funcf { frame_slots: 3 }),
            Inst::from(Uop::KstrBorrow {
                dst: 2,
                kidx: ConstIdx(1),
            }),
            call(0, 1),
            Inst::from(Uop::Kconst {
                dst: 1,
                kidx: ConstIdx(2),
            }),
            Inst::from(Uop::Ret { src: 1 }),
        ],
    )
    .expect("valid hook")
}

/// The session body: one list holding one claimed box whose hook fact names
/// the minting version's row, the list kept live in body slot 0 at the park.
fn keeper_main() -> Function {
    // body slots 0..5, overlay 5..9 (arg area 4)
    Function::new(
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
                SlotType::Raw,
            ],
            0,
            4,
        )
        .expect("valid layout"),
        vec![
            native_ref(BUILTIN_LIST_NEW),    // k0
            native_ref(BUILTIN_BOX_NEW),     // k1
            Constant::Str("payload".into()), // k2
            Constant::I64(1),                // k3: the hook's function-table index
            native_ref(BUILTIN_LIST_PUSH),   // k4
        ],
        vec![
            Inst::from(Uop::Funcf { frame_slots: 9 }),
            call(0, 0),
            Inst::from(Uop::Mov { dst: 0, src: 5 }),
            Inst::from(Uop::KstrBorrow {
                dst: 5,
                kidx: ConstIdx(2),
            }),
            Inst::from(Uop::Kimm {
                dst: 6,
                kidx: ConstIdx(3),
            }),
            Inst::from(Uop::TagNew {
                dst: 7,
                tag: HOOK_STAMP,
            }),
            call(1, 3),
            Inst::from(Uop::Mov { dst: 1, src: 5 }),
            Inst::from(Uop::Mov { dst: 5, src: 0 }),
            Inst::from(Uop::Mov { dst: 6, src: 1 }),
            call(4, 2),
            Inst::from(RcOp::Dec { src: 1 }),
            // the exit the splice parks at (pc = code.len() - 1 at splice time)
            Inst::from(Uop::Ret { src: 0 }),
        ],
    )
    .expect("valid entry")
}

fn session(name: &str, hash: &[u8]) -> Module {
    let module = Module::new(name, TargetClass::Bytecode, Hash128::compute(hash));
    let module = module.with_function(keeper_main()).with_function(hook());
    splice_park(module, "main", 12).expect("the splice lands")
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
fn a_list_fact_surviving_a_row_retirement_resolves_a_freed_row() {
    let mut vm = vm();
    // v1: the session parks holding the list whose element fact names v1.
    vm.install_dsmod(session("rline", b"rline-v1"))
        .expect("v1 installs");
    assert!(
        matches!(vm.repl_start("rline", "main"), Ok(ReplOutcome::Parked(_))),
        "the session parks holding the binding"
    );
    // v2's swap: the sweep keeps v1 (the parked entry frame names it).
    vm.install_dsmod(session("rline", b"rline-v2"))
        .expect("v2 installs");
    // the submission re-points the frame into v2: the park call re-parks at
    // the same seam (the spliced body is identical), and v1 loses its last
    // frame namer.
    assert!(
        matches!(
            vm.repl_resume("rline", "main", CodePc(13)),
            Ok(ReplOutcome::Parked(_))
        ),
        "the re-pointed session parks again"
    );
    // v3's swap: nothing names v1 any more, and the list element's fact is
    // invisible to the sweep's judge — v1's row retires and frees.
    vm.install_dsmod(session("rline", b"rline-v3"))
        .expect("v3 installs");
    // the session-end teardown kills the list; the element's fire resolves
    // under the retired row.
    vm.repl_teardown();
    let out = String::from_utf8_lossy(vm.captured_output());
    assert_eq!(
        out, "element gone\n",
        "the fact fires exactly once, under the row it names"
    );
}
