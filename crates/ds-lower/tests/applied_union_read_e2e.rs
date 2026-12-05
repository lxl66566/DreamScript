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
/// are the lowerer's or the VM's. Answers the entry value beside the
/// captured stdout.
fn run_capturing(source: &str) -> (Result<FrameAnswer, ds_vm::Trap>, String) {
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
    vm.capture_output();
    let answer = vm.run("applied_union_read", "main", &[]);
    let output = String::from_utf8_lossy(vm.captured_output()).into_owned();
    (answer, output)
}

fn run_main(source: &str) -> Result<FrameAnswer, ds_vm::Trap> {
    run_capturing(source).0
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

/// A struct-pattern arm binds the applied case's payload fields through
/// the same member dispatch the field-access arm reads: the arm heads
/// the application-minted atom, and its puns bind the solved slots.
#[test]
fn a_struct_pattern_arm_binds_the_payload_fields() {
    let source = concat!(
        "tag other\n",
        "enum outer[t] { spot { x: t, y: int }, off }\n",
        "fn f(x: outer[int] | other) -> int {\n",
        "  match x {\n",
        "    spot { x, y } => x + y,\n",
        "    off => 0,\n",
        "    other => 0,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  f(spot(40, 1)) + f(off) + f(other)\n",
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

/// An `is` narrow onto the multi-case application member re-bases the
/// binder at the member's region word: the arm's dispatch tests the
/// application's own tag there and the payload binder reads one word
/// past it, while the `is` test itself reads the wide union's tag.
#[test]
fn an_is_narrow_reads_the_application_member_region() {
    let source = concat!(
        "tag other\n",
        "enum outer[t] { foo(t), bar }\n",
        "extern fn println (s: string) -> ()\n",
        "fn narrow(x: outer[int] | other) -> int {\n",
        "  if x is outer[int] {\n",
        "    match x { foo(n) => n, bar => 0 }\n",
        "  } else {\n",
        "    7\n",
        "  }\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${narrow(foo(1))} ${narrow(other)}\")\n",
        "}\n",
    );
    let (answer, output) = run_capturing(source);
    assert_eq!(answer, Ok(FrameAnswer::one(Value::I64(0))));
    assert_eq!(output, "1 7\n", "the narrowed payload and the else branch");
}

/// A wrong-case arm's tag test slides to the later arm that names the
/// case: the narrowed binder's region word decides both tests.
#[test]
fn a_wrong_case_arm_slides_to_the_matching_one() {
    let source = concat!(
        "tag other\n",
        "enum outer[t] { foo(t), bar }\n",
        "fn narrow(x: outer[int] | other) -> int {\n",
        "  if x is outer[int] {\n",
        "    match x { bar => 0, foo(n) => n }\n",
        "  } else {\n",
        "    7\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  narrow(foo(5)) + narrow(bar) + narrow(other)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(12))));
}

/// A single-case application's narrow keeps its own layout: the
/// application carries no tag of its own, so the binder reads the
/// member's region words directly.
#[test]
fn a_single_case_applications_narrow_keeps_its_layout() {
    let source = concat!(
        "tag other\n",
        "enum single[t] { only(t) }\n",
        "fn narrow(x: single[int] | other) -> int {\n",
        "  if x is single[int] {\n",
        "    match x { only(n) => n }\n",
        "  } else {\n",
        "    7\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  narrow(only(3)) + narrow(other)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(10))));
}
