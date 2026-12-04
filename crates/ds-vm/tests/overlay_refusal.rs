//! The answer overlay's refusal: a native answers a span wider than the
//! caller's argument area, so the CALL site answers `RetSpanTooWide`
//! rather than writing past the area, and the answer's words stay with
//! the counts the native acquired for them. Those counts are the calling
//! frame's claims, so the trap's drain is their only owner from there:
//! the refusal strands none of them, and the payload's own container
//! still fires its hook exactly once.

use ds_vm::{
    Const, ConstFuncRef, FIBER_ROOT, FunctionDef, ModuleRegistry, ModuleVersion, Platform, RefId,
    Trap, Vm,
    abi::{
        ConstIdx, FrameLayout, Inst, SlotType,
        native::{BUILTIN_BOX_GET, BUILTIN_BOX_NEW, BUILTIN_BOX_READ, HOOK_STAMP},
        uop::Uop,
    },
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

fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "builtin".into(),
        func: index,
    })
}

fn local(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "ov".into(),
        func: index,
    })
}

/// The observer hook `res$deinit`: the dying span's two borrowed words
/// (ignored), one constant line through the platform console, a scalar
/// answer.
fn hook(msg: &'static str) -> FunctionDef {
    def(
        "res$deinit",
        &[SlotType::Ref, SlotType::Bool, SlotType::Raw, SlotType::Raw],
        2,
        2,
        vec![
            Const::FuncRef(ConstFuncRef::Named {
                module: "std".into(),
                func: 0,
            }),
            Const::Str(msg.into()),
            Const::Bool(false),
        ],
        &[
            Uop::Funcf { frame_slots: 4 }.into(),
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

/// The minting entry: one box over a two-word span (a string and a flag),
/// optionally under a hook fact, then a call to `narrow`, whose one-word
/// argument area cannot hold the read's two-word answer.
fn minter(hooked: bool) -> FunctionDef {
    let mut body: Vec<Inst> = vec![
        Uop::Funcf { frame_slots: 5 }.into(),
        Uop::KstrBorrow { dst: 1, kidx: k(0) }.into(),
        Uop::Kconst { dst: 2, kidx: k(1) }.into(),
    ];
    if hooked {
        body.push(Uop::Kimm { dst: 3, kidx: k(2) }.into());
        body.push(
            Uop::TagNew {
                dst: 4,
                tag: HOOK_STAMP,
            }
            .into(),
        );
    }
    let tail: [Inst; 5] = [
        Uop::Call {
            callee: k(4),
            nargs: if hooked { 4 } else { 2 },
        }
        .into(),
        Uop::Mov { dst: 0, src: 1 }.into(),
        Uop::Mov { dst: 1, src: 0 }.into(),
        Uop::Call {
            callee: k(3),
            nargs: 1,
        }
        .into(),
        Uop::Halt { slot: 0 }.into(),
    ];
    body.extend(tail);
    def(
        "main",
        &[
            SlotType::Ref,
            SlotType::Ref,
            SlotType::Bool,
            SlotType::I64,
            SlotType::Tag,
        ],
        0,
        4,
        vec![
            Const::Str("payload".into()), // k0: the payload's string word
            Const::Bool(true),            // k1: the payload's flag word
            Const::I64(2),                // k2: the hook's function-table index
            local(1),                     // k3: the narrow reader
            builtin(BUILTIN_BOX_NEW),     // k4
        ],
        &body,
    )
}

/// The narrow caller: one argument word in the area, so the read's
/// two-word answer has nowhere to land. `box_read` never refuses; the
/// `box_get` twin is the copy-out read.
fn narrower(row: u32) -> FunctionDef {
    def(
        "narrow",
        &[SlotType::Ref, SlotType::Ref],
        1,
        1,
        vec![builtin(row)],
        &[
            Uop::Funcf { frame_slots: 2 }.into(),
            Uop::Mov { dst: 1, src: 0 }.into(),
            Uop::Call {
                callee: k(0),
                nargs: 1,
            }
            .into(),
            Uop::Halt { slot: 0 }.into(),
        ],
    )
}

fn registry(defs: Vec<FunctionDef>) -> Vm {
    let module = ModuleVersion::new("ov", defs).expect("valid ov module");
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::std());
    registry.install(module);
    let mut vm = Vm::new(registry);
    vm.capture_output();
    vm
}

/// The word of the box's held string word, by its interned content.
fn payload_word(vm: &Vm) -> RefId {
    (0..16)
        .map(|id| RefId::new(FIBER_ROOT, id))
        .find(|word| vm.delivered_str(*word) == Some("payload"))
        .expect("the payload's string word is interned")
}

/// The `RetSpanTooWide` shape both pins answer: the read's two-word span
/// against the caller's one-word area.
fn refused(vm: &mut Vm) -> Trap {
    match vm.run("ov", "main", &[]) {
        Err(trap) => trap,
        Ok(answer) => panic!("the narrow call site refuses: {answer:?}"),
    }
}

/// A copy-out read's answer is refused after the native retained one
/// count per `Ref` word for it: the trap's drain releases that count with
/// the frame's own, so the refused answer strands nothing and the payload
/// frees with the box.
#[test]
fn a_refused_get_answer_releases_what_it_retained() {
    let mut vm = registry(vec![minter(false), narrower(BUILTIN_BOX_GET)]);
    assert_eq!(refused(&mut vm), Trap::RetSpanTooWide {
        span: 2,
        caller_area: 1,
    });
    let payload = payload_word(&vm);
    assert_eq!(
        vm.objects_at(FIBER_ROOT).rc_at(payload.id()),
        Ok(3),
        "the box's edge, the staged word's claim, and the refused answer's retain"
    );
    assert!(
        vm.release_interrupted(FIBER_ROOT),
        "the trapped root releases"
    );
    assert_eq!(
        vm.objects_at(FIBER_ROOT).rc_at(payload.id()),
        Err(Trap::UnknownObject { obj: payload.id() }),
        "the refused answer's retain releases with the frame: the payload frees"
    );
}

/// A borrowed read's answer is refused after the payload's container
/// minted its hook fact: the container's dying share is the only count
/// left, so the trap's drain fires the fact exactly once.
#[test]
fn a_refused_read_answer_fires_the_containers_fact() {
    let mut vm = registry(vec![
        minter(true),
        narrower(BUILTIN_BOX_READ),
        hook("payload gone"),
    ]);
    assert_eq!(refused(&mut vm), Trap::RetSpanTooWide {
        span: 2,
        caller_area: 1,
    });
    assert!(
        vm.release_interrupted(FIBER_ROOT),
        "the trapped root releases"
    );
    assert_eq!(
        vm.captured_output(),
        b"payload gone\n",
        "the box's fact fires once at the trap's drain"
    );
}
