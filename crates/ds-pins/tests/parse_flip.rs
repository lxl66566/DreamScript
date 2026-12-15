//! The parse-loop page: a minimal source fixture whose main rides the
//! covered checked/fallible str rows and the tag-test join — the shape
//! that caught the scratch pool handing a fresh word over a carried
//! frame slot. The fixture's main must flip behind the switch and answer
//! identically on both tiers; the reader stop index and the ok value
//! fold into one scalar, so a lost or replaced answer word moves it.

use ds_pins::kernel_chain;
use ds_vm::{ModuleRegistry, Platform, Vm};

const MODULE: &str = "parse_min";

/// The fixture: a straight-line checked parse whose union answer crosses
/// the tag-test join, the ok value the only carrier of the printed
/// result.
const SOURCE: &str = r#"fn main() -> () {
  const n = "123".parse_int().err((_: parse_err) => -1)
  println("result: ${n}")
}
"#;

/// The golden the fixture prints on an honest page.
const GOLDEN: &str = "result: 123";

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
    vm.install_dsmod(module).expect("the fixture installs");
    vm
}

#[test]
fn the_parse_fixture_flips_and_answers_identically_behind_the_tier_switch() {
    let mut off = install(false);
    let off_answer = off
        .run(MODULE, "main", &[])
        .expect("the tier-1 drive answers");

    let mut on = install(true);
    let on_version = on
        .registry()
        .current_version(MODULE)
        .expect("the tier-2 install lands");
    let lowered = on_version
        .lowering()
        .expect("the tier-2 load builds the partial lowering");
    let (main_pos, _) = on_version
        .functions()
        .iter()
        .enumerate()
        .find(|(_, function)| function.name == "main")
        .expect("main rides the module table");
    assert!(
        lowered.refusals[main_pos].is_none(),
        "main's own lowering stands"
    );
    if ds_jit::word1::available() {
        assert!(
            on_version
                .word1(u32::try_from(main_pos).expect("main rides the table"))
                .is_some(),
            "main's page flips: the covered parse row serves the checked call"
        );
    }
    let on_answer = on
        .run(MODULE, "main", &[])
        .expect("the tier-2 drive answers");
    assert_eq!(off_answer, on_answer, "the tiers disagree on main");
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        GOLDEN,
        "the tier-1 drive prints the golden line"
    );
    assert_eq!(
        String::from_utf8_lossy(on.captured_output()).trim_end(),
        GOLDEN,
        "the tier-2 drive prints the golden line"
    );
}
