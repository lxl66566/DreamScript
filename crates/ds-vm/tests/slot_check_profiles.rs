//! The slot-check profile contract: one corpus, two builds, identical
//! answers. The `relaxed-slots` feature elides the dispatch arms'
//! per-access bounds and write type checks into debug assertions; this
//! file is the differential test the elision boundary requires — every
//! fixture below runs through the elided paths (scalar arith reads and
//! writes, the typed readers, the fused pairs, the string loads, the
//! call staging and its answer slide, the `Raw`-staged call boundary)
//! and asserts its golden answer, so running the file under both
//! feature states asserts the two builds execute the corpus
//! identically. The staging boundary (the checked twins behind the
//! entry checks, capture staging, inter-frame staged reads, and
//! native-result staging) keeps its runtime checks in both profiles,
//! and the wrong-type `Raw` fixture here traps through it in each of
//! them.
//!
//! The hand-assembled slot-abuse fixtures are checked-profile only: the
//! relaxed build downgrades exactly these traps to debug assertions, so
//! a debug-profile run panics in them (the assertion doing its job) and
//! a release-profile run is unspecified within memory safety — the
//! boundary contract pins them only where the runtime check stands.

use ds_vm::{
    Const, ConstFuncRef, FrameAnswer, FunctionDef, ModuleRegistry, ModuleVersion, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, I64, Raw, Ref},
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
    body: &[Uop],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool,
        code: assemble(body).expect("fixture body encodes"),
    }
}

fn self_ref(func: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "profiles".into(),
        func,
    })
}

/// Function-table order: 0 scalar, 1 loopsum, 2 strings, 3 twice,
/// 4 callside, 5 raw_stage_wrong.
fn registry() -> ModuleRegistry {
    let scalar = def(
        "scalar",
        &[I64, I64, I64, I64, Bool],
        2,
        0,
        vec![Const::I64(2), Const::I64(2), Const::I64(1)],
        &[
            Uop::Funcf { frame_slots: 5 },
            Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // t = x + y
            Uop::MulI64 {
                dst: 2,
                lhs: 2,
                rhs: 0,
            }, // t *= x
            Uop::Kimm { dst: 3, kidx: k(0) }, // the load half of a fused pair
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            }, // t += 2 (fuses with pc3)
            Uop::Kimm { dst: 3, kidx: k(1) },
            Uop::ShlI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            }, // t <<= 2
            Uop::LtI64 {
                dst: 4,
                lhs: 0,
                rhs: 1,
            }, // x < y
            Uop::JmpifNot {
                cond: 4,
                target: 10,
            },
            Uop::WrapAddI64 {
                dst: 2,
                lhs: 2,
                rhs: 0,
            }, // t = t +% x
            Uop::Ret { src: 2 },
        ],
    );
    let loopsum = def(
        "loopsum",
        &[I64, I64, I64, I64, Bool],
        1,
        0,
        vec![Const::I64(0), Const::I64(0), Const::I64(1)],
        &[
            Uop::Funcf { frame_slots: 5 },
            Uop::Kimm { dst: 1, kidx: k(0) }, // sum = 0
            Uop::Kimm { dst: 2, kidx: k(1) }, // i = 0
            Uop::LtI64 {
                dst: 4,
                lhs: 2,
                rhs: 0,
            }, // i < n (fuses with pc4)
            Uop::JmpifNot { cond: 4, target: 9 },
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 2,
            }, // sum += i
            Uop::Kimm { dst: 3, kidx: k(2) },
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            }, // i += 1
            Uop::Jmp { target: 3 }, // the back edge
            Uop::Ret { src: 1 },
        ],
    );
    let strings = def(
        "strings",
        &[Ref, Ref, Bool, Ref, Ref],
        0,
        0,
        vec![
            Const::Str("alpha".into()),
            Const::Str("beta".into()),
            Const::Str("alphabeta".into()),
        ],
        &[
            Uop::Funcf { frame_slots: 5 },
            Uop::Kstr { dst: 0, kidx: k(0) }, // the claiming load
            Uop::KstrBorrow { dst: 1, kidx: k(0) }, // the borrow load of the same content
            Uop::EqStr {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // one object: true
            Uop::Kstr { dst: 3, kidx: k(1) }, // claim beta
            Uop::StrCat {
                dst: 3,
                lhs: 0,
                rhs: 3,
            }, // "alphabeta", a fresh heap string
            Uop::Kstr { dst: 4, kidx: k(2) }, // claim the same content as a const
            Uop::EqStr {
                dst: 2,
                lhs: 3,
                rhs: 4,
            }, // content equality across the intern: true
            Uop::Ret { src: 2 },
        ],
    );
    let twice = def("twice", &[I64, I64], 1, 0, vec![Const::I64(2)], &[
        Uop::Funcf { frame_slots: 2 },
        Uop::Kimm { dst: 1, kidx: k(0) },
        Uop::MulI64 {
            dst: 0,
            lhs: 0,
            rhs: 1,
        },
        Uop::Ret { src: 0 },
    ]);
    let callside = def("callside", &[I64, I64], 1, 1, vec![self_ref(3)], &[
        Uop::Funcf { frame_slots: 2 },
        Uop::Mov { dst: 1, src: 0 }, // stage x into the outgoing area
        Uop::Call {
            callee: k(0),
            nargs: 1,
        }, // twice(x); the answer overlays slot 1
        Uop::Ret { src: 1 },
    ]);
    // the Raw-staged call boundary: a Bool word staged where the callee
    // takes an I64 — the staging check reads it through the checked
    // reader in every profile, so this traps in both builds.
    let raw_stage_wrong = def(
        "raw_stage_wrong",
        &[Raw],
        0,
        1,
        vec![Const::Bool(true), self_ref(3)],
        &[
            Uop::Funcf { frame_slots: 1 },
            Uop::Kconst { dst: 0, kidx: k(0) }, // Bool into a Raw slot
            Uop::Call {
                callee: k(1),
                nargs: 1,
            },
            Uop::Ret { src: 0 },
        ],
    );
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("profiles", vec![
            scalar,
            loopsum,
            strings,
            twice,
            callside,
            raw_stage_wrong,
        ])
        .expect("valid fixture module"),
    );
    reg
}

