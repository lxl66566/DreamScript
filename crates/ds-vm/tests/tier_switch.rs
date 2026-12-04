//! The tier switch's pins: the load path builds the ds-jit SSA only
//! behind the switch, stores it on the installed version for the later
//! word-1 writer, and answers tier-1 identically in both switch states —
//! a module the lowering refuses stores no lowering and never refuses
//! the load, and every entry descriptor stays interpreted (the word-1
//! flip has no writer yet).

use ds_mod::{Constant, FuncRefKey, Function, Hash128, Module, TargetClass};
use ds_vm::{
    FrameAnswer, ModuleRegistry, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, I64},
        Tier,
        uop::Uop,
    },
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn layout(slots: &[SlotType], params: usize, args: usize) -> FrameLayout {
    FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout")
}

/// The canonical parity fixture: every word kind it uses is inside the
/// lowering's covered set (constants, typed arithmetic and comparisons,
/// branches, plain and tail calls, returns), so the whole module lowers.
fn parity(depth: i64) -> Module {
    let even = Function::new(
        "even",
        layout(&[I64, Bool, I64, I64], 1, 1),
        vec![
            Constant::I64(0),
            Constant::I64(1),
            Constant::Bool(true),
            Constant::FuncRef {
                key: FuncRefKey::Dep(0), // enclosing module: odd, table index 1
                func: 1,
            },
        ],
        vec![
            Uop::Funcf { frame_slots: 4 },
            Uop::Kimm { dst: 2, kidx: k(0) },
            Uop::EqI64 {
                dst: 1,
                lhs: 0,
                rhs: 2,
            },
            Uop::Jmpif { cond: 1, target: 7 },
            Uop::Kimm { dst: 2, kidx: k(1) },
            Uop::SubI64 {
                dst: 3,
                lhs: 0,
                rhs: 2,
            },
            Uop::Callt {
                callee: k(3),
                nargs: 1,
            },
            Uop::Kconst { dst: 1, kidx: k(2) },
            Uop::Ret { src: 1 },
        ],
    )
    .expect("valid function");
    let odd = Function::new(
        "odd",
        layout(&[I64, Bool, I64, I64], 1, 1),
        vec![
            Constant::I64(0),
            Constant::I64(1),
            Constant::Bool(false),
            Constant::FuncRef {
                key: FuncRefKey::Dep(0), // enclosing module: even, table index 0
                func: 0,
            },
        ],
        vec![
            Uop::Funcf { frame_slots: 4 },
            Uop::Kimm { dst: 2, kidx: k(0) },
            Uop::EqI64 {
                dst: 1,
                lhs: 0,
                rhs: 2,
            },
            Uop::Jmpif { cond: 1, target: 7 },
            Uop::Kimm { dst: 2, kidx: k(1) },
            Uop::SubI64 {
                dst: 3,
                lhs: 0,
                rhs: 2,
            },
            Uop::Callt {
                callee: k(3),
                nargs: 1,
            },
            Uop::Kconst { dst: 1, kidx: k(2) },
            Uop::Ret { src: 1 },
        ],
    )
    .expect("valid function");
    let main = Function::new(
        "main",
        layout(&[I64], 0, 1),
        vec![Constant::I64(depth), Constant::FuncRef {
            key: FuncRefKey::Dep(0),
            func: 0,
        }],
        vec![
            Uop::Funcf { frame_slots: 1 },
            Uop::Kimm { dst: 0, kidx: k(0) }, // stage the depth
            Uop::Call {
                callee: k(1),
                nargs: 1,
            },
            Uop::Halt { slot: 0 }, // the returned bool overlays the staged word
        ],
    )
    .expect("valid function");
    Module::new(
        "mut",
        TargetClass::Bytecode,
        Hash128::compute(b"parity source"),
    )
    .with_function(even)
    .with_function(odd)
    .with_function(main)
}

