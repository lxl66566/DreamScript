//! The closure build's staged-span acquire: CLOSURE_NEW adopts one edge
//! count per `Ref` capture before the object exists, so a capture word
//! naming no live object traps mid-block. The closure is then never
//! allocated, and the counts the block already took release with the trap
//! while the stripped capture facts answer to the refusal queue — the fire
//! door's staleness gate drops a span naming a freed capture (the hook
//! cannot drive over it), so the refused staging strands neither a count
//! nor a fact.

use ds_vm::{
    Const, ConstFuncRef, FIBER_ROOT, FunctionDef, ModuleRegistry, ModuleVersion, Trap, Vm,
    abi::{ConstIdx, FrameLayout, Inst, RcOp, SlotType, native::HOOK_STAMP, uop::Uop},
    assemble,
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

fn local(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "acq".into(),
        func: index,
    })
}

/// The closure body: never called — the refused build leaves no object.
fn body() -> FunctionDef {
    def("body", &[SlotType::Raw], 0, 0, vec![Const::I64(0)], &[
        Uop::Funcf { frame_slots: 1 }.into(),
        Uop::Kimm { dst: 0, kidx: k(0) }.into(),
        Uop::Ret { src: 0 }.into(),
    ])
}

/// The observer hook `res$deinit`: one borrowed `Ref` parameter (the dying
/// span), a constant line through the platform console, a scalar answer.
fn observer() -> FunctionDef {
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
            Const::Str("built".into()),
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
    )
}

/// The build: a kept capture and a freed one, the fact's stamp, then the
/// closure over the four staged words. The dead word is the block's second
/// capture, so the acquire takes the first capture's count before it
/// refuses.
fn main_def() -> FunctionDef {
    def(
        "main",
        &[
            SlotType::I64,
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
        vec![
            Const::Str("kept".into()), // k0
            Const::Str("gone".into()), // k1
            Const::I64(2),             // k2: the observer's function index
            local(1),                  // k3: the closure body
            Const::I64(0),             // k4: the answer, never written
        ],
        &[
            Uop::Funcf { frame_slots: 8 }.into(),
            // the two captures: the second frees its own word, and the
            // overlay copies keep naming it
            Uop::Kstr { dst: 1, kidx: k(0) }.into(),
            Uop::Kstr { dst: 2, kidx: k(1) }.into(),
            Inst::Rc(RcOp::Dec { src: 2 }),
            Inst::Rc(RcOp::Dec { src: 2 }),
            Uop::Mov { dst: 4, src: 1 }.into(),
            Uop::Mov { dst: 5, src: 2 }.into(),
            Uop::Kimm { dst: 6, kidx: k(2) }.into(),
            Uop::TagNew {
                dst: 7,
                tag: HOOK_STAMP,
            }
            .into(),
            Uop::Kconst { dst: 3, kidx: k(3) }.into(),
            Uop::ClosureNew {
                dst: 0,
                func: 3,
                n: 4,
            }
            .into(),
            Uop::Kimm { dst: 0, kidx: k(4) }.into(),
            Uop::Ret { src: 0 }.into(),
        ],
    )
}

/// The build over a scalar `Fn` capture and a freed `Ref` capture: the
/// scalar's wrapper closure is allocated after the acquire walk, so the
/// trap leaves no wrapper behind. Two words free in order, the second on
/// the allocator's head, so the capture word naming the first stays dead
/// across the whole build.
fn wrap_def() -> FunctionDef {
    def(
        "wrap",
        &[
            SlotType::I64, // the answer, never written
            SlotType::Raw, // the first freed word's source
            SlotType::Raw, // the second freed word's source
            SlotType::Raw, // the closure body
            SlotType::Raw, // the staged scalar capture
            SlotType::Raw, // the staged freed capture
        ],
        0,
        2,
        vec![
            Const::Str("a".into()), // k0
            Const::Str("b".into()), // k1
            local(1),               // k2: the scalar fn capture
            Const::I64(0),          // k3: the answer, never written
        ],
        &[
            Uop::Funcf { frame_slots: 6 }.into(),
            Uop::Kstr { dst: 1, kidx: k(0) }.into(),
            Uop::Kstr { dst: 2, kidx: k(1) }.into(),
            Inst::Rc(RcOp::Dec { src: 1 }),
            Inst::Rc(RcOp::Dec { src: 1 }),
            Inst::Rc(RcOp::Dec { src: 2 }),
            Inst::Rc(RcOp::Dec { src: 2 }),
            Uop::Kconst { dst: 3, kidx: k(2) }.into(),
            Uop::Kconst { dst: 4, kidx: k(2) }.into(),
            Uop::Mov { dst: 5, src: 1 }.into(),
            Uop::ClosureNew {
                dst: 0,
                func: 3,
                n: 2,
            }
            .into(),
            Uop::Kimm { dst: 0, kidx: k(3) }.into(),
            Uop::Ret { src: 0 }.into(),
        ],
    )
}

#[test]
fn a_refused_closure_build_releases_the_captures_it_adopted() {
    let mut registry = ModuleRegistry::new();
    registry.install(
        ModuleVersion::new("acq", vec![main_def(), body(), observer()])
            .expect("valid fixture module"),
    );
    let mut vm = Vm::new(registry);
    // the freed capture refuses the build at its own word
    assert_eq!(
        vm.run("acq", "main", &[]),
        Err(Trap::UnknownObject { obj: 1 }),
        "the build traps on the freed capture"
    );
    assert_eq!(
        vm.objects_at(FIBER_ROOT).rc_at(0),
        Ok(2),
        "the adopted capture's edge released: the frame claim and the pin stand"
    );
    assert!(
        vm.release_interrupted(FIBER_ROOT),
        "the trapped root leaves"
    );
    assert_eq!(
        vm.captured_output(),
        b"",
        "the gated fire drops a span naming a freed capture"
    );
    assert!(
        vm.objects_at(FIBER_ROOT).is_empty(),
        "the refused build strands no count"
    );
}

/// The scalar capture's wrapper closure is the outer object's edge by its
/// birth count alone, so an acquire walk's refusal must find no wrapper:
/// the pin reads the store empty right after the trap, before the kept
/// frames release.
#[test]
fn a_refused_closure_build_wraps_no_fn_capture() {
    let mut registry = ModuleRegistry::new();
    registry.install(
        ModuleVersion::new("acq", vec![main_def(), body(), observer(), wrap_def()])
            .expect("valid fixture module"),
    );
    let mut vm = Vm::new(registry);
    assert_eq!(
        vm.run("acq", "wrap", &[]),
        Err(Trap::UnknownObject { obj: 0 }),
        "the build traps on the freed capture"
    );
    assert_eq!(
        vm.objects_at(FIBER_ROOT).len(),
        0,
        "the refused build allocates no wrapper"
    );
    assert!(
        vm.release_interrupted(FIBER_ROOT),
        "the trapped root leaves"
    );
    assert!(
        vm.objects_at(FIBER_ROOT).is_empty(),
        "the refused build strands no count"
    );
}
