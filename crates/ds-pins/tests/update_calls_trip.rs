//! The staged callable word's tier-pair leg: a member body whose `fn`
//! parameter carries a closure stages the Ref into the Fn slot, and the
//! dynamic call inside the compiled instance must never decode that
//! word by the slot's static kind. The writer keeps the site the
//! interpreter's (`Refused::SlotKind`), so both tiers answer the
//! program's own bytes — the regression this leg pins compiled the
//! instance and decoded the closure Ref's raw bits as a module-and-index
//! mint, trapping a wrong-callee arity fault inside the page.

use ds_pins::kernel_chain;
use ds_vm::{ModuleRegistry, Platform, Vm};

/// The minimal shape: a ds-body member (`map#update`) whose staged
/// lambda closes over a local, called from a main that drives the
/// instance and prints through the platform tail.
const SOURCE: &str = "struct st { a: int }

fn main() {
  var m = map[int, st]()
  const bump = 1
  m = m.update(1, st { a: 0 }, (s: st) => st { a: s.a + bump })
  println(\"${m.get(1).unwrap_or(st { a: -1 }).a}\")
}
";

/// The module name the chain installs the fixture under.
const MODULE: &str = "min_update";

fn install(tier2: bool) -> Vm {
    let module = kernel_chain::compiled(MODULE, SOURCE);
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::std());
    let mut vm = Vm::new(registry);
    vm.set_cycle_collection(false);
    vm.capture_output();
    if tier2 {
        vm.enable_tier2();
    }
    vm.install_dsmod(module)
        .expect("the fixture module installs");
    vm
}

/// The member instance whose body holds the staged callable word: the
/// callable instance spells the declaration's own generic names.
const INSTANCE: &str = "map[k, v]#update";

#[test]
fn the_staged_closure_word_keeps_the_instance_interpreted_and_answers_identically() {
    // tier 1: the interpreted baseline
    let mut off = install(false);
    let off_version = off
        .registry()
        .current_version(MODULE)
        .expect("the tier-1 install lands");
    assert!(
        off_version.lowering().is_none(),
        "tier 1 builds no lowering"
    );
    let off_answer = off
        .run(MODULE, "main", &[])
        .expect("tier 1 answers")
        .as_slice()
        .to_vec();

    // tier 2: the same records behind the switch
    let mut on = install(true);
    let on_version = on
        .registry()
        .current_version(MODULE)
        .expect("the tier-2 install lands");
    let lowered = on_version
        .lowering()
        .expect("the tier-2 load builds the partial lowering");
    let (pos, function) = on_version
        .functions()
        .iter()
        .enumerate()
        .find(|(_, f)| f.name.starts_with(INSTANCE))
        .unwrap_or_else(|| panic!("the {INSTANCE} instance rides the module table"));
    assert_eq!(
        function.entry.tier(),
        ds_abi::Tier::Interpreted,
        "the instance stays interpreted: its CALLS site stages a callable word the body did not \
         mint"
    );
    assert!(
        lowered.functions[pos].is_some(),
        "the instance lowers whole: the refusal is the writer's gate alone"
    );
    assert!(
        on_version
            .word1(u32::try_from(pos).expect("the instance rides the table"))
            .is_none(),
        "no page exists for the instance"
    );

    // the drives: identical answers behind the switch, the store clean
    let on_answer = on
        .run(MODULE, "main", &[])
        .expect("tier 2 answers")
        .as_slice()
        .to_vec();
    assert_eq!(off_answer, on_answer, "the tiers disagree on main");
    assert_eq!(
        String::from_utf8_lossy(on.captured_output()).trim_end(),
        "1",
        "the switch-on drive prints the program's own line"
    );
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        "1",
        "the switch-off drive prints the program's own line"
    );
    assert_eq!(
        off.objects().len(),
        on.objects().len(),
        "the tiers disagree on the drive's leftover liveness"
    );
}