/// Switch off (the default): the install stores no lowering and tier 1
/// answers. Every pre-existing ds-vm test runs in this state, which is
/// the byte-identical proof.
#[test]
fn the_switch_stays_off_by_default() {
    let mut vm = Vm::new(ModuleRegistry::new());
    let row = vm.install_dsmod(parity(4)).expect("module installs");
    let version = vm.registry().version(row).expect("the row is live");
    assert!(version.lowering().is_none(), "no switch, no lowering");
    assert_eq!(
        vm.run("mut", "main", &[]),
        Ok(FrameAnswer::one(Value::Bool(true)))
    );
}

/// Switch on, covered body: the lowering rides the installed version in
/// table order, every descriptor stays interpreted (the word-1 flip has
/// no writer yet), and tier-1 answers are unchanged.
#[test]
fn the_switch_builds_the_ssa_for_a_covered_body() {
    let mut vm = Vm::new(ModuleRegistry::new());
    vm.enable_tier2();
    let row = vm.install_dsmod(parity(4)).expect("module installs");
    let version = vm.registry().version(row).expect("the row is live");
    let lowered = version.lowering().expect("the covered module lowers");
    assert_eq!(lowered.name, "mut");
    assert_eq!(lowered.index_of("even"), Some(0));
    assert_eq!(lowered.index_of("odd"), Some(1));
    assert_eq!(lowered.functions.len(), 3);
    for f in version.functions() {
        assert_eq!(f.entry.tier(), Tier::Interpreted, "word 1 stays null");
        assert_eq!(
            f.entry.resolve(),
            f.entry.tier1_prologue(),
            "resolution still routes through word 0"
        );
    }
    assert_eq!(
        vm.run("mut", "main", &[]),
        Ok(FrameAnswer::one(Value::Bool(true)))
    );
    assert_eq!(
        vm.run("mut", "even", &[Value::I64(5)]),
        Ok(FrameAnswer::one(Value::Bool(false)))
    );
}

/// Switch on, refused body: the ARENA_MARK word is outside the
/// lowering's boundary, so the version carries no lowering — the refusal
/// is storage absence, never a load refusal or a behavior change, and
/// the same body answers identically in both switch states.
#[test]
fn a_refused_body_stores_no_lowering_and_answers_tier1() {
    let refused = || {
        let main = Function::new(
            "main",
            layout(&[I64, I64], 0, 1),
            vec![Constant::I64(42)],
            vec![
                Uop::Funcf { frame_slots: 2 },
                Uop::ArenaMark { dst: 1 },
                Uop::Kimm { dst: 0, kidx: k(0) },
                Uop::Halt { slot: 0 },
            ],
        )
        .expect("valid function");
        Module::new(
            "refused",
            TargetClass::Bytecode,
            Hash128::compute(b"refused"),
        )
        .with_function(main)
    };
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(refused()).expect("module installs");
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(refused())
        .expect("the refusal is not a load refusal");
    let version = on.registry().version(row).expect("the row is live");
    assert!(version.lowering().is_none(), "a refused body lowers not");
    let answer = Ok(FrameAnswer::one(Value::I64(42)));
    assert_eq!(off.run("refused", "main", &[]), answer);
    assert_eq!(on.run("refused", "main", &[]), answer);
}

/// Switch on, deps walk: the root and every installed dependency carry
/// their lowerings, exactly like a directly installed module.
#[test]
fn the_switch_rides_the_deps_walk() {
    let leaf = |name: &str| {
        let answer = Function::new(
            "answer",
            layout(&[I64], 0, 0),
            vec![Constant::I64(1)],
            vec![
                Uop::Funcf { frame_slots: 1 },
                Uop::Kimm { dst: 0, kidx: k(0) },
                Uop::Ret { src: 0 },
            ],
        )
        .expect("valid function");
        Module::new(
            name,
            TargetClass::Bytecode,
            Hash128::compute(name.as_bytes()),
        )
        .with_function(answer)
    };
    let root = leaf("root").with_dep("leaf", Hash128::compute(b"leaf"));
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    on.load(root, |name, _| Some(leaf(name)))
        .expect("the walk installs");
    for name in ["root", "leaf"] {
        let lowered = on
            .registry()
            .current_version(name)
            .expect("installed")
            .lowering();
        assert!(lowered.is_some(), "{name} lowered behind the switch");
    }
}
