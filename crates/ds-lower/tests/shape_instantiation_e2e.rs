//! The per-shape instantiation surface end to end: every call
//! site entering a free generic fn plans the body it needs before
//! anything lowers — an instance over the types the checker solved for
//! the site's generic arguments, equal argument shapes sharing one body,
//! or the ONE Raw-word body where the site still names a variable. The
//! retired DS4009 family lives here as positives (a bare variable
//! parameter and return, a `t | miss` answer, a `var` binding over a
//! variable, a captured two-word value inside an instance, a tail call
//! into an instance), the sharing discipline as table pins, and the
//! doors that stay closed as refusals (a generic fn value and a generic
//! lambda value), and whole-span tuple elements as positives.

use ds_abi::Uop;
use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{LowerError, Lowered, PlacedOp, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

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

/// Parse and check one source, asserting the lowering refuses naming the
/// expected seam.
/// The generic-value check-door pin: the instantiation-less word
/// refuses at the value use's own span, the lowering door staying the
/// backstop these spellings can no longer reach.
fn check_refuse(name: &str, source: &str, expected: &str) {
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds"), source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    let rendered = analyzed
        .checked
        .diags
        .iter()
        .map(|diag| human(diag, &files))
        .collect::<String>();
    assert!(
        rendered.contains(expected),
        "the check names the seam: {rendered}"
    );
}

fn refuse(name: &str, source: &str, expected: &str) {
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
        .expect("the shape must refuse at lowering");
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

/// The table names of one generic fn's instances.
fn instances_of<'l>(lowered: &'l Lowered, prefix: &str) -> Vec<&'l str> {
    lowered
        .functions()
        .iter()
        .map(String::as_str)
        .filter(|name| *name == prefix || name.starts_with(&format!("{prefix}@")))
        .collect()
}

