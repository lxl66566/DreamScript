//! The comptime evaluator end to end: a comptime call runs as ordinary
//! code on the same uop VM in a world-fenced context, its answer embeds
//! at the call site, `fields`/`type_name` answer over the declared data,
//! and every unimplemented edge refuses with its own diagnostic — the
//! fence itself for world-touching calls, the evaluator for the rest.

use std::fmt::Write;

use ds_check::{DeclaredRows, Effect, EffectRow, WorldCaps, analyze, effects};
use ds_comptime::{evaluate, evaluate_with_budgets, evaluate_with_heap_cap};
use ds_diag::{Diagnostic, Files};
use ds_mod::Hash128;
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader};

const AMBIENT: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "struct field { name: string, type: type, tag: string }\n",
    "extern fn fields (t: type) -> list[field]\n",
    "extern fn type_name (t: type) -> string\n",
    "extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
    "extern fn str_concat (a: string, b: string) -> string\n",
    "tag char\n",
    "extern fn list_join (parts: list[string], sep: char | string) -> string\n",
    "extern fn println (msg: string) -> ()\n",
    "extern fn read_file (path: string) -> string\n",
    "pub enum never { }\n",
    "extern fn panic (msg: string) -> never\n",
);

/// The ambient preamble plus one body.
fn source(body: &str) -> String {
    format!("{AMBIENT}{body}")
}

/// The package's solved rows over the checked trees, with the world
/// externs carrying their declared rows — the same shape the CLI's
/// compile seam hands the evaluator, so the admission reads the one
/// row source of truth.
fn rows_of(asts: &[ds_parse::Ast], analyzed: &ds_check::Analyzed) -> effects::Effects {
    effects::effects_of_resolved(
        asts,
        &analyzed.package,
        &analyzed.resolutions,
        &analyzed.checked.hole_show_dispatches,
        &DeclaredRows::new()
            .with("println", EffectRow::of(Effect::World))
            .with("read_file", EffectRow::of(Effect::World)),
        &WorldCaps::new(),
    )
}

/// Runs one source through check, evaluation, and the runtime module:
/// parse -> analyze -> evaluate -> lower-with-answers -> write -> read
/// -> install -> run, asserting every stage before the run so failures
/// name their own seam.
fn run_source(name: &str, source: &str) -> (Vm, Result<FrameAnswer, ds_vm::Trap>) {
    let (asts, analyzed, hash) = checked(name, source);
    let values = evaluate(name, hash, &asts, &analyzed, &rows_of(&asts, &analyzed))
        .map_err(|diags| rendered(&diags))
        .expect("the comptime evaluation answers");
    let lowered =
        ds_lower::lower_with_comptime(name, hash, &asts, &analyzed, None, &values).expect("lowers");
    let bytes = ds_mod::write(lowered.module());
    let module = ds_mod::read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::std());
    // the builtin core installs before the module's FuncRefs validate
    // (Vm::new would add it too late for the loader's install check), so
    // a runtime main may consume an embedded answer through the pure
    // builtins exactly as a `ds run` main does
    registry.install_native(
        ds_vm::native::BUILTIN_MODULE,
        ds_vm::native::builtin_module(),
    );
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    let result = vm.run(name, "main", &[]);
    (vm, result)
}

