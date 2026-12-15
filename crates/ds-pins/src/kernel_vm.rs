//! The tiered kernel-VM seam the pin harness shares: one `Vm::new` site
//! for every gungraun kernel, reading the forced-tier selector so the
//! pin_bake parent and its Callgrind children cannot disagree on the
//! tier a kernel measures.
//!
//! The selector ([`TIER_ENV`]) defaults to tier 1 — the interpreted
//! dispatch the committed pin table and the CI gate measure. Setting it
//! to `2` arms the VM's tier switch and routes the kernel's fixture
//! through the dsmod install door, so the load path builds the tier-2
//! lowering and the word-1 writer compiles and flips what it covers; a
//! fixture the writer refuses keeps every descriptor interpreted and
//! answers identically. The selector never changes a kernel's fixture,
//! only its install door.

use ds_mod::{Constant, FuncRefKey, Module, TargetClass};
use ds_vm::{
    Const, ConstFuncRef, FunctionDef, ModuleRegistry, ModuleVersion, Value, Vm,
    abi::{ConstIdx, FrameLayout, Inst, SlotType, uop::Uop},
};

/// The forced-tier selector, spelled after the pin harness's kernel
/// selector (`PIN_BAKE_KERNEL`): `PIN_BAKE_TIER`. Unset or `1` keeps
/// tier 1, `2` arms tier 2 for the kernels' fixtures, anything else
/// refuses.
pub const TIER_ENV: &str = "PIN_BAKE_TIER";

/// The tier a kernel's VM runs, as the selector demands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForcedTier {
    /// The interpreted dispatch: the committed pin table's tier.
    One,
    /// The tier-2 load path: the lowering builds and the word-1 writer
    /// compiles what it covers.
    Two,
}

/// Reads the selector's value: unset and `1` answer tier 1, `2` answers
/// tier 2, anything else refuses — a misspelled selector must fail the
/// run, not silently re-measure a tier the caller did not ask for.
///
/// # Panics
///
/// Panics when the value is neither `1` nor `2`.
#[must_use]
pub fn forced_tier(selector: Option<&str>) -> ForcedTier {
    match selector {
        None | Some("1") => ForcedTier::One,
        Some("2") => ForcedTier::Two,
        Some(other) => panic!("pin-bake: {TIER_ENV}={other:?} is not a tier (1 or 2)"),
    }
}

/// Reads the selector's spelling: `None` when unset, the raw string
/// otherwise.
fn selector() -> Option<String> {
    std::env::var_os(TIER_ENV).map(|raw| {
        raw.into_string()
            .unwrap_or_else(|_| panic!("pin-bake: {TIER_ENV} is not unicode"))
    })
}

/// Builds the kernel VM the selector demands. Tier 1 installs the raw
/// fixture registry exactly as the pins have always measured it; tier 2
/// hands the same fixture to the dsmod install door behind
/// [`Vm::enable_tier2`], so the load path builds the lowering and the
/// word-1 writer promotes the functions it covers.
#[must_use]
pub fn open_vm(module: &'static str, defs: Vec<FunctionDef>) -> Vm {
    open_vm_forced(module, defs, forced_tier(selector().as_deref()))
}

/// [`open_vm`] for a ds-mod payload: the same selector semantics, but
/// both tiers ride the dsmod install door — tier 1 maps the payload
/// raw, tier 2 arms the switch so the load builds the lowering and the
/// writer compiles what it covers. A payload whose pool spells a
/// callee the SSA build refuses keeps every descriptor interpreted and
/// answers identically.
///
/// # Panics
///
/// Panics when the payload fails the load checks, and when
/// [`TIER_ENV`] names no tier.
#[must_use]
pub fn open_vm_module_forced(module: Module, tier: ForcedTier) -> Vm {
    let mut vm = Vm::new(ModuleRegistry::new());
    if tier == ForcedTier::Two {
        vm.enable_tier2();
    }
    vm.install_dsmod(module)
        .expect("the dsmod payload installs");
    vm
}

