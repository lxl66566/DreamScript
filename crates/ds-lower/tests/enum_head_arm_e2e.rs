//! The bare enum-head arm end to end: a non-generic enum head mints no
//! atom of its own, so the arm label tests the head's case atoms over
//! the scrutinee's members — the same intersection the checker's
//! coverage walk proves — the multi-tag dispatch jumping one arm, the
//! catchall binder receiving the remainder, a guarded head arm sliding
//! into a later head arm on the guard's failure, and an or-arm of two
//! heads folding both case sets into one dispatch entry.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const PRELUDE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "\n",
);

/// One source run end to end: parse -> check -> lower -> write -> read
/// back -> install -> run, asserting the check is clean so failures
/// are the lowerer's or the VM's.
fn run_main(source: &str) -> Result<FrameAnswer, ds_vm::Trap> {
    let combined = format!("{PRELUDE}{source}");
    let mut files = Files::new();
    let id = files.add_source("enum_head_probe.ds", &combined);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the probe checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        "enum_head_probe",
        Hash128::compute(combined.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the probe lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.run("enum_head_probe", "main", &[])
}

/// One two-file run end to end: the first file's `main` runs over a
/// package that also carries the second file's declarations — the
/// merged-namespace composition every multi-file session serves.
fn run_two_files(first: &str, second: &str) -> Result<FrameAnswer, ds_vm::Trap> {
    let combined_first = format!("{PRELUDE}{first}");
    let mut files = Files::new();
    let a = files.add_source("binder_side.ds", &combined_first);
    let b = files.add_source("private_case.ds", second);
    let asts = [
        parse(&files, a).expect("the first file parses"),
        parse(&files, b).expect("the second file parses"),
    ];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the package checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        "binder_side",
        Hash128::compute(combined_first.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the package lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.run("binder_side", "main", &[])
}

/// The head arm dispatches on its case atoms: each enum value lands in
/// the head arm whatever its case, and the catchall binder takes the
/// remainder alone.
#[test]
fn the_head_arm_tests_its_case_set_and_narrows_the_catchall() {
    let source = concat!(
        "enum mark { red, green { n: int } }\n",
        "fn f(x: mark | int) -> int {\n",
        "  match x {\n",
        "    mark => 0,\n",
        "    i => i + 1,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(red) + f(green(2)) + f(7)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(8))));
}

/// Two head arms over one scrutinee hold their own case sets, and an
/// or-arm of two heads folds both sets into one dispatch entry.
#[test]
fn head_arms_and_or_arms_fold_whole_case_sets() {
    let source = concat!(
        "enum mark { red, green }\n",
        "enum tone { dark, light }\n",
        "fn f(x: mark | tone | int) -> int {\n",
        "  match x {\n",
        "    mark => 1,\n",
        "    tone => 2,\n",
        "    i => i + 3,\n",
        "  }\n",
        "}\n",
        "fn g(x: mark | tone | int) -> int {\n",
        "  match x {\n",
        "    mark | tone => 1,\n",
        "    i => i + 1,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(red) + f(green) + f(dark) + f(light) + f(0) + g(red) + g(light) + g(4)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(16))));
}

/// A guarded head arm binds nothing (the scrutinee copy the binder
/// shape would take never happens), and the failed guard slides into
/// the later head arm before the catchall.
#[test]
fn a_guarded_head_arm_slides_into_the_later_head_arm() {
    let source = concat!(
        "enum ioerr { notfound, other }\n",
        "fn f(x: ioerr | int, flag: bool) -> int {\n",
        "  match x {\n",
        "    ioerr if flag == true => 0,\n",
        "    ioerr => 1,\n",
        "    i => i + 1,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(notfound, true) + f(notfound, false) + f(0, true)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(2))));
}
/// A foreign file's private case label never claims a binder arm: the
/// bare label serves its defining file alone, so an arm spelled with
/// the same name stays the catchall binder — the checker's unit-tag
/// read draws the visibility gate and the lowerer's atom resolution
/// draws the same one, instead of staging a member test the scrutinee
/// has no member for.
#[test]
fn a_foreign_private_case_label_keeps_the_binder_reading() {
    let first = concat!(
        "enum err { timeout }\n",
        "fn f(x: err | int) -> int {\n",
        "  match x {\n",
        "    timeout => 0,\n",
        "    h => h + 7,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(timeout) + f(5)\n",
        "}\n",
    );
    let second = "enum heavy { h }\n";
    assert_eq!(
        run_two_files(first, second),
        Ok(FrameAnswer::one(Value::I64(12))),
        "the binder arm takes the remainder across the private label"
    );
}