#[test]
fn the_corpus_executes_identically_across_slot_check_profiles() {
    let mut vm = Vm::new(registry());
    // scalar: t = ((3+5)*3+2)<<2 = 104, x<y so +% 3 -> 107
    assert_eq!(
        vm.run("profiles", "scalar", &[Value::I64(3), Value::I64(5)]),
        Ok(FrameAnswer::one(Value::I64(107)))
    );
    // scalar, false leg: x<y fails, no wrap add -> ((5+3)*5+2)<<2 = 168
    assert_eq!(
        vm.run("profiles", "scalar", &[Value::I64(5), Value::I64(3)]),
        Ok(FrameAnswer::one(Value::I64(168)))
    );
    // loopsum: 0+..+9
    assert_eq!(
        vm.run("profiles", "loopsum", &[Value::I64(10)]),
        Ok(FrameAnswer::one(Value::I64(45)))
    );
    // loopsum, zero iterations
    assert_eq!(
        vm.run("profiles", "loopsum", &[Value::I64(0)]),
        Ok(FrameAnswer::one(Value::I64(0)))
    );
    // strings: claim and borrow share the pinned object, the concat
    // equals the same-content const
    assert_eq!(
        vm.run("profiles", "strings", &[]),
        Ok(FrameAnswer::one(Value::Bool(true)))
    );
    // the staged call: twice(21) = 42, the answer overlays the staged slot
    assert_eq!(
        vm.run("profiles", "callside", &[Value::I64(21)]),
        Ok(FrameAnswer::one(Value::I64(42)))
    );
    // the same call site twice in one vm: the inline-cached hit answers
    // identically
    assert_eq!(
        vm.run("profiles", "callside", &[Value::I64(9)]),
        Ok(FrameAnswer::one(Value::I64(18)))
    );
    assert!(
        vm.objects().is_empty(),
        "the run's claims all drained: {} live",
        vm.objects().len()
    );
}

/// The staging boundary keeps its runtime type check in BOTH profiles:
/// a Bool word staged into a `Raw` overlay against an I64 callee
/// parameter traps through the checked staged reader, whatever build
/// runs. This is the boundary contract's always-on half.
#[test]
fn the_raw_staging_boundary_checks_the_staged_word_in_both_profiles() {
    let mut vm = Vm::new(registry());
    let got = vm.run("profiles", "raw_stage_wrong", &[]);
    match got {
        Err(Trap::CallLayout(err)) => {
            assert!(
                matches!(err, ds_vm::abi::SlideError::TypeMismatch { .. }),
                "the staging refusal names the type mismatch: {err:?}"
            );
        },
        other => panic!("the Raw-staged type mismatch traps at the staging boundary: {other:?}"),
    }
}