/// [`open_vm`] with the tier named outright: the pure half the unit
/// pins drive, so the selector's env read stays one line and the pins
/// never mutate a shared environment.
#[must_use]
pub fn open_vm_forced(module: &'static str, defs: Vec<FunctionDef>, tier: ForcedTier) -> Vm {
    match tier {
        ForcedTier::One => {
            let mut registry = ModuleRegistry::new();
            registry.install(ModuleVersion::new(module, defs).expect("the fixture installs"));
            Vm::new(registry)
        },
        ForcedTier::Two => {
            let fixture = fixture_module(module, &defs);
            let mut vm = Vm::new(ModuleRegistry::new());
            vm.enable_tier2();
            vm.install_dsmod(fixture)
                .expect("the fixture installs behind the selector");
            vm
        },
    }
}

/// The seam fixture's module name.
pub const SEAM_MODULE: &str = "seam_kernel";

/// The pinned Lehmer sum the seam fixture answers, the interpreted
/// tier's pin constant: the workload is scalar_loop's, so the two rows
/// measure one loop on the two dispatch paths.
pub const SEAM_SUM: i64 = 230_047_953;

/// The seam fixture's iteration count, the interpreted tier's pin
/// workload.
const SEAM_ITERATIONS: i64 = 5_000_000;

/// The seam fixture: scalar_loop's Lehmer loop in a leaf named `hot`,
/// called through an interpreted root's plain call site. The root's
/// own frame spells one untouched `I32` slot — a kind outside the
/// word-1 writer's covered set — so the writer refuses the root and
/// the interpreted plain call stays the seam into `hot`'s page: a
/// plain-call root over a covered callee compiles since the world-op
/// face, and the refusal spelling keeps the crossing the baked tier-2
/// row measures (the root stages the iteration count, the seam enters
/// `hot`'s page, and the page's own body carries the
/// five-million-iteration loop the compiled dispatch's Ir rides).
#[must_use]
pub fn seam_fixture() -> Module {
    let pool: [Constant; 7] = [
        Constant::I64(1),
        Constant::I64(0),
        Constant::I64(48_271),
        Constant::I64(2_147_483_647),
        Constant::I64(2),
        Constant::I64(97),
        Constant::I64(89),
    ];
    let k = |idx: u16| ConstIdx(idx);
    // `hot(n: int) -> int`: the loop, the bound read off the parameter
    // slot
    let hot_body: Vec<Inst> = vec![
        Uop::Funcf { frame_slots: 10 }.into(),
        Uop::Kimm { dst: 1, kidx: k(0) }.into(), // x = 1
        Uop::Kimm { dst: 2, kidx: k(1) }.into(), // acc = 0
        Uop::Kimm { dst: 3, kidx: k(1) }.into(), // i = 0
        Uop::Kimm { dst: 4, kidx: k(2) }.into(), // 48271
        Uop::Kimm { dst: 5, kidx: k(3) }.into(), // p
        Uop::Kimm { dst: 6, kidx: k(0) }.into(), // one
        Uop::Kimm { dst: 9, kidx: k(1) }.into(), // zero
        Uop::MulI64 {
            dst: 7,
            lhs: 1,
            rhs: 4,
        }
        .into(),
        Uop::ModI64 {
            dst: 1,
            lhs: 7,
            rhs: 5,
        }
        .into(), // x = t % p
        Uop::Kimm { dst: 7, kidx: k(4) }.into(), // 2
        Uop::ModI64 {
            dst: 7,
            lhs: 1,
            rhs: 7,
        }
        .into(), // t = x % 2
        Uop::EqI64 {
            dst: 8,
            lhs: 7,
            rhs: 9,
        }
        .into(), // cond = t == 0
        Uop::JmpifNot {
            cond: 8,
            target: 18,
        }
        .into(),
        Uop::Kimm { dst: 7, kidx: k(5) }.into(), // 97
        Uop::ModI64 {
            dst: 7,
            lhs: 1,
            rhs: 7,
        }
        .into(), // t = x % 97
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }
        .into(), // acc += t
        Uop::Jmp { target: 21 }.into(),
        Uop::Kimm { dst: 7, kidx: k(6) }.into(), // 89
        Uop::ModI64 {
            dst: 7,
            lhs: 1,
            rhs: 7,
        }
        .into(), // t = x % 89
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 7,
        }
        .into(), // acc += t
        Uop::AddI64 {
            dst: 7,
            lhs: 3,
            rhs: 6,
        }
        .into(), // t = i + 1
        Uop::Mov { dst: 3, src: 7 }.into(),      // i = t
        Uop::LtI64 {
            dst: 8,
            lhs: 3,
            rhs: 0,
        }
        .into(), // cond = i < n
        Uop::Jmpif { cond: 8, target: 8 }.into(),
        Uop::Ret { src: 2 }.into(),
    ];
    let hot = ds_mod::Function::new(
        "hot",
        FrameLayout::new(
            vec![
                SlotType::I64,  // 0: n
                SlotType::I64,  // 1: x
                SlotType::I64,  // 2: acc
                SlotType::I64,  // 3: i
                SlotType::I64,  // 4: 48271
                SlotType::I64,  // 5: p
                SlotType::I64,  // 6: one
                SlotType::I64,  // 7: t
                SlotType::Bool, // 8: cond
                SlotType::I64,  // 9: zero
            ],
            1,
            0,
        )
        .expect("the leaf's layout"),
        pool.to_vec(),
        hot_body,
    )
    .expect("the leaf records");
    // `main() -> int`: stage the iteration count, call, return the sum
    let root_body: Vec<Inst> = vec![
        Uop::Funcf { frame_slots: 3 }.into(),
        Uop::Kimm { dst: 2, kidx: k(0) }.into(), // the outgoing slot stages n
        Uop::Call {
            callee: k(1),
            nargs: 1,
        }
        .into(), // the answer lands in the outgoing slot
        Uop::Ret { src: 2 }.into(),
    ];
    let root_pool = [Constant::I64(SEAM_ITERATIONS), Constant::FuncRef {
        key: FuncRefKey::Dep(0),
        func: 0,
    }];
    let root = ds_mod::Function::new(
        "main",
        // slot 1 is the untouched `I32` local whose kind the writer's
        // covered set lacks: the refusal that keeps the root interpreted
        // (slot 2 is the outgoing-argument area the tail reserves, its
        // kind the staged word's own)
        FrameLayout::new(vec![SlotType::I64, SlotType::I32, SlotType::I64], 0, 1)
            .expect("the root's layout"),
        root_pool.to_vec(),
        root_body,
    )
    .expect("the root records");
    Module::new(SEAM_MODULE, TargetClass::Bytecode, ds_mod::Hash128::ZERO)
        .with_function(hot)
        .with_function(root)
}

