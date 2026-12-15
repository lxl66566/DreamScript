//! The owning container's construction doors: `Heaps::alloc_cell` and
//! `alloc_shared_cell` take one edge count per `Ref` word of the staged
//! span through the store's span door, so a word naming no live object
//! refuses the whole construction and the counts the span already took
//! release. The pins hand-assemble frames whose second staged word was
//! freed: the earlier word reads its frame claim back and no container is
//! born.

use ds_vm::{
    Const, ConstFuncRef, FIBER_ROOT, FunctionDef, ModuleRegistry, ModuleVersion, Trap, Vm,
    abi::{ConstIdx, FrameLayout, Inst, RcOp, SlotType, native::CELL_SHARED_STAMP, uop::Uop},
    assemble,
    native::BUILTIN_BOX_NEW,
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

fn def(
    name: &str,
    slots: &[SlotType],
    args: usize,
    pool: Vec<Const>,
    body: &[Inst],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), 0, args).expect("valid fixture layout"),
        pool,
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// `box_new` over `[a kept word, a freed word]`: the acquire takes the
/// first word's count before the second refuses the construction.
fn plain_def() -> FunctionDef {
    def(
        "plain",
        &[
            SlotType::I64, // the answer, never written
            SlotType::Ref, // the kept source word
            SlotType::Raw, // the staged kept word
            SlotType::Raw, // the staged freed word
        ],
        2,
        vec![
            Const::Str("held".into()), // k0
            Const::Str("gone".into()), // k1
            builtin(BUILTIN_BOX_NEW),  // k2
            Const::I64(0),             // k3
        ],
        &[
            Uop::Funcf { frame_slots: 4 }.into(),
            Uop::Kstr { dst: 1, kidx: k(0) }.into(),
            Uop::Kstr { dst: 3, kidx: k(1) }.into(),
            RcOp::Dec { src: 3 }.into(),
            RcOp::Dec { src: 3 }.into(),
            Uop::Mov { dst: 2, src: 1 }.into(),
            Uop::Call {
                callee: k(2),
                nargs: 2,
            }
            .into(),
            Uop::Kimm { dst: 0, kidx: k(3) }.into(),
            Uop::Ret { src: 0 }.into(),
        ],
    )
}

/// The shared flavor's mint: the leading marker word, then the same kept
/// and freed pair behind it.
fn shared_def() -> FunctionDef {
    def(
        "shared",
        &[
            SlotType::I64, // the answer, never written
            SlotType::Ref, // the kept source word
            SlotType::Raw, // the staged marker word
            SlotType::Raw, // the staged kept word
            SlotType::Raw, // the staged freed word
        ],
        3,
        vec![
            Const::Str("held".into()), // k0
            Const::Str("gone".into()), // k1
            builtin(BUILTIN_BOX_NEW),  // k2
            Const::I64(0),             // k3
        ],
        &[
            Uop::Funcf { frame_slots: 5 }.into(),
            Uop::Kstr { dst: 1, kidx: k(0) }.into(),
            Uop::Kstr { dst: 4, kidx: k(1) }.into(),
            RcOp::Dec { src: 4 }.into(),
            RcOp::Dec { src: 4 }.into(),
            Uop::Mov { dst: 3, src: 1 }.into(),
            Uop::TagNew {
                dst: 2,
                tag: CELL_SHARED_STAMP,
            }
            .into(),
            Uop::Call {
                callee: k(2),
                nargs: 3,
            }
            .into(),
            Uop::Kimm { dst: 0, kidx: k(3) }.into(),
            Uop::Ret { src: 0 }.into(),
        ],
    )
}

fn registry() -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("cell_new_acquire", vec![plain_def(), shared_def()])
            .expect("valid fixture module"),
    );
    reg
}

/// The refused construction's balance: the kept word reads its frame
/// claim back, and the released run leaves an empty store.
fn assert_refused_construction(entry: &str) {
    let mut vm = Vm::new(registry());
    assert_eq!(
        vm.run("cell_new_acquire", entry, &[]),
        Err(Trap::UnknownObject { obj: 1 }),
        "the construction traps on the freed word"
    );
    assert_eq!(
        vm.objects_at(FIBER_ROOT).rc_at(0),
        Ok(2),
        "the adopted word's edge released: the frame claim and the row's pin stand"
    );
    assert!(
        vm.release_interrupted(FIBER_ROOT),
        "the trapped root leaves"
    );
    assert!(
        vm.objects_at(FIBER_ROOT).is_empty(),
        "the refused construction strands no count: {} live",
        vm.objects_at(FIBER_ROOT).len()
    );
}

/// The plain owning container's construction.
#[test]
fn a_refused_box_new_releases_the_counts_the_span_already_took() {
    assert_refused_construction("plain");
}

/// The shared cell's construction over the same refused span.
#[test]
fn a_refused_shared_cell_new_releases_the_counts_the_span_already_took() {
    assert_refused_construction("shared");
}