/// The entry boundary keeps its runtime checks in BOTH profiles: a
/// wrong-typed host argument traps at `entry_checks`, and a wrong arity
/// traps before any body runs.
#[test]
fn the_entry_boundary_checks_host_arguments_in_both_profiles() {
    let mut vm = Vm::new(registry());
    let got = vm.run("profiles", "scalar", &[Value::Bool(true), Value::I64(5)]);
    assert!(
        matches!(got, Err(Trap::SlotTypeMismatch { expected: I64, .. })),
        "the entry check refuses a Bool staged into an I64 parameter: {got:?}"
    );
    let got = vm.run("profiles", "scalar", &[Value::I64(1)]);
    assert!(
        matches!(
            got,
            Err(Trap::ArityMismatch {
                expected: 2,
                given: 1
            })
        ),
        "the entry check refuses the short argument list: {got:?}"
    );
}

/// Checked-profile only: the dispatch arms' slot checks are real traps
/// here. Under `relaxed-slots` these become debug assertions, so this
/// fixture compiles out of the elided build (a debug-profile run would
/// panic in the assertion, and a release-profile run is unspecified
/// within memory safety — the elision boundary's documented residual
/// risk).
#[cfg(not(feature = "relaxed-slots"))]
#[test]
fn the_checked_profile_traps_hand_assembled_slot_abuse() {
    use ds_vm::abi::{Inst, RcOp};

    // a read past the layout's last slot
    let abused = def("abuse_read", &[I64, I64], 1, 0, vec![], &[
        Uop::Funcf { frame_slots: 2 },
        Uop::AddI64 {
            dst: 1,
            lhs: 5,
            rhs: 0,
        }, // slot 5 is out of range
        Uop::Ret { src: 1 },
    ]);
    let mut reg = ModuleRegistry::new();
    reg.install(ModuleVersion::new("abuse", vec![abused]).expect("validate_body admits the body"));
    let mut vm = Vm::new(reg);
    assert_eq!(
        vm.run("abuse", "abuse_read", &[Value::I64(1)]),
        Err(Trap::SlotOutOfRange {
            slot: 5,
            frame_slots: 2
        }),
        "the checked profile traps the out-of-range slot read"
    );

    // a Bool word written into an I64 slot
    let mut wrong_write = def(
        "abuse_write",
        &[I64, Bool],
        0,
        0,
        vec![Const::Bool(true)],
        &[
            Uop::Funcf { frame_slots: 2 },
            Uop::Kconst { dst: 0, kidx: k(0) }, // Bool into an I64 slot
            Uop::Ret { src: 0 },
        ],
    );
    wrong_write.pool = vec![Const::Bool(true)];
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("abuse2", vec![wrong_write]).expect("validate_body admits the body"),
    );
    let mut vm = Vm::new(reg);
    let got = vm.run("abuse2", "abuse_write", &[]);
    assert!(
        matches!(
            got,
            Err(Trap::SlotTypeMismatch {
                slot: 0,
                expected: I64,
                actual: Bool
            })
        ),
        "the checked profile traps the wrong-type write: {got:?}"
    );

    // a counted read past the layout's last slot: install admits every RC
    // operand byte, so the dispatcher's bounds check is the trap
    let rc_abuse = FunctionDef {
        name: "abuse_rc".into(),
        layout: FrameLayout::new(vec![I64, I64], 1, 0).expect("valid fixture layout"),
        pool: vec![],
        code: assemble(&[
            Inst::Uop(Uop::Funcf { frame_slots: 2 }),
            Inst::Rc(RcOp::Dec { src: 5 }), // slot 5 is out of range
            Inst::Uop(Uop::Ret { src: 0 }),
        ])
        .expect("fixture body encodes"),
    };
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("abuse_rc", vec![rc_abuse]).expect("validate_body admits the body"),
    );
    let mut vm = Vm::new(reg);
    assert_eq!(
        vm.run("abuse_rc", "abuse_rc", &[Value::I64(1)]),
        Err(Trap::SlotOutOfRange {
            slot: 5,
            frame_slots: 2
        }),
        "the checked profile traps the out-of-range counted read"
    );
}