/// Drives the seam fixture through the selector's tier: the tier-2
/// baked row's child half. Tier 1 answers the pinned sum over the
/// interpreted pair; tier 2 flips `hot` behind the load door and the
/// root's call site rides the seam into the compiled page. A build
/// without the stencil target keeps both functions interpreted and
/// answers the same, which is exactly why the row skips there.
///
/// # Panics
///
/// Panics when the drive traps, when the answer drifts from
/// [`SEAM_SUM`], or when the store claims.
#[must_use]
pub fn drive_seam() -> Value {
    let mut vm = open_vm_module_forced(seam_fixture(), forced_tier(selector().as_deref()));
    vm.set_cycle_collection(false);
    let answer = vm
        .run(SEAM_MODULE, "main", &[])
        .expect("the seam kernel runs");
    let [got] = answer.as_slice() else {
        panic!("the seam kernel answers one word");
    };
    assert_eq!(
        *got,
        Value::I64(SEAM_SUM),
        "the seam kernel's sum drifted from the pinned constant"
    );
    assert!(
        vm.objects().is_empty(),
        "the seam kernel claims nothing: {} live",
        vm.objects().len()
    );
    *got
}

/// Mirrors a fixture's function defs into dsmod records: the same body
/// words decode and re-encode canonically, and the pool entries map
/// onto the payload spellings the install door resolves. Only a tier-2
/// run pays this; the tier-1 install never sees it.
fn fixture_module(name: &str, defs: &[FunctionDef]) -> Module {
    let mut built = Module::new(name, TargetClass::Bytecode, ds_mod::Hash128::ZERO);
    for def in defs {
        let body = def.code.iter().enumerate().map(|(pc, &word)| {
            Inst::decode(u32::try_from(pc).expect("pc fits u32"), word)
                .expect("the fixture words decode")
        });
        let constants: Vec<Constant> = def.pool.iter().map(pool_constant).collect();
        let record = ds_mod::Function::new(def.name.clone(), def.layout.clone(), constants, body)
            .expect("the fixture record builds");
        built = built.with_function(record);
    }
    built
}