/// Parse and check one source, asserting the check is clean.
fn checked(name: &str, source: &str) -> (Vec<ds_parse::Ast>, ds_check::Analyzed, Hash128) {
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds"), source);
    let asts = vec![parse(&files, id).expect("the source parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the source checks clean: {}",
        rendered(&analyzed.checked.diags)
    );
    (asts, analyzed, Hash128::compute(source.as_bytes()))
}

/// Diagnostics rendered as one code-plus-message string.
fn rendered(diags: &[Diagnostic]) -> String {
    diags.iter().fold(String::new(), |acc, diag| {
        format!("{acc}{} {}", diag.code.as_str(), diag.message)
    })
}

/// The evaluation's diagnostics rendered with their codes.
fn evaluate_refused(name: &str, source: &str) -> String {
    let (asts, analyzed, hash) = checked(name, source);
    match evaluate(name, hash, &asts, &analyzed, &rows_of(&asts, &analyzed)) {
        Ok(_) => panic!("the evaluation refuses"),
        Err(diags) => rendered(&diags),
    }
}

/// The dep-side const evaluation's diagnostics rendered with their codes.
fn const_refused(name: &str, source: &str) -> String {
    let (asts, analyzed, hash) = checked(name, source);
    match ds_comptime::evaluate_consts(name, hash, &asts, &analyzed, &rows_of(&asts, &analyzed), 0)
    {
        Ok(_) => panic!("the const evaluation refuses"),
        Err(diags) => rendered(&diags),
    }
}

/// The dep-side const evaluation's heap-cap refusal rendered with its
/// codes: the same entry under a low object-heap word cap, so a pin
/// reaches the bound without materializing the production one.
fn const_refused_with_cap(name: &str, source: &str, heap_words: u64) -> String {
    let (asts, analyzed, hash) = checked(name, source);
    match ds_comptime::evaluate_consts_with_heap_cap(
        name,
        hash,
        &asts,
        &analyzed,
        &rows_of(&asts, &analyzed),
        0,
        heap_words,
    ) {
        Ok(_) => panic!("the const evaluation refuses"),
        Err(diags) => rendered(&diags),
    }
}

/// The evaluation's heap-cap refusal rendered with its codes: the same
/// entry under a low object-heap word cap, so a pin reaches the bound
/// without materializing the production one.
fn evaluate_with_cap_refused(name: &str, source: &str, heap_words: u64) -> String {
    let (asts, analyzed, hash) = checked(name, source);
    match evaluate_with_heap_cap(
        name,
        hash,
        &asts,
        &analyzed,
        &rows_of(&asts, &analyzed),
        heap_words,
    ) {
        Ok(_) => panic!("the evaluation refuses"),
        Err(diags) => rendered(&diags),
    }
}

/// The evaluation's budget refusal rendered with its codes: the same
/// entry under a small per-site budget and a small compile-wide pool,
/// so a pin reaches both walls in bounded time instead of the
/// production walls.
fn budget_refused(name: &str, source: &str, site_steps: u64, total_steps: u64) -> String {
    let (asts, analyzed, hash) = checked(name, source);
    match evaluate_with_budgets(
        name,
        hash,
        &asts,
        &analyzed,
        &rows_of(&asts, &analyzed),
        0,
        site_steps,
        total_steps,
    ) {
        Ok(_) => panic!("the evaluation refuses"),
        Err(diags) => rendered(&diags),
    }
}

/// The dep-side const evaluation's budget refusal rendered with its
/// codes: the same entry under a small per-site budget and a small
/// compile-wide pool.
fn const_budget_refused(name: &str, source: &str, site_steps: u64, total_steps: u64) -> String {
    let (asts, analyzed, hash) = checked(name, source);
    match ds_comptime::evaluate_consts_with_budgets(
        name,
        hash,
        &asts,
        &analyzed,
        &rows_of(&asts, &analyzed),
        0,
        0,
        site_steps,
        total_steps,
    ) {
        Ok(_) => panic!("the const evaluation refuses"),
        Err(diags) => rendered(&diags),
    }
}

/// The captured stdout of one run.
fn output_of(body: &str) -> String {
    let (vm, result) = run_source("witness", body);
    assert!(result.is_ok(), "the run succeeds: {:?}", result.err());
    let out = vm.captured_output().to_vec();
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn the_schema_witness_embeds_its_answer() {
    let out = output_of(&source(concat!(
        "struct point { x: int, y: int }\n",
        "fn schema(comptime t: type) -> string {\n",
        "  var s = \"{\"\n",
        "  for f in fields(t) {\n",
        "    s += f.name + \": \" + type_name(f.type) + \", \"\n",
        "  }\n",
        "  s + \"}\"\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(schema(point))\n",
        "}\n",
    )));
    assert_eq!(out, "{x: int, y: int, }\n");
}

#[test]
fn a_nested_comptime_call_runs_inside_the_fence() {
    let out = output_of(&source(concat!(
        "struct point { x: int, y: int }\n",
        "fn count(comptime t: type) -> int {\n",
        "  var n = 0\n",
        "  for f in fields(t) {\n",
        "    n += 1\n",
        "  }\n",
        "  n\n",
        "}\n",
        "fn schema(comptime t: type) -> string {\n",
        "  \"fields: ${count(t)}\"\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(schema(point))\n",
        "}\n",
    )));
    assert_eq!(out, "fields: 2\n");
}

#[test]
fn a_composite_field_type_names_without_traversal() {
    let out = output_of(&source(concat!(
        "struct outer { label: string, many: list[int] }\n",
        "fn schema(comptime t: type) -> string {\n",
        "  var s = \"{\"\n",
        "  for f in fields(t) {\n",
        "    s += f.name + \": \" + type_name(f.type) + \", \"\n",
        "  }\n",
        "  s + \"}\"\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(schema(outer))\n",
        "}\n",
    )));
    assert_eq!(out, "{label: string, many: list[int], }\n");
}

#[test]
fn enum_cases_answer_through_fields() {
    let out = output_of(&source(concat!(
        "enum shape {\n",
        "  dot\n",
        "  boxed(int)\n",
        "  label { text: string }\n",
        "}\n",
        "fn cases(comptime t: type) -> string {\n",
        "  var s = \"{\"\n",
        "  for c in fields(t) {\n",
        "    s += c.name + \": \" + type_name(c.type) + \"/\" + c.tag + \", \"\n",
        "  }\n",
        "  s + \"}\"\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(cases(shape))\n",
        "}\n",
    )));
    assert_eq!(
        out,
        "{dot: none/dot, boxed: boxed/boxed, label: label/label, }\n"
    );
}

#[test]
fn a_payloaded_case_traverses_like_a_struct() {
    let out = output_of(&source(concat!(
        "enum shape {\n",
        "  dot\n",
        "  boxed(int)\n",
        "  label { text: string }\n",
        "}\n",
        "fn payloads(comptime t: type) -> string {\n",
        "  var s = \"{\"\n",
        "  for c in fields(t) {\n",
        "    var parts = 0\n",
        "    for pf in fields(c.type) {\n",
        "      parts += 1\n",
        "    }\n",
        "    s += c.name + \": ${parts}, \"\n",
        "  }\n",
        "  s + \"}\"\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(payloads(shape))\n",
        "}\n",
    )));
    assert_eq!(out, "{dot: 0, boxed: 1, label: 1, }\n");
}

#[test]
fn a_tag_answers_no_fields() {
    let out = output_of(&source(concat!(
        "struct point { x: int }\n",
        "fn count(comptime t: type) -> string {\n",
        "  var n = 0\n",
        "  for f in fields(t) {\n",
        "    n += 1\n",
        "  }\n",
        "  \"${n}\"\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(count(point))\n",
        "  println(count(bool))\n",
        "}\n",
    )));
    assert_eq!(out, "1\n0\n");
}

#[test]
fn a_string_list_answer_embeds_as_the_literal() {
    let out = output_of(&source(concat!(
        "struct page { title: string, views: int }\n",
        "fn field_names(comptime t: type) -> list[string] {\n",
        "  var ns = list[string]()\n",
        "  for f in fields(t) {\n",
        "    ns.list_push(f.name)\n",
        "  }\n",
        "  ns\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(list_join(field_names(page), \".\"))\n",
        "}\n",
    )));
    assert_eq!(out, "title.views\n");
}

/// A comptime call in tail position embeds its answer through the
/// value walk and the frame returns it like a written literal: the
/// tail-callee test excludes comptime defs, since treating the embed
/// as a control transfer would stage the constant with no return
/// emitted and control would run off the frame's code stream.
#[test]
fn a_tail_position_comptime_call_returns_through_the_value_walk() {
    let out = output_of(&source(concat!(
        "fn twice(comptime n: int) -> int {\n",
        "  n + n\n",
        "}\n",
        "fn call_it() -> int {\n",
        "  twice(21)\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${call_it()} ${twice(5)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "42 10\n");
}

/// The entry frame's own tail comptime call: the embedded answer
/// returns through the frame exit like the named callee's.
#[test]
fn an_entry_tail_comptime_call_answers_the_frame() {
    let (_, result) = run_source(
        "witness",
        &source(concat!(
            "fn twice(comptime n: int) -> int {\n",
            "  n + n\n",
            "}\n",
            "fn main() -> int {\n",
            "  twice(21)\n",
            "}\n",
        )),
    );
    assert_eq!(result, Ok(FrameAnswer::one(Value::I64(42))));
}

#[test]
fn an_int_list_answer_embeds_and_runs() {
    let out = output_of(&source(concat!(
        "struct page { title: string }\n",
        "fn digits(comptime t: type) -> list[int] {\n",
        "  [2, 3, 5]\n",
        "}\n",
        "fn main() -> () {\n",
        "  var total = 0\n",
        "  for d in digits(page) {\n",
        "    total += d\n",
        "  }\n",
        "  println(\"total: ${total}\")\n",
        "}\n",
    )));
    assert_eq!(out, "total: 10\n");
}

#[test]
fn an_empty_list_answer_embeds() {
    let out = output_of(&source(concat!(
        "struct page { title: string }\n",
        "fn no_items(comptime t: type) -> list[int] {\n",
        "  list[int]()\n",
        "}\n",
        "fn main() -> () {\n",
        "  var total = 0\n",
        "  for d in no_items(page) {\n",
        "    total += 1\n",
        "  }\n",
        "  println(\"count: ${total}\")\n",
        "}\n",
    )));
    assert_eq!(out, "count: 0\n");
}

/// A trapping comptime body over a still-live `fields` record list: the
/// element words' claims left the frame with the list's adoption, so the
/// trapped fiber's drain at the fence's next comptime site sees a
/// balanced store — the trap surfaces as its own diagnostic and the
/// compiler answers instead of panicking on the unbalanced frame.
#[test]
fn a_trap_over_a_live_fields_list_refuses_cleanly() {
    let rendered = evaluate_refused(
        "fields_trap",
        &source(concat!(
            "struct page { title: string, views: int }\n",
            "fn boom(comptime t: type) -> int {\n",
            "  var n = 0\n",
            "  for f in fields(t) {\n",
            "    n += 1\n",
            "    var d = 0\n",
            "    n = n / d\n",
            "  }\n",
            "  n\n",
            "}\n",
            "fn ok(comptime t: type) -> string { \"ok\" }\n",
            "fn main() -> () {\n",
            "  println(\"${boom(page)}\")\n",
            "  println(ok(page))\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2034") && rendered.contains("trapped"),
        "the trap surfaces as the comptime fence's diagnostic: {rendered}"
    );
}

#[test]
fn a_multi_word_element_list_refuses_at_the_embed() {
    let rendered = evaluate_refused(
        "bad_list",
        &source(concat!(
            "struct page { title: string, views: int }\n",
            "fn raw(comptime t: type) -> list[field] {\n",
            "  fields(t)\n",
            "}\n",
            "fn main() -> () {\n",
            "  const xs = raw(page)\n",
            "  println(\"built\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("one embeddable word per element"),
        "the embed names the literal vocabulary: {rendered}"
    );
}

#[test]
fn a_list_answer_through_a_wider_return_type_refuses() {
    let rendered = evaluate_refused(
        "wide_list",
        &source(concat!(
            "struct page { title: string }\n",
            "fn maybe(comptime t: type) -> list[int] | none {\n",
            "  [7]\n",
            "}\n",
            "fn main() -> () {\n",
            "  const xs = maybe(page)\n",
            "  println(\"built\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("the embeddable answers"),
        "the embed names the literal vocabulary: {rendered}"
    );
}

/// The from_json shape's blocking seam: a comptime fn walking a
/// target's fields can build the value inside the fence, but its call
/// cannot answer a constructed struct to runtime code — the answer
/// must embed as the literal a user would write, and the embed
/// vocabulary carries the scalars, their lists, and scalar tuples
/// alone, so the constructed struct refuses at the call site.
#[test]
fn a_struct_answer_refuses_at_the_embed() {
    let rendered = evaluate_refused(
        "struct_answer",
        &source(concat!(
            "struct point { x: int, y: int }\n",
            "fn make(comptime t: type) -> point {\n",
            "  var n = 0\n",
            "  for f in fields(t) {\n",
            "    n += 1\n",
            "  }\n",
            "  point { x: n, y: 0 }\n",
            "}\n",
            "fn main() -> () {\n",
            "  const p = make(point)\n",
            "  println(\"${p.x}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("the embeddable answers"),
        "the embed names the literal vocabulary: {rendered}"
    );
}

#[test]
fn a_tuple_answer_embeds_at_the_call() {
    let out = output_of(&source(concat!(
        "struct point { x: int, y: int }\n",
        "fn pair(comptime t: type) -> (int, int) {\n",
        "  (7, 8)\n",
        "}\n",
        "fn main() -> () {\n",
        "  var (a, b) = pair(point)\n",
        "  println(\"${a + b}\")\n",
        "}\n",
    )));
    assert_eq!(out, "15\n");
}

#[test]
fn an_int_literal_argument_stages() {
    let out = output_of(&source(concat!(
        "struct page { title: string }\n",
        "fn ruler(comptime n: int) -> string {\n",
        "  var s = \"\"\n",
        "  var i = 0\n",
        "  while i < n {\n",
        "    s += \"-\"\n",
        "    i += 1\n",
        "  }\n",
        "  s\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(ruler(4))\n",
        "}\n",
    )));
    assert_eq!(out, "----\n");
}

#[test]
fn a_string_literal_argument_stages() {
    let out = output_of(&source(concat!(
        "fn greet(comptime name: string) -> string {\n",
        "  \"hello, \" + name\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(greet(\"ds\"))\n",
        "}\n",
    )));
    assert_eq!(out, "hello, ds\n");
}

#[test]
fn type_and_scalar_arguments_stage_in_one_call() {
    let out = output_of(&source(concat!(
        "struct page { title: string, views: int }\n",
        "fn table(comptime t: type, comptime sep: string) -> string {\n",
        "  var s = \"{\"\n",
        "  for f in fields(t) {\n",
        "    s += f.name + sep\n",
        "  }\n",
        "  s + \"}\"\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(table(page, \" | \"))\n",
        "}\n",
    )));
    assert_eq!(out, "{title | views | }\n");
}

#[test]
fn a_parenthesized_literal_argument_stages() {
    let out = output_of(&source(concat!(
        "fn greet(comptime name: string) -> string {\n",
        "  \"hello, \" + name\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(greet((\"ds\")))\n",
        "}\n",
    )));
    assert_eq!(out, "hello, ds\n");
}

/// A raw string literal is the same argument text the escaped spelling
/// carries: the staging reads its bytes, not its syntax.
#[test]
fn a_raw_string_literal_argument_stages() {
    let out = output_of(&source(concat!(
        "fn greet(comptime name: string) -> string {\n",
        "  \"hello, \" + name\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(greet(r\"ds\"))\n",
        "}\n",
    )));
    assert_eq!(out, "hello, ds\n");
}

/// A leading minus folds into a numeric argument the way the checker's
/// own literal read folds it, the `i64::MIN` magnitude included.
#[test]
fn a_negative_numeric_literal_argument_stages() {
    let out = output_of(&source(concat!(
        "tag float\n",
        "fn twice(comptime n: int) -> int {\n",
        "  n * 2\n",
        "}\n",
        "fn echo(comptime n: int) -> int {\n",
        "  n\n",
        "}\n",
        "fn neg(comptime n: float) -> float {\n",
        "  n\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${twice(-5)} ${echo(-9223372036854775808)} ${neg(-1.5)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "-10 -9223372036854775808 -1.5\n");
}

/// A float answer keeps its exact bits through the embed: the sign
/// word of -0.0 survives the literal spelling, so the bit-structural
/// equality face answers the same at run as the unfixed computation.
#[test]
fn a_float_answer_keeps_its_bits_through_the_embed() {
    let out = output_of(&source(concat!(
        "tag float\n",
        "fn nz(comptime x: float) -> float {\n",
        "  (0.0 - 1.0) * 0.0\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${nz(1.0) == (0.0 - 1.0) * 0.0} ${nz(1.0) == 0.0}\")\n",
        "}\n",
    )));
    assert_eq!(out, "true false\n");
}

/// A NaN answer refuses at the embed: the literal spelling carries no
/// NaN bits, and the bit-structural equality face would compare the
/// embedded value against the runtime's own NaN bits differently than
/// the unfixed computation does.
#[test]
fn a_nan_answer_refuses_at_the_embed() {
    let rendered = evaluate_refused(
        "nan_answer",
        &source(concat!(
            "tag float\n",
            "fn nan(comptime x: float) -> float {\n",
            "  0.0 / 0.0\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${nan(1.0) == 0.0 / 0.0}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("carries no NaN sign or payload bits"),
        "the refusal names the NaN embed seam: {rendered}"
    );
}

#[test]
fn a_parenthesized_type_name_argument_stages() {
    let out = output_of(&source(concat!(
        "struct point { x: int }\n",
        "fn schema(comptime t: type) -> string {\n",
        "  type_name(t)\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(schema((point)))\n",
        "}\n",
    )));
    assert_eq!(out, "point\n");
}

#[test]
fn an_interpolated_literal_argument_refuses_at_the_staging() {
    let rendered = evaluate_refused(
        "hole_arg",
        &source(concat!(
            "fn greet(comptime name: string) -> string {\n",
            "  name\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(greet(\"${\"ds\"}\"))\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("a plain literal of its annotation"),
        "the staging names its shape: {rendered}"
    );
}

#[test]
fn an_omitted_comptime_parameter_refuses_at_the_staging() {
    let rendered = evaluate_refused(
        "defaulted",
        &source(concat!(
            "fn greet(comptime name: string = \"x\") -> string {\n",
            "  name\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(greet())\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("one plain argument per parameter"),
        "the staging names the arity shape: {rendered}"
    );
}

/// A bodiless `fn` signature rows a comptime parameter at the check, so
/// the site collection stages its calls while the fn collection holds no
/// body for it: the call refuses at the evaluator's own door, naming the
/// callee — a bodiless signature never silently skips past the evaluator
/// onto the runtime lowering's refusal.
#[test]
fn a_bodiless_comptime_signature_refuses_at_the_evaluator() {
    let rendered = evaluate_refused(
        "bodiless",
        &source(concat!(
            "fn c(comptime t: type) -> int\n",
            "fn main() -> int { c(int) }\n",
        )),
    );
    assert!(
        rendered.contains("DS2034") && rendered.contains("bodiless `fn` signature"),
        "the evaluator names the bodiless callee: {rendered}"
    );
}

#[test]
fn the_fence_refuses_a_console_call() {
    let rendered = evaluate_refused(
        "fence",
        &source(concat!(
            "struct point { x: int }\n",
            "fn loud(comptime t: type) -> string {\n",
            "  println(\"computing\")\n",
            "  \"done\"\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(loud(point))\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2033") && rendered.contains("console"),
        "the fence names the capability: {rendered}"
    );
}

#[test]
fn the_fence_refuses_a_file_call() {
    let rendered = evaluate_refused(
        "fence_file",
        &source(concat!(
            "struct point { x: int }\n",
            "fn reader(comptime t: type) -> string {\n",
            "  const text = read_file(\"config.txt\")\n",
            "  text\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(reader(point))\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2033") && rendered.contains("fsys"),
        "the fence names the file capability: {rendered}"
    );
}

#[test]
fn a_trap_row_helper_admits_and_embeds_its_answer() {
    // int arithmetic rows `trap`, and a row of `trap` alone admits: the
    // helper's body joins the fenced evaluation and its answer embeds at
    // the call site
    let out = output_of(&source(concat!(
        "struct point { x: int, y: int }\n",
        "fn double(n: int) -> int { n * 2 }\n",
        "fn sized(comptime t: type) -> int {\n",
        "  double(4)\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${sized(point)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "8\n");
}

#[test]
fn a_ufcs_trap_row_helper_admits_and_embeds_its_answer() {
    let out = output_of(&source(concat!(
        "fn double(n: int) -> int { n * 2 }\n",
        "fn sized(comptime t: type) -> int {\n",
        "  4.double()\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${sized(int)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "8\n");
}

#[test]
fn a_hit_trap_inside_an_admitted_callee_reports_the_comptime_error() {
    // the trap-only row admits the callee at the fence; the trap the
    // fenced run then hits (1/0) surfaces as the comptime call's own
    // compile error — a structured diagnostic, never a panic
    let rendered = evaluate_refused(
        "helper_hits_trap",
        &source(concat!(
            "fn inv(n: int) -> int { 1 / n }\n",
            "fn probe(comptime t: type) -> int {\n",
            "  inv(0)\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${probe(int)}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2034") && rendered.contains("trapped"),
        "the hit trap names the comptime call: {rendered}"
    );
}

#[test]
fn a_pure_row_helper_admits_and_embeds_its_answer() {
    let out = output_of(&source(concat!(
        "struct point { x: int }\n",
        "fn quoted(s: string) -> string {\n",
        "  if s == \"\" { \"<>\" } else { s }\n",
        "}\n",
        "fn label(comptime t: type) -> string {\n",
        "  const n = type_name(t)\n",
        "  quoted(n)\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(label(point))\n",
        "}\n",
    )));
    assert_eq!(out, "point\n");
}

#[test]
fn a_zero_parameter_pure_helper_admits() {
    let out = output_of(&source(concat!(
        "struct point { x: int }\n",
        "fn blank() -> string { \"\" }\n",
        "fn frame(comptime t: type) -> string {\n",
        "  const n = type_name(t)\n",
        "  n + blank()\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(frame(point))\n",
        "}\n",
    )));
    assert_eq!(out, "point\n");
}

#[test]
fn a_world_row_helper_refuses_at_the_fence() {
    let rendered = evaluate_refused(
        "helper_world",
        &source(concat!(
            "struct point { x: int }\n",
            "fn shout(s: string) -> () {\n",
            "  println(s)\n",
            "}\n",
            "fn banner(comptime t: type) -> string {\n",
            "  const n = type_name(t)\n",
            "  shout(n)\n",
            "  n\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(banner(point))\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2037") && rendered.contains("`shout`") && rendered.contains("`world`"),
        "the admission names the world row's helper: {rendered}"
    );
}

#[test]
fn a_transitively_impure_helper_refuses_naming_the_first_hop() {
    let rendered = evaluate_refused(
        "helper_reach",
        &source(concat!(
            "struct point { x: int }\n",
            "fn emit(s: string) -> () {\n",
            "  println(s)\n",
            "}\n",
            "fn announce(s: string) -> string {\n",
            "  emit(s)\n",
            "  s\n",
            "}\n",
            "fn herald(comptime t: type) -> string {\n",
            "  const n = type_name(t)\n",
            "  announce(n)\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(herald(point))\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2037")
            && rendered.contains("`announce`")
            && rendered.contains("`world`")
            && rendered.contains("the row turns refusing at `emit`"),
        "the admission names the callee and drills to the first refusing hop: {rendered}"
    );
}

#[test]
fn a_string_concat_helper_admits_on_the_over_approximated_trap_row() {
    // the effects pass rows every `+` as trapping without solved operand
    // types, so the total string concat carries `trap` — the honest
    // over-approximation the trap-only admission now absorbs: the helper
    // evaluates inside the fence and its answer embeds
    let out = output_of(&source(concat!(
        "struct point { x: int }\n",
        "fn indent(s: string) -> string { s + \"  \" }\n",
        "fn layout(comptime t: type) -> string {\n",
        "  const n = type_name(t)\n",
        "  indent(n)\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(layout(point))\n",
        "}\n",
    )));
    assert_eq!(out, "point  \n");
}

#[test]
fn an_own_impl_member_call_evaluates_inside_a_helper() {
    // the member door: the solved dispatch names an own-package impl
    // body, the body joins the walk and the slice's plan set, and the
    // call dispatches to a slice-local table entry
    let out = output_of(&source(concat!(
        "struct point { x: int }\n",
        "struct cell { v: int }\n",
        "impl cell {\n",
        "  fn peek(self) -> int { self.v }\n",
        "}\n",
        "fn reader(c: cell) -> int {\n",
        "  c.peek()\n",
        "}\n",
        "fn probe(comptime t: type) -> int {\n",
        "  reader(cell { v: 7 })\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${probe(point)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "7\n");
}

#[test]
fn a_member_call_inside_the_comptime_fn_itself_evaluates() {
    // the door applies at the root bodies too, not only admitted
    // helpers: the comptime fn's own member reach opens the same way
    let out = output_of(&source(concat!(
        "struct point { x: int }\n",
        "struct cell { v: int }\n",
        "impl cell {\n",
        "  fn peek(self) -> int { self.v }\n",
        "  fn bump(self) -> cell { cell { v: self.v + 1 } }\n",
        "}\n",
        "fn probe(comptime t: type) -> int {\n",
        "  const c = cell { v: 9 }\n",
        "  c.bump().peek()\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${probe(point)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "10\n");
}

#[test]
fn a_generic_helper_admits_and_instantiates_in_the_slice() {
    // the generic door: a bounds-free generic callee's per-shape
    // instance plans into the slice at the entering call site, the
    // same instantiation story the runtime module runs
    let out = output_of(&source(concat!(
        "struct point { x: int }\n",
        "fn dup[t](v: t) -> t { v }\n",
        "fn probe(comptime t: type) -> int {\n",
        "  dup(21) + dup(21)\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${probe(point)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "42\n");
}

#[test]
fn a_runtime_evidence_member_dispatch_refuses_at_the_fence() {
    // the principled keep: a generic body's bound-receiver dispatch
    // resolves at run over the type variable (the runtime-evidence
    // form); the fence plans no runtime dispatch, so the callee refuses
    let rendered = evaluate_refused(
        "evidence_member",
        &source(concat!(
            "struct point { x: int }\n",
            "trait Show {\n",
            "  fn show(self) -> string\n",
            "}\n",
            "impl Show for point {\n",
            "  fn show(self) -> string { \"pt\" }\n",
            "}\n",
            "fn render[t: Show](x: t) -> string {\n",
            "  x.show()\n",
            "}\n",
            "fn probe(comptime t: type) -> string {\n",
            "  render(point { x: 1 })\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${probe(point)}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2037") && rendered.contains("resolves at run over a type variable"),
        "the runtime-evidence form names its own seam: {rendered}"
    );
}

#[test]
fn an_interpolation_hole_with_a_solved_show_dispatch_refuses_at_the_fence() {
    // the interpolation hole's belt behavior unchanged: a hole whose
    // implicit `show` dispatch the checker solved refuses ahead of the
    // slice (a printable primitive hole still lowers)
    let rendered = evaluate_refused(
        "hole_show",
        &source(concat!(
            "struct point { x: int }\n",
            "impl point {\n",
            "  fn show(self) -> string { \"pt\" }\n",
            "}\n",
            "fn label(comptime t: type) -> string {\n",
            "  const p = point { x: 1 }\n",
            "  \"v = ${p}\"\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${label(point)}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2037") && rendered.contains("implicit `show` dispatch"),
        "the hole gate names the implicit dispatch: {rendered}"
    );
}

#[test]
fn a_deinit_carrying_helper_refuses_at_the_slice() {
    let rendered = evaluate_refused(
        "helper_deinit",
        &source(concat!(
            "struct res: ~Copyable {\n",
            "  id: int\n",
            "  deinit { println(\"dying\") }\n",
            "}\n",
            "fn use_res() -> int {\n",
            "  const r = res { id: 1 }\n",
            "  r.id\n",
            "}\n",
            "fn probe(comptime t: type) -> int {\n",
            "  use_res()\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${probe(int)}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2037")
            && rendered.contains("deinit-carrying")
            && rendered.contains("inside `use_res`"),
        "the deinit-carrying helper refuses at the fence: {rendered}"
    );
}

/// A deinit-carrying construction inside an exported const's initializer
/// refuses under the const's own admission code: the const answers as the
/// dep-side owner its siblings answer as, never the comptime evaluator's
/// own code.
#[test]
fn a_deinit_carrying_const_refuses_under_the_const_s_own_code() {
    let rendered = const_refused(
        "const_deinit",
        &source(concat!(
            "struct res: ~Copyable {\n",
            "  id: int\n",
            "  deinit { println(\"dying\") }\n",
            "}\n",
            "pub const r = res { id: 1 }\n",
        )),
    );
    assert!(
        rendered.contains("DS2043")
            && rendered.contains("deinit-carrying")
            && rendered.contains("the exported const `r`"),
        "the deinit-carrying const refuses as the const: {rendered}"
    );
    assert!(
        !rendered.contains("DS2034"),
        "the const never borrows the comptime evaluator's code: {rendered}"
    );
}

/// An exported const whose initializer's answer the embed gate refuses
/// answers in the const's own voice: the gate names the const's checked
/// type and the initializer, never the comptime call machinery a const
/// initializer names none of.
#[test]
fn a_const_answer_the_embed_gate_refuses_answers_in_the_const_s_voice() {
    let rendered = const_refused("const_wide_answer", &source("pub const u: () = { }\n"));
    assert!(
        rendered.contains("DS2043")
            && rendered.contains("at the initializer")
            && rendered.contains("the const's checked type `()` is wider")
            && rendered.contains("an initializer answering anything else refuses here"),
        "the embed gate answers as the const: {rendered}"
    );
    assert!(
        !rendered.contains("at the call")
            && !rendered.contains("the call's checked type")
            && !rendered.contains("a comptime function answering"),
        "the const never borrows the comptime call's voice: {rendered}"
    );
}

#[test]
fn a_name_argument_refuses_at_the_staging() {
    let rendered = evaluate_refused(
        "name_arg",
        &source(concat!(
            "fn ruler(comptime n: int) -> string {\n",
            "  \"n\"\n",
            "}\n",
            "fn other() -> () {\n",
            "  var width = 4\n",
            "  println(ruler(width))\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"done\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("a plain literal of its annotation"),
        "the staging names its shape: {rendered}"
    );
}

#[test]
fn concurrent_evaluations_keep_their_own_reflection() {
    // two packages whose answers differ, each driven on its own thread:
    // the natives read the evaluating thread's own table, so an
    // interleaved evaluation never swaps another package's reflection
    let bodies = [
        concat!(
            "struct point { x: int, y: int }\n",
            "fn schema(comptime t: type) -> string {\n",
            "  var s = \"\"\n",
            "  for f in fields(t) {\n",
            "    s += f.name + \"-\" + type_name(f.type)\n",
            "  }\n",
            "  s\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(schema(point))\n",
            "}\n",
        ),
        concat!(
            "enum shape {\n",
            "  dot\n",
            "  boxed(int)\n",
            "}\n",
            "fn cases(comptime t: type) -> string {\n",
            "  var s = \"\"\n",
            "  for c in fields(t) {\n",
            "    s += c.name + \"/\" + c.tag\n",
            "  }\n",
            "  s\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(cases(shape))\n",
            "}\n",
        ),
    ];
    let answers = ["x-inty-int", "dot/dotboxed/boxed"];
    let threads: Vec<_> = bodies
        .iter()
        .zip(answers)
        .map(|(body, answer)| {
            let body = (*body).to_owned();
            let answer = answer.to_owned();
            std::thread::spawn(move || {
                for _ in 0..12 {
                    let out = output_of(&source(&body));
                    assert_eq!(out, format!("{answer}\n"));
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().expect("the concurrent evaluations finish");
    }
}

/// A tuple answer over a string element embeds word for word: the string
/// interns into the fenced VM's root heap and re-embeds as the literal a
/// user would have written.
#[test]
fn a_tuple_answer_over_a_string_embeds_at_the_call() {
    let out = output_of(&source(concat!(
        "struct page { title: string }\n",
        "fn label(comptime t: type) -> (string, int) {\n",
        "  (type_name(t), 1)\n",
        "}\n",
        "fn main() -> () {\n",
        "  var (s, n) = label(page)\n",
        "  println(\"${s} ${n}\")\n",
        "}\n",
    )));
    assert_eq!(out, "page 1\n");
}

/// A pure fn whose loop never terminates answers the fence's step
/// budget instead of hanging the compile: the refusal is the evaluator's
/// own diagnostic at the call site, in bounded wall time.
#[test]
fn a_non_terminating_comptime_loop_refuses_at_the_step_budget() {
    let rendered = evaluate_refused(
        "spin_budget",
        &source(concat!(
            "fn spin(comptime n: int) -> int {\n",
            "  var i = n\n",
            "  while i > 0 {\n",
            "    i = i + 1\n",
            "  }\n",
            "  i\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${spin(1)}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2034") && rendered.contains("step budget"),
        "the runaway loop answers the step-budget refusal: {rendered}"
    );
}

/// A large-but-terminating comptime computation stays inside the budget:
/// a ~10^7-step build loop embeds its answer, so the cap bites only the
/// runaway shape.
#[test]
fn a_large_terminating_computation_passes_the_budget() {
    let out = output_of(&source(concat!(
        "fn sum(comptime n: int) -> int {\n",
        "  var acc = 0\n",
        "  var i = 0\n",
        "  while i < n {\n",
        "    acc = acc + i\n",
        "    i = i + 1\n",
        "  }\n",
        "  acc\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${sum(2000000)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "1999999000000\n");
}

/// Four runaway sites refuse at the compile-wide pool naming the fourth:
/// each earlier site burns its own wall against the pool, and the site
/// that exhausts the pool refuses the whole compile without
/// running — well before four per-site walls. The pin drives a
/// 500-step site wall against a 1500-step pool, so the whole drive
/// costs milliseconds, not walls.
#[test]
fn runaway_sites_refuse_at_the_compile_pool_naming_the_exhausting_site() {
    let text = source(concat!(
        "fn spin(comptime n: int) -> int {\n",
        "  var i = n\n",
        "  while i > 0 {\n",
        "    i = i + 1\n",
        "  }\n",
        "  i\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${spin(1)}${spin(1)}${spin(1)}${spin(1)}\")\n",
        "}\n",
    ));
    let (asts, analyzed, hash) = checked("pool_sites", &text);
    let diags = evaluate_with_budgets(
        "pool_sites",
        hash,
        &asts,
        &analyzed,
        &rows_of(&asts, &analyzed),
        0,
        500,
        1500,
    )
    .expect_err("the pool refuses the compile");
    let rendered = rendered(&diags);
    assert!(
        rendered.contains("DS2034")
            && rendered.contains("1500-step pool")
            && rendered.contains("instead of driving one more site"),
        "the pool refusal states the total: {rendered}"
    );
    // three per-site walls burn against the pool, then the pool's wall
    assert_eq!(
        rendered.matches("step budget").count(),
        3,
        "three sites answer the per-site refusal, the fourth the pool's: {rendered}"
    );
    // the pool refusal parks on the fourth call, the one whose charge
    // the pool could not cover
    let pool = diags
        .iter()
        .find(|diag| diag.message.contains("pool"))
        .expect("the pool refusal is among the diagnostics");
    let fourth = text
        .rfind("spin(1)")
        .expect("the fourth call is in the source");
    assert_eq!(
        pool.labels[0].span.start as usize, fourth,
        "the pool refusal parks on the fourth call: {:?}",
        pool.labels[0].span
    );
}

/// A legitimate multi-site compile — derive-like field walks beside
/// comptime build loops — stays far under the pool: the production pool
/// holds 64 full site budgets and these sites spend a few million steps
/// together, so every site answers and the compile passes.
#[test]
fn a_legitimate_multi_site_compile_stays_under_the_pool() {
    let out = output_of(&source(concat!(
        "struct point { x: int, y: int }\n",
        "struct pair { a: int, b: int, c: int }\n",
        "fn count(comptime t: type) -> int {\n",
        "  var n = 0\n",
        "  for f in fields(t) {\n",
        "    n += 1\n",
        "  }\n",
        "  n\n",
        "}\n",
        "fn sum(comptime n: int) -> int {\n",
        "  var acc = 0\n",
        "  var i = 0\n",
        "  while i < n {\n",
        "    acc = acc + i\n",
        "    i = i + 1\n",
        "  }\n",
        "  acc\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${count(point)} ${count(pair)} ${sum(100000)} ${sum(200000)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "2 3 4999950000 19999900000\n");
}

/// A single runaway body still answers the per-site refusal, not the
/// pool's: the site wall sits below the pool wall, so the site's own
/// voice fires first. The pin keeps the production 64x pool ratio.
#[test]
fn a_single_runaway_body_refuses_at_the_site_wall_before_the_pool() {
    let rendered = budget_refused(
        "single_spin",
        &source(concat!(
            "fn spin(comptime n: int) -> int {\n",
            "  var i = n\n",
            "  while i > 0 {\n",
            "    i = i + 1\n",
            "  }\n",
            "  i\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${spin(1)}\")\n",
            "}\n",
        )),
        500,
        64 * 500,
    );
    assert!(
        rendered.contains("DS2034")
            && rendered.contains("500-step budget")
            && !rendered.contains("pool"),
        "the site wall fires first, in the site's own voice: {rendered}"
    );
}

/// The dep-side const drive rides the same pool: two runaway
/// initializers burn one per-site wall each against a pool sized for
/// one, and the second initializer refuses the whole evaluation at the
/// pool's wall without running.
#[test]
fn runaway_const_initializers_refuse_at_the_compile_pool() {
    let rendered = const_budget_refused(
        "const_pool",
        &source(concat!(
            "fn spin(n: int) -> int {\n",
            "  var i = n\n",
            "  while i > 0 {\n",
            "    i = i + 1\n",
            "  }\n",
            "  i\n",
            "}\n",
            "pub const one: int = spin(1)\n",
            "pub const two: int = spin(1)\n",
        )),
        500,
        500,
    );
    assert!(
        rendered.contains("DS2043")
            && rendered.contains("500-step pool")
            && rendered.matches("step budget").count() == 1,
        "the first initializer answers the site wall, the second the pool's: {rendered}"
    );
}

/// A comptime body that grows a payload every iteration answers the
/// object-heap cap instead of the step budget: the loop is short, its
/// allocation unbounded. The pin drives a low cap, so the production
/// bound is never materialized.
#[test]
fn a_growing_comptime_body_refuses_at_the_heap_cap() {
    let rendered = evaluate_with_cap_refused(
        "heap_growth",
        &source(concat!(
            "fn grow(comptime n: int) -> int {\n",
            "  var xs = [1, 2]\n",
            "  var i = 0\n",
            "  while i < n {\n",
            "    list_push(xs, i)\n",
            "    i = i + 1\n",
            "  }\n",
            "  i\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${grow(1000)}\")\n",
            "}\n",
        )),
        8,
    );
    assert!(
        rendered.contains("DS2034") && rendered.contains("object-heap budget"),
        "the growing body answers the heap-cap refusal: {rendered}"
    );
}

/// A growing exported const's initializer answers the object-heap cap
/// instead of the step budget: the initializer's loop allocates without
/// bound while its step count stays low, so the word cap — not the fuel
/// budget — refuses it. The pin drives a low cap through the same
/// explicit-cap entry the call side reads, so the production bound is
/// never materialized.
#[test]
fn a_growing_const_initializer_refuses_at_the_heap_cap() {
    let rendered = const_refused_with_cap(
        "const_heap_growth",
        &source(concat!(
            "fn grow(n: int) -> int {\n",
            "  var xs = [1, 2]\n",
            "  var i = 0\n",
            "  while i < n {\n",
            "    list_push(xs, i)\n",
            "    i = i + 1\n",
            "  }\n",
            "  i\n",
            "}\n",
            "pub const seed: int = grow(1000)\n",
        )),
        8,
    );
    assert!(
        rendered.contains("DS2043") && rendered.contains("object-heap budget"),
        "the growing initializer answers the heap-cap refusal: {rendered}"
    );
}

/// The same growing body stays far inside the production cap: the bound
/// bites only a body whose allocation is unbounded.
#[test]
fn a_modest_comptime_allocation_passes_the_heap_cap() {
    let out = output_of(&source(concat!(
        "fn grow(comptime n: int) -> int {\n",
        "  var xs = [1, 2]\n",
        "  var i = 0\n",
        "  while i < n {\n",
        "    list_push(xs, i)\n",
        "    i = i + 1\n",
        "  }\n",
        "  i\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${grow(1000)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "1000\n");
}

#[test]
fn a_pure_builtin_row_past_the_clock_rows_serves_inside_the_fence() {
    // the fenced table marks the clock rows refused in place, so the rows
    // appended after them keep serving: the list membership read answers
    // at comptime
    let out = output_of(&source(concat!(
        "extern fn list_contains[t] (xs: list[t], x: t) -> bool\n",
        "fn present(comptime t: type) -> bool {\n",
        "  const xs = [1, 2]\n",
        "  list_contains(xs, 2)\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${present(int)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "true\n");
}

#[test]
fn the_timer_race_refuses_at_the_fence() {
    // a world-touching builtin core row: the fenced table marks it refused
    // in place, so the slice's own load refuses the call as a compile
    // error exactly the platform natives' unserved ops
    let rendered = evaluate_refused(
        "timer_fence",
        &source(concat!(
            "tag timed_out\n",
            "extern fn timeout[t] (nanos: int, thunk: fn() -> t) -> t | timed_out\n",
            "fn bounded(comptime t: type) -> int {\n",
            "  timeout(1000, () => 5).err((e) => 0)\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${bounded(int)}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("comptime fence refuses world-touching calls")
            && rendered.contains("`timeout`"),
        "the fence names the timer race's world touch: {rendered}"
    );
}

#[test]
fn the_channel_deadline_twins_refuse_at_the_fence() {
    // the deadline twins ride the same refusal: the fenced table marks
    // every clock-parking row refused in place, so a channel deadline
    // call refuses with the same world refusal naming its own row
    let rendered = evaluate_refused(
        "chan_deadline_fence",
        &source(concat!(
            "tag timed_out\n",
            "struct chan[t]\n",
            "extern fn chan_recv_deadline[t] (ch: chan[t], nanos: int) -> t | timed_out\n",
            "fn bounded(comptime t: type) -> int {\n",
            "  const ch = chan[int](0)\n",
            "  chan_recv_deadline(ch, 1000).err((e) => 0)\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${bounded(int)}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("comptime fence refuses world-touching calls")
            && rendered.contains("`chan_recv_deadline`"),
        "the fence names the channel deadline's world touch: {rendered}"
    );
}

#[test]
fn an_uppercase_radix_prefix_stages_like_the_lowercase_one() {
    // the grammar admits `0X`/`0B`/`0O` beside the lowercase prefixes,
    // so a plain uppercase-prefixed literal stages as the same word
    let out = output_of(&source(concat!(
        "fn twice(comptime n: int) -> int {\n",
        "  n * 2\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${twice(0X10)}\")\n",
        "}\n",
    )));
    assert_eq!(out, "32\n");
}

/// A package whose distinct staged atoms exceed the reflection table's
/// u8 index word refuses naming the 256-row cap, never surfacing as a
/// missing reflection entry.
#[test]
fn a_reflection_table_over_its_u8_cap_refuses_by_name() {
    let mut body = String::new();
    for i in 0..257 {
        let _ = writeln!(body, "struct t{i} {{ x: int }}");
    }
    body.push_str("fn one(comptime t: type) -> int { 1 }\n");
    body.push_str("fn main() -> () {\n");
    for i in 0..257 {
        let _ = writeln!(body, "  const a{i} = one(t{i})");
    }
    body.push_str("  println(\"${a256}\")\n");
    body.push_str("}\n");
    let rendered = evaluate_refused("reflection_cap", &source(&body));
    assert!(
        rendered.contains("the comptime reflection table caps at 256 rows"),
        "the overflow refuses by its own name: {rendered}"
    );
    assert!(
        !rendered.contains("has no reflection entry"),
        "the overflow never mislabels as a missing entry: {rendered}"
    );
}

/// A deliberate `panic` inside a comptime body is the body's own compile
/// error: the refusal names the message the spelling staged, and the
/// runaway classes name themselves beside it.
#[test]
fn a_comptime_panic_refuses_with_its_message() {
    let rendered = evaluate_refused(
        "comptime_panic",
        &source(concat!(
            "fn shape_of(comptime t: type) -> string {\n",
            "  panic(\"a struct has no name here\")\n",
            "}\n",
            "struct point { x: int }\n",
            "fn main() -> () {\n",
            "  println(shape_of(point))\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2034") && rendered.contains("a struct has no name here"),
        "the refusal carries the panicking message: {rendered}"
    );
    assert!(
        !rendered.contains("Die {"),
        "the refusal is the panic's own text, never the trap's debug shape: {rendered}"
    );
}

/// A recursion that never unwinds is bounded by the value stack: the fenced
/// run answers its own class at the call site, in bounded wall time and
/// never the host's own stack.
#[test]
fn a_non_terminating_comptime_recursion_refuses_at_the_stack_class() {
    let rendered = evaluate_refused(
        "spin_recursion",
        &source(concat!(
            "fn down(n: int) -> int {\n",
            "  if n < 0 {\n",
            "    0\n",
            "  } else {\n",
            "    1 + down(n + 1)\n",
            "  }\n",
            "}\n",
            "fn spin(comptime n: int) -> int {\n",
            "  down(n)\n",
            "}\n",
            "fn main() -> () {\n",
            "  println(\"${spin(1)}\")\n",
            "}\n",
        )),
    );
    assert!(
        rendered.contains("DS2034") && rendered.contains("value stack"),
        "the runaway recursion answers the stack class: {rendered}"
    );
}

/// A panicking exported const's initializer refuses the producer's artifact
/// build by the const's own name, carrying the message the spelling staged.
#[test]
fn an_exported_const_whose_initializer_panics_refuses_by_name() {
    let rendered = const_refused(
        "const_panic",
        &source("pub const seed: string = panic(\"no seed on this target\")"),
    );
    assert!(
        rendered.contains("DS2043") && rendered.contains("no seed on this target"),
        "the const's refusal carries the panicking message: {rendered}"
    );
    assert!(
        !rendered.contains("Die {"),
        "the refusal is the panic's own text, never the trap's debug shape: {rendered}"
    );
}

/// A computed exported const answers its fact: the initializer's answer is
/// the const's link fact, exactly as a plain literal's would be.
#[test]
fn an_exported_computed_const_answers_its_fact() {
    let (asts, analyzed, hash) = checked("const_fact", &source("pub const computed = 6 * 7"));
    let values = ds_comptime::evaluate_consts(
        "const_fact",
        hash,
        &asts,
        &analyzed,
        &rows_of(&asts, &analyzed),
        0,
    )
    .expect("the exported const evaluates");
    let def = analyzed
        .package
        .lookup_value("computed")
        .expect("the const declares");
    assert_eq!(
        values.get(&def),
        Some(&ds_check::ConstFact::Int(42)),
        "the initializer's answer is the const's fact"
    );
}

/// An exported computed const whose initializer answers an empty list
/// refuses naming the empty list, never a tuple or a nested answer: the
/// link fact's list carries its element's word, so an elementless
/// answer has none to cross with.
#[test]
fn an_empty_list_const_answer_names_the_empty_list() {
    let rendered = const_refused(
        "const_empty_list",
        &source("pub const xs: list[int] = list[int]()"),
    );
    assert!(
        rendered.contains("DS2043") && rendered.contains("empty list"),
        "the refusal names the empty list: {rendered}"
    );
    assert!(
        !rendered.contains("tuple"),
        "the refusal never misnames the answer as a tuple: {rendered}"
    );
}

/// A comptime call inside a deinit block is a runtime position like any
/// other: its answer embeds there, so the block's body reads the literal a
/// user would have written instead of refusing the lowering.
#[test]
fn a_comptime_call_inside_a_deinit_block_embeds_its_answer() {
    let out = output_of(&source(concat!(
        "fn twice(comptime n: int) -> int {\n",
        "  n * 2\n",
        "}\n",
        "struct holder: ~Copyable {\n",
        "  n: int\n",
        "  deinit {\n",
        "    const k = twice(2)\n",
        "    println(\"dying ${self.n} ${k}\")\n",
        "  }\n",
        "}\n",
        "fn main() -> () {\n",
        "  var h = holder { n: 1 }\n",
        "  ()\n",
        "}\n",
    )));
    assert_eq!(out, "dying 1 4\n");
}

/// The evaluation's facts for the named consts, in the order asked: a
/// name the source does not export answers `None`.
fn const_facts(name: &str, source: &str, consts: &[&str]) -> Vec<Option<ds_check::ConstFact>> {
    let (asts, analyzed, hash) = checked(name, source);
    let values =
        ds_comptime::evaluate_consts(name, hash, &asts, &analyzed, &rows_of(&asts, &analyzed), 0)
            .map_err(|diags| rendered(&diags))
            .expect("the exported consts evaluate");
    consts
        .iter()
        .map(|name| {
            let def = analyzed.package.lookup_value(name)?;
            values.get(&def).cloned()
        })
        .collect()
}

/// A const whose initializer reads a neighbouring plain-literal const
/// answers: the slice substitutes the literal's own fact, so the read is
/// the value a user would have written, never a runtime read.
#[test]
fn an_exported_const_reads_a_neighbouring_const() {
    let facts = const_facts(
        "const_reads_neighbour",
        &source(concat!("pub const b = 1\n", "pub const a = b + 1\n",)),
        &["a"],
    );
    assert_eq!(
        facts[0],
        Some(ds_check::ConstFact::Int(2)),
        "the read of `b` is its literal fact"
    );
}

/// A three-deep read chain answers in dependency order: the middle site's
/// solved fact is staged before the outermost initializer lowers, so a
/// read of a computed const substitutes that const's value too.
#[test]
fn a_three_deep_const_read_chain_answers() {
    let facts = const_facts(
        "const_reads_chain",
        &source(concat!(
            "pub const c = 2\n",
            "pub const b = c * 3\n",
            "pub const a = b + 1\n",
        )),
        &["b", "a"],
    );
    assert_eq!(facts[0], Some(ds_check::ConstFact::Int(6)));
    assert_eq!(facts[1], Some(ds_check::ConstFact::Int(7)));
}

/// A source whose consts read one another never reaches the evaluation:
/// the checker's own value cycle refusal names the binding, so the
/// evaluator's ring refusal stays the order's own invariant.
#[test]
fn a_const_read_ring_refuses_at_the_check() {
    let mut files = Files::new();
    let id = files.add_source(
        "const_ring.ds",
        &source(concat!("pub const a = b + 1\n", "pub const b = a + 1\n",)),
    );
    let asts = vec![parse(&files, id).expect("the source parses")];
    let analyzed = analyze(&files, &asts);
    let rendered = rendered(&analyzed.checked.diags);
    assert!(
        rendered.contains("DS2002") && rendered.contains("value cycle"),
        "the checker names the ring: {rendered}"
    );
}

/// A read of a top-level value the evaluation never answers keeps the
/// slice's refusal: a computed local const outside the exported site list
/// has no fact to substitute.
#[test]
fn a_const_read_of_an_unevaluated_top_level_value_refuses() {
    let rendered = const_refused(
        "const_read_tucked",
        &source(concat!(
            "const tucked = 6 * 7\n",
            "pub const a = tucked + 1\n",
        )),
    );
    assert!(
        rendered.contains("DS2043") && rendered.contains("a top-level value"),
        "the refusal keeps the top-level value line: {rendered}"
    );
}
