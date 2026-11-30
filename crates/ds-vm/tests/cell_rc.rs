//! The owning container's copy-out read: `box_get` hands the held span out
//! under exactly one fresh count per `Ref` word, the container keeping its
//! own. The pin hand-assembles the lowered reader's release sequence — one
//! dec of the answer word, then the frame's own shares — over a one-word
//! held value and asserts the store drains: a second retain leaves the held
//! element alive after the container's dying share.

use ds_vm::{
    Const, ConstFuncRef, FrameAnswer, FunctionDef, ModuleRegistry, ModuleVersion, Value, Vm,
    abi::{ConstIdx, FrameLayout, Inst, RcOp, SlotType, uop::Uop},
    assemble,
    native::{BUILTIN_BOX_GET, BUILTIN_BOX_NEW, BUILTIN_LIST_NEW},
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

/// A pool FuncRef naming a builtin core native by its contract index.
fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "builtin".into(),
        func: index,
    })
}

fn def(name: &str, slots: &[SlotType], params: usize, args: usize, body: &[Inst]) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool: Vec::new(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// The stream: slot 0 holds a fresh list (one count, the frame's), slot 1
/// the box built over it (its own edge count acquired at the construction),
/// slot 2 the staged argument and then the read's answer. The read's
/// release is one dec of the answer word; the frame's shares follow — the
/// box's death cascades into the container edge, the list word decs last.
fn balance_stream() -> FunctionDef {
    let mut main = def(
        "main",
        &[SlotType::Ref, SlotType::Ref, SlotType::Raw],
        0,
        1,
        &[
            Uop::Funcf { frame_slots: 3 }.into(),
            // slot 0 = a fresh list
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }
            .into(),
            Uop::Mov { dst: 0, src: 2 }.into(),
            // the held word staged, then the box takes its own edge count
            Uop::Mov { dst: 2, src: 0 }.into(),
            Uop::Call {
                callee: k(1),
                nargs: 1,
            }
            .into(),
            // slot 1 = the box word
            Uop::Mov { dst: 1, src: 2 }.into(),
            // the copy-out read, released once (the lowered reader's dec)
            Uop::Mov { dst: 2, src: 1 }.into(),
            Uop::Call {
                callee: k(2),
                nargs: 1,
            }
            .into(),
            RcOp::Dec { src: 2 }.into(),
            // the frame's shares: the box, then the list
            RcOp::Dec { src: 1 }.into(),
            RcOp::Dec { src: 0 }.into(),
            Uop::Kimm { dst: 2, kidx: k(3) }.into(),
            Uop::Ret { src: 2 }.into(),
        ],
    );
    main.pool = vec![
        builtin(BUILTIN_LIST_NEW),
        builtin(BUILTIN_BOX_NEW),
        builtin(BUILTIN_BOX_GET),
        Const::I64(0),
    ];
    main
}

fn registry() -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("cell_rc", vec![balance_stream()]).expect("valid fixture module"),
    );
    reg
}

#[test]
fn a_box_get_retains_the_held_word_once_and_the_heap_drains() {
    let mut vm = Vm::new(registry());
    assert_eq!(
        vm.run("cell_rc", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the read and the releases execute"
    );
    assert!(
        vm.objects().is_empty(),
        "one copy-out read leaves no held count behind: {} live",
        vm.objects().len()
    );
}
