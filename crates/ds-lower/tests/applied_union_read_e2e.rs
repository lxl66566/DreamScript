//! A union scrutinee narrowed to a generic enum application member:
//! the case arm's tag dispatch tests the application's own tag first,
//! the case's at the application's region word, and the arm's binders
//! and value tests read the case's payload one span past it. Each
//! payload shape — a scalar, a struct's fields, a tuple's slots, and a
//! nested union — is read inside the arm and runs on tier 1.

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
    let id = files.add_source("applied_union_read.ds", &combined);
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
        "applied_union_read",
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
    vm.run("applied_union_read", "main", &[])
}

/// A scalar payload binder reads the application member's own word: the
/// dispatch tests the application's tag before the case's.
#[test]
fn a_scalar_payload_reads_out_of_the_wide_union() {
    let source = concat!(
        "tag other\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[int] | other) -> int {\n",
        "  match x {\n",
        "    foo(n) => n + 1,\n",
        "    bar => 0,\n",
        "    other => 0,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(foo(41)) + f(bar) + f(other)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(42))));
}

/// A struct payload's fields read through the case's own region offsets.
#[test]
fn a_struct_payloads_fields_read() {
    let source = concat!(
        "tag other\n",
        "struct point { x: int, y: int }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[point] | other) -> int {\n",
        "  match x {\n",
        "    foo(p) => p.x + p.y,\n",
        "    bar => 0,\n",
        "    other => 0,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(foo(point { x: 40, y: 1 })) + f(bar) + f(other)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(41))));
}

/// A tuple payload reads whole out of the arm, and destructures at the
/// caller.
#[test]
fn a_tuple_payload_reads_whole() {
    let source = concat!(
        "tag other\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[(int, int)] | other) -> (int, int) {\n",
        "  match x {\n",
        "    foo(t) => t,\n",
        "    bar => (0, 0),\n",
        "    other => (1, 1),\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  const (a, b) = f(foo((40, 2)))\n",
        "  const (c, d) = f(bar)\n",
        "  const (e, g) = f(other)\n",
        "  a + b + c + d + e + g\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(44))));
}

/// A payload that is itself a union reads as its own span inside the
/// application: the arm's binder carries the payload word and the nested
/// match dispatches on it.
#[test]
fn a_nested_union_payload_reads() {
    let source = concat!(
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[inner] | inner) -> int {\n",
        "  match x {\n",
        "    foo(i) => match i { duo => 1, mono => 2 },\n",
        "    bar => 0,\n",
        "    duo => 3,\n",
        "    mono => 4,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(foo(duo)) * 10000 + f(foo(mono)) * 1000 + f(bar) * 100 + f(duo) * 10 + f(mono)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(12_034))));
}

/// The application's unit case is a member of the wide union too: a bare
/// arm tests the application's tag and then the shared unit case's.
#[test]
fn an_applications_unit_case_dispatches_inside_a_wide_union() {
    let source = concat!(
        "enum inner { duo, mono }\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn f(x: outer[inner] | inner) -> int {\n",
        "  match x {\n",
        "    foo(_) => 10,\n",
        "    bar => 20,\n",
        "    duo => 30,\n",
        "    mono => 40,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(foo(duo)) + f(bar) + f(duo) + f(mono)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(100))));
}