/// The retired bare-parameter family over four shapes: a struct's whole
/// span crosses the body and back (two words), a tuple's, a string's
/// counted Ref, and a float's scalar — each through its own instance,
/// the struct's two entering sites sharing one body.
#[test]
fn a_bare_variable_parameter_and_return_lowers_over_four_shapes() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "tag float\n",
        "struct point { x: int, y: int }\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn str_int (x: int) -> string\n",
        "extern fn str_float (x: float) -> string\n",
        "fn echo[t] (x: t) -> t { x }\n",
        "fn main() -> int {\n",
        "  const p = point { x: 1, y: 2 }\n",
        "  println(str_int(echo(p).x))\n",
        "  println(str_int(echo(p).y))\n",
        "  const t = echo((3, 4))\n",
        "  const (n, _) = t\n",
        "  println(str_int(n))\n",
        "  println(echo(\"s\"))\n",
        "  println(str_float(echo(1.5)))\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("bare", source);
    let echo = instances_of(&lowered, "echo");
    // the struct, the tuple, the string, the float: four instances, the
    // struct's two sites sharing the one body
    assert_eq!(echo.len(), 4, "one instance per shape: {echo:?}");
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("bare", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        concat!("1\n", "2\n", "3\n", "s\n", "1.5\n",).as_bytes(),
        "every shape crosses the body whole"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A `t | miss` answer built inside a generic body: the instance's
/// return union lays the substituted member's payload beside the
/// declared `miss` discriminant, and the site's answer discriminates
/// the way a monomorphic body's does.
#[test]
fn a_t_or_none_answer_builds_inside_an_instance() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "tag bool\n",
        "tag miss\n",
        "struct point { x: int, y: int }\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn str_int (x: int) -> string\n",
        "fn find[t] (hit: bool, x: t) -> t | miss {\n",
        "  if hit { x } else { miss }\n",
        "}\n",
        "fn main() -> int {\n",
        "  match find(true, point { x: 1, y: 2 }) {\n",
        "    point { x: _, y: _ } => println(\"hit\"),\n",
        "    miss => println(\"miss\"),\n",
        "  }\n",
        "  match find(false, point { x: 1, y: 2 }) {\n",
        "    point { x: _, y: _ } => println(\"hit\"),\n",
        "    miss => println(\"miss\"),\n",
        "  }\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("or_none", source);
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("or_none", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"hit\nmiss\n" as &[u8],
        "the union member and the miss arm both discriminate"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A `var` binding over the fn's own variable re-assigns inside the
/// instance: the substituted concrete words carry a real overwrite
/// contract (the retired Raw-word seam), and the heap drains.
#[test]
fn a_var_binding_over_a_variable_reassigns_inside_an_instance() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct point { x: int, y: int }\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn str_int (x: int) -> string\n",
        "fn bump[t] (start: t, next: t) -> t {\n",
        "  var v = start\n",
        "  v = next\n",
        "  v\n",
        "}\n",
        "fn main() -> int {\n",
        "  const p = bump(point { x: 1, y: 2 }, point { x: 3, y: 4 })\n",
        "  println(str_int(p.y))\n",
        "  const s = bump(\"a\", \"b\")\n",
        "  println(s)\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("var", source);
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("var", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"4\nb\n" as &[u8],
        "the reassignment stores the whole substituted span"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A generic lambda mint inside an instance capturing a two-word
/// variable value: the capture list reads the substituted types at the
/// discovery, the closure's capture block carries the struct's whole
/// span, and the call through the closure answers the captured value.
#[test]
fn a_lambda_minted_inside_an_instance_captures_a_two_word_value() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct point { x: int, y: int }\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn str_int (x: int) -> string\n",
        "fn holder[t] (p: t) -> t {\n",
        "  const get = () => { p }\n",
        "  get()\n",
        "}\n",
        "fn main() -> int {\n",
        "  const q = holder(point { x: 5, y: 6 })\n",
        "  println(str_int(q.y))\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("capture", source);
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("capture", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"6\n" as &[u8],
        "the closure answers the captured two-word value"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A tail call into an instance: the CALLT transfer names the whole
/// staged count and the instance's frame returns through the reuse
/// slide — the instance enters the tail discipline like any body.
#[test]
fn a_tail_call_transfers_into_an_instance() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "extern fn println (s: string) -> ()\n",
        "tag bool\n",
        "fn route[t] (hit: bool, x: t) -> t {\n",
        "  if hit { x } else { route(true, x) }\n",
        "}\n",
        "fn main() -> int {\n",
        "  println(route(false, \"late\"))\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("tail", source);
    // the instance body's else arm carries the tail transfer
    let tail = instances_of(&lowered, "route").iter().any(|name| {
        lowered.placed(name).is_some_and(|ops| {
            ops.iter()
                .any(|op| matches!(op, PlacedOp::Uop(Uop::Callt { .. })))
        })
    });
    assert!(tail, "the instance's else arm lowers a CALLT");
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("tail", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"late\n" as &[u8],
        "the tail transfer answers the instance's body"
    );
}

/// Equal shapes share one body: two struct types whose fields take the
/// same word spans key one instance, while a body whose answer unions
/// in a member atom beside the parameter keys apart — the local `t |
/// miss` exposure the signature alone cannot see.
#[test]
fn equal_shapes_share_one_body_and_a_union_answer_stays_unshared() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "tag bool\n",
        "tag miss\n",
        "struct point { x: int, y: int }\n",
        "struct pair { a: int, b: int }\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn str_int (x: int) -> string\n",
        "fn echo[t] (x: t) -> t { x }\n",
        "fn maybe[t] (hit: bool, x: t) -> t | miss {\n",
        "  if hit { x } else { miss }\n",
        "}\n",
        "fn main() -> int {\n",
        "  const p = echo(point { x: 1, y: 2 })\n",
        "  const q = echo(pair { a: 3, b: 4 })\n",
        "  println(str_int(p.x))\n",
        "  println(str_int(q.a))\n",
        "  const r = maybe(true, point { x: 5, y: 6 })\n",
        "  const s = maybe(true, pair { a: 7, b: 8 })\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("share", source);
    assert_eq!(
        instances_of(&lowered, "echo").len(),
        1,
        "the two same-shape structs share the one instance: {:?}",
        instances_of(&lowered, "echo")
    );
    assert_eq!(
        instances_of(&lowered, "maybe").len(),
        2,
        "the union answers stay one body per shape: {:?}",
        instances_of(&lowered, "maybe")
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("share", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"1\n3\n" as &[u8],
        "both shared-body sites answer their own values"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// Equal shapes still share one body where that body resolves no nested
/// dispatch: an `int` and a `byte` take the same integer word and key
/// one instance, while only a body whose lowering bakes a nested
/// dispatch's precise type splits.
#[test]
fn an_int_and_a_byte_still_share_one_body() {
    let source = concat!(
        "tag int\n",
        "tag byte\n",
        "tag string\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn str_int (x: int) -> string\n",
        "fn echo[t] (x: t) -> t { x }\n",
        "fn main() -> int {\n",
        "  const a = echo(1)\n",
        "  const b = echo(b'a')\n",
        "  println(str_int(a))\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("share_scalar", source);
    assert_eq!(
        instances_of(&lowered, "echo").len(),
        1,
        "the two one-word shapes share the one instance: {:?}",
        instances_of(&lowered, "echo")
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("share_scalar", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"1\n" as &[u8],
        "the shared body answers its own value"
    );
}

/// A call from a generic impl member's body still enters the ONE body:
/// the member's site names the impl's own variable, so no instance
/// plans and the runtime-evidence form rides the frame's slot, the
/// Raw-word body.
#[test]
fn a_call_from_a_generic_impl_member_enters_the_one_body() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct list[t]\n",
        "extern fn println (s: string) -> ()\n",
        "trait shows {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "impl shows for int {\n",
        "  fn show(self) -> string { \"n\" }\n",
        "}\n",
        "fn name_it[t: shows] (x: t) -> string { x.show() }\n",
        "impl [t: shows] shows for list[t] {\n",
        "  fn show(self) -> string { name_it(self) }\n",
        "}\n",
        "fn main() -> int {\n",
        "  println(name_it(1))\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("one_body", source);
    assert!(
        lowered.functions().contains(&"name_it".to_owned()),
        "the impl member's site enters the ONE body: {:?}",
        lowered.functions()
    );
    assert_eq!(
        lowered
            .functions()
            .iter()
            .filter(|name| name.starts_with("name_it@"))
            .count(),
        1,
        "main's concrete site plans the one instance beside the ONE body the
         impl member's variable-naming site enters: {:?}",
        lowered.functions()
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("one_body", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(vm.captured_output(), b"n\n" as &[u8]);
}

/// An instance's own nested call plans its callee's instance: the
/// entering site inside the first body solves its vector under the
/// enclosing substitution, so the second generic fn instantiates over
/// the concrete shape the first was entered with.
#[test]
fn an_instances_nested_call_plans_the_callees_instance() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct point { x: int, y: int }\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn str_int (x: int) -> string\n",
        "fn inner[t] (x: t) -> t { x }\n",
        "fn outer[t] (x: t) -> t { inner(x) }\n",
        "fn main() -> int {\n",
        "  const p = outer(point { x: 1, y: 2 })\n",
        "  println(str_int(p.y))\n",
        "  const s = outer(\"z\")\n",
        "  println(s)\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("nested", source);
    assert_eq!(
        instances_of(&lowered, "outer").len(),
        2,
        "outer instantiates over both shapes"
    );
    assert_eq!(
        instances_of(&lowered, "inner").len(),
        2,
        "inner plans one instance per enclosing shape: {:?}",
        instances_of(&lowered, "inner")
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("nested", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"2\nz\n" as &[u8],
        "both nested chains answer their own shapes"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A deinit-carrying instantiation keys by its own atom and shares with
/// nothing: two deinit structs of one field shape plan two instances
/// (the hook each body claims is the struct's own), and each value
/// fires its own struct's hook exactly once — the RC claims matching a
/// monomorphic body.
#[test]
fn deinit_carrying_instantiations_key_unshared_and_fire_their_hooks() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "trait Copyable { }\n",
        "struct guard: ~Copyable {\n",
        "  n: int\n",
        "  deinit { println(\"d-one\") }\n",
        "}\n",
        "struct watch: ~Copyable {\n",
        "  m: int\n",
        "  deinit { println(\"d-two\") }\n",
        "}\n",
        "extern fn println (s: string) -> ()\n",
        "fn pass[t] (x: t) -> () {\n",
        "  println(\"inside\")\n",
        "}\n",
        "fn main() -> int {\n",
        "  pass(guard { n: 1 })\n",
        "  pass(watch { m: 2 })\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("deinit", source);
    assert_eq!(
        instances_of(&lowered, "pass").len(),
        2,
        "two deinit structs of one field shape stay two bodies: {:?}",
        instances_of(&lowered, "pass")
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("deinit", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        concat!("inside\n", "inside\n", "d-one\n", "d-two\n",).as_bytes(),
        "each value's death fires its own struct's hook exactly once, in
         binding order at the frame exit"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// The element-carrying seams over the fn's own variable: a bare
/// element staged through `cons` and an indexed/`first` read answering a
/// union member over the variable both lower through the instance (the
/// substituted element shape carries the real word kind the placement
/// needs), across two element shapes sharing nothing but the seam.
#[test]
fn element_seams_over_a_variable_lower_through_the_instance() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct list[t]\n",
        "extern fn list_cons[t] (x: t, xs: list[t]) -> list[t]\n",
        "extern fn list_first[t] (xs: list[t]) -> t | none\n",
        "extern fn println (s: string) -> ()\n",
        "fn add_to[t] (xs: list[t], x: t) -> list[t] {\n",
        "  list_cons(x, xs)\n",
        "}\n",
        "fn head_of[t] (xs: list[t]) -> t | none {\n",
        "  const m = list_first(xs)\n",
        "  m\n",
        "}\n",
        "fn main() -> int {\n",
        "  const ys = add_to([2], 1)\n",
        "  match head_of(ys) {\n",
        "    int => println(\"int-head\"),\n",
        "    none => println(\"none-head\"),\n",
        "  }\n",
        "  const zs = add_to([\"b\"], \"a\")\n",
        "  match head_of(zs) {\n",
        "    string => println(\"string-head\"),\n",
        "    none => println(\"none-head\"),\n",
        "  }\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("elements", source);
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("elements", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"int-head\nstring-head\n" as &[u8],
        "the staged element and the answered union member cross both shapes"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// The doors that stay closed: a generic fn used as a value carries no
/// instantiation, and a generic lambda value has no site to stage a
/// body's evidence words.
#[test]
fn generic_values_keep_their_refusals() {
    // the check/lower lift: the generic fn value and the generic lambda
    // value refuse at the value use's own span
    check_refuse(
        "value.ds",
        concat!(
            "tag int\n",
            "tag string\n",
            "extern fn println (s: string) -> ()\n",
            "fn echo[t] (x: t) -> t { x }\n",
            "fn main() -> int {\n",
            "  const f = echo\n",
            "  println(\"m\")\n",
            "  0\n",
            "}\n",
        ),
        "its value carries no instantiation",
    );
    // the generic lambda value stays the lowering door's own face: the
    // raw pipeline's const-of-lambda head keeps the lambda's generics
    // out of the value gate's reach
    refuse(
        "lambda_value.ds",
        concat!(
            "tag int\n",
            "tag string\n",
            "extern fn println (s: string) -> ()\n",
            "fn main() -> int {\n",
            "  const f = [t] (x: t) => { x }\n",
            "  println(\"m\")\n",
            "  0\n",
            "}\n",
        ),
        "a generic lambda value",
    );
}

/// A self-entering recursion over a growing tuple shape refuses loudly:
/// whole element spans eventually exceed the value-span width belt in
/// front of the instance-count cap that guards a family never repeating.
#[test]
fn a_self_entering_recursion_over_a_growing_shape_refuses() {
    refuse(
        "grow.ds",
        concat!(
            "tag int\n",
            "tag string\n",
            "extern fn println (s: string) -> ()\n",
            "fn grow[t] (x: t) -> t { grow((x, x)) }\n",
            "fn main() -> int {\n",
            "  const r = grow(1)\n",
            "  println(\"m\")\n",
            "  0\n",
            "}\n",
        ),
        "more than 255 payload words",
    );
}

/// A multi-word tuple element over a variable instantiates as one
/// positional span: the struct and nested tuple cross the body whole,
/// destructuring binds each element's span, and counted words drain.
#[test]
fn a_multi_word_tuple_element_over_a_variable_runs_whole() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct point { x: int, y: int }\n",
        "extern fn println (s: string) -> ()\n",
        "fn widen[t] (x: t) -> (t, (string, int)) { (x, (\"tail\", 1)) }\n",
        "fn main() -> int {\n",
        "  const p = point { x: 1, y: 2 }\n",
        "  const (q, meta) = widen(p)\n",
        "  const (label, n) = meta\n",
        "  println(\"${q.x + q.y + n} ${label}\")\n",
        "  println(if widen(p) == widen(p) { \"true\" } else { \"false\" })\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("wide_element", source);
    let widen = instances_of(&lowered, "widen");
    assert_eq!(widen.len(), 1, "one point-shaped instance: {widen:?}");
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("wide_element", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(vm.captured_output(), b"4 tail\ntrue\n");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}
/// A tuple-typed field and a `var` destructuring over a wide element
/// lower inside an instance: the substituted application lays its tuple
/// field out over the elements' whole spans, the body destructures the
/// field, and the `var` destructuring's wide element binds its own
/// re-storable slot span (the substituted types carry the real word
/// kinds the ONE Raw-word body refuses).
#[test]
fn tuple_fields_and_var_wide_elements_lower_inside_an_instance() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct point { x: int, y: int }\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn str_int (x: int) -> string\n",
        "struct holder[t] {\n",
        "  pair: (t, int)\n",
        "}\n",
        "fn first_of[x] (h: holder[x]) -> x {\n",
        "  const (a, _) = h.pair\n",
        "  a\n",
        "}\n",
        "fn swap_head[x] (src: (x, int), next: x) -> x {\n",
        "  var (a, k) = src\n",
        "  a = next\n",
        "  a\n",
        "}\n",
        "fn main() -> int {\n",
        "  const h: holder[point] = holder { pair: (point { x: 1, y: 2 }, 5) }\n",
        "  const p = first_of(h)\n",
        "  println(str_int(p.x + p.y))\n",
        "  const q = swap_head((point { x: 3, y: 4 }, 6), point { x: 9, y: 9 })\n",
        "  println(str_int(q.x))\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("tuple_fields_instance", source);
    let first = instances_of(&lowered, "first_of");
    assert_eq!(first.len(), 1, "one holder[point] instance: {first:?}");
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("tuple_fields_instance", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(vm.captured_output(), b"3\n9\n");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A tuple element that is a generic application keys its own case atoms:
/// the tuple key recurses into every non-word element, so the two
/// applications plan two instances and each site's arm tests its own
/// application's tag.
#[test]
fn a_tuple_element_over_a_variable_keys_its_own_application_instance() {
    let source = concat!(
        "tag int\n",
        "tag bool\n",
        "tag string\n",
        "extern fn println (s: string) -> ()\n",
        "enum opt[t] { some(t), none }\n",
        "fn hits[t] (p: (opt[t], int)) -> int {\n",
        "  const (o, _) = p\n",
        "  match o {\n",
        "    some(_) => 1,\n",
        "    none => 0,\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  const a: (opt[int], int) = (some(1), 2)\n",
        "  const b: (opt[bool], int) = (some(true), 3)\n",
        "  const c: (opt[int], int) = (none, 4)\n",
        "  println(\"${hits(a)} ${hits(b)} ${hits(c)}\")\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("tuple_element_application", source);
    let hits = instances_of(&lowered, "hits");
    assert_eq!(
        hits.len(),
        2,
        "the two applications stay apart while the int shape's two sites share one body: {hits:?}"
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("tuple_element_application", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"1 1 0\n" as &[u8],
        "each application's arm tests its own tag, the absent member matching none"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A tuple answer carrying the fn's own variable: the deinit-carrying
/// entering shape keys unshared, and each answered element's claim fires
/// its own struct's hook exactly once at the frame exit — the
/// consuming-parameter story of the deinit key through the return path.
#[test]
fn a_deinit_carrying_tuple_answer_keys_unshared_and_fires_each_element_hook() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "trait Copyable { }\n",
        "extern fn println (s: string) -> ()\n",
        "struct held: ~Copyable {\n",
        "  n: int\n",
        "  deinit { println(\"die-held\") }\n",
        "}\n",
        "struct other: ~Copyable {\n",
        "  m: int\n",
        "  deinit { println(\"die-other\") }\n",
        "}\n",
        "fn pair_of[t] (move x: t) -> (t, int) { (x, 1) }\n",
        "fn main() -> int {\n",
        "  const (a, k) = pair_of(held { n: 1 })\n",
        "  const (b, j) = pair_of(other { m: 2 })\n",
        "  println(\"${k + j}\")\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("deinit_tuple_answer", source);
    let pair_of = instances_of(&lowered, "pair_of");
    assert_eq!(
        pair_of.len(),
        2,
        "two deinit structs of one field shape stay two bodies: {pair_of:?}"
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("deinit_tuple_answer", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        concat!("2\n", "die-held\n", "die-other\n",).as_bytes(),
        "each answered element's claim fires its own struct's hook exactly once"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// A callee instantiation's types key by their word span: two same-word
/// enums staged through one generic call share the one body, because the
/// body bakes no tag of them and the callee's own key carries its
/// dispatch, while a key word of another width still plans its own.
#[test]
fn a_callee_instantiation_shares_the_one_body_its_word_span_names() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "enum tone { quiet, loud }\n",
        "enum mood { low, high }\n",
        "struct list[t]\n",
        "struct map[k, v]\n",
        "extern fn println (s: string) -> ()\n",
        "extern fn map_keys[k, v] (m: map[k, v]) -> list[k]\n",
        "extern fn list_len[t] (xs: list[t]) -> int\n",
        "fn width_of[k, v] (m: map[k, v]) -> int {\n",
        "  const ks = map_keys(m)\n",
        "  list_len(ks)\n",
        "}\n",
        "fn main() -> int {\n",
        "  const a: map[string, tone] = map[string, tone]()\n",
        "  const b: map[string, mood] = map[string, mood]()\n",
        "  const c: map[int, tone] = map[int, tone]()\n",
        "  println(\"${width_of(a)} ${width_of(b)} ${width_of(c)}\")\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("callee_instantiation", source);
    let widths = instances_of(&lowered, "width_of");
    assert_eq!(
        widths.len(),
        2,
        "the two same-word instantiations share one body while the int-keyed one plans its own: \
         {widths:?}"
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("callee_instantiation", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"0 0 0\n" as &[u8],
        "both staged shapes key the same empty maps"
    );
}

/// A dispatched word stays in the key: two same-word enums returned
/// through the body's own union answer plan their own bodies, each
/// re-span testing its own member's tag — the fork a word span alone
/// cannot see.
#[test]
fn a_dispatched_word_keeps_its_own_body() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "tag bool\n",
        "extern fn println (s: string) -> ()\n",
        "enum tone { quiet, loud }\n",
        "enum mood { low, high }\n",
        "fn wrap[t] (x: t) -> t | none { x }\n",
        "fn main() -> int {\n",
        "  match wrap(quiet) {\n",
        "    quiet => println(\"quiet\"),\n",
        "    _ => println(\"none\"),\n",
        "  }\n",
        "  match wrap(low) {\n",
        "    low => println(\"low\"),\n",
        "    _ => println(\"none\"),\n",
        "  }\n",
        "  0\n",
        "}\n",
    );
    let lowered = lower_clean("dispatched_word", source);
    let wraps = instances_of(&lowered, "wrap");
    assert_eq!(
        wraps.len(),
        2,
        "the two answer unions dispatch their own members, so each plans its own body: {wraps:?}"
    );
    let mut vm = run_of(&lowered);
    assert_eq!(
        vm.run("dispatched_word", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main returns its declared int"
    );
    assert_eq!(
        vm.captured_output(),
        b"quiet\nlow\n" as &[u8],
        "each body's re-span writes its own member's tag"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}
