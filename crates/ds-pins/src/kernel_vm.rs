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
use ds_vm::{Const, ConstFuncRef, FunctionDef, ModuleRegistry, ModuleVersion, Vm, abi::Inst};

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

/// Builds the kernel VM the selector demands. Tier 1 installs the raw
/// fixture registry exactly as the pins have always measured it; tier 2
/// hands the same fixture to the dsmod install door behind
/// [`Vm::enable_tier2`], so the load path builds the lowering and the
/// word-1 writer promotes the functions it covers.
#[must_use]
pub fn open_vm(module: &'static str, defs: Vec<FunctionDef>) -> Vm {
    let selector = std::env::var_os(TIER_ENV).map(|raw| {
        raw.into_string()
            .unwrap_or_else(|_| panic!("pin-bake: {TIER_ENV} is not unicode"))
    });
    open_vm_forced(module, defs, forced_tier(selector.as_deref()))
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
/// hand-built fixtures carry scalars, strings, and the name-keyed
/// native callees; the registry-id and bound-artifact forms only arise
/// from a compiler issue pass, which no pin fixture runs.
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
