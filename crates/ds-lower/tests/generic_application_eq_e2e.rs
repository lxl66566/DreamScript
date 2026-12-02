//! A generic application atom inside a flattened equality plan compares
//! end to end: an application's own value shape is a struct over its
//! solved field signature (a generic struct, a single-case generic
//! enum's payload) or a tag-plus-region union (a multi-case one), and
//! the per-word plan of a struct, tuple, or list element reads that
//! shape the way the shape layer lays it out. A bare application, one
//! as a struct field, as a tuple element, and as a list element each
//! answer `==`/`!=`, over a generic struct and a single-case generic
//! enum, with a differing field answering false. A deinit-free payload
//! compares through its application. The seams that stay closed pin
//! too: a multi-case application as the whole operand keeps its tag
//! dispatch, while one nested inside a flattened span keeps a
//! union-typed field's refusal — its tag word has no scalar uop.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{LowerError, Lowered, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// The declaration prelude every case shares.
const PRELUDE: &str = concat!(
    "tag int\n",
    "tag bool\n",
    "tag string\n",
    "struct list[t]\n",
    "extern fn println (s: string) -> ()\n",
    "struct gpair[t] {\n",
    "  a: int\n",
    "  b: t\n",
    "}\n",
    "enum pair[t] {\n",
    "  both(int, int)\n",
    "}\n",
    "enum solo[t] {\n",
    "  only(t)\n",
    "}\n",
    "struct inner {\n",
    "  v: int\n",
    "}\n",
    "enum hold[t] {\n",
    "  keep(t)\n",
    "}\n",
    "enum multi[t] {\n",
    "  one(int)\n",
    "  two\n",
    "}\n",
    "struct holder {\n",
    "  g: gpair[int]\n",
    "}\n",
    "struct tagged {\n",
    "  w: multi[int]\n",
    "}\n",
);

/// Parse, check, and lower one source; panics with the rendered
/// diagnostics when an earlier stage refuses.
fn lower_clean(name: &str, source: &str) -> Lowered {
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds"), source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the surface checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    lower(name, Hash128::compute(source.as_bytes()), &asts, &analyzed).expect("the probe lowers")
}

/// Parse, check, and assert the lowering refuses naming the expected
/// seam.
fn lower_refuses(name: &str, source: &str, expected: &str) {
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds"), source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the surface checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let err = lower(name, Hash128::compute(source.as_bytes()), &asts, &analyzed)
        .err()
        .expect("the surface must refuse at lowering");
    assert!(
        matches!(err, LowerError::Unsupported { .. }),
        "the refusal is an unsupported shape: {err}"
    );
    assert!(
        err.to_string().contains(expected),
        "the refusal names the seam: {err}"
    );
}

/// One lowered module installed into a fresh VM, output captured.
fn run_of(lowered: &Lowered) -> Vm {
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    vm
}