/// Maps one fixture pool entry onto its payload spelling. The pins'
/// hand-built fixtures carry scalars, strings, the name-keyed
/// native callees, and the callable-call site shapes; the registry-id
/// and bound-artifact forms only arise from a compiler issue pass,
/// which no pin fixture runs.
fn pool_constant(entry: &Const) -> Constant {
    match entry {
        Const::I64(v) => Constant::I64(*v),
        Const::F64(v) => Constant::F64(*v),
        Const::Bool(v) => Constant::Bool(*v),
        Const::Str(raw) => Constant::Str(raw.clone()),
        Const::FuncRef(ConstFuncRef::Named { module, func }) => Constant::FuncRef {
            key: FuncRefKey::Native(module.clone()),
            func: *func,
        },
        Const::CallsSpan { nargs, answer } => Constant::CallsSpan {
            nargs: *nargs,
            answer: answer.clone(),
        },
        Const::FuncRef(other) => panic!("the pin fixtures carry no {other:?} pool entries"),
    }
}

#[cfg(test)]
mod tests {
    use ds_vm::{
        abi::{ConstIdx, FrameLayout, SlotType, uop::Uop},
        assemble,
    };

    use super::*;

    /// The selector's spellings: unset and `1` keep the interpreted
    /// tier, `2` arms tier 2.
    #[test]
    fn the_selector_reads_its_two_tiers() {
        assert_eq!(forced_tier(None), ForcedTier::One);
        assert_eq!(forced_tier(Some("1")), ForcedTier::One);
        assert_eq!(forced_tier(Some("2")), ForcedTier::Two);
    }

    /// A selector value that names no tier refuses instead of silently
    /// measuring whatever tier the default would have kept.
    #[test]
    #[should_panic(expected = "is not a tier")]
    fn the_selector_refuses_a_value_that_names_no_tier() {
        let _ = forced_tier(Some("tier2"));
    }

    /// The fixture mirror keeps the body words exact: decode, re-encode,
    /// and compare against the assembled stream, jump displacement
    /// included, and the pool entries land on their payload spellings.
    #[test]
    fn the_fixture_mirror_round_trips_the_body_words() {
        let body: Vec<Inst> = vec![
            Uop::Funcf { frame_slots: 2 }.into(),
            Uop::Kimm {
                dst: 0,
                kidx: ConstIdx(0),
            }
            .into(),
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(1),
            }
            .into(),
            Uop::AddI64 {
                dst: 1,
                lhs: 0,
                rhs: 1,
            }
            .into(),
            Uop::Ret { src: 1 }.into(),
        ];
        let def = FunctionDef {
            name: "main".into(),
            layout: FrameLayout::new(vec![SlotType::I64, SlotType::I64], 0, 0)
                .expect("valid fixture layout"),
            pool: vec![
                Const::I64(7),
                Const::Str("a".into()),
                Const::FuncRef(ConstFuncRef::Named {
                    module: "builtin".into(),
                    func: 1,
                }),
            ],
            code: assemble(&body).expect("fixture body encodes"),
        };
        let module = fixture_module("mirror", &[def]);
        let record = module.functions().first().expect("the record installs");
        assert_eq!(record.name(), "main");
        let (_, _, constants, words) = record.clone().into_parts();
        assert_eq!(words, assemble(&body).expect("fixture body encodes"));
        assert_eq!(constants.len(), 3);
        assert!(matches!(constants[0], Constant::I64(7)));
        assert!(matches!(&constants[1], Constant::Str(raw) if raw == "a"));
        assert!(matches!(
            &constants[2],
            Constant::FuncRef {
                key: FuncRefKey::Native(module),
                func: 1,
            } if module == "builtin"
        ));
    }
}
