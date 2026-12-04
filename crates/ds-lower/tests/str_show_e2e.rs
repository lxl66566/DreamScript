//! The explicit `str(v)` conversion over a `show`-carrying operand end to
//! end: the call stages the same solved `show` dispatch the interpolation
//! hole stages, so `str(v)` and `"${v}"` print identical text for a derived
//! struct and a `bytes` value. A list and a tuple carry no `show` instance:
//! both spellings refuse at the checker (pinned in ds-check's type_of
//! suite), never at the lowering's internal boundary.

use ds_diag::{Files, human};
use ds_lower::lower;
use ds_meta::analyze;
use ds_mod::{Hash128, read_checked, write};
use ds_parse::parse;
use ds_stdlib::AMBIENT_SOURCE;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// Parses, checks, lowers, and installs one inline source over the ambient
/// package, then runs `main` and returns the captured stdout.
fn run_stdout(body: &str) -> String {
    let mut files = Files::new();
    let ambient = files.add_source("ambient.ds", AMBIENT_SOURCE);
    let id = files.add_source("inline.ds", body);
    let asts = [
        parse(&files, ambient).expect("the ambient parses"),
        parse(&files, id).expect("the source parses"),
    ];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the source checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        "inline",
        Hash128::compute(body.as_bytes()),
        &analyzed.asts,
        &analyzed,
    )
    .expect("the source lowers");
    let bytes = write(lowered.module());
    let module = read_checked(&bytes, body.as_bytes()).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    assert_eq!(
        vm.run("inline", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0)))
    );
    String::from_utf8(vm.captured_output().to_vec()).expect("stdout is UTF-8")
}

/// A derived struct and a `bytes` value answer the explicit call and the
/// hole with the same rendered text: the explicit call's operand resolves
/// the same `show` instance the hole records.
#[test]
fn explicit_str_matches_the_hole_over_show_carriers() {
    let stdout = run_stdout(concat!(
        "#[derive(show)]\n",
        "struct point { x: int, y: int }\n",
        "fn main() -> () {\n",
        "  const p = point { x: 1, y: 2 }\n",
        "  println(str(p))\n",
        "  println(\"${p}\")\n",
        "  const b = bytes_of([b'a', b'b'])\n",
        "  println(str(b))\n",
        "  println(\"${b}\")\n",
        "}\n",
    ));
    assert_eq!(
        stdout,
        concat!(
            "point { x: 1, y: 2 }\n",
            "point { x: 1, y: 2 }\n",
            "bytes[97, 98]\n",
            "bytes[97, 98]\n",
        )
    );
}

/// A printable operand keeps its direct conversion: the explicit call and
/// the hole answer the same scalar text beside the show-carrying operand.
#[test]
fn explicit_str_keeps_the_printable_conversion() {
    let stdout = run_stdout(concat!(
        "fn main() -> () {\n",
        "  println(str(42))\n",
        "  println(\"${42}\")\n",
        "  println(str(\"word\"))\n",
        "  println(\"${\"word\"}\")\n",
        "}\n",
    ));
    assert_eq!(stdout, "42\n42\nword\nword\n");
}
