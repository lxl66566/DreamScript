//! A self-assignment end to end: the store's replacement release skips
//! the words the incoming value still occupies in place (a self-store
//! replaces nothing), so every spelling runs green with a drained heap —
//! the direct self-assignment, the aliasing-read variant, the scalar
//! twin, wider spans (a struct, a union-typed var), the field-terminated
//! place store, the deinit-carrying var (no hook fires for a store that
//! replaces no value), and the loop-carried rollover. Before the skip the
//! release dec'd the word the store re-stored, the slot reading a spent
//! count (`trap: reference 0 names no heap object`).

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{Lowered, lower};
use ds_mod::{Hash128, read_checked, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const ATOMS: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "extern fn println (s: string) -> ()\n",
);

/// The declared-atom preamble plus one body.
fn source(body: &str) -> String {
    format!("{ATOMS}{body}")
}

/// Parse, check, and lower one source, asserting the check is clean so
/// failures are the lowerer's.
fn lower_clean(name: &str, source: &str) -> Lowered {
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds"), source);
    let asts = [parse(&files, id).expect("the source parses")];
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
    lower(name, Hash128::compute(source.as_bytes()), &asts, &analyzed).expect("the source lowers")
}

/// Runs one source's `main`, asserting the golden stdout, the scalar 0
/// answer, and a fully drained heap.
fn run_drains(name: &str, source: &str, stdout: &str) {
    let lowered = lower_clean(name, source);
    let bytes = write(lowered.module());
    let module = read_checked(&bytes, source.as_bytes()).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    assert_eq!(
        vm.run(name, "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the run answers its scalar tail"
    );
    assert_eq!(vm.captured_output(), stdout.as_bytes(), "the golden stdout");
    assert!(
        vm.objects().is_empty(),
        "the heap drains ({} live)",
        vm.objects().len()
    );
}

/// The direct self-assignment the corpus found, plus its scalar twin:
/// the same spelling over a counted word and a plain scalar.
#[test]
fn the_direct_self_assignment_and_its_scalar_twin_run_green() {
    run_drains(
        "self_direct",
        &source(concat!(
            "fn main() -> int {\n",
            "  var out = \"seed\"\n",
            "  out = out\n",
            "  println(out)\n",
            "  0\n",
            "}\n",
        )),
        "seed\n",
    );
    run_drains(
        "self_scalar",
        &source(concat!(
            "fn main() -> int {\n",
            "  var n = 1\n",
            "  n = n\n",
            "  println(\"${n}\")\n",
            "  0\n",
            "}\n",
        )),
        "1\n",
    );
}

/// The aliasing-read variant: assigning through a second binding that
/// read the first, each var's own word keeping its count.
#[test]
fn the_aliasing_read_variant_runs_green() {
    run_drains(
        "self_alias",
        &source(concat!(
            "fn main() -> int {\n",
            "  var out = \"seed\"\n",
            "  var alias = out\n",
            "  alias = alias\n",
            "  out = alias\n",
            "  println(out)\n",
            "  println(alias)\n",
            "  0\n",
            "}\n",
        )),
        "seed\nseed\n",
    );
}

/// Wider spans take the same rule: a struct-typed var, a union-typed
/// var over its payload region, and a field-terminated place store whose
/// right side reads the stored leaf.
#[test]
fn wider_spans_and_the_field_store_run_green() {
    run_drains(
        "self_struct",
        &source(concat!(
            "struct pair { a: string, b: string }\n",
            "fn main() -> int {\n",
            "  var q = pair { a: \"x\", b: \"y\" }\n",
            "  q = q\n",
            "  println(q.a)\n",
            "  0\n",
            "}\n",
        )),
        "x\n",
    );
    run_drains(
        "self_union",
        &source(concat!(
            "enum cell { empty, full { s: string } }\n",
            "fn main() -> int {\n",
            "  var u: cell = full(s: \"deep\")\n",
            "  u = u\n",
            "  match u { full { s } => println(s), empty => println(\"none\") }\n",
            "  0\n",
            "}\n",
        )),
        "deep\n",
    );
    run_drains(
        "self_field",
        &source(concat!(
            "struct box2 { s: string }\n",
            "fn main() -> int {\n",
            "  var b = box2 { s: \"x\" }\n",
            "  b.s = b.s\n",
            "  println(b.s)\n",
            "  0\n",
            "}\n",
        )),
        "x\n",
    );
}

/// A deinit-carrying var's self-store fires no hook: the release would
/// have run the "replaced" content's destructor for a value that never
/// died, so the hook fires exactly once at the binder's own scope end.
#[test]
fn a_deinit_var_self_store_fires_no_hook() {
    run_drains(
        "self_deinit",
        &source(concat!(
            "struct res: ~Copyable {\n",
            "  v: string\n",
            "  deinit { println(\"released\") }\n",
            "}\n",
            "fn main() -> int {\n",
            "  var r = res { v: \"x\" }\n",
            "  r = r\n",
            "  println(r.v)\n",
            "  0\n",
            "}\n",
        )),
        "x\nreleased\n",
    );
}

/// The loop-carried rollover: a self-store inside a loop skips the
/// per-iteration rollover dec too — each iteration replaces nothing, so
/// the single count survives every back edge and dies once past the
/// loop.
#[test]
fn a_loop_carried_self_store_balances_every_iteration() {
    run_drains(
        "self_loop",
        &source(concat!(
            "fn main() -> int {\n",
            "  var out = \"seed\"\n",
            "  var i = 0\n",
            "  while i < 3 {\n",
            "    out = out\n",
            "    i = i + 1\n",
            "  }\n",
            "  println(out)\n",
            "  0\n",
            "}\n",
        )),
        "seed\n",
    );
}

/// A self-store that is the binding's last use keeps its one death: the
/// scope-end drop answers for the surviving word, so the heap drains.
#[test]
fn a_self_store_as_the_last_use_still_drains() {
    run_drains(
        "self_last_use",
        &source(concat!(
            "fn main() -> int {\n",
            "  var s = \"a\"\n",
            "  s = s\n",
            "  0\n",
            "}\n",
        )),
        "",
    );
}

/// A union-typed var over a deinit-carrying member keeps its claim armed
/// across the self-store: the union's widen path does not self-spend the
/// band (the value moved nowhere), so the hook fires exactly once at the
/// binder's own scope end, past the stored value's surviving read.
#[test]
fn a_union_var_self_store_keeps_the_claim_armed() {
    run_drains(
        "self_union_claim",
        &source(concat!(
            "struct res: ~Copyable {\n",
            "  v: string\n",
            "  deinit { println(\"released\") }\n",
            "}\n",
            "fn main() -> int {\n",
            "  var r: res | none = res { v: \"x\" }\n",
            "  r = r\n",
            "  match r { res { v } => println(v), none => println(\"none\") }\n",
            "  0\n",
            "}\n",
        )),
        "x\nreleased\n",
    );
}
