//! The parse-loop page: minimal source fixtures whose main rides the
//! covered checked/fallible str rows and the tag-test join — the shape
//! that caught the scratch pool handing a fresh word over a carried
//! frame slot. Each fixture's main must flip behind the switch and
//! answer identically on both tiers; the reader stop index and the ok
//! values fold into one scalar, so a lost or replaced answer word moves
//! it.

use ds_pins::kernel_chain;
use ds_vm::{ModuleRegistry, ModuleVersion, Platform, Vm};

/// The golden the fixture prints on an honest page.
const GOLDEN: &str = "result: 123";

/// The fixture: a straight-line checked parse whose union answer crosses
/// the tag-test join, the ok value the only carrier of the printed
/// result.
const PARSE_SOURCE: &str = r#"fn main() -> () {
  const n = "123".parse_int().err((_: parse_err) => -1)
  println("result: ${n}")
}
"#;

/// The str-chain fixture: a helper whose checked `substring` window
/// answer crosses the tag-test join (the ok/err lambda extraction) into
/// `parse_int`'s fallible answer, folded over a loop — the surface shape
/// the strings kernel's reader rides, the page wrongness its flipped
/// main printed as `result: 0` before the scratch pool's origin moved
/// past every slot position.
const STR_CHAIN_MODULE: &str = "str_chain";
const STR_CHAIN_SOURCE: &str = r#"fn pick(s: string, start: int) -> int {
  const sub = s.substring(start, start + 2).ok((x: string) => x).err((_: none) => "")
  sub.parse_int().err((_: parse_err) => 0)
}

fn main() -> () {
  const s = "1234567890"
  var i = 0
  var acc = 0
  while i < 9 {
    acc += pick(s, i)
    i += 1
  }
  println(str(acc))
}
"#;

/// The str-chain golden: the two-digit windows "12".."90", summed.
const STR_CHAIN_GOLDEN: &str = "494";

fn install(name: &str, source: &str, tier2: bool) -> Vm {
    let module = kernel_chain::compiled(name, source);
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

/// Asserts the named functions' pages flip behind the switch (no-op on a
/// target the stencil gate refuses, where nothing compiles).
fn assert_flipped(version: &ModuleVersion, names: &[&str]) {
    if !ds_jit::word1::available() {
        return;
    }
    let lowered = version
        .lowering()
        .expect("the tier-2 load builds the partial lowering");
    let version_functions = version.functions();
    for name in names {
        let (pos, _) = version_functions
            .iter()
            .enumerate()
            .find(|(_, function)| function.name == *name)
            .unwrap_or_else(|| panic!("{name} rides the module table"));
        assert!(
            lowered.refusals[pos].is_none(),
            "{name}'s own lowering stands"
        );
        let pos = u32::try_from(pos).expect("the table fits u32");
        assert!(
            version.word1(pos).is_some(),
            "{name}'s page flips: the covered rows serve the site"
        );
    }
}

#[test]
fn the_parse_fixture_flips_and_answers_identically_behind_the_tier_switch() {
    let mut off = install("parse_min", PARSE_SOURCE, false);
    let off_answer = off
        .run("parse_min", "main", &[])
        .expect("the tier-1 drive answers");

    let mut on = install("parse_min", PARSE_SOURCE, true);
    let on_version = on
        .registry()
        .current_version("parse_min")
        .expect("the tier-2 install lands");
    assert_flipped(on_version, &["main"]);
    let on_answer = on
        .run("parse_min", "main", &[])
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

#[test]
fn the_str_chain_fixture_flips_and_answers_identically_behind_the_tier_switch() {
    let mut off = install(STR_CHAIN_MODULE, STR_CHAIN_SOURCE, false);
    let off_answer = off
        .run(STR_CHAIN_MODULE, "main", &[])
        .expect("the tier-1 drive answers");

    let mut on = install(STR_CHAIN_MODULE, STR_CHAIN_SOURCE, true);
    let on_version = on
        .registry()
        .current_version(STR_CHAIN_MODULE)
        .expect("the tier-2 install lands");
    assert_flipped(on_version, &["pick", "main"]);
    let on_answer = on
        .run(STR_CHAIN_MODULE, "main", &[])
        .expect("the tier-2 drive answers");
    assert_eq!(off_answer, on_answer, "the tiers disagree on main");
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        STR_CHAIN_GOLDEN,
        "the tier-1 drive prints the golden sum"
    );
    assert_eq!(
        String::from_utf8_lossy(on.captured_output()).trim_end(),
        STR_CHAIN_GOLDEN,
        "the tier-2 drive prints the golden sum"
    );
}
