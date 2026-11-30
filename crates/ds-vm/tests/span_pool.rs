//! The store's element-span buffer pool at the closure-build seam:
//! CLOSURE_NEW takes the capture block from the pool and the closure's
//! death returns it, so a run that builds and drops closures keeps its
//! blocks for the next build instead of paying a fresh allocation, and a
//! reused block arrives cleared. The pins: the heap drains with the
//! returned blocks sitting in the pool after the run, a later build
//! takes one back out of the pool, and that build's closure captures
//! exactly the words the run wrote — never a previous owner's.

use ds_vm::{
    Const, ConstFuncRef, FrameAnswer, FunctionDef, ModuleRegistry, ModuleVersion, Value, Vm,
    abi::{ConstIdx, FrameLayout, Inst, RcOp, SlotType, uop::Uop},
    assemble,
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

/// A pool FuncRef naming this fixture module's body, the closure header.
fn callable() -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "sp".into(),
        func: 0,
    })
}

fn def(name: &str, slots: &[SlotType], body: &[Inst]) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), 0, 2).expect("valid fixture layout"),
        pool: Vec::new(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// One closure build: the capture word staged at overlay word 0, the
/// closure word at `slot`.
fn build(capture: u16, slot: u8) -> [Inst; 2] {
    [
        Uop::Kimm {
            dst: 7,
            kidx: k(capture),
        }
        .into(),
        Uop::ClosureNew {
            dst: slot,
            func: 1,
            n: 1,
        }
        .into(),
    ]
}

/// `main`'s body: the header FuncRef at slot 1, `body`'s builds and
/// releases at slots 2 and up, then the answer. The pool carries the
/// header FuncRef at index 0 and the capture words from index 1 on,
/// the answer word last.
fn main_def(body: Vec<Inst>, captures: u16) -> FunctionDef {
    let mut slots = vec![SlotType::I64];
    slots.resize(9, SlotType::Raw);
    let mut code = vec![
        Uop::Funcf { frame_slots: 9 }.into(),
        // slot 1: the header FuncRef every build wraps
        Uop::Kconst { dst: 1, kidx: k(0) }.into(),
    ];
    code.extend(body);
    code.push(
        Uop::Kimm {
            dst: 0,
            kidx: k(captures + 1),
        }
        .into(),
    );
    code.push(Uop::Ret { src: 0 }.into());
    let mut main = def("main", &slots, &code);
    let mut pool = vec![callable()];
    for word in 1..=captures {
        pool.push(Const::I64(i64::from(word)));
    }
    pool.push(Const::I64(0));
    main.pool = pool;
    main
}

fn run(main: FunctionDef) -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install(ModuleVersion::new("sp", vec![main]).expect("valid fixture module"));
    let mut vm = Vm::new(reg);
    assert_eq!(
        vm.run("sp", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the builds and their deaths ran clean"
    );
    vm
}

/// Four closures built and dropped in one run: every block returns to
/// the store's pool, and the heap holds nothing else.
#[test]
fn dead_closures_return_their_capture_blocks_to_the_pool() {
    let mut body = Vec::new();
    for at in 0..4u8 {
        body.extend(build(u16::from(at) + 1, 2 + at));
    }
    for at in 0..4u8 {
        body.push(Inst::Rc(RcOp::Dec { src: 2 + at }));
    }
    let vm = run(main_def(body, 4));
    assert!(
        vm.objects().is_empty(),
        "every closure died with its frame's release"
    );
    assert_eq!(
        vm.objects().spans_buffered(),
        4,
        "the four capture blocks wait in the store's pool"
    );
}

/// A block that a dead closure returned serves the next build: the pool
/// empties when the second closure takes it, and that closure's captures
/// are exactly the word the run wrote — the previous owner's word is not
/// visible through the pool.
#[test]
fn a_reused_capture_block_holds_only_the_words_just_written() {
    let mut body = Vec::new();
    // build, release, then build again over the same slot
    body.extend(build(1, 2));
    body.push(Inst::Rc(RcOp::Dec { src: 2 }));
    body.extend(build(2, 2));
    let vm = run(main_def(body, 2));
    assert_eq!(
        vm.objects().spans_buffered(),
        0,
        "the second build took the first build's returned block"
    );
    let live: Vec<u32> = (0..8u32)
        .filter(|id| vm.objects().closure_at(*id).is_ok())
        .collect();
    assert_eq!(live.len(), 1, "the run's only surviving closure");
    let (_, captures) = vm
        .objects()
        .closure_at(live[0])
        .expect("the live closure reads back");
    assert_eq!(captures.len(), 1, "a one-capture block");
    assert_eq!(
        captures[0],
        Value::I64(2),
        "the block holds the second build's word"
    );
}
