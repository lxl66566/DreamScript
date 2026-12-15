//! The word-union optionals inside parts, end to end over the real
//! ambient: a `list[t?]` literal stages each element's whole
//! tag-plus-region span (the stride the first push fixes), the for
//! iteration hands the span back so the presence narrow over the
//! element binder lowers both spellings, an optional enum payload
//! field narrows over the payload binder (the member's own tag word
//! binding the union's whole span), and an is-narrowed binder whose
//! physical layout is a wider union's re-spans into the callee's own
//! region at the call (the payload's multi-word span interleaves the
//! wider region differently). The to_json derive's optional-in-part
//! rows compose these seams; this suite pins them hand-written, the
//! derive e2e living beside the @std json driver's ds-cli fixture.

use ds_diag::{Files, human};
use ds_lower::lower;
use ds_meta::analyze_owned;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_stdlib::AMBIENT_SOURCE;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// Parse -> check -> lower -> round-trip -> run over the composed
/// ambient, answering the captured stdout of `main`. Panics with the
/// checker's renderings when the source does not check clean, and with
/// the lowering error when it does not lower.
fn runs(name: &str, probe: &str) -> String {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", AMBIENT_SOURCE);
    let id = files.add_source("probe.ds", probe);
    let asts = vec![
        std::sync::Arc::new(parse(&files, amb).expect("the ambient parses")),
        std::sync::Arc::new(parse(&files, id).expect("the probe parses")),
    ];
    let analyzed = analyze_owned(&files, asts, &[]);
    assert!(
        analyzed.checked.diags.is_empty(),
        "{}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        name,
        Hash128::compute(probe.as_bytes()),
        &analyzed.asts[..],
        &analyzed,
    )
    .unwrap_or_else(|err| panic!("the probe lowers: {err}"));
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    assert_eq!(
        vm.run(name, "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the unit entry result"
    );
    String::from_utf8_lossy(vm.captured_output()).into_owned()
}

/// A `list[int?]` literal stages one whole tag-plus-region span per
/// element — the stride the first push fixes — so the count, the
/// checked read, and the iteration all answer over the same elements
/// both narrow spellings (the `is` test and the match).
#[test]
fn optional_elements_ride_the_list_channel_whole() {
    let is_spelling = concat!(
        "fn count_some(xs: list[int?]) -> int {\n",
        "  var n = 0\n",
        "  for e in xs {\n",
        "    if e is none { } else { n = n + 1 }\n",
        "  }\n",
        "  n\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${count_some([1, none, 3])}\")\n",
        "}\n",
    );
    assert_eq!(runs("opt_elem_is", is_spelling), "2\n");
    let match_spelling = concat!(
        "fn count_some(xs: list[int?]) -> int {\n",
        "  var n = 0\n",
        "  for e in xs {\n",
        "    match e {\n",
        "      none => { }\n",
        "      v => { n = n + 1 }\n",
        "    }\n",
        "  }\n",
        "  n\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${count_some([none, 8, none])}\")\n",
        "}\n",
    );
    assert_eq!(runs("opt_elem_match", match_spelling), "1\n");
}

/// The presence narrow over an optional enum payload field binds the
/// catchall over the member's own tag word — the union's whole span at
/// that word — so the inner value reads from the payload region both
/// spellings, presence and absence.
#[test]
fn the_optional_payload_field_narrows_over_the_binder() {
    let probe = concat!(
        "enum wav { on, blip { times: int? } }\n",
        "fn hold(v: wav) -> int {\n",
        "  match v {\n",
        "    on => { 0 }\n",
        "    blip { times: p0 } => {\n",
        "      match p0 {\n",
        "        none => { 0 }\n",
        "        n0 => { n0 }\n",
        "      }\n",
        "    }\n",
        "  }\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(\"${hold(blip(times: 9))}\")\n",
        "  println(\"${hold(blip(times: none))}\")\n",
        "  println(\"${hold(on)}\")\n",
        "}\n",
    );
    assert_eq!(runs("opt_payload", probe), "9\n0\n0\n");
}

/// A struct field spelled `t | none` enters the universe atom exactly
/// like the `t?` spelling (one optional, two spellings), so it
/// constructs and narrows both sides — before the conversion carried
/// the predeclared member, the field silently missed its atom and the
/// construction refused at lowering over the wrong vocabulary.
#[test]
fn the_union_spelled_optional_field_constructs_like_the_sugar() {
    let probe = concat!(
        "struct cellrow { v: int | none }\n",
        "fn spell(c: cellrow) -> string {\n",
        "  match c.v {\n",
        "    none => { \"empty\" }\n",
        "    n => { \"full ${n}\" }\n",
        "  }\n",
        "}\n",
        "fn main() -> () {\n",
        "  println(spell(cellrow { v: none }))\n",
        "  println(spell(cellrow { v: 5 }))\n",
        "}\n",
    );
    assert_eq!(runs("opt_union_field", probe), "empty\nfull 5\n");
}

/// An is-narrowed binder whose physical words keep a wider union's
/// layout re-spans into the callee's own region at the call: the
/// optional payload field's multi-word span interleaves the wider
/// region differently, so the flat staging would hand the callee words
/// its parameter span never laid out.
#[test]
fn an_equal_typed_argument_re_spans_its_wider_layout() {
    let probe = concat!(
        "enum wav { on, blip { times: int? } }\n",
        "fn pick(v: int) -> wav | none {\n",
        "  if v == 0 { none } else { blip(times: v) }\n",
        "}\n",
        "fn spell(v: wav) -> string {\n",
        "  match v {\n",
        "    on => { \"on\" }\n",
        "    blip { times: p0 } => {\n",
        "      match p0 {\n",
        "        none => { \"never\" }\n",
        "        n0 => { \"t${n0}\" }\n",
        "      }\n",
        "    }\n",
        "  }\n",
        "}\n",
        "fn main() -> () {\n",
        "  const r = pick(3)\n",
        "  if r is none { println(\"none\") } else {\n",
        "    println(spell(r))\n",
        "  }\n",
        "  const s = pick(0)\n",
        "  if s is none { println(\"none\") } else {\n",
        "    println(spell(s))\n",
        "  }\n",
        "}\n",
    );
    assert_eq!(runs("opt_respan", probe), "t3\nnone\n");
}

/// The constructor spelling `list[t?]()` / `map[k, v?]()` constructs the
/// same empty union-element containers the annotated literal always
/// built: the empty count answers, the pushed elements ride the same
/// tag-plus-region span, and the for-iteration narrow reads them back
/// through `is none`.
#[test]
fn constructor_spelled_union_elements_match_the_literal_path() {
    let probe = concat!(
        "fn count_some(xs: list[int?]) -> int {\n",
        "  var n = 0\n",
        "  for e in xs {\n",
        "    if e is none { } else { n = n + 1 }\n",
        "  }\n",
        "  n\n",
        "}\n",
        "fn main() -> () {\n",
        "  var xs = list[int?]()\n",
        "  println(\"${xs.len()}\")\n",
        "  xs.push(1)\n",
        "  xs.push(none)\n",
        "  println(\"${count_some(xs)}\")\n",
        "  var m = map[string, int?]()\n",
        "  println(\"${m.len()}\")\n",
        "  m.set(\"k\", 7)\n",
        "  m.set(\"z\", none)\n",
        "  println(\"${m.len()}\")\n",
        "}\n",
    );
    assert_eq!(runs("ctor_union_elems", probe), "0\n1\n0\n2\n");
}

/// The indexed checked read over a union-element container serves the
/// element's whole tag-plus-region span behind the ok discriminant —
/// the layout discipline for-iteration already uses — so both narrow
/// spellings read the hit, the stored `none` element (its own tag word
/// riding through verbatim), and the read's own miss over `list[t?]`
/// and `map[k, t?]` alike.
#[test]
fn the_indexed_get_serves_a_union_element_whole() {
    let probe = concat!(
        "fn main() -> () {\n",
        "  var xs: list[int?] = [1, none, 3]\n",
        "  const hit = xs.get(2)\n",
        "  match hit {\n",
        "    none => { println(\"empty\") }\n",
        "    v => { println(\"full ${v}\") }\n",
        "  }\n",
        "  const gone = xs.get(1)\n",
        "  if gone is none { println(\"empty\") } else { println(\"full ${gone}\") }\n",
        "  const miss = xs.get(9)\n",
        "  if miss is none { println(\"empty\") } else { println(\"full ${miss}\") }\n",
        "  var m = map[string, int?]()\n",
        "  m.set(\"k\", 7)\n",
        "  m.set(\"z\", none)\n",
        "  const mk = m.get(\"k\")\n",
        "  if mk is int { println(\"full ${mk}\") } else { println(\"empty\") }\n",
        "  const mz = m.get(\"z\")\n",
        "  if mz is none { println(\"empty\") } else { println(\"full ${mz}\") }\n",
        "  const mm = m.get(\"nope\")\n",
        "  if mm is none { println(\"empty\") } else { println(\"full ${mm}\") }\n",
        "}\n",
    );
    assert_eq!(
        runs("opt_elem_get", probe),
        "full 3\nempty\nempty\nfull 7\nempty\nempty\n"
    );
}