/// One case body lowered over the prelude, run, and pinned: main's
/// answer, the captured output, and the drained heap. Every body ends on
/// a plain print, so the last interpolation's object is released before
/// the frame returns.
fn run_pins(name: &str, body: &str, output: &[u8]) {
    let source = format!("{PRELUDE}{body}");
    let lowered = lower_clean(name, &source);
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run(name, "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main answers the unit value"
    );
    assert_eq!(
        vm.captured_output(),
        output,
        "the application's words compare as its fields do"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A bare generic struct application is its solved field span: `a` and
/// `b` compare word for word, a differing field answers unequal, and
/// `!=` inverts the same chain.
#[test]
fn a_bare_struct_application_compares_its_fields() {
    run_pins(
        "apply_eq_bare",
        concat!(
            "fn main() -> () {\n",
            "  const x: gpair[int] = gpair { a: 1, b: 2 }\n",
            "  const y: gpair[int] = gpair { a: 1, b: 2 }\n",
            "  const z: gpair[int] = gpair { a: 1, b: 3 }\n",
            "  println(\"${x == y} ${x != y} ${x == z} ${x != z}\")\n",
            "  println(\"end\")\n",
            "}\n",
        ),
        b"true false false true\nend\n",
    );
}

/// A bare single-case generic enum application lays out as its sole
/// case's shape, so its payload compares through the same field span.
#[test]
fn a_bare_single_case_application_compares_its_payload() {
    run_pins(
        "apply_eq_enum",
        concat!(
            "fn main() -> () {\n",
            "  const x: pair[int] = both(1, 2)\n",
            "  const y: pair[int] = both(1, 2)\n",
            "  const z: pair[int] = both(1, 3)\n",
            "  println(\"${x == y} ${x != y} ${x == z} ${x != z}\")\n",
            "  println(\"end\")\n",
            "}\n",
        ),
        b"true false false true\nend\n",
    );
}

/// An application as a struct field contributes its solved field span
/// to the enclosing struct's plan.
#[test]
fn an_application_field_compares_inside_the_enclosing_span() {
    run_pins(
        "apply_eq_field",
        concat!(
            "fn main() -> () {\n",
            "  const x: holder = holder { g: gpair { a: 1, b: 2 } }\n",
            "  const y: holder = holder { g: gpair { a: 1, b: 2 } }\n",
            "  const z: holder = holder { g: gpair { a: 1, b: 3 } }\n",
            "  println(\"${x == y} ${x != y} ${x == z} ${x != z}\")\n",
            "  println(\"end\")\n",
            "}\n",
        ),
        b"true false false true\nend\n",
    );
}

/// An application as a tuple element is one whole positional span the
/// tuple's plan flattens.
#[test]
fn an_application_tuple_element_compares_inside_the_span() {
    run_pins(
        "apply_eq_tuple",
        concat!(
            "fn main() -> () {\n",
            "  const p: gpair[int] = gpair { a: 1, b: 2 }\n",
            "  const q: gpair[int] = gpair { a: 1, b: 2 }\n",
            "  const r: gpair[int] = gpair { a: 1, b: 3 }\n",
            "  const x = (p, 3)\n",
            "  const y = (q, 3)\n",
            "  const z = (r, 3)\n",
            "  println(\"${x == y} ${x != y} ${x == z} ${x != z}\")\n",
            "  println(\"end\")\n",
            "}\n",
        ),
        b"true false false true\nend\n",
    );
}

/// A single-case application as a tuple element is the same whole
/// positional span, its sole case's shape planned in place.
#[test]
fn a_single_case_application_tuple_element_compares_inside_the_span() {
    run_pins(
        "apply_eq_tuple_enum",
        concat!(
            "fn main() -> () {\n",
            "  const p: solo[int] = only(1)\n",
            "  const q: solo[int] = only(1)\n",
            "  const r: solo[int] = only(2)\n",
            "  const x = (p, 3)\n",
            "  const y = (q, 3)\n",
            "  const z = (r, 3)\n",
            "  println(\"${x == y} ${x != y} ${x == z} ${x != z}\")\n",
            "  println(\"end\")\n",
            "}\n",
        ),
        b"true false false true\nend\n",
    );
}

/// A list of applications compares by content: the element's own plan
/// gates the list's content-compare native.
#[test]
fn an_application_list_element_compares_by_content() {
    run_pins(
        "apply_eq_list",
        concat!(
            "fn main() -> () {\n",
            "  const p: gpair[int] = gpair { a: 1, b: 2 }\n",
            "  const q: gpair[int] = gpair { a: 1, b: 2 }\n",
            "  const r: gpair[int] = gpair { a: 1, b: 3 }\n",
            "  const x: list[gpair[int]] = [p]\n",
            "  const y: list[gpair[int]] = [q]\n",
            "  const z: list[gpair[int]] = [r]\n",
            "  println(\"${x == y} ${x != y} ${x == z} ${x != z}\")\n",
            "  println(\"end\")\n",
            "}\n",
        ),
        b"true false false true\nend\n",
    );
}

/// A deinit-free payload compares through its single-case application:
/// the payload's own field span plans the words.
#[test]
fn a_deinit_free_payload_compares_through_its_application() {
    run_pins(
        "apply_eq_payload",
        concat!(
            "fn main() -> () {\n",
            "  const x: hold[inner] = keep(inner { v: 1 })\n",
            "  const y: hold[inner] = keep(inner { v: 1 })\n",
            "  const z: hold[inner] = keep(inner { v: 2 })\n",
            "  println(\"${x == y} ${x != y} ${x == z} ${x != z}\")\n",
            "  println(\"end\")\n",
            "}\n",
        ),
        b"true false false true\nend\n",
    );
}

/// A multi-case application as the whole operand keeps its tag
/// dispatch: two values of one case compare their payloads, a value of
/// the other case answers unequal, and `!=` inverts the chain.
#[test]
fn a_multi_case_application_compares_by_tag() {
    run_pins(
        "apply_eq_tagged",
        concat!(
            "fn main() -> () {\n",
            "  const x: multi[int] = one(1)\n",
            "  const y: multi[int] = one(1)\n",
            "  const z: multi[int] = one(2)\n",
            "  const w: multi[int] = two\n",
            "  println(\"${x == y} ${x != y} ${x == z} ${x != w} ${x != z} ${w == w}\")\n",
            "  println(\"end\")\n",
            "}\n",
        ),
        b"true false false true true true\nend\n",
    );
}

/// A multi-case application nested inside a flattened span keeps the
/// union-typed field's refusal: the plan would have to compare its tag
/// word, and the uop set has no scalar tag compare.
#[test]
fn a_tagged_application_inside_a_flattened_span_refuses() {
    let body = concat!(
        "fn main() -> () {\n",
        "  const x: tagged = tagged { w: one(1) }\n",
        "  const y: tagged = tagged { w: one(1) }\n",
        "  println(\"${x == y}\")\n",
        "}\n",
    );
    lower_refuses(
        "apply_eq_tagged_field",
        &format!("{PRELUDE}{body}"),
        "a scalar equality",
    );
}
