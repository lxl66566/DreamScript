//! The application-qualified constructor and destructuring at a union
//! position carrying two applications of one generic enum head: the
//! bracket argument beside the case path names the application the
//! construction fills, the `is` narrow picks one member out, and the
//! narrowed binder's case arm reads the payload. The lowerer needed no
//! case machinery for the spelling: `case_value_for`/`applied_case_value`
//! already take the checked type's application, and the arm's dispatch
//! reads the checker's directed tag record.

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
    let id = files.add_source("applied_case_spelling.ds", &combined);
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
        "applied_case_spelling",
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
    let answer = vm.run("applied_case_spelling", "main", &[]);
    let output = String::from_utf8_lossy(vm.captured_output()).into_owned();
    (answer, output)
}

fn run_main(source: &str) -> Result<FrameAnswer, ds_vm::Trap> {
    run_capturing(source).0
}

/// Both applications construct into the union position, the `is` narrow
/// picks each member out, and the narrowed binder's arm reads the
/// scalar payload.
#[test]
fn both_applications_construct_and_narrow() {
    let source = concat!(
        "tag other\n",
        "enum slot[t] { filled { v: t }, empty }\n",
        "fn read(u: slot[int] | slot[string] | other) -> int {\n",
        "  if u is slot[int] {\n",
        "    match u {\n",
        "      slot::filled(v) => v + 1,\n",
        "      _ => 0,\n",
        "    }\n",
        "  } else {\n",
        "    0\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  const n: slot[int] | slot[string] | other = slot::filled[int](40)\n",
        "  const s: slot[int] | slot[string] | other = slot::filled[string](\"hi\")\n",
        "  read(n) * 100 + read(s)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(4100))));
}

/// The second application's payload reads through the `is` narrow over
/// the same union position: the string application's case arm binds the
/// string word and prints it.
#[test]
fn the_second_application_reads_through_the_narrow() {
    let source = concat!(
        "tag other\n",
        "enum slot[t] { filled { v: t }, empty }\n",
        "extern fn println (s: string) -> ()\n",
        "fn read(u: slot[int] | slot[string] | other) -> string {\n",
        "  if u is slot[string] {\n",
        "    match u {\n",
        "      slot::filled(v) => v,\n",
        "      _ => \"empty\",\n",
        "    }\n",
        "  } else {\n",
        "    \"other\"\n",
        "  }\n",
        "}\n",
        "fn main() -> () {\n",
        "  const n: slot[int] | slot[string] | other = slot::filled[int](7)\n",
        "  const s: slot[int] | slot[string] | other = slot::filled[string](\"hi\")\n",
        "  println(\"${read(n)} ${read(s)}\")\n",
        "}\n",
    );
    let (answer, output) = run_capturing(source);
    assert_eq!(answer, Ok(FrameAnswer::one(Value::I64(0))));
    assert_eq!(output, "other hi\n", "both applications' arms");
}

/// The widened union discriminates the applications' own tags: a
/// two-application union's `is` test selects the member the bracket
/// argument constructed.
#[test]
fn the_widened_union_discriminates_the_application_tags() {
    let source = concat!(
        "enum slot[t] { filled { v: t }, empty }\n",
        "fn which(u: slot[int] | slot[string]) -> int {\n",
        "  if u is slot[int] {\n",
        "    1\n",
        "  } else if u is slot[string] {\n",
        "    2\n",
        "  } else {\n",
        "    3\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  const n: slot[int] | slot[string] = slot::filled[int](7)\n",
        "  const s: slot[int] | slot[string] = slot::filled[string](\"hi\")\n",
        "  which(n) * 10 + which(s)\n",
        "}\n",
    );
    assert_eq!(run_main(source), Ok(FrameAnswer::one(Value::I64(12))));
}
