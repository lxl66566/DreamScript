//! The deinit wiring: a `~Copyable` struct's declared `deinit`
//! block lowers as a synthesized module function — one borrowed `self`
//! parameter, the declared block as its body — and the RC placement
//! claims it at every value's binding, firing the hook at the value's
//! unique death: the scope end, an early return, a `?` propagation, an
//! assignment's replaced content, and the frame exit. The observable
//! golden pins the firing order (the hook runs while the value's fields
//! are still alive; drops stay in ascending slot order); the refusal
//! probes pin the positions a deinit value cannot inhabit yet.

use ds_abi::uop::{Inst, Uop};
use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{LowerError, PlacedOp, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const ATOMS: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag oops\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "extern fn list_new[t] () -> list[t]\n",
    "extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
    "extern fn list_set[t] (xs: mut list[t], i: int, x: t) -> ()\n",
    "extern fn list_insert[t] (xs: mut list[t], i: int, x: t) -> ()\n",
    "struct map[k, v]\n",
    "extern fn map_set[k, v] (m: mut map[k, v], key: k, value: v) -> map[k, v]\n",
    "extern fn println (msg: string) -> ()\n",
);

const RES: &str = concat!(
    "struct res: ~Copyable {\n",
    "  id: int\n",
    "  deinit { println(\"dying ${self.id}\") }\n",
    "}\n",
    "\n",
);

/// A struct whose field is a union of its own: a claim on the field
/// crosses the outer union's tag word beside the field union's.
const NESTED: &str = concat!(
    "struct pairing {\n",
    "  inner: res | oops\n",
    "}\n",
    "\n",
    "type nested = pairing | oops\n",
    "\n",
);

/// The declared-struct preamble plus one body.
fn source(body: &str) -> String {
    format!("{ATOMS}{RES}{body}")
}

/// The declared-struct preamble, the two-guard declarations, and one
/// body.
fn nested_source(body: &str) -> String {
    format!("{ATOMS}{RES}{NESTED}{body}")
}

/// Runs one source end to end: parse -> check -> lower -> write -> read
/// back -> install -> run, asserting the check is clean so failures are
/// the lowerer's or the VM's.
fn run_source(name: &str, source: &str) -> (Vm, Result<FrameAnswer, ds_vm::Trap>) {
    run_source_over(name, source, None)
}

/// [`run_source`] over a supplied builtin table, installed at the VM's
/// own door: a call site lowered against one row and run against another
/// is the stale-row refusal's shape.
fn run_source_over(
    name: &str,
    source: &str,
    table: Option<Vec<native::NativeFunction>>,
) -> (Vm, Result<FrameAnswer, ds_vm::Trap>) {
    let mut files = Files::new();
    let file_name = format!("{name}.ds");
    let id = files.add_source(&file_name, source);
    let asts = [parse(&files, id)
        .unwrap_or_else(|e| panic!("the source does not parse ({e:?}); SOURCE:\n{source}"))];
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
    let lowered = lower(name, Hash128::compute(source.as_bytes()), &asts, &analyzed)
        .expect("the source lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    if let Some(table) = table {
        vm.install_native_module(native::BUILTIN_MODULE, table);
    }
    if let Some(reactor) = ds_vm::reactor::platform_default() {
        vm.install_reactor(reactor);
    }
    vm.capture_output();
    let result = vm.run(name, "main", &[]);
    (vm, result)
}

/// One acceptance: the source runs to the expected result, prints the
/// golden bytes, and drains the heap (the hook's dec keeps the
/// dec-to-alloc pairing balanced).
fn acceptance(name: &str, source: &str, result: Value, stdout: &[u8]) {
    let (vm, got) = run_source(name, source);
    assert_eq!(got, Ok(FrameAnswer::one(result)), "the run result");
    assert_eq!(vm.captured_output(), stdout, "the golden stdout");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// One refusal probe: the source must check clean, and lowering must
/// report the named seam.
fn refused(source: &str, needle: &str) {
    let mut files = Files::new();
    let id = files.add_source("refusal_probe.ds", source);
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
    let Err(error) = lower(
        "refusal_probe",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    ) else {
        panic!("the probe refuses at lowering")
    };
    assert!(
        error.to_string().contains(needle),
        "the refusal names the seam: {error}"
    );
}

/// One checker-refusal probe: the source must report the named
/// diagnostic at the check, so the door refuses before any lowering.
fn refused_at_check(source: &str, needle: &str) {
    let mut files = Files::new();
    let id = files.add_source("refusal_probe.ds", source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    let rendered = analyzed
        .checked
        .diags
        .iter()
        .map(|diag| human(diag, &files))
        .collect::<String>();
    assert!(
        rendered.contains(needle),
        "the probe refuses at the check naming the seam: {rendered}"
    );
}

/// Every exit path fires the hook exactly once, in the golden order:
/// the early return's deinit runs before the caller resumes, the `?`
/// failure's before the propagation lands, the assignment's before the
/// store overwrites, and the frame exit's at the last scope end. A
/// borrow-parameter callee never fires the hook — the caller's own
/// scope end owns the value's death.
#[test]
fn declared_deinits_fire_at_every_exit_path() {
    let source = source(concat!(
        "fn early(n: int) -> int {\n",
        "  const a = res { id: n }\n",
        "  if n > 3 {\n",
        "    return 99\n",
        "  }\n",
        "  a.id\n",
        "}\n",
        "\n",
        "fn find(n: int) -> int | oops {\n",
        "  if n > 5 { n } else { oops }\n",
        "}\n",
        "\n",
        "fn failing() -> int | oops {\n",
        "  const a = res { id: 9 }\n",
        "  return find(1)?\n",
        "}\n",
        "\n",
        "fn take(f: res) -> int { f.id }\n",
        "\n",
        "fn main() -> int {\n",
        "  println(\"early: ${early(7)}\")\n",
        "  println(\"kept: ${early(1)}\")\n",
        "  println(\"failing: ${failing().err((_: oops) => 0)}\")\n",
        "  const r = res { id: 4 }\n",
        "  const got = take(r)\n",
        "  println(\"borrow: ${got + r.id}\")\n",
        "  var b: res = res { id: 100 }\n",
        "  b = res { id: 200 }\n",
        "  println(\"rolled: ${b.id}\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "deinit_exits",
        &source,
        Value::I64(0),
        concat!(
            "dying 7\n",
            "early: 99\n",
            "dying 1\n",
            "kept: 1\n",
            "dying 9\n",
            "failing: 0\n",
            "borrow: 8\n",
            "dying 100\n",
            "rolled: 200\n",
            "dying 4\n",
            "dying 200\n",
        )
        .as_bytes(),
    );
}

/// A deinit value whose base word carries a `Ref` count (a string field)
/// fires the hook off the count word, and a borrowed read of the field
/// before the death keeps the string alive for the hook — the
/// discipline pins the value's words, so no use kills the count early.
#[test]
fn a_ref_word_deinit_value_reads_its_fields_at_the_hook() {
    let source = format!(
        "{ATOMS}struct named: ~Copyable {{\n  label: string\n  deinit {{ println(\"bye \
         ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  const s = named {{ label: \"alpha\" \
         }}\n  println(\"have ${{s.label}}\")\n  println(\"again ${{s.label}}\")\n  0\n}}\n",
    );
    acceptance(
        "deinit_ref_word",
        &source,
        Value::I64(0),
        concat!("have alpha\n", "again alpha\n", "bye alpha\n").as_bytes(),
    );
}

/// The returned value's deinit fires at the receiving frame's own scope
/// end, exactly once: the return transfers the claim, the caller's
/// exit fires it.
#[test]
fn a_returned_deinit_value_dies_in_the_receiving_frame() {
    let source = source(concat!(
        "fn maker(n: int) -> res { res { id: n } }\n",
        "\n",
        "fn main() -> int {\n",
        "  const r = maker(5)\n",
        "  println(\"made ${r.id}\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "deinit_return",
        &source,
        Value::I64(0),
        concat!("made 5\n", "dying 5\n").as_bytes(),
    );
}

/// A scalar field read of a deinit value escaping as the return value
/// fires the hook at the hand-off: the word leaves with the smaller
/// value, so the struct's claim runs while its words are still in
/// place.
#[test]
fn a_returned_field_read_fires_the_claim_at_the_hand_off() {
    let source = source(concat!(
        "fn last_id(n: int) -> int {\n",
        "  const a = res { id: n }\n",
        "  a.id\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  println(\"last: ${last_id(6)}\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "deinit_field_return",
        &source,
        Value::I64(0),
        concat!("dying 6\n", "last: 6\n").as_bytes(),
    );
}

/// The firing order is deterministic: the same module run repeatedly
/// prints byte-identical output (drops stay in ascending slot order and
/// scope-end binders in source order).
#[test]
fn the_deinit_firing_order_is_deterministic_across_runs() {
    let source = source(concat!(
        "fn main() -> int {\n",
        "  const a = res { id: 1 }\n",
        "  const b = res { id: 2 }\n",
        "  var c: res = res { id: 3 }\n",
        "  c = res { id: 4 }\n",
        "  if a.id < b.id {\n",
        "    println(\"ordered ${a.id}${b.id}${c.id}\")\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    let first = run_source("deinit_determinism", &source)
        .0
        .captured_output()
        .to_vec();
    assert_eq!(
        String::from_utf8_lossy(&first),
        "dying 3\nordered 124\ndying 1\ndying 2\ndying 4\n"
    );
    for _ in 0..7 {
        let again = run_source("deinit_determinism", &source)
            .0
            .captured_output()
            .to_vec();
        assert_eq!(again, first, "repeated runs print identical output");
    }
}

/// A lambda capturing a deinit value owns the hook: the construction
/// spends the enclosing binding's claim into the closure object's hook
/// fact (the capture block's whole span its arguments), so the closure's
/// death fires the captured hook exactly once — however many calls the
/// body takes, the object dies once at the closure word's death — and
/// the heap drains.
#[test]
fn a_closure_capturing_a_deinit_value_fires_its_hook_once() {
    acceptance(
        "deinit_closure_capture",
        &source(concat!(
            "fn main() -> int {\n",
            "  const r = res { id: 3 }\n",
            "  const f = () => r.id\n",
            "  println(\"${f()} ${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 3\n3 3\n",
    );
}

/// A `var` capture moves the binding into the closure on the same seam,
/// and the closure's last use fires the captured hook there.
#[test]
fn a_var_capture_moves_a_deinit_value_into_the_closure() {
    acceptance(
        "deinit_closure_var_capture",
        &source(concat!(
            "fn main() -> int {\n",
            "  var r = res { id: 7 }\n",
            "  const f = () => r.id\n",
            "  println(\"read ${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 7\nread 7\n",
    );
}

/// A captured value whose claim spans a `Ref` word fires and releases
/// it: the hosted fire's argument hand-off rides the door, which spends
/// the counts its drive acquired.
#[test]
fn a_closure_capture_with_a_ref_word_fires_and_drains() {
    let source = format!(
        "{ATOMS}struct named: ~Copyable {{\n  label: string\n  id: int\n  deinit {{ println(\"bye \
         ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  const n = named {{ label: \"alpha\", \
         id: 4 }}\n  const f = () => n.id\n  println(\"read ${{f()}}\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_closure_ref_word",
        &source,
        Value::I64(0),
        b"bye alpha\nread 4\n",
    );
}

/// A guarded capture whose member carries a `Ref` word: the fact's
/// window stages the member's own arguments, the construction releases
/// the captured source counts, and the hook fires on the arm the value
/// holds alone.
#[test]
fn a_guarded_closure_capture_with_a_ref_word_fires_on_its_own_arm() {
    let guarded = |arm: &str| {
        format!(
            "{ATOMS}struct named: ~Copyable {{\n  label: string\n  id: int\n  deinit {{ \
             println(\"bye ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  const v: named | \
             oops = {arm}\n  const f = () => match v {{\n    named {{ id }} => id,\n    oops => \
             0,\n  }}\n  println(\"read ${{f()}}\")\n  0\n}}\n"
        )
    };
    for (arm, stdout) in [
        (
            "named { label: \"alpha\", id: 4 }",
            b"bye alpha\nread 4\n".as_slice(),
        ),
        ("oops", b"read 0\n".as_slice()),
    ] {
        acceptance(
            "deinit_closure_guard_ref_word",
            &guarded(arm),
            Value::I64(0),
            stdout,
        );
    }
}

/// A closure moved into a struct field keeps the captured hook: the
/// store hands the closure word to the field, so the holder's last use
/// dies the object and fires the captured hook once.
#[test]
fn a_stored_closure_fires_its_captured_hook_once() {
    let source = format!(
        "{ATOMS}{RES}struct holder {{\n  f: fn() -> int\n}}\n\nfn main() -> int {{\n  const r = \
         res {{ id: 5 }}\n  const f = () => r.id\n  const h = holder {{ f: f }}\n  println(\"read \
         ${{h.f()}}\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_closure_field",
        &source,
        Value::I64(0),
        b"dying 5\nread 5\n",
    );
}

/// A closure a cancel cuts keeps its captured hook: the frame's words
/// drain at the teardown, so the closure object's death queues the fire
/// and the pass's second door drives it exactly once.
#[test]
fn a_cut_closure_fires_its_captured_hook_in_the_teardown() {
    let preamble = format!("{ATOMS}tag timeout\npub extern fn cancel[t] (e: t) -> () \n{RES}");
    let source = format!(
            "{preamble}fn spun() -> int | oops {{\n  nursery {{\n    spawn {{\n      \
             cancel(oops)\n    }}\n    spawn {{\n      const r = res {{ id: 5 }}\n      const f = \
             () => r.id\n      var i = 0\n      while i < 1000000 {{\n        i = i + 1\n      \
             }}\n      i\n    }}\n  }}\n  0\n}}\n\nfn main() -> int {{\n  match spun() {{\n    \
             oops => println(\"cancelled\"),\n  n => println(\"kept ${{n}}\"),\n  }}\n  0\n}}\n"
        );
    let (vm, got) = run_source("deinit_closure_cut", &source);
    assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
    assert_eq!(
        vm.captured_output(),
        b"dying 5\ncancelled\n",
        "the golden stdout"
    );
    assert!(
        vm.objects().is_empty(),
        "the heap drains after the cut ({} live)",
        vm.objects().len()
    );
}

/// A captured guarded union's claim keeps its tag guard in the fact: the
/// handle arm fires once at the closure's death and the error arm fires
/// nothing, its captured words releasing bare.
#[test]
fn a_guarded_closure_capture_fires_on_its_own_arm() {
    let guarded = |arm: &str| {
        source(&format!(
            "fn main() -> int {{\n  const v: res | oops = {arm}\n  const f = () => match v \
             {{\n    res {{ id }} => id,\n    oops => 0,\n  }}\n  println(\"read \
             ${{f()}}\")\n  0\n}}\n"
        ))
    };
    for (arm, stdout) in [
        ("res { id: 5 }", b"dying 5\nread 5\n".as_slice()),
        ("oops", b"read 0\n".as_slice()),
    ] {
        let (vm, got) = run_source("deinit_closure_guard", &guarded(arm));
        assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
        assert_eq!(vm.captured_output(), stdout, "the golden stdout ({arm})");
        assert!(
            vm.objects().is_empty(),
            "the heap drains ({} live, {arm})",
            vm.objects().len()
        );
    }
}

/// A catchall binder over a captured claim-carrying union reads the
/// capture block as a borrow: the hook fact staged at the construction
/// owns the captured death, so the binder's owning registration skips
/// and the lambda frame's exit fires nothing — the object's own fire is
/// the only one, and the heap drains.
#[test]
fn a_catchall_binder_over_a_captured_union_fires_its_hook_once() {
    acceptance(
        "deinit_catchall_capture",
        &source(concat!(
            "fn main() -> int {\n",
            "  const v: res | oops = res { id: 6 }\n",
            "  const f = () => match v {\n",
            "    oops => 0\n",
            "    g => g.id\n",
            "  }\n",
            "  println(\"read ${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 6\nread 6\n",
    );
}

/// The same catchall shape over a `var` capture — the mut window's
/// frame — reads the same provenance: the capture block anchors no
/// claim of the frame whatever binder shape walks it, and the object's
/// fire is the only one.
#[test]
fn a_catchall_binder_over_a_var_capture_fires_its_hook_once() {
    acceptance(
        "deinit_catchall_var_capture",
        &source(concat!(
            "fn main() -> int {\n",
            "  var v: res | oops = res { id: 6 }\n",
            "  const f = () => match v {\n",
            "    oops => 0\n",
            "    g => g.id\n",
            "  }\n",
            "  println(\"read ${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 6\nread 6\n",
    );
}

/// The catchall over a local union keeps the owner's own claim: the
/// binder aliases the owner's span, the registration re-arms the
/// existing site, the field projection is a read, and the hook fires
/// once at the owner's scope end.
#[test]
fn a_catchall_binder_over_a_local_union_fires_its_hook_once() {
    acceptance(
        "deinit_catchall_local",
        &source(concat!(
            "fn main() -> int {\n",
            "  const v: res | oops = res { id: 6 }\n",
            "  const g = match v {\n",
            "    oops => 0\n",
            "    g => g.id\n",
            "  }\n",
            "  println(\"read ${g}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"read 6\ndying 6\n",
    );
}

/// A catchall whose body answers the whole binding consumes the
/// captured value, and a consumed capture refuses at lowering: the
/// closure object's hook fact owns the captured death, so the words
/// cannot move out from under it. The refusal is the copy-out rule the
/// borrow provenance already spells.
#[test]
fn a_catchall_whole_binding_over_a_capture_refuses() {
    refused(
        &source(concat!(
            "fn main() -> int {\n",
            "  const v: res | int = res { id: 6 }\n",
            "  const f = () => match v {\n",
            "    int => 0\n",
            "    g => g\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        "copied out of a borrow",
    );
}

/// A lambda body re-storing its captured claim-carrying `var` fires the
/// displaced value's hook exactly once at the store: a capture slot over
/// a claimed word is an ordinary owned count slot (the owning-copy
/// contract), so its overwrite is an owning dec — the displaced claim
/// spends at the store, and the object's own fact fires the surviving
/// content at the object's death. Exactly one hook per value, in order,
/// the heap draining.
#[test]
fn a_capture_re_store_fires_the_displaced_hook_at_the_store() {
    acceptance(
        "deinit_capture_re_store",
        &source(concat!(
            "fn main() -> int {\n",
            "  var v = res { id: 1 }\n",
            "  const f = () => {\n",
            "    v = res { id: 2 }\n",
            "    v = res { id: 3 }\n",
            "    0\n",
            "  }\n",
            "  f()\n",
            "  println(\"stored\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\ndying 2\ndying 3\nstored\n",
    );
}

/// The Ref-carrying twin: a captured value whose claim folds a `Ref`
/// word re-stores the same way — the displaced hook stages the displaced
/// words alive, its decs release the displaced copy's counts, and the
/// incoming content rides the standing slot entry to the frame's exit.
#[test]
fn a_capture_re_store_fires_the_displaced_hook_for_a_ref_carrying_capture() {
    acceptance(
        "deinit_capture_re_store_ref",
        &concat!(
            "{ATOMS}struct named: ~Copyable {\n",
            "  label: string\n",
            "  deinit { println(\"bye ${self.label}\") }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  var b = named { label: \"one\" }\n",
            "  const f = () => {\n",
            "    b = named { label: \"two\" }\n",
            "    b = named { label: \"three\" }\n",
            "    0\n",
            "  }\n",
            "  f()\n",
            "  println(\"stored\")\n",
            "  0\n",
            "}\n",
        )
        .replace("{ATOMS}", ATOMS),
        Value::I64(0),
        b"bye one\nbye two\nbye three\nstored\n",
    );
}

/// A closure whose only use is its own construction dies at the frame's
/// scope end and fires the captured hook there — the fire boundary runs
/// after the death door released the store's intern pins, so the door
/// that drives it releases the pins its hook body minted.
#[test]
fn a_scope_end_closure_fires_its_captured_hook() {
    acceptance(
        "deinit_closure_scope_end",
        &source(concat!(
            "fn main() -> int {\n",
            "  const r = res { id: 8 }\n",
            "  const f = () => r.id\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"built\ndying 8\n",
    );
}

/// A deinit capture beside a scalar sibling fires its hook once: the
/// flat stamp carries the claim's own window, so the fire stages the
/// captured value's words alone and the sibling rides the block
/// untouched.
#[test]
fn a_closure_capture_beside_a_sibling_capture_fires_its_own_hook() {
    acceptance(
        "deinit_closure_sibling",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a = 2\n",
            "  const r = res { id: 3 }\n",
            "  const f = () => r.id + a\n",
            "  println(\"${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 3\n5\n",
    );
}

/// Two sibling captures beside the claim leave them untouched: the
/// window names the claim's words alone, the hook fires once, and the
/// string sibling's count releases with the closure object's death (the
/// heap-empty acceptance).
#[test]
fn a_closure_capture_beside_two_sibling_captures_fires_its_own_hook() {
    acceptance(
        "deinit_closure_siblings",
        &source(concat!(
            "fn main() -> int {\n",
            "  const s = \"alpha\"\n",
            "  const a = 2\n",
            "  const r = res { id: 3 }\n",
            "  const f = () => {\n",
            "    println(s)\n",
            "    a + r.id\n",
            "  }\n",
            "  println(\"${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"alpha\ndying 3\n5\n",
    );
}

/// A windowed claim whose own span carries a `Ref` word fires and
/// releases it beside the sibling: the fire's argument hand-off rides the
/// door and the window's words alone reach the hook, so the sibling's
/// count and the label both release at the object's death (the heap-empty
/// acceptance).
#[test]
fn a_windowed_capture_with_a_ref_word_fires_and_drains() {
    let source = format!(
        "{ATOMS}struct named: ~Copyable {{\n  label: string\n  id: int\n  deinit {{ println(\"bye \
         ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  const a = 2\n  const n = named {{ \
         label: \"alpha\", id: 4 }}\n  const f = () => a + n.id\n  println(\"read ${{f()}}\")\n  \
         0\n}}\n"
    );
    acceptance(
        "deinit_closure_window_ref_word",
        &source,
        Value::I64(0),
        b"bye alpha\nread 6\n",
    );
}

/// A nested claim inside the captured value windows at its own word: the
/// enclosing struct's sibling field drains with the object while the hook
/// stages the inner value alone.
#[test]
fn a_windowed_capture_windows_a_nested_claim() {
    let source = format!(
        "{ATOMS}{RES}struct wrap: ~Copyable {{\n  note: string\n  inner: res\n}}\n\nfn main() -> \
         int {{\n  const a = 2\n  const w = wrap {{ note: \"alpha\", inner: res {{ id: 3 }} }}\n  \
         const f = () => a + w.inner.id\n  println(\"${{f()}}\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_closure_nested_window",
        &source,
        Value::I64(0),
        b"dying 3\n5\n",
    );
}

/// The flat fact's staging words: a claim whose span is the whole capture
/// block stages the two-word stamp it always staged, while a sibling
/// capture widens the block and the fact stages its window word ahead of
/// the index under the guarded tag's empty band.
#[test]
fn the_flat_capture_stamp_gains_a_window_word_only_beside_a_sibling() {
    let single = source(concat!(
        "fn main() -> int {\n",
        "  const r = res { id: 3 }\n",
        "  const f = () => r.id\n",
        "  println(\"${f()}\")\n",
        "  0\n",
        "}\n",
    ));
    let sibling = source(concat!(
        "fn main() -> int {\n",
        "  const r = res { id: 3 }\n",
        "  const a = 2\n",
        "  const f = () => r.id + a\n",
        "  println(\"${f()}\")\n",
        "  0\n",
        "}\n",
    ));
    for (src, captures, tag, window) in [
        // the single capture: one capture word and the stamp's index and
        // tag, exactly the bytes the whole-block claim always staged
        (&single, 3, ds_abi::native::HOOK_STAMP, None),
        // the sibling widens the block past the claim's span (the claim
        // first, the scalar second): two capture words, then the window
        // word witnessing the claim's own offset and width
        (
            &sibling,
            5,
            ds_abi::native::HOOK_STAMP_GUARDED,
            Some(i64::from(1) << 8 | i64::from(u8::MAX) << 16),
        ),
    ] {
        let mut files = Files::new();
        let id = files.add_source("closure_stamp.ds", src);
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
            "closure_stamp",
            Hash128::compute(src.as_bytes()),
            &asts,
            &analyzed,
        )
        .expect("the capture lowers");
        let bytes = write(lowered.module());
        let module = read(&bytes).expect("the module round-trips");
        let main = &module.functions()
            [lowered.function_index("main").expect("the entry planned") as usize];
        let body = main
            .code()
            .iter()
            .copied()
            .enumerate()
            .map(|(pc, word)| {
                let pc = u32::try_from(pc).expect("the body fits the pc space");
                Inst::decode(pc, word).expect("the body decodes")
            })
            .collect::<Vec<_>>();
        let built = body
            .iter()
            .position(|inst| matches!(inst, Inst::Uop(Uop::ClosureNew { .. })))
            .expect("the closure construction is staged");
        let Inst::Uop(Uop::ClosureNew { n, .. }) = body[built] else {
            unreachable!("the position names the construction")
        };
        assert_eq!(n, captures, "the staged capture count ({src})");
        let Inst::Uop(Uop::TagNew { tag: stamp, .. }) = body[built - 1] else {
            panic!("the stamp tag is the last staged word ({src})")
        };
        assert_eq!(stamp, tag, "the stamp tag ({src})");
        let Some(window) = window else {
            continue;
        };
        let Inst::Uop(Uop::Kimm { kidx, .. }) = body[built - 3] else {
            panic!("the window word stands ahead of the index ({src})")
        };
        assert_eq!(
            main.constants()[usize::from(kidx.0)],
            ds_mod::Constant::I64(window),
            "the window word names the claim's own offset and width ({src})"
        );
        assert!(
            matches!(body[built - 2], Inst::Uop(Uop::Kimm { .. })),
            "the index word stands directly ahead of the stamp ({src})"
        );
    }
}

/// A lambda capturing several claims fires every claim's hook at the
/// closure's death: one fact per claim trails the capture block in
/// capture order, so the object's cascade fires the first capture's hook
/// then the second's, however many calls the body takes, and the heap
/// drains.
#[test]
fn a_closure_capturing_two_claims_fires_each_hook_once() {
    acceptance(
        "deinit_closure_two_claims",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a = res { id: 1 }\n",
            "  const b = res { id: 2 }\n",
            "  const f = () => a.id + b.id\n",
            "  println(\"read ${f()} ${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\ndying 2\nread 3 3\n",
    );
}

/// The repeated facts name their own windows: a scalar sibling capture
/// rides the block untouched while the two captured claims fire their
/// hooks alone, in capture order.
#[test]
fn a_closure_capturing_two_claims_beside_a_sibling_fires_each_hook() {
    acceptance(
        "deinit_closure_two_claims_sibling",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a = 2\n",
            "  const r = res { id: 3 }\n",
            "  const b = res { id: 4 }\n",
            "  const f = () => a + r.id + b.id\n",
            "  println(\"read ${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 3\ndying 4\nread 9\n",
    );
}

/// Two captured claims each carrying a `Ref` word fire and release the
/// block's counts once: the last fact's fire releases every captured
/// edge count, so both labels live through both hooks and the heap
/// drains.
#[test]
fn a_closure_capturing_two_claims_with_ref_words_drains() {
    let source = format!(
        "{ATOMS}struct named: ~Copyable {{\n  label: string\n  id: int\n  deinit {{ println(\"bye \
         ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  const n = named {{ label: \"alpha\", \
         id: 1 }}\n  const m = named {{ label: \"beta\", id: 2 }}\n  const f = () => n.id + \
         m.id\n  println(\"read ${{f()}}\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_closure_two_claims_ref_words",
        &source,
        Value::I64(0),
        b"bye alpha\nbye beta\nread 3\n",
    );
}

/// A guarded claim beside a flat claim composes: the guarded fact's member
/// word selects the arm the captured union holds, so the handle arm fires
/// both hooks in capture order and the error arm fires the flat claim
/// alone, each run draining the heap.
#[test]
fn a_guarded_capture_beside_a_flat_claim_fires_on_its_own_arm() {
    let guarded = |arm: &str| {
        source(&format!(
            "fn main() -> int {{\n  const x: res | oops = {arm}\n  const y = res {{ id: 5 }}\n  \
             const f = () => match x {{\n    res {{ id }} => id,\n    oops => 0,\n  }} + y.id\n  \
             println(\"read ${{f()}}\")\n  0\n}}\n"
        ))
    };
    for (arm, stdout) in [
        ("res { id: 4 }", b"dying 4\ndying 5\nread 9\n".as_slice()),
        ("oops", b"dying 5\nread 5\n".as_slice()),
    ] {
        let (vm, got) = run_source("deinit_closure_guard_beside_flat", &guarded(arm));
        assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
        assert_eq!(vm.captured_output(), stdout, "the golden stdout ({arm})");
        assert!(
            vm.objects().is_empty(),
            "the heap drains ({} live, {arm})",
            vm.objects().len()
        );
    }
}

/// A captured claim a second union guards fires on its member arm at
/// every level: the handle arm fires once at the closure's death, while
/// the outer and the inner error arm each fire nothing, their held
/// counts releasing bare.
#[test]
fn a_captured_claim_under_two_guards_fires_on_its_member_arm() {
    let guarded = |arm: &str| {
        nested_source(&format!(
            "fn main() -> int {{\n  const v: nested = {arm}\n  const f = () => match v {{\n    \
             pairing {{ inner }} => match inner {{\n      res {{ id }} => id,\n      oops => 0,\n    \
             }}\n    oops => 0,\n  }}\n  println(\"read ${{f()}}\")\n  0\n}}\n"
        ))
    };
    for (arm, stdout) in [
        (
            "pairing { inner: res { id: 4 } }",
            b"dying 4\nread 4\n".as_slice(),
        ),
        ("pairing { inner: oops }", b"read 0\n".as_slice()),
        ("oops", b"read 0\n".as_slice()),
    ] {
        let (vm, got) = run_source("deinit_closure_two_guards", &guarded(arm));
        assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
        assert_eq!(vm.captured_output(), stdout, "the golden stdout ({arm})");
        assert!(
            vm.objects().is_empty(),
            "the heap drains ({} live, {arm})",
            vm.objects().len()
        );
    }
}

/// A claim a second union guards beside a flat claim composes: the banded
/// fact's members select the arm the captured union holds while the flat
/// fact stays its whole-block window, so the handle arm fires both hooks
/// in capture order and the outer error arm fires the flat claim alone.
#[test]
fn a_banded_capture_beside_a_flat_claim_fires_each_hook() {
    let guarded = |arm: &str| {
        nested_source(&format!(
            "fn main() -> int {{\n  const v: nested = {arm}\n  const y = res {{ id: 5 }}\n  const \
             f = () => match v {{\n    pairing {{ inner }} => match inner {{\n      res {{ id }} \
             => id,\n      oops => 0,\n    }}\n    oops => 0,\n  }} + y.id\n  println(\"read \
             ${{f()}}\")\n  0\n}}\n"
        ))
    };
    for (arm, stdout) in [
        (
            "pairing { inner: res { id: 4 } }",
            b"dying 4\ndying 5\nread 9\n".as_slice(),
        ),
        ("oops", b"dying 5\nread 5\n".as_slice()),
    ] {
        let (vm, got) = run_source("deinit_closure_band_beside_flat", &guarded(arm));
        assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
        assert_eq!(vm.captured_output(), stdout, "the golden stdout ({arm})");
        assert!(
            vm.objects().is_empty(),
            "the heap drains ({} live, {arm})",
            vm.objects().len()
        );
    }
}

/// The guarded capture stamp grows one member word per union nesting
/// level: the single-guard fact keeps the four words it always staged (its
/// window's spare byte clear), and a claim a second union guards prepends
/// one packed member word beside the band byte that counts it.
#[test]
fn the_guarded_capture_stamp_grows_one_word_per_level() {
    let single = source(concat!(
        "fn main() -> int {\n",
        "  const v: res | oops = res { id: 3 }\n",
        "  const f = () => match v {\n",
        "    res { id } => id,\n",
        "    oops => 0,\n",
        "  }\n",
        "  println(\"${f()}\")\n",
        "  0\n",
        "}\n",
    ));
    let nested = nested_source(concat!(
        "fn main() -> int {\n",
        "  const v: nested = pairing { inner: res { id: 3 } }\n",
        "  const f = () => match v {\n",
        "    pairing { inner } => match inner {\n",
        "      res { id } => id,\n",
        "      oops => 0,\n",
        "    }\n",
        "    oops => 0,\n",
        "  }\n",
        "  println(\"${f()}\")\n",
        "  0\n",
        "}\n",
    ));
    // the capture block's words, then the fact: one member word per level
    // (outermost first), the window word, the index and the guarded tag
    for (src, captures, window) in [
        (&single, 2, 1_i64 | (1_i64 << 8)),
        (&nested, 3, 2_i64 | (1_i64 << 8) | (1_i64 << 16)),
    ] {
        let mut files = Files::new();
        let id = files.add_source("closure_guard_stamp.ds", src);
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
            "closure_guard_stamp",
            Hash128::compute(src.as_bytes()),
            &asts,
            &analyzed,
        )
        .expect("the capture lowers");
        let bytes = write(lowered.module());
        let module = read(&bytes).expect("the module round-trips");
        let main = &module.functions()
            [lowered.function_index("main").expect("the entry planned") as usize];
        let body = main
            .code()
            .iter()
            .copied()
            .enumerate()
            .map(|(pc, word)| {
                let pc = u32::try_from(pc).expect("the body fits the pc space");
                Inst::decode(pc, word).expect("the body decodes")
            })
            .collect::<Vec<_>>();
        let built = body
            .iter()
            .position(|inst| matches!(inst, Inst::Uop(Uop::ClosureNew { .. })))
            .expect("the closure construction is staged");
        let band = usize::try_from(window >> 16).expect("the band byte") + 1;
        let Inst::Uop(Uop::ClosureNew { n, .. }) = body[built] else {
            unreachable!("the position names the construction")
        };
        assert_eq!(
            usize::from(n),
            captures + band + 3,
            "the capture block beside one member word per level and the three fixed words ({src})"
        );
        let Inst::Uop(Uop::TagNew { tag, .. }) = body[built - 1] else {
            panic!("the stamp tag is the last staged word ({src})")
        };
        assert_eq!(tag, ds_abi::native::HOOK_STAMP_GUARDED, "the guarded stamp");
        let Inst::Uop(Uop::Kimm { kidx, .. }) = body[built - 2] else {
            panic!("the index word stands directly ahead of the stamp ({src})")
        };
        assert!(
            matches!(
                main.constants()[usize::from(kidx.0)],
                ds_mod::Constant::I64(_)
            ),
            "the fact's function index ({src})"
        );
        let Inst::Uop(Uop::Kimm { kidx, .. }) = body[built - 3] else {
            panic!("the window word stands ahead of the index ({src})")
        };
        assert_eq!(
            main.constants()[usize::from(kidx.0)],
            ds_mod::Constant::I64(window),
            "the window word names the member's payload and the band's count ({src})"
        );
        // every member word packs its tag beside the capture block word
        // holding that level's tag: the claim's anchor sits at the
        // window's own offset
        let anchor = window & 0xff;
        let mut band_words = Vec::new();
        for level in 0..band {
            let Inst::Uop(Uop::Kimm { kidx, .. }) = body[built - 3 - band + level] else {
                panic!("the band's member word ({src})")
            };
            let level_tag = match &main.constants()[usize::from(kidx.0)] {
                ds_mod::Constant::I64(word) => *word,
                other => panic!("the member word is a constant ({other:?})"),
            };
            assert_eq!(
                level_tag >> 8,
                anchor - i64::try_from(band).expect("the band fits")
                    + i64::try_from(level).expect("the level fits"),
                "the member word names the level's tag word inside the block ({src})"
            );
            band_words.push(level_tag & 0xff);
        }
        if band == 1 {
            assert_eq!(
                band_words,
                [i64::from(module.tag_id("res").expect("res carries a tag"))],
                "the single guard tests the member's own tag word"
            );
        } else {
            assert_eq!(
                band_words,
                [
                    i64::from(module.tag_id("pairing").expect("pairing carries a tag")),
                    i64::from(module.tag_id("res").expect("res carries a tag")),
                ],
                "the band tests the outer level then the field union's"
            );
        }
    }
}

/// The capture block carries one stamp pair per captured claim, in
/// capture order: two windowed facts trail the two capture words, the
/// second claim's window naming the block's second word.
#[test]
fn the_capture_stamp_repeats_per_claim() {
    let src = source(concat!(
        "fn main() -> int {\n",
        "  const a = res { id: 1 }\n",
        "  const b = res { id: 2 }\n",
        "  const f = () => a.id + b.id\n",
        "  println(\"${f()}\")\n",
        "  0\n",
        "}\n",
    ));
    let mut files = Files::new();
    let id = files.add_source("closure_stamps.ds", &src);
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
        "closure_stamps",
        Hash128::compute(src.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the captures lower");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let main =
        &module.functions()[lowered.function_index("main").expect("the entry planned") as usize];
    let body = main
        .code()
        .iter()
        .copied()
        .enumerate()
        .map(|(pc, word)| {
            let pc = u32::try_from(pc).expect("the body fits the pc space");
            Inst::decode(pc, word).expect("the body decodes")
        })
        .collect::<Vec<_>>();
    let built = body
        .iter()
        .position(|inst| matches!(inst, Inst::Uop(Uop::ClosureNew { .. })))
        .expect("the closure construction is staged");
    let Inst::Uop(Uop::ClosureNew { n, .. }) = body[built] else {
        unreachable!("the position names the construction")
    };
    assert_eq!(n, 8, "two capture words and two three-word facts");
    // the facts trail the block in capture order: the last stamp is the
    // second claim's, the one four words ahead the first's
    for (stamp, window, offset) in [(built - 1, built - 3, 1_i64), (built - 4, built - 6, 0_i64)] {
        let Inst::Uop(Uop::TagNew { tag, .. }) = body[stamp] else {
            panic!("the fact's stamp tag is its last staged word")
        };
        assert_eq!(
            tag,
            ds_abi::native::HOOK_STAMP_GUARDED,
            "the flat windowed stamp"
        );
        let Inst::Uop(Uop::Kimm { kidx, .. }) = body[window] else {
            panic!("the window word stands ahead of the index")
        };
        assert_eq!(
            main.constants()[usize::from(kidx.0)],
            ds_mod::Constant::I64(offset | (i64::from(1) << 8) | (i64::from(u8::MAX) << 16)),
            "the fact's window names its claim's own word"
        );
    }
}

/// A deinit value in a union payload fires its hook on the arm it was
/// constructed on: the union's one claim anchors at its base word and
/// the drop tests the tag before staging the member's payload, so the
/// handle arm fires once and the error arm's value fires nothing.
#[test]
fn a_deinit_value_in_a_union_payload_fires_on_its_own_arm() {
    acceptance(
        "deinit_union_payload",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a: res | oops = res { id: 3 }\n",
            "  const b: res | oops = oops\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"built\ndying 3\n",
    );
}

/// A union payload holding a `Ref` word fires the hook off the member's
/// own words and decs them once: the dead arm's words carry the interned
/// empty string, which the same claim's decs release on either arm.
#[test]
fn a_union_payload_with_a_ref_word_fires_and_drains() {
    let source = format!(
        "{ATOMS}struct named: ~Copyable {{\n  label: string\n  deinit {{ println(\"bye \
         ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  const a: named | oops = named {{ \
         label: \"alpha\" }}\n  const b: named | oops = oops\n  println(\"built\")\n  0\n}}\n",
    );
    acceptance(
        "deinit_union_ref_word",
        &source,
        Value::I64(0),
        b"built\nbye alpha\n",
    );
}

/// A return transfers the union value's claim with the frame: the
/// callee's exit fires nothing, and the caller's own scope end fires the
/// hook once.
#[test]
fn a_returned_union_value_fires_at_the_receiving_frames_scope_end() {
    acceptance(
        "deinit_union_return",
        &source(concat!(
            "fn mk(n: int) -> res | oops {\n",
            "  const r = res { id: n }\n",
            "  r\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const v = mk(6)\n",
            "  println(\"made\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ndying 6\n",
    );
}

/// A branch join writes both arms into one union temp: the member's claim
/// re-registers under the union's own hook, so the joined value fires
/// once on the handle arm and never on the error arm.
#[test]
fn a_joined_union_value_fires_on_the_handle_arm_alone() {
    acceptance(
        "deinit_union_join",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a: res | oops = if 1 < 2 { res { id: 4 } } else { oops }\n",
            "  const b: res | oops = if 2 < 1 { res { id: 5 } } else { oops }\n",
            "  println(\"joined\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"joined\ndying 4\n",
    );
}

/// A match over the union keeps its one claim: the catchall binder
/// aliases the owner's span and a member pattern's fields bind borrowed,
/// so the hook fires once at the owner's scope end.
#[test]
fn a_match_over_the_union_fires_the_hook_once() {
    acceptance(
        "deinit_union_match",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a: res | oops = res { id: 8 }\n",
            "  match a {\n",
            "    v => println(\"caught\"),\n",
            "  }\n",
            "  const b: res | oops = res { id: 9 }\n",
            "  match b {\n",
            "    res { id } => println(\"id ${id}\"),\n",
            "    oops => println(\"err\"),\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"caught\nid 9\ndying 8\ndying 9\n",
    );
}

/// Two members declaring their own deinit compose: the shape walk
/// reserves each member's payload exclusively, so each member's claim
/// anchors its own reserved word with the tag word its guard reads
/// backward, and a value carrying one member fires its one hook at the
/// death — construction per member, the `var` re-store firing the
/// replaced member's claim and re-arming the incoming one, the
/// consuming parameter carrying whichever member's claim into the
/// callee's own death, and the heap draining.
#[test]
fn two_members_declaring_deinit_compose() {
    let source = source(concat!(
        "struct more: ~Copyable {\n",
        "  id: int\n",
        "  deinit { println(\"dying more ${self.id}\") }\n",
        "}\n",
        "\n",
        "fn take(move v: res | more) -> int {\n",
        "  if v is res {\n",
        "    v.id\n",
        "  } else {\n",
        "    -1\n",
        "  }\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const a: res | more = res { id: 1 }\n",
        "  if a is res {\n",
        "    println(\"a ${a.id}\")\n",
        "  }\n",
        "  const b: res | more = more { id: 2 }\n",
        "  if b is more {\n",
        "    println(\"b ${b.id}\")\n",
        "  }\n",
        "  var v: res | more = res { id: 3 }\n",
        "  v = more { id: 4 }\n",
        "  if v is more {\n",
        "    println(\"v ${v.id}\")\n",
        "  }\n",
        "  println(\"took ${take(res { id: 5 })}\")\n",
        "  println(\"took ${take(more { id: 6 })}\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "deinit_union_two_self_deinits",
        &source,
        Value::I64(0),
        concat!(
            "a 1\n",
            "b 2\n",
            "dying 3\n",
            "v 4\n",
            "dying 5\n",
            "took 5\n",
            "dying more 6\n",
            "took -1\n",
            "dying 1\n",
            "dying more 2\n",
            "dying more 4\n",
        )
        .as_bytes(),
    );
}

/// The handler partition over a race whose adopted union carries two
/// self-deiniting members beside the deadline: the handled member's
/// arm keeps no claim (no handle the construction made), the kept
/// members' claims re-anchor at the join, and the winner's hook fires
/// once at the answer's death.
#[test]
fn a_race_over_two_self_deiniting_members_keeps_their_claims() {
    let body = concat!(
        "struct more: ~Copyable {\n",
        "  id: int\n",
        "  deinit { println(\"dying more ${self.id}\") }\n",
        "}\n",
        "\n",
        "fn pick(n: int) -> res | more | oops {\n",
        "  if n > 0 {\n",
        "    res { id: n }\n",
        "  } else if n < -10 {\n",
        "    more { id: 99 }\n",
        "  } else {\n",
        "    oops\n",
        "  }\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const r = timeout(100_000_000, () => pick(7)).err((_: timed_out) => oops)\n",
        "  if r is res {\n",
        "    println(\"kept res ${r.id}\")\n",
        "  } else if r is more {\n",
        "    println(\"kept more ${r.id}\")\n",
        "  } else {\n",
        "    println(\"mapped\")\n",
        "  }\n",
        "  const m = timeout(100_000_000, () => pick(-20)).err((_: timed_out) => oops)\n",
        "  if m is more {\n",
        "    println(\"kept more ${m.id}\")\n",
        "  } else {\n",
        "    println(\"mapped\")\n",
        "  }\n",
        "  0\n",
        "}\n",
    );
    let source = format!("{ATOMS}{RACE}{RES}{body}");
    acceptance(
        "deinit_union_two_self_deinits_race",
        &source,
        Value::I64(0),
        concat!(
            "kept res 7\n",
            "kept more 99\n",
            "dying 7\n",
            "dying more 99\n",
        )
        .as_bytes(),
    );
}

/// A cancelled nursery's already-completed spawn fires its guarded
/// claim at its own scope end: the value's spawn runs to its ordinary
/// exit before the cancel spawn lands, so the hook fires once for the
/// handle arm's value and never for the error arm's, and the cut spares
/// the already-dead frame. Both runs drain the heap.
#[test]
fn a_cancelled_frame_fires_the_union_claim_on_the_handle_arm_alone() {
    let preamble = format!("{ATOMS}tag timeout\npub extern fn cancel[t] (e: t) -> ()\n{RES}");
    let spun = |arm: &str| {
        format!(
            "{preamble}fn spun() -> int | oops {{\n  nursery {{\n    spawn {{\n      const v: res \
             | oops = {arm}\n      var i = 0\n      while i < 1000000 {{\n        i = i + 1\n      \
             }}\n      i\n    }}\n    spawn {{\n      cancel(oops)\n    }}\n  }}\n  0\n}}\n\nfn \
             main() -> int {{\n  match spun() {{\n    oops => println(\"cancelled\"),\n    n => \
             println(\"kept ${{n}}\"),\n  }}\n  0\n}}\n"
        )
    };
    for (arm, stdout) in [
        ("res { id: 5 }", b"dying 5\ncancelled\n".as_slice()),
        ("oops", b"cancelled\n".as_slice()),
    ] {
        let source = spun(arm);
        let (vm, got) = run_source("deinit_union_teardown", &source);
        assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
        assert_eq!(vm.captured_output(), stdout, "the golden stdout ({arm})");
        assert!(
            vm.objects().is_empty(),
            "the heap drains after the cut ({} live, {arm})",
            vm.objects().len()
        );
    }
}

/// The cancel-cut door over a live guarded claim: the cancel spawn lands
/// first, so the value's spawn dies at its first back edge with the claim
/// still live — the door reads the establishment band, which the
/// registration armed for the handle arm's value and spent for every
/// other member's, so the cut fires the hook exactly once for the one
/// and nothing for the other.
#[test]
fn a_cancel_cut_over_a_live_guarded_claim_fires_on_the_band_alone() {
    let preamble = format!("{ATOMS}tag timeout\npub extern fn cancel[t] (e: t) -> ()\n{RES}");
    let spun = |arm: &str| {
        format!(
            "{preamble}fn spun() -> int | oops {{\n  nursery {{\n    spawn {{\n      \
             cancel(oops)\n    }}\n    spawn {{\n      const v: res | oops = {arm}\n      var i = \
             0 \n      while i < 1000000 {{\n        i = i + 1\n      }}\n      i\n    }}\n  }}\n  \
             0\n}}\n\nfn main() -> int {{\n  match spun() {{\n    oops => \
             println(\"cancelled\"),\n  n => println(\"kept ${{n}}\"),\n  }}\n  0\n}}\n"
        )
    };
    for (arm, stdout) in [
        ("res { id: 5 }", b"dying 5\ncancelled\n".as_slice()),
        ("oops", b"cancelled\n".as_slice()),
    ] {
        let source = spun(arm);
        let (vm, got) = run_source("deinit_union_cut_door", &source);
        assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
        assert_eq!(vm.captured_output(), stdout, "the golden stdout ({arm})");
        assert!(
            vm.objects().is_empty(),
            "the heap drains after the cut ({} live, {arm})",
            vm.objects().len()
        );
    }
}

/// A deinit value staged into a tail call lowers in place: the call
/// runs as an ordinary CALL, the post-call flush settles the borrow
/// window, and the return's exit drops fire the frame-exit claim after
/// the callee has read the borrow — the callee's own effect prints
/// before the hook, the hook fires exactly once, and the call's answer
/// is the frame's result.
#[test]
fn a_deinit_argument_in_tail_position_lowers_in_place() {
    acceptance(
        "deinit_tail_borrow",
        &source(concat!(
            "fn use(f: res) -> int {\n",
            "  println(\"reading ${f.id}\")\n",
            "  f.id\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 3 }\n",
            "  use(r)\n",
            "}\n",
        )),
        Value::I64(3),
        concat!("reading 3\n", "dying 3\n").as_bytes(),
    );
}

/// The recursive tail chain over a borrowed deinit value: every frame
/// of the chain lowers in place, so the innermost answer rides the
/// returns back and the owning frame's hook fires once, after the
/// whole chain has read the borrow. A borrowed parameter stages no
/// claim of its own, so exactly one hook runs at the chain's owner.
#[test]
fn a_recursive_tail_chain_borrows_the_deinit_value_and_fires_once() {
    acceptance(
        "deinit_tail_borrow_chain",
        &source(concat!(
            "fn down(f: res, n: int) -> int {\n",
            "  println(\"down ${n}\")\n",
            "  if n == 0 {\n",
            "    return f.id\n",
            "  }\n",
            "  down(f, n - 1)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 7 }\n",
            "  down(r, 2)\n",
            "}\n",
        )),
        Value::I64(7),
        concat!("down 2\n", "down 1\n", "down 0\n", "dying 7\n").as_bytes(),
    );
}

/// The dispatch-tier tail face: the runtime-evidence seat (the
/// bound-variable dispatch inside a generic impl body's ONE shape) in
/// tail position over a deinit-carrying argument lowers the dispatch
/// in place — CALLG, post-call flush, return — so any claim the frame
/// anchors fires at the return's exit drops, after the serving body
/// has read the borrow. The transfer form stages the borrowed word
/// with no post-call position and fires the claim before the CALLG
/// runs. The borrowed parameter anchors no claim of its own (the
/// caller's binding keeps the hook), so the parameter-borrow body
/// stages no fire; the body-owned construction below carries the
/// frame's own claim.
#[test]
fn a_runtime_dispatch_tail_over_a_borrowed_deinit_value_lowers_in_place() {
    let placed = placed_of("deinit_dispatch_tail", &dispatch_probe_source(), "#feed");
    assert!(
        !placed
            .iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::Calltg { .. }))),
        "the borrowed dispatch tail takes no frame-reuse transfer: {placed:?}"
    );
    let callg = positions(&placed, |op| matches!(op, PlacedOp::Uop(Uop::Callg { .. })));
    assert_eq!(callg.len(), 1, "one dispatch word: {placed:?}");
    assert!(
        !placed
            .iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::Call { .. }))),
        "the borrowed parameter anchors no claim of its own, so the ONE body stages no fire: \
         {placed:?}"
    );
    assert!(
        placed
            .iter()
            .enumerate()
            .any(|(at, op)| at > callg[0] && matches!(op, PlacedOp::Uop(Uop::Ret { .. }))),
        "the in-place tail returns through the post-call flush: {placed:?}"
    );
}

/// The frame-owned claim at the same seat: the ONE body's own
/// construction anchors the hook, so the in-place dispatch tail stages
/// the fire after the CALLG (the serving body reads first) and the
/// return's exit drops carry it — the transfer form's pre-read fire
/// never owns the position.
#[test]
fn a_body_owned_claim_fires_after_the_runtime_dispatch_tail() {
    let placed = placed_of(
        "deinit_dispatch_tail_hold",
        &dispatch_probe_source(),
        "#hold",
    );
    assert!(
        !placed
            .iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::Calltg { .. }))),
        "the frame-owned dispatch tail takes no frame-reuse transfer: {placed:?}"
    );
    let callg = positions(&placed, |op| matches!(op, PlacedOp::Uop(Uop::Callg { .. })));
    let fire = positions(&placed, |op| matches!(op, PlacedOp::Uop(Uop::Call { .. })));
    assert_eq!(callg.len(), 1, "one dispatch word: {placed:?}");
    assert_eq!(
        fire.len(),
        1,
        "the hook fire is the body's one plain call: {placed:?}"
    );
    assert!(
        callg[0] < fire[0],
        "the claim fires after the callee has read the borrow: {placed:?}"
    );
    assert!(
        placed
            .iter()
            .enumerate()
            .any(|(at, op)| at > fire[0] && matches!(op, PlacedOp::Uop(Uop::Ret { .. }))),
        "the in-place tail returns through the claim's own exit: {placed:?}"
    );
}

/// The non-deinit control at the same seat: the claim-free runtime
/// dispatch tail keeps its mid-block dispatch and return, staging no
/// fire — the flag's boundary sits exactly on the deinit-carrying
/// argument, and the control's shape is unchanged by the route.
#[test]
fn a_runtime_dispatch_tail_without_a_claim_keeps_the_transfer() {
    let placed = placed_of(
        "deinit_dispatch_tail_control",
        &dispatch_probe_source(),
        "#look",
    );
    assert!(
        !placed
            .iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::Calltg { .. }))),
        "the control's shape is the body's own mid-block dispatch: {placed:?}"
    );
    assert!(
        !placed
            .iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::Call { .. }))),
        "the claim-free control stages no fire: {placed:?}"
    );
    assert!(
        placed
            .iter()
            .any(|op| matches!(op, PlacedOp::Uop(Uop::Callg { .. }))),
        "the control keeps its runtime dispatch: {placed:?}"
    );
}

/// The dispatch-tail chain end to end: the served instance answers
/// through the in-place dispatch tails, the callee's read printing
/// before every hook, each hook firing exactly once, and the heap
/// draining.
#[test]
fn a_dispatch_tail_chain_over_borrowed_deinit_values_fires_in_order() {
    acceptance(
        "deinit_dispatch_tail_chain",
        &dispatch_probe_source(),
        Value::I64(0),
        b"take 5\npeek 5\ntake 9\ndying 6\ndying 9\ncode 5 seen 5 held 9\ndying 5\ndying 7\n",
    );
}

/// The two-member probe the dispatch-tail pins lower: the ONE body
/// `feed` carries the borrowed deinit-carrying argument and `look` the
/// claim-free control. `main` enters the served instance, whose honest
/// order the run pin reads back. A consuming (`move`) member has no
/// runtime-seat face at all: the checker refuses the seat's argument
/// window with DS3005, so the consuming hand-off stays the static
/// seats' own control.
fn dispatch_probe_source() -> String {
    format!("{ATOMS}{RES}trait taker {{\n")
        + concat!(
            "  fn take(self, r: res) -> int\n",
            "  fn peek(self, n: int) -> int\n",
            "}\n",
            "\n",
            "impl taker for string {\n",
            "  fn take(self, r: res) -> int {\n",
            "    println(\"str take ${r.id}\")\n",
            "    r.id\n",
            "  }\n",
            "  fn peek(self, n: int) -> int {\n",
            "    println(\"str peek ${n}\")\n",
            "    n\n",
            "  }\n",
            "}\n",
            "\n",
            "impl taker for res {\n",
            "  fn take(self, r: res) -> int {\n",
            "    println(\"take ${r.id}\")\n",
            "    r.id\n",
            "  }\n",
            "  fn peek(self, n: int) -> int {\n",
            "    println(\"peek ${n}\")\n",
            "    n\n",
            "  }\n",
            "}\n",
            "\n",
            "trait feeder[t: taker] {\n",
            "  fn feed(self, x: t, r: res) -> int\n",
            "  fn look(self, x: t, n: int) -> int\n",
            "  fn hold(self, x: t) -> int\n",
            "}\n",
            "\n",
            "impl[t: taker] feeder[t] for list[t] {\n",
            "  fn feed(self, x: t, r: res) -> int {\n",
            "    x.take(r)\n",
            "  }\n",
            "  fn look(self, x: t, n: int) -> int {\n",
            "    x.peek(n)\n",
            "  }\n",
            "  fn hold(self, x: t) -> int {\n",
            "    const local = res { id: 9 }\n",
            "    x.take(local)\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const x = res { id: 6 }\n",
            "  const r = res { id: 5 }\n",
            "  const l = list[res]()\n",
            "  l.list_push(x)\n",
            "  const e = res { id: 7 }\n",
            "  const code = l.feed(e, r)\n",
            "  const seen = l.look(e, 5)\n",
            "  const held = l.hold(e)\n",
            "  println(\"code ${code} seen ${seen} held ${held}\")\n",
            "  0\n",
            "}\n",
        )
}

/// Lowers one source and answers the placed ops of the function whose
/// table name carries `fragment` (the ONE body's mangled name spells
/// the impl's generics segment and its content hash beside the member).
fn placed_of(name: &str, src: &str, fragment: &str) -> Vec<PlacedOp> {
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds"), src);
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
    let lin = ds_check::linearity_check(
        &asts,
        &analyzed.package,
        &analyzed.resolutions,
        &analyzed.decls,
        &analyzed.checked,
    );
    assert!(
        lin.diags.is_empty(),
        "the probe walks linear: {}",
        lin.diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered =
        lower(name, Hash128::compute(src.as_bytes()), &asts, &analyzed).expect("the probe lowers");
    let names = lowered.functions();
    let matched: Vec<&String> = names
        .iter()
        .filter(|name| name.contains(fragment))
        .collect();
    assert_eq!(
        matched.len(),
        1,
        "exactly one {fragment} body is planned (table: {names:?})"
    );
    lowered
        .placed(matched[0])
        .expect("the body lowers")
        .to_vec()
}

/// Positions of the placed ops one predicate names.
fn positions(placed: &[PlacedOp], pick: impl Fn(&PlacedOp) -> bool) -> Vec<usize> {
    placed
        .iter()
        .enumerate()
        .filter(|(_, op)| pick(op))
        .map(|(at, _)| at)
        .collect()
}

/// A deinit element pushed onto a list stages with its hook fact: the
/// claim spends at the push, the fact arms the list's side row, and the
/// container's own death fires the hook exactly once — the list dies at
/// its last use (the var register's own release), the cascade's fire
/// draining at the boundary before the next call enters — and the heap
/// drains.
#[test]
fn a_deinit_element_pushed_onto_a_list_fires_at_the_lists_death() {
    acceptance(
        "deinit_list_push",
        &source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  const r = res { id: 3 }\n",
            "  xs.list_push(r)\n",
            "  println(\"pushed\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 3\npushed\n",
    );
}

/// The literal construction's twin: a deinit element built inside a
/// list literal stages its hook fact through the construction push's
/// unique door — the claim spends at the push, the fact arms the list's
/// side row, and the list's death fires the hook exactly once, the heap
/// draining.
#[test]
fn a_deinit_element_built_in_a_list_literal_fires_at_the_lists_death() {
    acceptance(
        "deinit_list_literal",
        &source(concat!(
            "fn main() -> int {\n",
            "  var xs = [res { id: 3 }]\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"built\ndying 3\n",
    );
}

/// The remaining collection element doors refuse their own seams today:
/// a temporary probe at either read side and at the list's membership
/// read (a pure borrow, so a live claim on the probe word has no drop
/// position at the call — the binding whose claim a store spent lands
/// above) and the iteration binder at the lowering, the subscript store
/// at the check — a claim-carrying collection binding is not a copyable
/// place root, so the store never reaches its element seam. The per-side
/// rows lifted every store door (the fired pins above: the list's
/// elements, the map's values and keys, the arena's slots).
#[test]
fn a_deinit_element_refuses_at_every_collection_door() {
    refused(
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, int]()\n",
            "  map_remove(m, res { id: 3 })\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying argument",
    );
    refused(
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, int]()\n",
            "  const got = map_get(m, res { id: 3 })\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying argument",
    );
    refused(
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, int]()\n",
            "  const held = map_contains(m, res { id: 3 })\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying argument",
    );
    refused(
        &list_source(concat!(
            "fn main() -> int {\n",
            "  const xs = list[res]()\n",
            "  const held = list_contains(xs, res { id: 3 })\n",
            "  0\n",
            "}\n",
        )),
        "a list_contains element",
    );
    refused(
        &map_source(concat!(
            "struct pair: ~Copyable {\n",
            "  a: int\n",
            "  b: int\n",
            "  deinit { println(\"dying ${self.a}\") }\n",
            "}\n",
            "struct wide {\n",
            "  a: int\n",
            "  b: int\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  var xs = list[pair]()\n",
            "  var m = map[wide, int]()\n",
            "  const k = pair { a: 1, b: 2 }\n",
            "  list_push(xs, k)\n",
            "  const k2 = wide { a: 3, b: 4 }\n",
            "  const got = map_get(m, k2)\n",
            "  0\n",
            "}\n",
        )),
        "map keys lower as one machine word",
    );
    refused(
        &source(concat!(
            "fn main() -> int {\n",
            "  const xs = list[res]()\n",
            "  for x in xs { println(\"${x.id}\") }\n",
            "  0\n",
            "}\n",
        )),
        "the iteration binder would own a claim the list's edge retention cannot honor",
    );
    refused_at_check(
        &source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.list_push(res { id: 1 })\n",
            "  xs[0] = res { id: 2 }\n",
            "  0\n",
            "}\n",
        )),
        "a place path needs a copyable root",
    );
}

/// The just-inside of the native-argument refusal: a trait dispatch
/// staging the whole deinit value plans as a plain local callee, so the
/// claim discipline covers it — the dispatched Ref word's count rides
/// the call, the hook fires exactly once at the binding's scope end,
/// and the heap drains.
#[test]
fn a_trait_dispatch_stages_a_deinit_value_with_the_claim_intact() {
    acceptance(
        "deinit_trait_dispatch",
        &source(concat!(
            "trait show { fn show(self) -> string }\n",
            "struct named: ~Copyable {\n",
            "  label: string\n",
            "  deinit { println(\"bye ${self.label}\") }\n",
            "}\n",
            "impl show for named {\n",
            "  fn show(self) -> string { self.label }\n",
            "}\n",
            "fn main() -> int {\n",
            "  const s = named { label: \"alpha\" }\n",
            "  println(s.show())\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        concat!("alpha\n", "bye alpha\n").as_bytes(),
    );
}

/// The just-inside of the tail-argument refusal: the same call out of
/// tail position borrows the value and runs — the callee reads the
/// field, the hook fires exactly once at the caller's own scope end
/// (after the call's result lands), and the heap drains.
#[test]
fn a_non_tail_call_borrows_the_value_and_the_hook_fires_at_the_caller_scope_end() {
    acceptance(
        "deinit_non_tail_call",
        &source(concat!(
            "fn use_it (f: res) -> int { f.id }\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 3 }\n",
            "  const v = use_it(r)\n",
            "  println(\"got ${v}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        concat!("got 3\n", "dying 3\n").as_bytes(),
    );
}

/// A struct field holding a deinit-carrying struct anchors its hook at
/// the field's own word: the nested value fires once at the outer
/// value's death, and the heap drains.
#[test]
fn a_deinit_struct_field_fires_at_the_value_death() {
    acceptance(
        "deinit_struct_field",
        &source(concat!(
            "struct wrap {\n",
            "  inner: res\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const w = wrap { inner: res { id: 3 } }\n",
            "    println(\"in\")\n",
            "  }\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"in\ndying 3\nbuilt\n",
    );
}

/// A deinit-carrying struct as an enum case's payload field fires its
/// hook once at the enum value's death on the payloaded arm alone.
#[test]
fn a_case_payload_holding_a_deinit_struct_fires_on_its_arm() {
    acceptance(
        "deinit_case_payload_field",
        &source(concat!(
            "enum holder {\n",
            "  empty\n",
            "  full(res)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const h = full(res { id: 3 })\n",
            "    println(\"in\")\n",
            "  }\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"in\ndying 3\nbuilt\n",
    );
}

/// A generic struct whose declaration carries a deinit refuses at every
/// value, its application included: the constructed value would claim
/// the struct's own hook, and no per-shape hook instantiates, so the
/// deinit hook's generic arm ("the struct's deinit is generic; the
/// monomorphic instantiation is the CALL_GENERIC seam") is the reachable
/// refusal.
#[test]
fn a_generic_struct_deinit_value_refuses_at_the_application_seam() {
    refused(
        &source(concat!(
            "struct packet[t]: ~Copyable {\n",
            "  v: int\n",
            "  deinit { println(\"gone\") }\n",
            "}\n",
            "\n",
            "fn mk () -> packet[int] {\n",
            "  packet { v: 3 }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  0\n",
            "}\n",
        )),
        "the struct's deinit is generic",
    );
}

/// A local binding aliasing a borrowed deinit-carrying value anchors no
/// claim: the const alias, the match binder, the nested alias chain,
/// and the `_` discard over a borrow parameter all read the owner's
/// value without re-establishing this frame's claim, so the hook fires
/// exactly once at the owning caller's scope end (before the fix the
/// alias anchored a second claim that fired early at the callee's
/// exit, then again at the owner's), and the caller's own reads stay
/// live past every call.
#[test]
fn an_aliased_borrow_fires_the_hook_once_at_the_owner() {
    acceptance(
        "alias_claim",
        &source(concat!(
            "fn take_bind(b: res) -> int {\n",
            "  const v = b\n",
            "  v.id\n",
            "}\n",
            "\n",
            "fn take_match(b: res) -> int {\n",
            "  match b {\n",
            "    v => v.id,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn take_nested(b: res) -> int {\n",
            "  const v1 = b\n",
            "  const v2 = v1\n",
            "  v2.id\n",
            "}\n",
            "\n",
            "fn take_discard(b: res) -> int {\n",
            "  const _ = b\n",
            "  b.id\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 7 }\n",
            "  println(\"${take_bind(r)}${take_match(r)}${take_nested(r)}${take_discard(r)}${r.\
             id}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"77777\ndying 7\n",
    );
}

/// A Ref-word deinit value aliased from a borrow keeps its counts
/// plain: the aliased binder anchors no claim, so the callee's handed
/// count decs at its own frame exit as a plain dec (never a claim fire),
/// the caller's own count and read stay live past every call, and the
/// hook fires once at the owning caller's scope end — the heap draining
/// proves the dec pairing stayed balanced (before the fix the alias
/// turned the param's exit dec into an early hook fire).
#[test]
fn a_ref_word_aliased_borrow_keeps_the_plain_count_discipline() {
    let source = format!(
        "{ATOMS}struct named: ~Copyable {{\n  label: string\n  deinit {{ println(\"bye \
         ${{self.label}}\") }}\n}}\n\nfn alias_it(b: named) -> string {{\n  const v = b\n  \
         v.label\n}}\n\nfn main() -> int {{\n  const s = named {{ label: \"alpha\" }}\n  \
         println(alias_it(s))\n  println(s.label)\n  0\n}}\n",
    );
    acceptance(
        "deinit_ref_alias",
        &source,
        Value::I64(0),
        concat!("alpha\n", "alpha\n", "bye alpha\n").as_bytes(),
    );
}

/// A value block's tail read of a deinit value stages the claim past the
/// block's scope end: the scope once fired the hook before the consumer
/// read the value (and the binder's re-registration fired it again), so
/// the block tail's answer now keeps the claim armed until its owning
/// consumer's death — the hook fires once, after the value's last read,
/// in the ordinary binding order.
#[test]
fn a_value_blocks_tail_read_fires_the_claim_at_the_consumers_death() {
    let source = source(concat!(
        "fn mk(n: int) -> res { res { id: n } }\n",
        "\n",
        "fn main() -> int {\n",
        "  const r = {\n",
        "    var v = mk(7)\n",
        "    v\n",
        "  }\n",
        "  println(\"kept ${r.id}\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "deinit_block_tail_claim",
        &source,
        Value::I64(0),
        b"kept 7\ndying 7\n",
    );
}

/// The `.err` handler over the guarded union keeps one claim: the kept
/// `res` arm re-spans into the answer union under the union's own hook,
/// so the hook fires once at the answer's death.
#[test]
fn an_err_handler_over_the_guarded_union_keeps_one_claim() {
    acceptance(
        "deinit_union_err",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a: res | oops = res { id: 11 }\n",
            "  const b = a.err((e: oops) => 0)\n",
            "  match b {\n",
            "    res { id } => println(\"kept ${id}\"),\n",
            "    n => println(\"handled ${n}\"),\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"kept 11\ndying 11\n",
    );
}

/// The `.ok` handler over the guarded union keeps one claim: the
/// narrowed handler binder aliases the member, and the value dies at
/// the handler's own hand-off, so the hook fires once there.
#[test]
fn an_ok_handler_over_the_guarded_union_keeps_one_claim() {
    acceptance(
        "deinit_union_ok",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a: res | oops = res { id: 12 }\n",
            "  const b = a.ok((r: res) => r.id)\n",
            "  match b {\n",
            "    oops => println(\"err\"),\n",
            "    n => println(\"got ${n}\"),\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 12\ngot 12\n",
    );
}

/// The error arm's handler carries no claim: the union value there holds
/// the bare `oops`, so the answer's registration spends its band on the
/// spot and no door fires a hook.
#[test]
fn an_error_arm_handler_over_the_guarded_union_keeps_no_hook() {
    acceptance(
        "deinit_union_err_arm",
        &source(concat!(
            "fn main() -> int {\n",
            "  const a: res | oops = oops\n",
            "  const b = a.err((e: oops) => 0)\n",
            "  match b {\n",
            "    res { id } => println(\"kept ${id}\"),\n",
            "    n => println(\"handled ${n}\"),\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"handled 0\n",
    );
}

/// A tail `?` over the guarded union: every member re-spans into the
/// return union under the guarded claim, so the handle arm's answer
/// fires its hook at the caller's death and the error arm's fires none.
#[test]
fn a_tail_try_propagates_the_guarded_union() {
    acceptance(
        "deinit_union_tail_try",
        &source(concat!(
            "fn inner(bad: int) -> res | oops {\n",
            "  if bad > 0 {\n",
            "    return oops\n",
            "  }\n",
            "  res { id: 21 }\n",
            "}\n",
            "\n",
            "fn outer(bad: int) -> res | oops {\n",
            "  inner(bad)?\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const a = outer(1)\n",
            "  const b = outer(0)\n",
            "  println(\"done\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"done\ndying 21\n",
    );
}

/// A narrowed member's field read escaping fires the hook at the
/// hand-off: the read word maps back to the union's claim base, whose
/// guard names the handle arm.
#[test]
fn a_narrowed_members_field_read_fires_at_the_hand_off() {
    acceptance(
        "deinit_union_narrowed_read",
        &source(concat!(
            "fn last(n: int) -> int {\n",
            "  const a: res | oops = res { id: n }\n",
            "  match a {\n",
            "    res { id } => id,\n",
            "    oops => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"last ${last(31)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 31\nlast 31\n",
    );
}

/// A handler whose answer arm is the union value keeps one claim: the
/// handled arm's answer re-spans under the guarded registration, so the
/// hook fires once where the answer dies.
#[test]
fn a_handler_answering_the_union_keeps_one_claim() {
    acceptance(
        "deinit_union_handler_answer",
        &source(concat!(
            "fn rescue(n: int) -> res | oops {\n",
            "  const a: res | oops = if n > 0 { res { id: n } } else { oops }\n",
            "  a.err((e: oops) => if 1 < 2 { res { id: 9 } } else { oops })\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const a = rescue(5)\n",
            "  const b = rescue(0)\n",
            "  println(\"done\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"done\ndying 5\ndying 9\n",
    );
}

/// A consuming union-typed parameter takes the claim through the
/// re-span's staging temp: the callee's own parameter anchors it, so
/// the hook fires once at the callee's scope end.
#[test]
fn a_consuming_union_parameter_carries_the_claim() {
    acceptance(
        "deinit_union_param_move",
        &source(concat!(
            "fn adopt(move u: res | oops) -> int {\n",
            "  match u {\n",
            "    res { id } => id,\n",
            "    oops => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 44 }\n",
            "  println(\"v ${adopt(r)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 44\nv 44\n",
    );
}

/// A borrowed union-typed parameter keeps the refusal: its anonymous
/// re-span temp would strand the claim beside the owner's.
#[test]
fn a_borrowed_union_parameter_refuses_a_deinit_argument() {
    refused(
        &source(concat!(
            "fn look(u: res | oops) -> int { 0 }\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 3 }\n",
            "  const v = look(r)\n",
            "  println(\"v ${v}\")\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying argument into a borrowed union parameter",
    );
}

/// A deinit-carrying union field at a struct's base word owns the value's
/// one claim: the member value's guarded claim anchors at the field's tag
/// word, which is the struct's own base, so the handle arm fires once at
/// the struct's death and the error arm fires nothing.
#[test]
fn a_deinit_union_field_at_the_base_word_fires_on_its_arm() {
    acceptance(
        "deinit_union_field",
        &source(concat!(
            "struct held {\n",
            "  inner: res | oops\n",
            "  note: string\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const w = held { inner: res { id: 3 }, note: \"held\" }\n",
            "    println(\"${w.note}\")\n",
            "  }\n",
            "  const e = held { inner: oops, note: \"err\" }\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"held\ndying 3\nbuilt\n",
    );
}

/// The replaced content's claim fires at the store that overwrites it, not
/// at the frame exit: the `var` re-store drops the struct's base word (the
/// field's tag word) before the incoming words widen in, and the incoming
/// error arm spends its band on the spot.
#[test]
fn a_deinit_union_field_dies_at_the_store_that_replaces_it() {
    acceptance(
        "deinit_union_field_store",
        &source(concat!(
            "struct held {\n",
            "  inner: res | oops\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  var w = held { inner: res { id: 4 } }\n",
            "  w = held { inner: oops }\n",
            "  println(\"replaced\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 4\nreplaced\n",
    );
}

/// A field read moving the union value out hands the claim over: the
/// struct keeps no claim behind, so the hook fires once, at the moved
/// value's death.
#[test]
fn a_deinit_union_field_hands_its_claim_to_the_moved_value() {
    acceptance(
        "deinit_union_field_move",
        &source(concat!(
            "struct held {\n",
            "  inner: res | oops\n",
            "  note: string\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const w = held { inner: res { id: 5 }, note: \"n\" }\n",
            "  println(\"built ${w.note}\")\n",
            "  const moved: res | oops = w.inner\n",
            "  println(\"moved\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"built n\nmoved\ndying 5\n",
    );
}

/// A struct carrying the union claim returns like any deinit value: the
/// callee's exit transfers it with the frame, and the caller's scope end
/// fires the hook once.
#[test]
fn a_returned_union_field_fires_at_the_receiving_frame() {
    acceptance(
        "deinit_union_field_return",
        &source(concat!(
            "struct held {\n",
            "  inner: res | oops\n",
            "}\n",
            "\n",
            "fn mk(n: int) -> held {\n",
            "  held { inner: res { id: n } }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const w = mk(7)\n",
            "  println(\"made\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ndying 7\n",
    );
}

/// Two deinit-carrying union fields anchor their guarded claims at each
/// field's own word, so the value's death fires the field's own hook
/// alone: the error arm constructs no handle, and a handle in each
/// field fires both in field order.
#[test]
fn two_deinit_union_fields_fire_at_the_value_death() {
    acceptance(
        "deinit_two_union_fields",
        &source(concat!(
            "struct two {\n",
            "  a: res | oops\n",
            "  b: res | oops\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const v = two { a: res { id: 1 }, b: res { id: 2 } }\n",
            "    println(\"in\")\n",
            "  }\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"in\ndying 1\ndying 2\nbuilt\n",
    );
}

/// A union field past the value's base word anchors its guarded claim at
/// the field's own word: the hook fires once at the value's death on the
/// handle arm, and the error arm fires nothing.
#[test]
fn a_deinit_union_field_claims_at_its_own_word() {
    let held = concat!(
        "struct pair {\n",
        "  n: int\n",
        "  inner: res | oops\n",
        "}\n",
        "\n",
    );
    let main = |arm: &str| {
        source(&format!(
            "{held}fn main() -> int {{\n  const p = pair {{ n: 1, inner: {arm} }}\n  \
             println(\"built\")\n  0\n}}\n"
        ))
    };
    acceptance(
        "deinit_union_field_offset",
        &main("res { id: 2 }"),
        Value::I64(0),
        b"built\ndying 2\n",
    );
    acceptance(
        "deinit_union_field_offset",
        &main("oops"),
        Value::I64(0),
        b"built\n",
    );
}

/// A union-typed field past the value's base word takes a member value
/// that carries several claims: each claim anchors its own word inside
/// the field's region, so the value's death fires both hooks in element
/// order, the other member's arm fires nothing, and a sibling field's
/// count keeps its own death.
#[test]
fn a_union_field_past_the_base_word_takes_every_member_claim() {
    let held = concat!(
        "struct wrap {\n",
        "  note: string\n",
        "  inner: (res, res) | oops\n",
        "}\n",
        "\n",
    );
    let main = |arm: &str| {
        source(&format!(
            "{held}fn main() -> int {{\n  if 1 < 2 {{\n    const w = wrap {{ note: \"n\", inner: \
             {arm} }}\n    println(\"in ${{w.note}}\")\n  }}\n  println(\"built\")\n  0\n}}\n"
        ))
    };
    acceptance(
        "deinit_union_field_two_offset",
        &main("(res { id: 4 }, res { id: 5 })"),
        Value::I64(0),
        b"in n\ndying 4\ndying 5\nbuilt\n",
    );
    acceptance(
        "deinit_union_field_two_offset",
        &main("oops"),
        Value::I64(0),
        b"in n\nbuilt\n",
    );
}

/// A `var` re-store of a struct whose union field past the base word
/// carries several claims: the replaced content's hooks fire at the
/// store before the incoming words land, and the incoming claims re-arm
/// at their own words.
#[test]
fn a_union_field_past_the_base_word_replaces_every_claim_at_the_store() {
    let source = source(concat!(
        "struct wrap {\n",
        "  note: string\n",
        "  inner: (res, res) | oops\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  var w = wrap { note: \"a\", inner: (res { id: 1 }, res { id: 2 }) }\n",
        "  w = wrap { note: \"b\", inner: (res { id: 3 }, res { id: 4 }) }\n",
        "  println(\"replaced ${w.note}\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "deinit_union_field_two_offset_store",
        &source,
        Value::I64(0),
        b"dying 1\ndying 2\nreplaced b\ndying 3\ndying 4\n",
    );
}

/// A field read moving the multi-claim union value out hands both claims
/// to the moved binding: the struct keeps none behind, and the moved
/// value's death fires them in element order.
#[test]
fn a_union_field_past_the_base_word_hands_every_claim_to_the_moved_value() {
    let source = source(concat!(
        "struct wrap {\n",
        "  note: string\n",
        "  inner: (res, res) | oops\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const w = wrap { note: \"n\", inner: (res { id: 4 }, res { id: 5 }) }\n",
        "  println(\"built ${w.note}\")\n",
        "  const moved: (res, res) | oops = w.inner\n",
        "  println(\"moved\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "deinit_union_field_two_offset_move",
        &source,
        Value::I64(0),
        b"built n\nmoved\ndying 4\ndying 5\n",
    );
}

/// A returned multi-claim union field carries both claims to the caller's
/// binding, and a consuming parameter re-anchors them at its own staging
/// temp.
#[test]
fn a_union_field_past_the_base_word_carries_both_claims_across_the_frame() {
    let source = source(concat!(
        "struct wrap {\n",
        "  note: string\n",
        "  inner: (res, res) | oops\n",
        "}\n",
        "\n",
        "fn mk(n: int) -> wrap {\n",
        "  wrap { note: \"made\", inner: (res { id: n }, res { id: n + 1 }) }\n",
        "}\n",
        "\n",
        "fn adopt(move w: wrap) -> int {\n",
        "  println(\"adopted ${w.note}\")\n",
        "  0\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const w = mk(7)\n",
        "  println(\"made ${w.note}\")\n",
        "  const v = adopt(w)\n",
        "  println(\"v ${v}\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "deinit_union_field_two_offset_return",
        &source,
        Value::I64(0),
        b"made made\nadopted made\ndying 7\ndying 8\nv 0\n",
    );
}

/// A value that declares its own deinit cannot also hold a union field's
/// claim: the one claim word at its base names one hook.
#[test]
fn a_deinit_union_field_of_a_self_deiniting_value_refuses() {
    refused(
        &source(concat!(
            "struct outer: ~Copyable {\n",
            "  inner: res | oops\n",
            "  deinit { println(\"outer\") }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const v = outer { inner: res { id: 1 } }\n",
            "  0\n",
            "}\n",
        )),
        "the value already declares its own deinit",
    );
}

/// A narrowed member read across the field fires the hook at the hand-off:
/// the field's word maps back to the struct's claim base, whose guard
/// names the handle arm.
#[test]
fn a_deinit_union_fields_narrowed_read_fires_at_the_hand_off() {
    acceptance(
        "deinit_union_field_narrowed",
        &source(concat!(
            "struct held {\n",
            "  inner: res | oops\n",
            "}\n",
            "\n",
            "fn last(n: int) -> int {\n",
            "  const w = held { inner: res { id: n } }\n",
            "  match w.inner {\n",
            "    res { id } => id,\n",
            "    oops => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"last ${last(31)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 31\nlast 31\n",
    );
}

/// A consuming parameter takes the struct's claim through the re-span's
/// staging temp: the callee's own parameter anchors it, so the hook fires
/// once at the callee's scope end.
#[test]
fn a_consuming_union_field_parameter_carries_the_claim() {
    acceptance(
        "deinit_union_field_param",
        &source(concat!(
            "struct held {\n",
            "  inner: res | oops\n",
            "}\n",
            "\n",
            "fn adopt(move w: held) -> int {\n",
            "  match w.inner {\n",
            "    res { id } => id,\n",
            "    oops => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const w = held { inner: res { id: 44 } }\n",
            "  println(\"v ${adopt(w)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 44\nv 44\n",
    );
}

/// A case payload holding the base-word union field keeps the value's one
/// claim: the payload store hands it to the case's region, so the handle
/// arm fires once at the enum value's death and the error arm fires
/// nothing.
#[test]
fn a_case_payload_holding_a_union_field_fires_on_its_arm() {
    for (arm, stdout) in [
        (
            "full(held { inner: res { id: 3 } })",
            b"in\ndying 3\nbuilt\n".as_slice(),
        ),
        ("full(held { inner: oops })", b"in\nbuilt\n".as_slice()),
    ] {
        let source = format!(
            "{ATOMS}{RES}enum holder {{\n  empty\n  full(held)\n}}\n\nstruct held {{\n  inner: \
             res | oops\n}}\n\nfn main() -> int {{\n  if 1 < 2 {{\n    const h = {arm}\n    \
             println(\"in\")\n  }}\n  println(\"built\")\n  0\n}}\n"
        );
        acceptance(
            &format!("deinit_union_field_case_{}", stdout.len()),
            &source,
            Value::I64(0),
            stdout,
        );
    }
}

/// A union member's payload field holding a deinit-carrying struct
/// anchors its claim at the payload field's own word inside the
/// member's reserved span: the value's death fires the hook once on the
/// member arm, and the error arm fires nothing.
#[test]
fn a_union_member_payload_field_fires_at_the_value_death() {
    let held = concat!(
        "struct pair {\n",
        "  inner: res\n",
        "}\n",
        "\n",
        "struct wrap {\n",
        "  inner: pair | oops\n",
        "}\n",
        "\n",
    );
    let main = |arm: &str| {
        source(&format!(
            "{held}fn main() -> int {{\n  if 1 < 2 {{\n    const w = wrap {{ inner: {arm} }}\n    \
             println(\"in\")\n  }}\n  println(\"built\")\n  0\n}}\n"
        ))
    };
    acceptance(
        "deinit_payload_field_member",
        &main("pair { inner: res { id: 3 } }"),
        Value::I64(0),
        b"in\ndying 3\nbuilt\n",
    );
    acceptance(
        "deinit_payload_field_member",
        &main("oops"),
        Value::I64(0),
        b"in\nbuilt\n",
    );
    acceptance(
        "deinit_payload_field_union",
        &source(concat!(
            "struct pair {\n",
            "  inner: res\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const u: pair | oops = pair { inner: res { id: 4 } }\n",
            "  println(\"in\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"in\ndying 4\n",
    );
}

/// A struct field holding a deinit-carrying struct crosses every hand-off:
/// the `var` re-store fires the replaced hook, a returned value carries it
/// to the caller, a consuming parameter owns it at its own scope end, and
/// the field read moves it out to the destination binding.
#[test]
fn a_struct_field_holding_a_deinit_struct_crosses_the_hand_offs() {
    acceptance(
        "deinit_struct_field_hand_offs",
        &source(concat!(
            "struct pair {\n",
            "  inner: res\n",
            "}\n",
            "\n",
            "struct wrap {\n",
            "  note: string\n",
            "  inner: pair\n",
            "}\n",
            "\n",
            "fn mk(n: int) -> wrap {\n",
            "  wrap { note: \"made\", inner: pair { inner: res { id: n } } }\n",
            "}\n",
            "\n",
            "fn adopt(move w: wrap) -> int {\n",
            "  println(\"adopted ${w.note}\")\n",
            "  0\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  var w = wrap { note: \"a\", inner: pair { inner: res { id: 1 } } }\n",
            "  w = wrap { note: \"b\", inner: pair { inner: res { id: 2 } } }\n",
            "  println(\"replaced ${w.note}\")\n",
            "  const w2 = mk(7)\n",
            "  const v = adopt(w2)\n",
            "  println(\"v ${v}\")\n",
            "  const moved: pair = w.inner\n",
            "  println(\"moved\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\nreplaced b\nadopted made\ndying 7\nv 0\nmoved\ndying 2\n",
    );
}

/// A narrowed read of a union member hands the payload field's claim to
/// the arm's binder: the hook fires once after the match, and the error
/// arm binds nothing.
#[test]
fn a_narrowed_union_member_read_fires_the_payload_field_claim() {
    acceptance(
        "deinit_payload_field_narrowed",
        &source(concat!(
            "struct pair {\n",
            "  inner: res\n",
            "}\n",
            "\n",
            "fn pick(n: int) -> pair | oops {\n",
            "  if n > 0 {\n",
            "    pair { inner: res { id: n } }\n",
            "  } else {\n",
            "    oops\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  match pick(6) {\n",
            "    pair { inner } => println(\"got ${inner.id}\"),\n",
            "    oops => println(\"none\"),\n",
            "  }\n",
            "  match pick(0) {\n",
            "    pair { inner } => println(\"got ${inner.id}\"),\n",
            "    oops => println(\"none\"),\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"got 6\nnone\ndying 6\n",
    );
}

/// A union member whose payload holds a nested union field: the claimed
/// value's guard chain tests the outer member's tag at the union's base
/// word beside the field union's own tag, so the handle arm fires once
/// and neither the outer error arm nor the member's own error arm runs a
/// hook.
#[test]
fn a_union_member_holding_a_nested_union_field_fires_once() {
    for (arm, stdout) in [
        (
            "held { inner: res { id: 3 } }",
            b"in\ndying 3\nbuilt\n".as_slice(),
        ),
        ("held { inner: oops }", b"in\nbuilt\n".as_slice()),
        ("oops", b"in\nbuilt\n".as_slice()),
    ] {
        let source = source(&format!(
            "struct held {{\n  inner: res | oops\n}}\n\nfn main() -> int {{\n  if 1 < 2 {{\n    \
             const u: held | oops = {arm}\n    println(\"in\")\n  }}\n  println(\"built\")\n  \
             0\n}}\n"
        ));
        acceptance(
            &format!("deinit_nested_union_member_{}", stdout.len()),
            &source,
            Value::I64(0),
            stdout,
        );
    }
}

/// The nested union field crosses every hand-off of the union value that
/// holds it: the `var` re-store fires the replaced handle and re-arms the
/// incoming one, the returned value carries the claim to the caller, the
/// consuming parameter owns it at its own scope end, and the member read
/// hands it off to the nested union's own binder.
#[test]
fn a_nested_union_field_member_crosses_the_hand_offs() {
    let held = "struct held {\n  inner: res | oops\n}\n\n";
    acceptance(
        "deinit_nested_union_member_store",
        &source(&format!(
            "{held}fn main() -> int {{\n  var u: held | oops = held {{ inner: res {{ id: 1 }} \
             }}\n  if 1 < 2 {{\n    u = held {{ inner: res {{ id: 2 }} }}\n  }}\n  \
             println(\"assigned\")\n  0\n}}\n"
        )),
        Value::I64(0),
        b"dying 1\nassigned\ndying 2\n",
    );
    acceptance(
        "deinit_nested_union_member_return",
        &source(&format!(
            "{held}fn make(n: int) -> held | oops {{\n  held {{ inner: res {{ id: n }} \
             }}\n}}\n\nfn main() -> int {{\n  const v = make(6)\n  println(\"made\")\n  0\n}}\n"
        )),
        Value::I64(0),
        b"made\ndying 6\n",
    );
    acceptance(
        "deinit_nested_union_member_param",
        &source(&format!(
            "{held}fn adopt(move u: held | oops) -> int {{\n  match u {{\n    held {{ inner }} => \
             match inner {{ res {{ id }} => id, oops => 0 }},\n    oops => -1,\n  }}\n}}\n\nfn \
             main() -> int {{\n  const w = held {{ inner: res {{ id: 8 }} }}\n  println(\"taken \
             ${{adopt(w)}}\")\n  0\n}}\n"
        )),
        Value::I64(0),
        b"dying 8\ntaken 8\n",
    );
    acceptance(
        "deinit_nested_union_member_read",
        &source(&format!(
            "{held}fn last(n: int) -> int {{\n  const u: held | oops = held {{ inner: res {{ id: \
             n }} }}\n  match u {{\n    held {{ inner }} => match inner {{ res {{ id }} => id, \
             oops => 0 }},\n    oops => 0,\n  }}\n}}\n\nfn main() -> int {{\n  println(\"last \
             ${{last(31)}}\")\n  0\n}}\n"
        )),
        Value::I64(0),
        b"dying 31\nlast 31\n",
    );
}

/// The nested union field reached through a plain struct field of a union
/// member: the claim walk recurses through the plain field, so the claim
/// anchors the nested union's payload word and the guard chain keeps both
/// the outer member's tag and the field union's own. The same value as a
/// plain struct fires the same hook.
#[test]
fn a_plain_field_of_a_nested_union_fires_inside_a_union_member() {
    let pair = concat!(
        "struct held {\n",
        "  inner: res | oops\n",
        "}\n",
        "\n",
        "struct pair {\n",
        "  h: held\n",
        "}\n",
        "\n",
    );
    acceptance(
        "deinit_nested_union_plain_field_member",
        &source(&format!(
            "{pair}fn main() -> int {{\n  if 1 < 2 {{\n    const u: pair | oops = pair {{ h: held \
             {{ inner: res {{ id: 5 }} }} }}\n    println(\"in\")\n  }}\n  println(\"built\")\n  \
             0\n}}\n"
        )),
        Value::I64(0),
        b"in\ndying 5\nbuilt\n",
    );
    acceptance(
        "deinit_nested_union_plain_field_struct",
        &source(&format!(
            "{pair}fn main() -> int {{\n  if 1 < 2 {{\n    const p: pair = pair {{ h: held {{ \
             inner: res {{ id: 5 }} }} }}\n    println(\"in\")\n  }}\n  println(\"built\")\n  \
             0\n}}\n"
        )),
        Value::I64(0),
        b"in\ndying 5\nbuilt\n",
    );
}

/// A tuple whose element carries a deinit hook: the hook anchors the
/// element's own word, so the tuple's death fires it once — while the
/// tuple is live, its other elements stay readable, and the heap drains.
#[test]
fn a_tuple_element_claim_fires_at_the_tuple_death() {
    acceptance(
        "deinit_tuple_binding",
        &source(concat!(
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const t = (res { id: 3 }, 7)\n",
            "    println(\"in\")\n",
            "  }\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"in\ndying 3\nbuilt\n",
    );
}

/// Two deinit-carrying elements in one tuple: each anchors its own word,
/// so the tuple's death emits both hooks in element order.
#[test]
fn two_tuple_element_claims_each_fire_once() {
    acceptance(
        "deinit_tuple_two",
        &source(concat!(
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const t = (res { id: 1 }, res { id: 2 }, 9)\n",
            "    println(\"two\")\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"two\ndying 1\ndying 2\n",
    );
}

/// A tuple element that is a struct with a base-word deinit union field:
/// the element walks the same claim path as the whole value, so its
/// guarded claim anchors the element's own word and fires once at the
/// tuple's death. The error arm's value carries no claim, so nothing
/// fires for it.
#[test]
fn a_tuple_element_struct_with_a_base_word_union_field_claims_at_its_word() {
    let held = concat!(
        "struct held {\n",
        "  inner: res | oops\n",
        "  note: string\n",
        "}\n",
        "\n",
    );
    let main = |arm: &str| {
        source(&format!(
            "{held}fn main() -> int {{\n  const t = (held {{ inner: {arm}, note: \"held\" }}, \
             9)\n  println(\"built\")\n  0\n}}\n"
        ))
    };
    acceptance(
        "deinit_tuple_nested_field",
        &main("res { id: 3 }"),
        Value::I64(0),
        b"built\ndying 3\n",
    );
    acceptance(
        "deinit_tuple_nested_field",
        &main("oops"),
        Value::I64(0),
        b"built\n",
    );
}

/// A `var` re-store of a tuple fires the replaced element's claim at the
/// store and re-anchors the incoming one, which fires at the frame exit.
#[test]
fn a_tuple_element_claim_dies_at_the_store_that_replaces_it() {
    acceptance(
        "deinit_tuple_store",
        &source(concat!(
            "fn main() -> int {\n",
            "  var t = (res { id: 4 }, 1)\n",
            "  t = (res { id: 5 }, 2)\n",
            "  println(\"replaced\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 4\nreplaced\ndying 5\n",
    );
}

/// A returned tuple carries its element's claim to the caller's binding:
/// the hook fires once, at the caller's death.
#[test]
fn a_returned_tuple_element_claim_fires_at_the_receiver() {
    acceptance(
        "deinit_tuple_return",
        &source(concat!(
            "fn mk(n: int) -> (res, int) { (res { id: n }, 1) }\n",
            "\n",
            "fn main() -> int {\n",
            "  const t = mk(7)\n",
            "  println(\"made\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ndying 7\n",
    );
}

/// A consuming tuple parameter owns the element's claim: the staging
/// moves it, so the callee's death fires the hook once.
#[test]
fn a_consuming_tuple_parameter_carries_the_element_claim() {
    acceptance(
        "deinit_tuple_param",
        &source(concat!(
            "fn adopt(move t: (res, int)) -> int {\n",
            "  const (r, n) = t\n",
            "  n\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const a = adopt((res { id: 44 }, 3))\n",
            "  println(\"v ${a}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 44\nv 3\n",
    );
}

/// A declaration destructuring binds the element's words in place: the
/// claim stays on the source word and fires at the element binder's
/// scope end.
#[test]
fn a_destructured_tuple_element_claim_fires_at_its_binder() {
    acceptance(
        "deinit_tuple_destructure",
        &source(concat!(
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const (r, n) = (res { id: 31 }, 2)\n",
            "    println(\"n ${n}\")\n",
            "  }\n",
            "  println(\"after\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"n 2\ndying 31\nafter\n",
    );
}

/// A tuple element over a deinit-carrying union: the product distributes
/// into a union of tuples, and the union's guarded claim stages the
/// handle tuple's element. The handle arm fires once at the value's
/// death; the error arm constructs no handle and fires nothing.
#[test]
fn a_union_of_tuples_fires_on_its_handle_arm_alone() {
    acceptance(
        "deinit_union_tuple_arms",
        &source(concat!(
            "fn pick(bad: int) -> (res, int) | oops {\n",
            "  if bad > 0 {\n",
            "    return oops\n",
            "  }\n",
            "  (res { id: 9 }, 1)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const a = pick(1)\n",
            "  const b = pick(0)\n",
            "  println(\"done\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"done\ndying 9\n",
    );
}

/// A tuple arm over the union narrows to the handle tuple: the binder
/// reads the element while the value is live, and the value's death at
/// its owner's scope end fires the hook once.
#[test]
fn a_union_of_tuples_narrows_over_its_tuple_arm() {
    acceptance(
        "deinit_union_tuple_arm",
        &source(concat!(
            "fn sum(v: (res, int) | oops) -> int {\n",
            "  match v {\n",
            "    (r, n) => r.id + n,\n",
            "    oops => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const v: (res, int) | oops = (res { id: 5 }, 2)\n",
            "  println(\"s ${sum(v)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"s 7\ndying 5\n",
    );
}

/// A consuming union-of-tuples parameter takes the guarded claim through
/// its staging temp: the callee's own parameter anchors it, so the hook
/// fires once at the callee's scope end.
#[test]
fn a_consuming_union_of_tuples_parameter_carries_the_claim() {
    acceptance(
        "deinit_union_tuple_param",
        &source(concat!(
            "fn adopt(move v: (res, int) | oops) -> int {\n",
            "  match v {\n",
            "    (r, n) => r.id + n,\n",
            "    oops => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const a = adopt((res { id: 6 }, 3))\n",
            "  println(\"a ${a}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 6\na 9\n",
    );
}

/// A `var` re-store of the union fires the replaced handle's claim at the
/// store and re-arms the incoming one, which fires at the frame exit.
#[test]
fn a_union_of_tuples_dies_at_the_store_that_replaces_it() {
    acceptance(
        "deinit_union_tuple_store",
        &source(concat!(
            "fn main() -> int {\n",
            "  var t: (res, int) | oops = (res { id: 7 }, 1)\n",
            "  t = (res { id: 8 }, 2)\n",
            "  println(\"replaced\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 7\nreplaced\ndying 8\n",
    );
}

/// A destructuring `var` copies each element into its own re-storable
/// slot: the element's claim moves with the words, so the hook fires
/// once — at the fresh slot's scope end — and the assignment through the
/// sibling element stays count-free.
#[test]
fn a_var_destructured_tuple_element_claim_moves_to_its_slot() {
    acceptance(
        "deinit_tuple_var_destructure",
        &source(concat!(
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    var (r, n) = (res { id: 33 }, 4)\n",
            "    n = 5\n",
            "    println(\"n ${n}\")\n",
            "  }\n",
            "  println(\"after\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"n 5\ndying 33\nafter\n",
    );
}

/// A tuple element's hook reads its `Ref` fields while they are still
/// live, and the claim's folded dec releases them at the same death: the
/// heap drains.
#[test]
fn a_tuple_element_claim_reads_its_ref_fields_at_the_hook() {
    let source = format!(
        "{ATOMS}struct named: ~Copyable {{\n  user: string\n  deinit {{ println(\"freed \
         ${{self.user}}\") }}\n}}\n\nfn main() -> int {{\n  if 1 < 2 {{\n    const t = (named {{ \
         user: \"u\" }}, 5)\n    println(\"in\")\n  }}\n  0\n}}\n"
    );
    acceptance(
        "deinit_tuple_ref_field",
        &source,
        Value::I64(0),
        b"in\nfreed u\n",
    );
}

/// A union member carrying two deinit-carrying elements anchors one
/// claim per element at its own payload word: the widening into that
/// member lowers, the consuming parameter takes both claims through its
/// staging, and a tuple arm\'s narrowing reads both elements while the
/// value is live.
#[test]
fn a_union_member_widens_two_element_claims() {
    acceptance(
        "deinit_union_tuple_two_widen",
        &source(concat!(
            "fn adopt(move v: (res, res) | oops) -> int {\n",
            "  match v {\n",
            "    (a, b) => a.id + b.id,\n",
            "    oops => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const a = adopt((res { id: 1 }, res { id: 2 }))\n",
            "  println(\"a ${a}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\ndying 2\na 3\n",
    );
}

/// A struct field whose tuple type carries a deinit element: the claim
/// anchors the element's own word inside the field's span, so the hook
/// fires once at the struct's death while the sibling element stays
/// readable.
#[test]
fn a_struct_field_tuple_element_claim_fires_at_the_struct_death() {
    let held = concat!("struct wrap {\n", "  inner: (res, int)\n", "}\n", "\n",);
    let main = |body: &str| source(&format!("{held}fn main() -> int {{\n{body}}}\n"));
    acceptance(
        "deinit_field_tuple_element",
        &main(
            "  if 1 < 2 {\n    const w = wrap { inner: (res { id: 3 }, 7) }\n    \
             println(\"in\")\n  }\n  println(\"built\")\n  0\n",
        ),
        Value::I64(0),
        b"in\ndying 3\nbuilt\n",
    );
}

/// A tuple element past the field's first word anchors its own claim:
/// the element reads back through a destructuring while the struct is
/// live, and the hook fires at the struct's death.
#[test]
fn a_struct_field_tuple_element_claim_anchors_its_offset_word() {
    acceptance(
        "deinit_field_tuple_offset",
        &source(concat!(
            "struct wrap {\n",
            "  inner: (int, res)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const w = wrap { inner: (7, res { id: 11 }) }\n",
            "    const (n, r) = w.inner\n",
            "    println(\"in ${n}\")\n",
            "  }\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"in 7\ndying 11\nbuilt\n",
    );
}

/// Two deinit-carrying elements in one field's tuple: each anchors its
/// own word, so the struct's death emits both hooks in element order.
#[test]
fn two_struct_field_tuple_element_claims_fire_in_element_order() {
    acceptance(
        "deinit_field_tuple_two",
        &source(concat!(
            "struct wrap {\n",
            "  inner: (res, res)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  if 1 < 2 {\n",
            "    const w = wrap { inner: (res { id: 1 }, res { id: 2 }) }\n",
            "    println(\"in\")\n",
            "  }\n",
            "  println(\"built\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"in\ndying 1\ndying 2\nbuilt\n",
    );
}

/// A tuple field whose element is a struct with a base-word union field:
/// the nested guarded claim anchors inside the field's span and fires
/// once at the struct's death on the handle arm; the error arm fires
/// nothing.
#[test]
fn a_struct_field_tuple_element_keeps_its_union_field_claim() {
    let held = concat!(
        "struct held {\n",
        "  inner: res | oops\n",
        "}\n",
        "struct wrap {\n",
        "  inner: (held, int)\n",
        "}\n",
        "\n",
    );
    let main = |arm: &str| {
        source(&format!(
            "{held}fn main() -> int {{\n  if 1 < 2 {{\n    const w = wrap {{ inner: (held {{ \
             inner: {arm} }}, 3) }}\n    println(\"in\")\n  }}\n  println(\"built\")\n  0\n}}\n"
        ))
    };
    acceptance(
        "deinit_field_tuple_nested",
        &main("res { id: 5 }"),
        Value::I64(0),
        b"in\ndying 5\nbuilt\n",
    );
    acceptance(
        "deinit_field_tuple_nested",
        &main("oops"),
        Value::I64(0),
        b"in\nbuilt\n",
    );
}

/// A tuple-typed field over a deinit-carrying union past the value's
/// first field: the field's guarded claim anchors the field's own word
/// and fires on the handle arm alone.
#[test]
fn a_struct_field_union_element_claims_on_its_arm_alone() {
    let held = concat!(
        "struct wrap {\n",
        "  n: int\n",
        "  inner: (res | oops, int)\n",
        "}\n",
        "\n",
    );
    let main = |arm: &str| {
        source(&format!(
            "{held}fn main() -> int {{\n  if 1 < 2 {{\n    const w = wrap {{ n: 1, inner: ({arm}, \
             7) }}\n    println(\"in\")\n  }}\n  println(\"built\")\n  0\n}}\n"
        ))
    };
    acceptance(
        "deinit_field_union_offset",
        &main("res { id: 3 }"),
        Value::I64(0),
        b"in\ndying 3\nbuilt\n",
    );
    acceptance(
        "deinit_field_union_offset",
        &main("oops"),
        Value::I64(0),
        b"in\nbuilt\n",
    );
}

/// A `var` re-store of the struct fires the replaced element's claim at
/// the store and re-arms the incoming one, which fires at the frame
/// exit; a consuming parameter carries the claims through its staging.
#[test]
fn a_struct_field_tuple_element_claim_dies_at_the_store_that_replaces_it() {
    acceptance(
        "deinit_field_tuple_store",
        &source(concat!(
            "struct wrap {\n",
            "  inner: (res, int)\n",
            "}\n",
            "\n",
            "fn adopt(move w: wrap) -> int {\n",
            "  const (r, n) = w.inner\n",
            "  n\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  var w = wrap { inner: (res { id: 4 }, 1) }\n",
            "  w = wrap { inner: (res { id: 5 }, 2) }\n",
            "  println(\"replaced\")\n",
            "  const a = adopt(w)\n",
            "  println(\"a ${a}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 4\nreplaced\ndying 5\na 2\n",
    );
}

/// A returned struct carries the field element's claim to the caller's
/// binding: the hook fires once, at the caller's death.
#[test]
fn a_returned_struct_field_tuple_element_claim_fires_at_the_receiver() {
    acceptance(
        "deinit_field_tuple_return",
        &source(concat!(
            "struct wrap {\n",
            "  inner: (res, int)\n",
            "}\n",
            "\n",
            "fn mk(n: int) -> wrap { wrap { inner: (res { id: n }, 1) } }\n",
            "\n",
            "fn main() -> int {\n",
            "  const b = mk(9)\n",
            "  println(\"made\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ndying 9\n",
    );
}

/// A tuple-typed case payload carrying a deinit element: the member walk
/// finds the element's claim inside the payload's field, the union's
/// guarded claim stages it, and the payloaded arm fires once at the enum
/// value's death while the empty arm fires nothing.
#[test]
fn a_tuple_typed_case_payload_fires_on_its_arm() {
    for (arm, stdout) in [
        (
            "full((res { id: 3 }, 7))",
            b"in\ndying 3\nbuilt\n".as_slice(),
        ),
        ("empty", b"in\nbuilt\n".as_slice()),
    ] {
        let source = format!(
            "{ATOMS}{RES}enum holder {{\n  empty\n  full((res, int))\n}}\n\nfn main() -> int \
             {{\n  if 1 < 2 {{\n    const h = {arm}\n    println(\"in\")\n  }}\n  \
             println(\"built\")\n  0\n}}\n"
        );
        acceptance(
            &format!("deinit_case_tuple_{}", stdout.len()),
            &source,
            Value::I64(0),
            stdout,
        );
    }
}

/// A generic enum application's case payload whose tuple carries a deinit
/// element: the member walk finds the element through the application's
/// own case payload, the claim stages under the application's guarded
/// member, and each value's hook fires once at its own binder's scope
/// end with its own element's identity.
#[test]
fn a_generic_application_case_payload_fires_on_its_element() {
    for (source, stdout) in [
        (
            concat!(
                "fn main() -> int {\n",
                "  if 1 < 2 {\n",
                "    const h: holder[int] = full((res { id: 8 }, 7))\n",
                "    println(\"in\")\n",
                "  }\n",
                "  println(\"built\")\n",
                "  0\n",
                "}\n",
            ),
            b"in\ndying 8\nbuilt\n".as_slice(),
        ),
        (
            concat!(
                "fn main() -> int {\n",
                "  if 1 < 2 {\n",
                "    const h: holder[int] = full((res { id: 8 }, 7))\n",
                "    const k: holder[int] = full((res { id: 66 }, 7))\n",
                "    println(\"in\")\n",
                "  }\n",
                "  println(\"built\")\n",
                "  0\n",
                "}\n",
            ),
            b"in\ndying 8\ndying 66\nbuilt\n".as_slice(),
        ),
    ] {
        let source =
            format!("{ATOMS}{RES}enum holder[t] {{\n  empty\n  full((res, int))\n}}\n\n{source}");
        acceptance(
            &format!("deinit_case_application_{}", stdout.len()),
            &source,
            Value::I64(0),
            stdout,
        );
    }
}

/// A `.err` handler answering a tuple that carries two deinit elements:
/// each claim takes its own site band at the answer's anchor word, the
/// join keeps both, and the hooks fire once at the receiver's death.
#[test]
fn a_handler_answer_tuple_claims_fire_at_the_receiver() {
    acceptance(
        "deinit_handler_tuple_answer",
        &source(concat!(
            "fn find(n: int) -> oops {\n",
            "  if n > 0 {\n",
            "    return oops\n",
            "  }\n",
            "  oops\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const v = find(5).err((_: oops) => (res { id: 0 }, res { id: 0 }))\n",
            "  println(\"done\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"done\ndying 0\ndying 0\n",
    );
}

/// A `var` re-store of a handler's multi-claim answer fires the replaced
/// claims at the store and re-arms the incoming ones, which fire at the
/// frame exit.
#[test]
fn a_handler_answer_claims_die_at_the_store_that_replaces_it() {
    acceptance(
        "deinit_handler_tuple_store",
        &source(concat!(
            "fn find(n: int) -> oops {\n",
            "  if n > 0 {\n",
            "    return oops\n",
            "  }\n",
            "  oops\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  var v = find(5).err((_: oops) => (res { id: 1 }, res { id: 2 }))\n",
            "  println(\"made\")\n",
            "  v = find(5).err((_: oops) => (res { id: 3 }, res { id: 4 }))\n",
            "  println(\"replaced\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ndying 1\ndying 2\nreplaced\ndying 3\ndying 4\n",
    );
}

/// The `.ok` twin answers a multi-claim tuple the same way: the handler
/// arm's answer lands both claims, firing once each at the receiver's
/// death.
#[test]
fn an_ok_handler_answer_tuple_claims_fire_at_the_receiver() {
    acceptance(
        "deinit_ok_handler_tuple_answer",
        &source(concat!(
            "fn f(n: int) -> oops {\n",
            "  if n > 0 {\n",
            "    return oops\n",
            "  }\n",
            "  oops\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const v = f(1).ok((_: oops) => (res { id: 1 }, res { id: 2 }))\n",
            "  println(\"ok\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"ok\ndying 1\ndying 2\n",
    );
}

/// A handler whose result union carries two claim-carrying tuple
/// members lands every member's element claims: the receiver's own
/// error arm's claim fires nothing, and the handler arm's answer fires
/// both hooks at the receiver's death.
#[test]
fn a_handler_over_two_claim_carrying_tuple_members_lands_both() {
    acceptance(
        "deinit_handler_two_members",
        &source(concat!(
            "fn find(n: int) -> (res, int) | oops {\n",
            "  if n > 0 {\n",
            "    return oops\n",
            "  }\n",
            "  (res { id: n }, 1)\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const v = find(5).err((_: oops) => (res { id: 0 }, res { id: 0 }))\n",
            "  println(\"done\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"done\ndying 0\ndying 0\n",
    );
}

/// The timer race's atoms: the parking sleep, the keyed deadline native
/// answering the deadline member by its ambient name, and the bare tag
/// the class mapping names.
const RACE: &str = concat!(
    "tag timed_out\n",
    "extern fn sleep (nanos: int) -> ()\n",
    "extern fn timeout[t] (nanos: int, thunk: fn() -> t) -> t | timed_out\n",
);

/// A race answers a deinit handle the construction made: the single-atom
/// answer hands its claim off the way the multi-atom adoption does — the
/// winner's words cross the boundary with the claim spent on the racer's
/// own exit, and the caller's join registration fires the hook exactly
/// once at the receiving value's death. A one-word and a two-word
/// payload cross alike (the `Ref` field's count rides the hand-off), the
/// `.err` handler keeps the narrowed claim, and a deadline cut before
/// the construction answers the class arm having made no handle.
#[test]
fn a_race_answers_a_deinit_handle_the_construction_made() {
    let source = format!(
        "{ATOMS}{RACE}{RES}struct named: ~Copyable {{\n  id: int\n  user: string\n  deinit {{ \
         println(\"bye ${{self.user}}\") }}\n}}\n\nfn win() -> res {{ res {{ id: 5 }} }}\n\nfn \
         wide() -> named {{ named {{ id: 6, user: \"wide\" }} }}\n\nfn late() -> res {{\n  \
         sleep(2_000_000_000)\n  res {{ id: 99 }}\n}}\n\nfn main() -> int {{\n  match \
         timeout(100_000_000, win) {{\n    timed_out => println(\"late\")\n    v => \
         println(\"got ${{v.id}}\")\n  }}\n  match timeout(100_000_000, wide) {{\n    \
         timed_out => println(\"late\")\n    v => println(\"kept ${{v.user}}\")\n  }}\n  \
         const r = timeout(100_000_000, win).err((_: timed_out) => res {{ id: 0 }})\n  \
         println(\"err ${{r.id}}\")\n  match timeout(100_000_000, late) {{\n    timed_out \
         => println(\"cut\")\n    v => println(\"got ${{v.id}}\")\n  }}\n  0\n}}\n",
    );
    acceptance(
        "deinit_race_single_atom",
        &source,
        Value::I64(0),
        concat!(
            "got 5\n",
            "kept wide\n",
            "err 5\n",
            "cut\n",
            "dying 5\n",
            "bye wide\n",
            "dying 5\n",
        )
        .as_bytes(),
    );
}

/// A deadline cut fires a cut racer's handed-off claim at the drain,
/// exactly once: the answer's claim left the frame through the return
/// hand-off, so the exit keeps the claim a band-guarded directory site
/// staging from the slot the value still occupies — the completed exit's
/// spent band skips the shape, the cut's drain reads the armed band and
/// fires the hook once, and the drain's release frees the heap. The bare
/// answer and the widened union answer hold, and the completed hand-off's
/// claim crosses to fire at the receiving frame alone.
#[test]
fn a_cut_racers_handed_off_claim_fires_at_the_drain() {
    let body = concat!(
        "fn cross() -> res {\n",
        "  var held = res { id: 1 }\n",
        "  held\n",
        "}\n",
        "\n",
        "fn cut_move() -> res {\n",
        "  var held = res { id: 2 }\n",
        "  sleep(2_000_000_000)\n",
        "  held\n",
        "}\n",
        "\n",
        "fn cut_union() -> res | oops {\n",
        "  var held = res { id: 3 }\n",
        "  sleep(2_000_000_000)\n",
        "  held\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  match timeout(100_000_000, cut_move) {\n",
        "    timed_out => println(\"cut 2\")\n",
        "    v => println(\"moved ${v.id}\")\n",
        "  }\n",
        "  const u = timeout(100_000_000, cut_union)\n",
        "  if u is res {\n",
        "    println(\"moved ${u.id}\")\n",
        "  } else {\n",
        "    println(\"cut 3\")\n",
        "  }\n",
        "  const _ = timeout(100_000_000, cross)\n",
        "  println(\"done\")\n",
        "  0\n",
        "}\n",
    );
    let source = format!("{ATOMS}{RACE}{RES}{body}");
    acceptance(
        "deinit_race_cut_drain",
        &source,
        Value::I64(0),
        concat!(
            "dying 2\n",
            "cut 2\n",
            "dying 3\n",
            "cut 3\n",
            "dying 1\n",
            "done\n",
        )
        .as_bytes(),
    );
}

/// A union member carrying two deinit-carrying elements crosses every
/// hand-off: a `var` re-store fires the replaced claims at the store and
/// re-arms the incoming ones at their own payload words, and a returned
/// value carries them to the caller's binding.
#[test]
fn a_union_member_two_element_claims_cross_the_hand_offs() {
    acceptance(
        "deinit_union_tuple_two_store",
        &source(concat!(
            "fn pick(n: int) -> (res, res) | oops {\n",
            "  (res { id: n }, res { id: n + 1 })\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  var v = pick(9)\n",
            "  println(\"made\")\n",
            "  v = pick(20)\n",
            "  println(\"replaced\")\n",
            "  const c = pick(40)\n",
            "  println(\"again\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ndying 9\ndying 10\nreplaced\nagain\ndying 20\ndying 21\ndying 40\ndying 41\n",
    );
    acceptance(
        "deinit_union_tuple_two_return",
        &source(concat!(
            "fn mk(n: int) -> (res, res) | oops {\n",
            "  (res { id: n }, res { id: n + 1 })\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const c = mk(30)\n",
            "  println(\"made\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ndying 30\ndying 31\n",
    );
}

/// A tuple-typed field over a union member carrying two deinit
/// elements: the field's claim walk finds both elements at their own
/// payload words past the field's first word, and the handle arm fires
/// both hooks at the struct's death while the error arm fires nothing.
#[test]
fn a_struct_field_union_member_fires_both_element_claims() {
    let held = concat!(
        "struct wrap {\n",
        "  inner: (res | oops, res)\n",
        "}\n",
        "\n",
    );
    let main = |arm: &str| {
        source(&format!(
            "{held}fn main() -> int {{\n  if 1 < 2 {{\n    const w = wrap {{ inner: ({arm}, res \
             {{ id: 4 }}) }}\n    println(\"in\")\n  }}\n  println(\"built\")\n  0\n}}\n"
        ))
    };
    acceptance(
        "deinit_field_union_two",
        &main("res { id: 3 }"),
        Value::I64(0),
        b"in\ndying 3\ndying 4\nbuilt\n",
    );
    acceptance(
        "deinit_field_union_two",
        &main("oops"),
        Value::I64(0),
        b"in\ndying 4\nbuilt\n",
    );
}

/// A tuple-typed case payload carrying two deinit elements: the member
/// walk finds both claims inside the payload's field, and the payloaded
/// arm fires both hooks at the enum value's death while the empty arm
/// fires nothing.
#[test]
fn a_case_payload_fires_both_element_claims() {
    for (arm, stdout) in [
        (
            "full((res { id: 5 }, res { id: 6 }))",
            b"in\ndying 5\ndying 6\nbuilt\n".as_slice(),
        ),
        ("empty", b"in\nbuilt\n".as_slice()),
    ] {
        let source = format!(
            "{ATOMS}{RES}enum holder {{\n  empty\n  full((res, res))\n}}\n\nfn main() -> int \
             {{\n  if 1 < 2 {{\n    const h = {arm}\n    println(\"in\")\n  }}\n  \
             println(\"built\")\n  0\n}}\n"
        );
        acceptance(
            &format!("deinit_case_two_{}", stdout.len()),
            &source,
            Value::I64(0),
            stdout,
        );
    }
}

/// `.err` over the timer race's adopted multi-atom union keeps the kept
/// member's words and claim: each kept arm re-spans behind the tag the
/// dispatch matched and jumps to the join, never falling into the
/// sibling arm's re-span — the res value reads its own field and its
/// hook fires once at the answer's death, on both the winner's member
/// and the bare member the racer answered beside it. (The arm-exit jump
/// was the miscompile this pin owns: an arm falling through zeroed the
/// kept payload behind a clean check.)
#[test]
fn an_err_handler_over_the_adopted_race_union_keeps_the_kept_member() {
    let body = concat!(
        "fn winner(n: int) -> res | oops {\n",
        "  if n > 0 {\n",
        "    res { id: n }\n",
        "  } else {\n",
        "    oops\n",
        "  }\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  const r = timeout(100_000_000, () => winner(7)).err((_: timed_out) => oops)\n",
        "  if r is res {\n",
        "    println(\"kept ${r.id}\")\n",
        "  } else {\n",
        "    println(\"mapped\")\n",
        "  }\n",
        "  const b = timeout(100_000_000, () => winner(0)).err((_: timed_out) => oops)\n",
        "  if b is res {\n",
        "    println(\"kept ${b.id}\")\n",
        "  } else {\n",
        "    println(\"mapped\")\n",
        "  }\n",
        "  0\n",
        "}\n",
    );
    let source = format!("{ATOMS}{RACE}{RES}{body}");
    acceptance(
        "deinit_race_err_adopted_union",
        &source,
        Value::I64(0),
        concat!("kept 7\n", "mapped\n", "dying 7\n",).as_bytes(),
    );
}

/// A `var` copy of a deinit value read out of a borrow refuses at the
/// lowering: the checker's alias model records the pattern binder as
/// owned, while the placement knows the word is the owner's, so a second
/// claim would fire the hook twice.
#[test]
fn a_var_binding_over_a_match_alias_refuses_the_borrow_copy() {
    refused(
        &source(concat!(
            "fn take_match(b: res) -> int {\n",
            "  match b {\n",
            "    v => {\n",
            "      var y = v\n",
            "      y.id\n",
            "    },\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int { 0 }\n",
        )),
        "copied out of a borrow",
    );
}

/// The consuming twin transfers the claim: a `move` parameter owns the
/// value, so the `var` slot takes the claim and the hook fires exactly
/// once at that slot's death.
#[test]
fn a_var_binding_over_a_move_parameter_fires_the_hook_once() {
    acceptance(
        "deinit_move_var",
        &source(concat!(
            "fn take(move x: res) -> int {\n",
            "  var y = x\n",
            "  y.id\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 7 }\n",
            "  println(\"got ${take(r)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 7\ngot 7\n",
    );
}

/// The payloaded error arm's fixture: a `~Copyable` handle beside an
/// enum whose payloaded case carries words of its own — the shape
/// `net_handle | net_err` spells. The shape layer reserves the handle's
/// whole payload span exclusively and the error side's words claim the
/// shared region outside it, so the union's width covers both and the
/// claim anchors the handle's own word alone.
const PAYLOADED_ERR: &str = concat!(
    "enum err {\n",
    "  timeout\n",
    "  other { code: int, msg: string }\n",
    "}\n",
    "\n",
    "struct named: ~Copyable {\n",
    "  label: string\n",
    "  id: int\n",
    "  deinit { println(\"bye ${self.label} ${self.id}\") }\n",
    "}\n",
    "\n",
    "fn pick(n: int) -> named | err {\n",
    "  if n > 0 { named { label: \"live\", id: n } } else { err::other(code: 7, msg: \"bad\") }\n",
    "}\n",
    "\n",
);

/// A payloaded error arm beside the handle: construction on either arm,
/// both sides' match arms, and the handle arm's hook firing once at the
/// value's death while the error arm's payload words release bare. The
/// error arm's `msg` stays a live `Ref` word the union's own tracked
/// spans dec — the claim's decs name the handle's words alone.
#[test]
fn a_payloaded_error_arm_fires_on_the_handle_arm_alone() {
    let source = format!(
            "{ATOMS}{RES}{PAYLOADED_ERR}fn main() -> int {{\n  const a = pick(7)\n  const b = \
             pick(0)\n  match a {{\n    named {{ label, id }} => println(\"h=${{label}} \
             ${{id}}\")\n    timeout => println(\"t\")\n    other {{ code, msg }} => \
             println(\"o=${{code}} ${{msg}}\")\n  }}\n  match b {{\n    named {{ label, id }} => \
             println(\"h=${{label}} ${{id}}\")\n    timeout => println(\"t\")\n    other {{ code, \
             msg }} => println(\"o=${{code}} ${{msg}}\")\n  }}\n  println(\"built\")\n  0\n}}\n"
        );
    acceptance(
        "payloaded_error_arm",
        &source,
        Value::I64(0),
        b"h=live 7\no=7 bad\nbuilt\nbye live 7\n",
    );
}

/// The payloaded error arm crosses every hand-off: the returned handle
/// fires in the receiving frame, a `var` re-store fires the replaced
/// handle at the store and re-arms the incoming one, and a consuming
/// union parameter carries whichever member's claim into the callee —
/// the error arm fires no hook on any path and its `msg` drains.
#[test]
fn a_payloaded_error_arm_crosses_the_hand_offs() {
    let source = format!(
        "{ATOMS}{RES}{PAYLOADED_ERR}fn take(move u: named | err) -> int {{\n  match u {{\n    \
         named {{ id }} => id\n    timeout => 0\n    other {{ code, msg }} => code\n  \
         }}\n}}\n\nfn main() -> int {{\n  const kept = take(pick(7))\n  const dropped = \
         take(pick(0))\n  println(\"kept=${{kept}} dropped=${{dropped}}\")\n  var v: named | err \
         = pick(8)\n  v = pick(0)\n  v = pick(9)\n  println(\"built\")\n  0\n}}\n"
    );
    acceptance(
        "payloaded_error_handoffs",
        &source,
        Value::I64(0),
        b"bye live 7\nkept=7 dropped=7\nbye live 8\nbuilt\nbye live 9\n",
    );
}

/// `.err` over the payloaded failure side: the handler's answer carries
/// its own payload word, the kept handle re-spans under the answer's
/// registration and fires once at the answer's death, and the handled
/// arm's answer fires no hook.
#[test]
fn a_payloaded_error_arm_extracts_through_err() {
    let source = format!(
        "{ATOMS}{RES}{PAYLOADED_ERR}fn main() -> int {{\n  const kept = pick(7).err((e: err) => \
         err::other(code: 1, msg: \"handled\"))\n  const handled = pick(0).err((e: err) => \
         err::other(code: 1, msg: \"handled\"))\n  match kept {{\n    named {{ label, id }} => \
         println(\"k=${{label}} ${{id}}\")\n    other {{ code, msg }} => println(\"ko=${{code}} \
         ${{msg}}\")\n  }}\n  match handled {{\n    named {{ label, id }} => \
         println(\"h=${{label}} ${{id}}\")\n    other {{ code, msg }} => println(\"ho=${{code}} \
         ${{msg}}\")\n  }}\n  println(\"built\")\n  0\n}}\n"
    );
    acceptance(
        "payloaded_error_err",
        &source,
        Value::I64(0),
        b"k=live 7\nho=1 handled\nbuilt\nbye live 7\n",
    );
}

/// `?` over the payloaded failure side: the error members are the return
/// union, so each propagates with its own payload words while the handle
/// stays in the value and fires at the callee's scope end.
#[test]
fn a_payloaded_error_arm_propagates_through_try() {
    let source = format!(
        "{ATOMS}{RES}{PAYLOADED_ERR}fn fetch(n: int) -> string | err {{\n  if n > 0 {{ \"ok\" }} \
         else {{err::other(code: 7, msg: \"bad\") }}\n}}\n\nfn keep(n: int) -> err {{\n  const s \
         = fetch(n)?\n  println(\"kept ${{s}}\")\n  err::timeout\n}}\n\nfn main() -> int {{\n  \
         const k = keep(7)\n  const d = keep(0)\n  match k {{\n    timeout => println(\"kt\")\n    \
         other {{ code, msg }} => println(\"ko=${{code}} ${{msg}}\")\n  }}\n  match d {{\n    \
         timeout => println(\"dt\")\n    other {{ code, msg }} => println(\"do=${{code}} \
         ${{msg}}\")\n  }}\n  println(\"built\")\n  0\n}}\n"
    );
    acceptance(
        "payloaded_error_try",
        &source,
        Value::I64(0),
        b"kept ok\nkt\ndo=7 bad\nbuilt\n",
    );
}

/// The cut door over a payloaded error arm: the cancelled frame's band
/// was spent by the registration's tag guard, so the cut fires no hook
/// and the arm's `msg` word releases with the frame's own drain.
#[test]
fn a_cut_payloaded_error_arm_fires_nothing() {
    let preamble = format!("{ATOMS}{PAYLOADED_ERR}pub extern fn cancel[t] (e: t) -> ()\n");
    let source = format!(
            "{preamble}fn spun() -> int | oops {{\n  nursery {{\n    spawn {{\n      \
             cancel(oops)\n    }}\n    spawn {{\n      const v: named | err = err::other(code: 3, \
             msg: \"bad\")\n      var i = 0\n      while i < 1000000 {{\n        i = i + 1\n      \
             }}\n      i\n    }}\n  }}\n  0\n}}\n\nfn main() -> int {{\n  match spun() {{\n    \
             oops => println(\"cancelled\"),\n    n => println(\"kept ${{n}}\"),\n  }}\n  0\n}}\n"
        );
    let (vm, got) = run_source("payloaded_error_cut", &source);
    assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "the run result");
    assert_eq!(vm.captured_output(), b"cancelled\n", "the golden stdout");
    assert!(
        vm.objects().is_empty(),
        "the heap drains after the cut ({} live)",
        vm.objects().len()
    );
}

/// A borrowed union parameter over an unnamed temporary: the temporary
/// keeps its own claim (a borrow parameter never carries it), so the
/// handle arm's hook fires at the temporary's death while the callee
/// reads the member. The claim's anchor word is also the member's first
/// payload word, so the argument's staging must not forward that entry
/// to the callee.
#[test]
fn a_borrowed_union_parameter_fires_the_handle_arm() {
    let source = format!(
        "{ATOMS}{RES}{PAYLOADED_ERR}fn look(u: named | err) -> int {{\n  match u {{\n    named {{ \
         id }} => id\n    timeout => 0\n    other {{ code, msg }} => code\n  }}\n}}\n\nfn main() \
         -> int {{\n  println(\"a=${{look(pick(7))}}\")\n  println(\"b=${{look(pick(0))}}\")\n  \
         0\n}}\n"
    );
    acceptance(
        "borrowed_union_param",
        &source,
        Value::I64(0),
        b"a=7\nb=7\nbye live 7\n",
    );
}

/// A `var` union re-store after a `match` over the same var: the match
/// arm binds the handle's `Ref` field, which marks the member's first
/// payload word as its own borrow — the very word the member claim
/// anchors. The incoming handle's claim must still register at the
/// store, so its hook fires once at the slot's death and its `label`
/// drains.
#[test]
fn a_var_union_restore_after_a_match_fires_the_incoming_hook() {
    let source = format!(
        "{ATOMS}{RES}{PAYLOADED_ERR}fn main() -> int {{\n  var v: named | err = pick(7)\n  match \
         v {{\n    named {{ label, id }} => println(\"v=${{label}} ${{id}}\")\n    timeout => \
         println(\"vt\")\n    other {{ code, msg }} => println(\"vo=${{code}} ${{msg}}\")\n  }}\n  \
         v = pick(9)\n  println(\"built\")\n  0\n}}\n"
    );
    acceptance(
        "var_union_restore",
        &source,
        Value::I64(0),
        b"v=live 7\nbye live 7\nbuilt\nbye live 9\n",
    );
}

/// The same re-store over a bare `res | oops` union: no `Ref` payload
/// word rides the arm binder, and the incoming hook still fires at the
/// slot's death.
#[test]
fn a_var_union_restore_over_a_bare_union_fires_the_incoming_hook() {
    let source = source(concat!(
        "fn pick(n: int) -> res | oops {\n",
        "  if n > 0 { res { id: n } } else { oops }\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  var v: res | oops = pick(7)\n",
        "  match v {\n",
        "    res { id } => println(\"v=${id}\")\n",
        "    oops => println(\"vo\")\n",
        "  }\n",
        "  v = pick(9)\n",
        "  println(\"built\")\n",
        "  0\n",
        "}\n",
    ));
    acceptance(
        "var_bare_union_restore",
        &source,
        Value::I64(0),
        b"v=7\ndying 7\nbuilt\ndying 9\n",
    );
}

/// A lambda capturing a borrowed deinit value refuses at lowering: the
/// capture stages the closure's hook fact unconditionally, so a borrow
/// source (a plain parameter, a pattern alias) would mint a stamp for a
/// claim this frame never owned — the closure object's death would
/// fire the hook beside the owning frame's own drop, and its decs
/// would release the owner's words early. A guarded capture of a
/// borrowed union refuses the same way, and a closure escaping its
/// owner's frame is the same refusal a fortiori.
#[test]
fn a_borrowed_capture_of_a_deinit_value_refuses() {
    refused(
        &source(concat!(
            "fn keep(x: res) -> int {\n",
            "  const f = () => x.id\n",
            "  println(\"got ${f()}\")\n",
            "  0\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"kept ${keep(res { id: 7 })}\")\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying value captured from a borrow",
    );
    refused(
        &source(concat!(
            "fn keep(x: res | oops) -> int {\n",
            "  const f = () => match x {\n",
            "    res { id } => id,\n",
            "    oops => 0,\n",
            "  }\n",
            "  println(\"got ${f()}\")\n",
            "  0\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"kept ${keep(res { id: 7 })}\")\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying value captured from a borrow",
    );
    refused(
        &source(concat!(
            "fn leak(x: res) -> fn() -> int {\n",
            "  () => x.id\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const r = res { id: 7 }\n",
            "  const f = leak(r)\n",
            "  println(\"leaked ${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying value captured from a borrow",
    );
}

/// An owning capture from a consuming parameter fires the hook exactly
/// once: the `move` parameter's own claim rides the closure's hook
/// fact, the closure's death fires it inside the callee's frame, and
/// the caller's value never fires again.
#[test]
fn a_move_parameter_capture_fires_its_hook_once() {
    acceptance(
        "deinit_closure_move_param",
        &source(concat!(
            "fn hold(move r: res) -> int {\n",
            "  const f = () => r.id\n",
            "  println(\"read ${f()}\")\n",
            "  0\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  println(\"held ${hold(res { id: 7 })}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 7\nread 7\nheld 0\n",
    );
}

/// The list element's doors: the fired pins below run the side row's
/// arm, the removal doors, the replaced store, the death cascade, and
/// the membership probe end to end; the extra list surface these pins
/// read declares beside the shared preamble's list stores.
const LIST_PINS: &str = concat!(
    "extern fn list_len[t] (xs: list[t]) -> int\n",
    "extern fn list_contains[t] (xs: list[t], x: t) -> bool\n",
    "extern fn list_remove[t] (xs: mut list[t], i: int) -> ()\n",
    "extern fn list_clear[t] (xs: mut list[t]) -> ()\n",
    "extern fn list_concat[t] (a: list[t], b: list[t]) -> list[t]\n",
);

/// The map value row's doors: the pins below run the replaced row, the
/// removal door, the death cascade, the two read probes, and the copy
/// door end to end; the extra map surface these pins read declares
/// beside the shared preamble's map store.
const MAP_PINS: &str = concat!(
    "extern fn map_len[k, v] (m: map[k, v]) -> int\n",
    "extern fn map_remove[k, v] (m: mut map[k, v], key: k) -> map[k, v]\n",
    "extern fn map_get[k, v] (m: map[k, v], key: k) -> v | none\n",
    "extern fn map_contains[k, v] (m: map[k, v], key: k) -> bool\n",
    "extern fn map_entries[k, v] (m: map[k, v]) -> list[(k, v)]\n",
    "extern fn list_len[t] (xs: list[t]) -> int\n",
);

/// The arena element's doors: the pins below run the insert's slot row,
/// the removal door, the slot reuse, the death cascade, and the copy-out
/// refusal end to end; the extra arena surface these pins read declares
/// beside the shared preamble's stores.
const ARENA_PINS: &str = concat!(
    "struct arena[t]\n",
    "extern fn arena_insert[t] (a: mut arena[t], x: t) -> int\n",
    "extern fn arena_remove[t] (a: mut arena[t], h: int) -> ()\n",
    "extern fn arena_at[t] (a: mut arena[t], h: int) -> t\n",
    "extern fn coll_len[t] (xs: t) -> int\n",
);

/// The map pins' source: the shared preamble, the extra map surface, and
/// one body.
fn map_source(body: &str) -> String {
    format!("{ATOMS}{RES}{MAP_PINS}{body}")
}

/// The arena pins' source: the shared preamble, the extra arena surface,
/// and one body.
fn arena_source(body: &str) -> String {
    format!("{ATOMS}{RES}{ARENA_PINS}{body}")
}

/// The list pins' source: the shared preamble, the extra list surface,
/// and one body.
fn list_source(body: &str) -> String {
    format!("{ATOMS}{RES}{LIST_PINS}{body}")
}

/// A list literal of deinit elements stages every item through the same
/// seam: each claim spends at its push, each fact arms its row, and the
/// container's death fires every hook once, in element order.
#[test]
fn a_list_literal_of_deinit_elements_fires_each_hook_once() {
    acceptance(
        "deinit_list_literal",
        &list_source(concat!(
            "fn main() -> int {\n",
            "  const r1 = res { id: 1 }\n",
            "  const r2 = res { id: 2 }\n",
            "  const xs = [r1, r2]\n",
            "  println(\"built ${xs.list_len()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\ndying 2\nbuilt 2\n",
    );
}

/// A store replacing a claim-carrying element fires the displaced
/// element's hook once at the boundary after the store, and the
/// incoming element's hook once at the container's death: one fire per
/// element word, never two.
#[test]
fn a_list_stores_replaced_element_fires_the_displaced_hook_once() {
    acceptance(
        "deinit_list_set",
        &list_source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.list_push(res { id: 1 })\n",
            "  xs.list_set(0, res { id: 2 })\n",
            "  println(\"mid\")\n",
            "  const n = xs.list_len()\n",
            "  println(\"end ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\nmid\ndying 2\nend 1\n",
    );
}

/// A store over a multi-word element's row keeps the row aligned to the
/// element index, not the word offset: the displaced member fires once
/// at the boundary, the incoming fact arms its own row, and the
/// container's death fires the survivors in element order.
#[test]
fn a_list_store_over_a_multi_word_element_fires_each_side_once() {
    let preamble =
        format!("{ATOMS}{RES}{LIST_PINS}struct wrap {{\n  note: string\n  inner: res\n}}\n\n");
    let body = concat!(
        "fn main() -> int {\n",
        "  var xs = list[wrap]()\n",
        "  xs.list_push(wrap { note: \"a\", inner: res { id: 1 } })\n",
        "  xs.list_push(wrap { note: \"b\", inner: res { id: 2 } })\n",
        "  xs.list_set(1, wrap { note: \"c\", inner: res { id: 3 } })\n",
        "  println(\"mid\")\n",
        "  const n = xs.list_len()\n",
        "  println(\"end ${n}\")\n",
        "  0\n",
        "}\n",
    );
    acceptance(
        "deinit_list_set_multiword",
        &format!("{preamble}{body}"),
        Value::I64(0),
        b"dying 2\nmid\ndying 1\ndying 3\nend 2\n",
    );
}

/// A store onto the error arm fires the displaced member once and arms
/// a fact that never fires: the union element type's guarded claim rows
/// every element, the fire door testing its tag, so the error arm's row
/// stays silent through its own replacement and the container's death,
/// and a re-stored member fires once there.
#[test]
fn a_list_store_onto_the_error_arm_never_fires_and_re_arms() {
    let preamble = format!("{ATOMS}{RES}{LIST_PINS}type item = res | oops\n\n");
    let body = concat!(
        "fn main() -> int {\n",
        "  var xs = list[item]()\n",
        "  xs.list_push(res { id: 1 })\n",
        "  const e: item = oops\n",
        "  xs.list_set(0, e)\n",
        "  println(\"mid\")\n",
        "  xs.list_set(0, res { id: 9 })\n",
        "  const n = xs.list_len()\n",
        "  println(\"end ${n}\")\n",
        "  0\n",
        "}\n",
    );
    acceptance(
        "deinit_list_set_error_arm",
        &format!("{preamble}{body}"),
        Value::I64(0),
        b"dying 1\nmid\ndying 9\nend 1\n",
    );
}

/// A removal fires the removed element's hook once and leaves the
/// survivors armed: the survivor's hook fires at the container's death.
#[test]
fn a_list_remove_fires_the_removed_hook_and_keeps_the_survivors() {
    acceptance(
        "deinit_list_remove",
        &list_source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.list_push(res { id: 1 })\n",
            "  xs.list_push(res { id: 2 })\n",
            "  xs.list_remove(0)\n",
            "  println(\"mid\")\n",
            "  const n = xs.list_len()\n",
            "  println(\"end ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\nmid\ndying 2\nend 1\n",
    );
}

/// A clear fires every live element's hook once, in element order, and
/// the emptied container's death fires nothing.
#[test]
fn a_list_clear_fires_every_live_element_once() {
    acceptance(
        "deinit_list_clear",
        &list_source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.list_push(res { id: 1 })\n",
            "  xs.list_push(res { id: 2 })\n",
            "  xs.list_clear()\n",
            "  println(\"cleared\")\n",
            "  const n = xs.list_len()\n",
            "  println(\"end ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\ndying 2\ncleared\nend 0\n",
    );
}

/// A claim-carrying element whose span holds a `Ref` word fires off its
/// own words and releases the count once: the list's death fires the
/// hook with the element's string alive, and the heap drains.
#[test]
fn a_list_element_with_a_ref_word_fires_and_drains() {
    let source = format!(
        "{ATOMS}{RES}{LIST_PINS}struct named: ~Copyable {{\n  label: string\n  id: int\n  deinit \
         {{ println(\"bye ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  var xs = \
         list[named]()\n  xs.list_push(named {{ label: \"alpha\", id: 4 }})\n  println(\"kept \
         ${{xs.list_len()}}\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_list_ref_word",
        &source,
        Value::I64(0),
        b"bye alpha\nkept 1\n",
    );
}

/// A guarded union element fires on the member arm it holds: the handle
/// element's hook fires once at the container's death, the error
/// element's fires nothing anywhere, and the heap drains on both
/// spellings.
#[test]
fn a_guarded_union_list_element_fires_on_its_member_arm() {
    let guarded = |items: &str, stdout: &[u8]| {
        let body = format!(
            "type item = res | oops\n\nfn main() -> int {{\n  var xs = list[item]()\n{items}  \
             println(\"kept ${{xs.list_len()}}\")\n  0\n}}\n"
        );
        let source = format!("{ATOMS}{RES}{LIST_PINS}{body}");
        acceptance("deinit_list_guarded", &source, Value::I64(0), stdout);
    };
    guarded(
        "  xs.list_push(res { id: 5 })\n  const e: item = oops\n  xs.list_push(e)\n",
        b"dying 5\nkept 2\n",
    );
    guarded(
        "  const e: item = oops\n  xs.list_push(e)\n  const f: item = oops\n           \
         xs.list_push(f)\n",
        b"kept 2\n",
    );
}

/// A multi-word element's claim anchors inside its own span: a second
/// element rides the row beside it, each hook firing once at the
/// container's death.
#[test]
fn a_list_of_multi_word_claim_elements_fires_each_row() {
    let source = format!(
        "{ATOMS}{RES}{LIST_PINS}struct wrap {{\n  note: string\n  inner: res\n}}\n\nfn main()          -> int {{\n  var xs = list[wrap]()\n  xs.list_push(wrap {{ note: \"a\", inner: res          {{ id: 1 }} }})\n  xs.list_push(wrap {{ note: \"b\", inner: res {{ id: 2 }} }})\n  \
         println(\"kept ${{xs.list_len()}}\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_list_multiword",
        &source,
        Value::I64(0),
        b"dying 1\ndying 2\nkept 2\n",
    );
}

/// A claimed list refuses the deep-copy door: the join would copy the
/// claimed element words beside the source's own row, one element's
/// death firing twice — the claimed container's copy rule answers
/// `ClaimCopy` at the runtime belt.
#[test]
fn a_claimed_list_refuses_the_deep_copy_join() {
    let (vm, got) = run_source(
        "deinit_list_claim_copy",
        &list_source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.list_push(res { id: 1 })\n",
            "  const ys = xs.list_concat(xs)\n",
            "  println(\"joined ${ys.list_len()}\")\n",
            "  0\n",
            "}\n",
        )),
    );
    let Err(trap) = got else {
        panic!("the claimed list's join refuses")
    };
    let ds_vm::Trap::ClaimCopy { obj: _ } = trap else {
        panic!("the refusal names the copy rule: {trap:?}")
    };
    let _ = vm;
}

/// A claimed list refuses the tail copy the same way: the fresh tail
/// would carry the claimed element words beside the source's own row.
#[test]
fn a_claimed_list_refuses_the_tail_copy() {
    let preamble =
        format!("{ATOMS}{RES}extern fn list_tail[t] (xs: list[t]) -> list[t]\n{LIST_PINS}");
    let body = concat!(
        "fn main() -> int {\n",
        "  var xs = list[res]()\n",
        "  xs.list_push(res { id: 1 })\n",
        "  const ys = list_tail(xs)\n",
        "  println(\"tailed ${ys.list_len()}\")\n",
        "  0\n",
        "}\n",
    );
    let source = format!("{preamble}{body}");
    let (vm, got) = run_source("deinit_list_tail_copy", &source);
    let Err(trap) = got else {
        panic!("the claimed list's tail copy refuses")
    };
    let ds_vm::Trap::ClaimCopy { obj: _ } = trap else {
        panic!("the refusal names the copy rule: {trap:?}")
    };
    let _ = vm;
}

/// The map value row's base door: a bound value's claim spends at the
/// store, its fact arms the row, and the map's own death fires the hook
/// once while the row's words are still alive (the binding's scope end
/// fires nothing beside it).
#[test]
fn a_deinit_value_stored_into_a_map_fires_at_the_maps_death() {
    acceptance(
        "deinit_map_set",
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[string, res]()\n",
            "  const r = res { id: 3 }\n",
            "  map_set(m, \"a\", r)\n",
            "  println(\"stored\")\n",
            "  const n = map_len(m)\n",
            "  println(\"kept ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"stored\ndying 3\nkept 1\n",
    );
}

/// A store onto a live row fires the displaced value's hook once at the
/// boundary — before the incoming words arm — and the map's death fires
/// the survivor alone.
#[test]
fn a_map_store_replaced_value_fires_the_displaced_hook_once() {
    acceptance(
        "deinit_map_set_replaced",
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[string, res]()\n",
            "  map_set(m, \"a\", res { id: 1 })\n",
            "  map_set(m, \"a\", res { id: 2 })\n",
            "  println(\"mid\")\n",
            "  println(\"end ${map_len(m)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\nmid\ndying 2\nend 1\n",
    );
}

/// A removal fires the removed row's hook once and keeps the survivors'
/// rows: the map's death fires the survivor alone.
#[test]
fn a_map_remove_fires_the_removed_hook_and_keeps_the_survivors() {
    acceptance(
        "deinit_map_remove",
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[string, res]()\n",
            "  map_set(m, \"a\", res { id: 1 })\n",
            "  map_set(m, \"b\", res { id: 2 })\n",
            "  map_remove(m, \"a\")\n",
            "  println(\"removed\")\n",
            "  const n = map_len(m)\n",
            "  println(\"end ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\nremoved\ndying 2\nend 1\n",
    );
}

/// A stored value whose span holds a `Ref` word fires off its own words
/// and releases the count once: the hook reads the row's string, and the
/// heap drains.
#[test]
fn a_map_value_with_a_ref_word_fires_and_drains() {
    let source = format!(
        "{ATOMS}{RES}{MAP_PINS}struct named: ~Copyable {{\n  label: string\n  id: int\n  deinit \
         {{ println(\"bye ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  var m = map[string, \
         named]()\n  map_set(m, \"a\", named {{ label: \"alpha\", id: 1 }})\n  map_set(m, \"b\", \
         named {{ label: \"beta\", id: 2 }})\n  println(\"mid\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_map_ref_word",
        &source,
        Value::I64(0),
        b"bye alpha\nbye beta\nmid\n",
    );
}

/// A stored value whose claim sits behind a union guard fires on its
/// member arm alone: the error arm's row stays silent at the map's death
/// and a re-stored member fires once at its own replacement boundary.
#[test]
fn a_guarded_union_map_value_fires_on_its_member_arm() {
    let preamble = format!("{ATOMS}{RES}{MAP_PINS}type item = res | oops\n\n");
    let body = concat!(
        "fn main() -> int {\n",
        "  var m = map[string, item]()\n",
        "  map_set(m, \"a\", res { id: 1 })\n",
        "  const e: item = oops\n",
        "  map_set(m, \"b\", e)\n",
        "  map_set(m, \"a\", res { id: 2 })\n",
        "  println(\"mid\")\n",
        "  const n = map_len(m)\n",
        "  println(\"end ${n}\")\n",
        "  0\n",
        "}\n",
    );
    acceptance(
        "deinit_map_union_value",
        &format!("{preamble}{body}"),
        Value::I64(0),
        b"dying 1\nmid\ndying 2\nend 2\n",
    );
}

/// A store over a multi-word value keeps the row aligned to the row index
/// and its claim anchored inside the span: the displaced member fires once
/// at the boundary, the incoming fact arms its own row, and the map's
/// death fires the survivors in entry order.
#[test]
fn a_map_store_over_a_multi_word_value_fires_each_side_once() {
    let preamble =
        format!("{ATOMS}{RES}{MAP_PINS}struct wrap {{\n  note: string\n  inner: res\n}}\n\n");
    let body = concat!(
        "fn main() -> int {\n",
        "  var m = map[string, wrap]()\n",
        "  map_set(m, \"a\", wrap { note: \"a\", inner: res { id: 1 } })\n",
        "  map_set(m, \"b\", wrap { note: \"b\", inner: res { id: 2 } })\n",
        "  map_set(m, \"a\", wrap { note: \"c\", inner: res { id: 3 } })\n",
        "  println(\"mid\")\n",
        "  println(\"end ${map_len(m)}\")\n",
        "  0\n",
        "}\n",
    );
    acceptance(
        "deinit_map_set_multiword",
        &format!("{preamble}{body}"),
        Value::I64(0),
        b"dying 1\nmid\ndying 3\ndying 2\nend 2\n",
    );
}

/// The entry-order pair list refuses over a claimed map: the fresh list
/// would carry the claimed value words with no row to fire them, so the
/// copy's hook would never run.
#[test]
fn a_claimed_map_refuses_the_entries_copy() {
    let (vm, got) = run_source(
        "deinit_map_entries_copy",
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[string, res]()\n",
            "  map_set(m, \"a\", res { id: 1 })\n",
            "  const es = map_entries(m)\n",
            "  println(\"entries ${list_len(es)}\")\n",
            "  0\n",
            "}\n",
        )),
    );
    let Err(trap) = got else {
        panic!("the claimed map's pair list refuses")
    };
    let ds_vm::Trap::ClaimCopy { obj: _ } = trap else {
        panic!("the refusal names the copy rule: {trap:?}")
    };
    let _ = vm;
}

/// The ordered key face refuses over a claimed key map: the fresh list
/// would carry the claimed key words with no row to fire them, so the
/// copy's hook would never run (the entry-pair copy's own rule).
#[test]
fn a_claimed_key_map_refuses_the_keys_copy() {
    let preamble =
        format!("{ATOMS}{RES}{MAP_PINS}extern fn map_keys[k, v] (m: map[k, v]) -> list[k]\n");
    let (vm, got) = run_source(
        "deinit_map_keys_copy",
        &format!(
            "{preamble}fn main() -> int {{\n  var m = map[res, int]()\n  map_set(m, res {{ id: 1 \
             }}, 7)\n  const ks = map_keys(m)\n  println(\"keys ${{list_len(ks)}}\")\n  0\n}}\n"
        ),
    );
    let Err(trap) = got else {
        panic!("the claimed key map's key list refuses")
    };
    let ds_vm::Trap::ClaimCopy { obj: _ } = trap else {
        panic!("the refusal names the copy rule: {trap:?}")
    };
    let _ = vm;
}

/// The map key row's base door: a bound key's claim spends at the store,
/// its fact arms the key row, and the map's own death fires the hook once
/// while the row's key word is still alive (the binding's scope end fires
/// nothing beside it).
#[test]
fn a_deinit_key_stored_into_a_map_fires_at_the_maps_death() {
    acceptance(
        "deinit_map_key_set",
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, int]()\n",
            "  const k = res { id: 3 }\n",
            "  map_set(m, k, 7)\n",
            "  println(\"stored\")\n",
            "  const n = map_len(m)\n",
            "  println(\"kept ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"stored\ndying 3\nkept 1\n",
    );
}

/// A store onto a live row fires the displaced key's hook once at the
/// boundary — before the incoming fact arms — and the map's death fires
/// the incoming key alone.
#[test]
fn a_map_store_replaced_key_fires_the_displaced_hook_once() {
    acceptance(
        "deinit_map_key_replaced",
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, int]()\n",
            "  map_set(m, res { id: 1 }, 1)\n",
            "  map_set(m, res { id: 1 }, 2)\n",
            "  println(\"mid\")\n",
            "  println(\"end ${map_len(m)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\nmid\ndying 1\nend 1\n",
    );
}

/// A removal fires the removed row's key hook once and keeps the
/// survivors' rows: the map's death fires the survivor alone. The probe
/// is the binding whose claim the store already spent — a temporary probe
/// keeps the native-argument refusal (a live claim has no drop position
/// at a pure borrow).
#[test]
fn a_map_remove_refuses_a_live_claims_key() {
    refused(
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, int]()\n",
            "  var a = res { id: 1 }\n",
            "  map_set(m, a, 1)\n",
            "  a = res { id: 1 }\n",
            "  map_remove(m, a)\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying argument",
    );
}

/// A stored key whose span holds a `Ref` word fires off its own word and
/// releases the count once: the hook reads the key, and the heap drains.
#[test]
fn a_map_key_with_a_ref_word_fires_and_drains() {
    let source = format!(
        "{ATOMS}{RES}{MAP_PINS}struct ker: ~Copyable {{\n  label: string\n  deinit {{\n    \
         println(\"bye ${{self.label}}\")\n  }}\n}}\n\nfn main() -> int {{\n  var m = map[ker, \
         int]()\n  map_set(m, ker {{ label: \"alpha\" }}, 1)\n  map_set(m, ker {{ label: \"beta\" \
         }}, 2)\n  println(\"mid\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_map_key_ref_word",
        &source,
        Value::I64(0),
        b"bye alpha\nbye beta\nmid\n",
    );
}

/// The map's read probes take the key as a pure borrow: a live
/// claim-carrying key has no drop position at the call, so the probe
/// refuses — the stored key binding itself is the checker's DS3001 (the
/// store door consumed it), and a borrowed window's key keeps probing.
#[test]
fn a_map_read_probe_refuses_a_live_claims_key() {
    refused(
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, int]()\n",
            "  map_set(m, res { id: 3 }, 7)\n",
            "  const k = res { id: 3 }\n",
            "  const got = map_get(m, k)\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying argument",
    );
    refused(
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var b = map[res, int]()\n",
            "  const k = res { id: 5 }\n",
            "  const got = map_get(b, k)\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying argument",
    );
}

/// The list membership read is the pure probe it always was: a live
/// claim-carrying element has no drop position at the call (its hook
/// would strand beside the collection's edge retention), so the read
/// refuses — only a spent claim's plain word stages, and a borrowed
/// window's element (whose base word anchors no claim) keeps probing.
#[test]
fn a_live_claim_carrying_element_refuses_at_the_membership_read() {
    refused(
        &list_source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  const a = res { id: 1 }\n",
            "  xs.list_push(a)\n",
            "  const b = res { id: 2 }\n",
            "  if list_contains(xs, b) {\n",
            "    println(\"yes\")\n",
            "  } else {\n",
            "    println(\"no\")\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying element's hook has no claim inside the collection's edge retention",
    );
}

/// One row may carry a fact on both sides: each side's hook fires once,
/// the displaced pair at the replaced store, the incoming pair at the
/// map's death, and the heap drains.
#[test]
fn a_map_store_over_both_sides_fires_each_hook_once() {
    acceptance(
        "deinit_map_key_and_value",
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, res]()\n",
            "  const a = res { id: 1 }\n",
            "  map_set(m, a, res { id: 2 })\n",
            "  println(\"one\")\n",
            "  map_set(m, res { id: 1 }, res { id: 3 })\n",
            "  const n = map_len(m)\n",
            "  println(\"two ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"one\ndying 1\ndying 2\ndying 1\ndying 3\ntwo 1\n",
    );
}

/// A claimed key beside a value whose claim anchors inside its span
/// (base plus offset): the element slot's base records the value's own
/// anchor word past the key word and its key-side stamp, so each side's
/// claim spends at its own staged position whatever order the two sides
/// stage in — the displaced pair fires at the replaced store, the
/// incoming pair at the map's last use.
#[test]
fn a_map_store_with_a_claimed_key_and_an_offset_anchored_value_fires_each_hook_once() {
    let preamble =
        format!("{ATOMS}{RES}{MAP_PINS}struct wrap {{\n  note: string\n  inner: res\n}}\n\n");
    let body = concat!(
        "fn main() -> int {\n",
        "  var m = map[res, wrap]()\n",
        "  const k = res { id: 1 }\n",
        "  map_set(m, k, wrap { note: \"a\", inner: res { id: 2 } })\n",
        "  println(\"stored\")\n",
        "  map_set(m, res { id: 1 }, wrap { note: \"b\", inner: res { id: 3 } })\n",
        "  println(\"end ${map_len(m)}\")\n",
        "  0\n",
        "}\n",
    );
    acceptance(
        "deinit_map_key_offset_value",
        &format!("{preamble}{body}"),
        Value::I64(0),
        b"stored\ndying 1\ndying 2\ndying 1\ndying 3\nend 1\n",
    );
}

/// A store door consumes its element binding, so one binding stores
/// once; a `var` element's re-initialized stores each spend their own
/// claim and arm their own row, and the container's death fires every
/// armed row exactly once.
#[test]
fn each_reinitialized_store_spends_and_arms_its_own_row() {
    acceptance(
        "deinit_spent_list_store",
        &list_source(concat!(
            "fn main() -> int {\n",
            "  var r = res { id: 1 }\n",
            "  var xs = list[res]()\n",
            "  xs.list_push(r)\n",
            "  println(\"one\")\n",
            "  r = res { id: 2 }\n",
            "  xs.list_push(r)\n",
            "  println(\"two\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"one\ndying 1\ndying 2\ntwo\n",
    );
}

/// The map's two sides read the same rule: every door store consumes the
/// binding it takes, so a `var` payload re-initializes between stores,
/// each store spends its own claim and arms its own row, and each map's
/// death fires its rows exactly once.
#[test]
fn each_reinitialized_map_store_arms_its_own_row() {
    acceptance(
        "deinit_spent_map_store",
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var r = res { id: 1 }\n",
            "  var m = map[string, res]()\n",
            "  var n = map[res, int]()\n",
            "  map_set(m, \"a\", r)\n",
            "  r = res { id: 2 }\n",
            "  map_set(n, r, 1)\n",
            "  println(\"one\")\n",
            "  r = res { id: 3 }\n",
            "  map_set(m, \"b\", r)\n",
            "  var o = map[res, int]()\n",
            "  r = res { id: 4 }\n",
            "  map_set(o, r, 2)\n",
            "  const kept = map_len(m)\n",
            "  println(\"two ${kept}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 2\none\ndying 4\ndying 1\ndying 3\ntwo 2\n",
    );
}

/// A consuming parameter's value is the callee's own claim, which spends
/// at its first store — the callee stores it once, and a second element
/// stages fresh beside the armed row.
#[test]
fn a_consuming_parameters_claim_spends_at_its_first_store() {
    acceptance(
        "deinit_spent_parameter",
        &list_source(concat!(
            "fn stash(move r: res) {\n",
            "  var xs = list[res]()\n",
            "  xs.list_push(r)\n",
            "  println(\"one\")\n",
            "  xs.list_push(res { id: 2 })\n",
            "  println(\"two\")\n",
            "}\n",
            "fn main() -> int {\n",
            "  stash(res { id: 1 })\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"one\ndying 1\ndying 2\ntwo\n",
    );
}

/// A returned value's claim registers in the caller's frame and the
/// arena's insert door consumes it at the store, so the caller's
/// re-initialized stores each arm their own slot row and the arena's
/// death fires them once.
#[test]
fn a_returned_values_reinitialized_stores_arm_their_own_rows() {
    acceptance(
        "deinit_spent_return",
        &arena_source(concat!(
            "fn make(n: int) -> res { res { id: n } }\n",
            "fn main() -> int {\n",
            "  var r = make(1)\n",
            "  var a = arena[res]()\n",
            "  arena_insert(a, r)\n",
            "  println(\"one\")\n",
            "  r = make(2)\n",
            "  arena_insert(a, r)\n",
            "  const kept = coll_len(a)\n",
            "  println(\"two ${kept}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"one\ndying 1\ndying 2\ntwo 2\n",
    );
}

/// A capture reads the binding it takes, so a store door's consumed
/// element is captured no more; the coherent shape captures a fresh
/// binding beside the stored row — the capture moves it and its claim
/// fires at the construction, the list's death fires the stored row once,
/// and the closure object's death fires nothing beside.
#[test]
fn a_capture_beside_a_stored_row_fires_each_hook_once() {
    acceptance(
        "deinit_spent_capture",
        &list_source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  const r = res { id: 1 }\n",
            "  xs.list_push(r)\n",
            "  println(\"one\")\n",
            "  const c = res { id: 2 }\n",
            "  const f = () => c.id\n",
            "  println(\"two ${f()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\none\ndying 2\ntwo 2\n",
    );
}

/// The arena slot's base door: a bound element's claim spends at the
/// insert, its fact arms the slot, and the arena's own death fires the
/// hook once while the slot's words are still alive (the binding's scope
/// end fires nothing beside it).
#[test]
fn a_deinit_element_inserted_into_an_arena_fires_at_the_arenas_death() {
    acceptance(
        "deinit_arena_insert",
        &arena_source(concat!(
            "fn main() -> int {\n",
            "  var a = arena[res]()\n",
            "  const r = res { id: 3 }\n",
            "  arena_insert(a, r)\n",
            "  println(\"stored\")\n",
            "  const n = coll_len(a)\n",
            "  println(\"kept ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"stored\ndying 3\nkept 1\n",
    );
}

/// A removal fires the removed slot's hook once and keeps the survivors'
/// facts: the arena's death fires the survivor alone.
#[test]
fn an_arena_remove_fires_the_removed_hook_and_keeps_the_survivors() {
    acceptance(
        "deinit_arena_remove",
        &arena_source(concat!(
            "fn main() -> int {\n",
            "  var a = arena[res]()\n",
            "  const h = arena_insert(a, res { id: 1 })\n",
            "  arena_insert(a, res { id: 2 })\n",
            "  arena_remove(a, h)\n",
            "  println(\"removed\")\n",
            "  const n = coll_len(a)\n",
            "  println(\"end ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\nremoved\ndying 2\nend 1\n",
    );
}

/// A removed slot's reuse answers a fresh element under the bumped
/// generation without firing the cleared fact again: the reuse clears the
/// slot's row beside the tombstoned span, so the fresh element's hook is
/// the slot's only fire past the removal.
#[test]
fn an_arena_slot_reuse_fires_the_fresh_elements_hook_alone() {
    acceptance(
        "deinit_arena_reuse",
        &arena_source(concat!(
            "fn main() -> int {\n",
            "  var a = arena[res]()\n",
            "  const h = arena_insert(a, res { id: 1 })\n",
            "  arena_remove(a, h)\n",
            "  println(\"retired\")\n",
            "  arena_insert(a, res { id: 2 })\n",
            "  const n = coll_len(a)\n",
            "  println(\"reused ${n}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"dying 1\nretired\ndying 2\nreused 1\n",
    );
}

/// An element whose span carries a `Ref` word fires and drains: the
/// fire's argument hand-off releases the slot's edge counts after the
/// hook returns.
#[test]
fn an_arena_element_with_a_ref_word_fires_and_drains() {
    let source = format!(
        "{ATOMS}{RES}{ARENA_PINS}struct named: ~Copyable {{\n  label: string\n  id: int\n  deinit \
         {{ println(\"bye ${{self.label}}\") }}\n}}\n\nfn main() -> int {{\n  var a = \
         arena[named]()\n  arena_insert(a, named {{ label: \"alpha\", id: 4 }})\n  println(\"kept \
         ${{coll_len(a)}}\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_arena_ref_word",
        &source,
        Value::I64(0),
        b"bye alpha\nkept 1\n",
    );
}

/// A multi-word element's claim anchors inside its own span: the
/// windowed stamp names the claim's own words, so each hook fires once at
/// the arena's death beside the tag-free sibling words.
#[test]
fn an_arena_element_claims_inside_a_multi_word_span() {
    let source = format!(
        "{ATOMS}{RES}{ARENA_PINS}struct wrap {{\n  note: string\n  inner: res\n}}\n\nfn main() -> \
         int {{\n  var a = arena[wrap]()\n  arena_insert(a, wrap {{ note: \"a\", inner: res {{ \
         id: 1 }} }})\n  arena_insert(a, wrap {{ note: \"b\", inner: res {{ id: 2 }} }})\n  \
         println(\"kept ${{coll_len(a)}}\")\n  0\n}}\n"
    );
    acceptance(
        "deinit_arena_multiword",
        &source,
        Value::I64(0),
        b"dying 1\ndying 2\nkept 2\n",
    );
}

/// A guarded union element fires on the member arm it holds: the handle
/// element's hook fires once at the arena's death, the error element's
/// fires nothing anywhere, and the heap drains on both spellings.
#[test]
fn a_guarded_union_arena_element_fires_on_its_member_arm() {
    let guarded = |items: &str, stdout: &[u8]| {
        let body = format!(
            "type item = res | oops\n\nfn main() -> int {{\n  var a = arena[item]()\n{items}  \
             println(\"kept ${{coll_len(a)}}\")\n  0\n}}\n"
        );
        let source = format!("{ATOMS}{RES}{ARENA_PINS}{body}");
        acceptance("deinit_arena_guarded", &source, Value::I64(0), stdout);
    };
    guarded(
        "  arena_insert(a, res { id: 5 })\n  const e: item = oops\n  arena_insert(a, e)\n",
        b"dying 5\nkept 2\n",
    );
    guarded(
        "  const e: item = oops\n  arena_insert(a, e)\n  const f: item = oops\n           \
         arena_insert(a, f)\n",
        b"kept 2\n",
    );
}

/// A claimed slot refuses the copy-out door: `at` would answer one
/// counted share of words the slot's own fact still owns, and a claim
/// cannot move onto a borrow — the runtime belt answers `ClaimCopy`.
#[test]
fn a_claimed_arena_slot_refuses_the_copy_out() {
    let (vm, got) = run_source(
        "deinit_arena_at_copy",
        &arena_source(concat!(
            "fn main() -> int {\n",
            "  var a = arena[res]()\n",
            "  const h = arena_insert(a, res { id: 1 })\n",
            "  const got = arena_at(a, h)\n",
            "  println(\"got ${got.id}\")\n",
            "  0\n",
            "}\n",
        )),
    );
    let Err(trap) = got else {
        panic!("the claimed slot's copy-out refuses")
    };
    let ds_vm::Trap::ClaimCopy { obj: _ } = trap else {
        panic!("the refusal names the copy rule: {trap:?}")
    };
    let _ = vm;
}

// ---- the map door refusals -----------------------------------------------------
//
// The four shapes left unpinned: the banded
// key store's refusal, the claimed value row's read door, the store's
// copy-before-write door over a claimed map, and a both-sides row
// removal.

/// The key side's one-word fact refuses a banded claim: a claimed key
/// widening into a union keys the map through the member band, and no
/// band fits a one-word span, so the store refuses at lowering.
#[test]
fn a_banded_key_refuses_the_map_store() {
    refused(
        &format!(
            "{ATOMS}{RES}type keyed = res | oops\n\n{MAP_PINS}fn main() -> int {{\n  var m = \
             map[keyed, int]()\n  const k: keyed = res {{ id: 1 }}\n  map_set(m, k, 7)\n  0\n}}\n"
        ),
        "a banded deinit-carrying map_set key",
    );
}

/// A read over a deinit-carrying value row refuses at lowering: the
/// checked-read answer re-spans the plain deinit element into the
/// `v | none` union with no boundary hand-off, so the row's door refuses
/// before the borrow question ever reaches the belt.
#[test]
fn a_map_get_over_a_deinit_value_row_refuses_the_answer() {
    refused(
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[string, res]()\n",
            "  map_set(m, \"a\", res { id: 1 })\n",
            "  const got = map_get(m, \"a\")\n",
            "  match got {\n",
            "    none => println(\"missing\")\n",
            "    v => println(\"value ${v.id}\")\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying union member",
    );
}

/// A value-position subscript read over a deinit-carrying element
/// refuses at the same contract the checked `get` answer keeps: the read
/// hands the plain deinit element out with no boundary hand-off, so the
/// read word's death and the container's own hook row would both fire
/// the deinit — the two spellings of one read refuse together.
#[test]
fn a_deinit_element_refuses_the_value_position_subscript_read() {
    refused(
        &list_source(concat!(
            "fn main() -> int {\n",
            "  const xs = [res { id: 1 }, res { id: 2 }]\n",
            "  const h = xs[0]\n",
            "  println(\"read ${h.id}\")\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying subscript element",
    );
}

/// A claim-free `~Copyable` element reads through the value-position
/// subscript with the container staying usable: the read borrows the
/// receiver, the element word hands off under its own count, and the
/// follow-on member call answers over the live container.
#[test]
fn a_claim_free_linear_element_reads_with_the_container_staying_usable() {
    acceptance(
        "subscript_linear_read",
        &list_source(concat!(
            "struct bare: ~Copyable {\n",
            "  n: int\n",
            "}\n",
            "\n",
            "fn take (move b: bare) -> int { b.n }\n",
            "\n",
            "fn main() -> int {\n",
            "  const xs = [bare { n: 1 }, bare { n: 2 }]\n",
            "  const n = take(xs[0])\n",
            "  println(\"took ${n} len ${xs.list_len()}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"took 1 len 2\n",
    );
}

/// The store's copy-before-write door refuses a claimed map: a caller
/// whose binding survives the call stages the callee a shared count, and
/// the shared receiver cannot duplicate the rows' facts (one value's
/// death firing twice), so the mutation answers `ClaimCopy` at the fresh
/// copy's own door — the refused call's staged value fact fires at that
/// refusal (its claim spent at the staging), the surviving row's at the
/// map's own death.
#[test]
fn a_claimed_map_refuses_the_copy_before_write() {
    let (mut vm, got) = run_source(
        "deinit_map_dup_write",
        &map_source(concat!(
            "fn write(m: map[string, res]) -> int {\n",
            "  map_set(m, \"b\", res { id: 2 })\n",
            "  0\n",
            "}\n",
            "fn main() -> int {\n",
            "  var m = map[string, res]()\n",
            "  map_set(m, \"a\", res { id: 1 })\n",
            "  const a = write(m)\n",
            "  const b = write(m)\n",
            "  println(\"wrote ${a} ${b}\")\n",
            "  0\n",
            "}\n",
        )),
    );
    let Err(trap) = got else {
        panic!("the claimed map's copy-before-write refuses")
    };
    let ds_vm::Trap::ClaimCopy { obj: _ } = trap else {
        panic!("the refusal names the copy rule: {trap:?}")
    };
    vm.release_interrupted(ds_vm::FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"dying 2\ndying 1\n",
        "the refused value's fact fires at the refusal, the stored row's at the map's death"
    );
}

/// A removal fires a both-sides row's key and value hooks once each and
/// keeps the survivor's rows: the map's death fires the survivor's two
/// facts alone.
#[test]
fn a_map_remove_refuses_a_live_claims_key_over_both_sides() {
    refused(
        &map_source(concat!(
            "fn main() -> int {\n",
            "  var m = map[res, res]()\n",
            "  var k = res { id: 1 }\n",
            "  map_set(m, k, res { id: 2 })\n",
            "  k = res { id: 1 }\n",
            "  map_remove(m, k)\n",
            "  0\n",
            "}\n",
        )),
        "a deinit-carrying argument",
    );
}

/// A store the collection door refuses (an index no element holds) still
/// fires the staged element's fact: the claim spends at the staging, so no
/// frame drop site owns the hook and the refusal's teardown fires it once,
/// ahead of the container's own elements.
#[test]
fn a_refused_list_store_fires_its_staged_fact() {
    for (name, call) in [
        ("set", "  xs.list_set(5, res { id: 2 })\n"),
        ("insert", "  xs.list_insert(5, res { id: 2 })\n"),
    ] {
        let (mut vm, got) = run_source(
            &format!("deinit_list_{name}_refused"),
            &list_source(&format!(
                "fn main() -> int {{\n  var xs = list[res]()\n  xs.list_push(res {{ id: 1 \
                 }})\n{call}  0\n}}\n"
            )),
        );
        let Err(trap) = got else {
            panic!("{name}: the out-of-range store traps")
        };
        assert!(
            matches!(trap, ds_vm::Trap::ListIndex { .. }),
            "{name}: the refusal names the index: {trap:?}"
        );
        vm.release_interrupted(ds_vm::FIBER_ROOT);
        assert_eq!(
            vm.captured_output(),
            b"dying 2\ndying 1\n",
            "{name}: the refused element's fact fires at the refusal, the pushed element's at the \
             list's death"
        );
    }
}

/// The list door's copy-before-write refusal stages a callee the caller's
/// shared count, so a claimed list answers `ClaimCopy` — the refused call's
/// staged element fact fires at that refusal (its claim spent at the
/// staging), the pushed element's at the list's own death.
#[test]
fn a_claimed_list_refuses_the_copy_before_write() {
    let (mut vm, got) = run_source(
        "deinit_list_dup_write",
        &list_source(concat!(
            "fn push(xs: list[res]) -> int {\n",
            "  xs.list_push(res { id: 2 })\n",
            "  0\n",
            "}\n",
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.list_push(res { id: 1 })\n",
            "  const a = push(xs)\n",
            "  const b = push(xs)\n",
            "  println(\"pushed ${a} ${b}\")\n",
            "  0\n",
            "}\n",
        )),
    );
    let Err(trap) = got else {
        panic!("the claimed list's copy-before-write refuses")
    };
    let ds_vm::Trap::ClaimCopy { obj: _ } = trap else {
        panic!("the refusal names the copy rule: {trap:?}")
    };
    vm.release_interrupted(ds_vm::FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"dying 2\ndying 1\n",
        "the refused element's fact fires at the refusal, the pushed element's at the list's death"
    );
}

/// A store site stages the claim spend and the hook stamp before its
/// `CALL`, so no native ever owns the fact when the site's own arity gate
/// refuses: the stale row (a table demanding more named words than the
/// linked call site staged) answers `ArityMismatch`, and the refusal
/// queues the staged fact for the trap's drain — the payload's hook fires
/// once instead of the deinit being lost with the frame.
#[test]
fn a_refused_store_arity_fires_its_staged_fact() {
    let mut table = native::builtin_module();
    table[ds_abi::native::BUILTIN_LIST_SET as usize].params = &[
        ds_abi::SlotType::Ref,
        ds_abi::SlotType::Raw,
        ds_abi::SlotType::Raw,
        ds_abi::SlotType::Raw,
        ds_abi::SlotType::Raw,
        ds_abi::SlotType::Raw,
    ];
    let (mut vm, got) = run_source_over(
        "deinit_list_set_stale_arity",
        &list_source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.list_set(0, res { id: 2 })\n",
            "  0\n",
            "}\n",
        )),
        Some(table),
    );
    let Err(trap) = got else {
        panic!("the stale row's arity gate refuses the site")
    };
    let ds_vm::Trap::ArityMismatch { expected, given } = trap else {
        panic!("the refusal names the row's named words: {trap:?}")
    };
    assert_eq!(
        (expected, given),
        (6, 5),
        "the row demands six named words, the site staged five"
    );
    vm.release_interrupted(ds_vm::FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"dying 2\n",
        "the refused element's fact fires at the trap's drain"
    );
}

/// A const alias over a borrowed value binds the owner's word and
/// re-establishes no claim of the borrower's: a guarded union's claim
/// anchors at its member's payload word, so a borrow registration that
/// marks only the value's base word would leave that anchor anchorable —
/// the alias arms a second claim there and the hook fires twice (at the
/// alias's scope end, then at the owner's death). The plain struct
/// field at a non-zero offset carries the same anchor shape.
#[test]
fn a_const_alias_over_a_borrowed_union_field_fires_the_owners_hook_once() {
    acceptance(
        "deinit_borrowed_union_alias",
        &source(concat!(
            "struct held {\n",
            "  inner: res | oops\n",
            "}\n",
            "\n",
            "fn peek(w: held) -> int {\n",
            "  const u = w.inner\n",
            "  match u {\n",
            "    res { id } => id,\n",
            "    oops => 0,\n",
            "  }\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const w = held { inner: res { id: 7 } }\n",
            "  println(\"peek ${peek(w)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"peek 7\ndying 7\n",
    );
    acceptance(
        "deinit_borrowed_field_offset_alias",
        &source(concat!(
            "struct wrapped {\n",
            "  note: string\n",
            "  inner: res\n",
            "}\n",
            "\n",
            "fn peek(w: wrapped) -> int {\n",
            "  const u = w.inner\n",
            "  u.id\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const w = wrapped { note: \"n\", inner: res { id: 8 } }\n",
            "  println(\"peek ${peek(w)}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"peek 8\ndying 8\n",
    );
}

/// A generic enum application's payload claim rides a returned union: the
/// claim walk reads the application's case payload, the return hands the
/// claim off, and the caller's binder owns it — so the hook fires after
/// the caller's own work, exactly once at its scope end. A walk that
/// missed the application's cases anchored no claim at the returned
/// value and left the payload's temp claim to fire in the callee, ahead
/// of the caller's read.
#[test]
fn a_returned_application_payload_fires_at_the_caller() {
    acceptance(
        "deinit_case_application_return",
        &source(concat!(
            "enum holder[t] {\n",
            "  empty\n",
            "  full((res, int))\n",
            "}\n",
            "\n",
            "fn make () -> holder[(res, int)] | int {\n",
            "  const v: holder[(res, int)] | int = full((res { id: 8 }, 7))\n",
            "  println(\"made\")\n",
            "  v\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const h = make()\n",
            "  println(\"got ${h is holder[(res, int)]}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ngot true\ndying 8\n",
    );
    // a single-case application lays out as its sole case's shape: the
    // same claim walk reads the case payload's element at its own word
    acceptance(
        "deinit_case_application_return_sole",
        &source(concat!(
            "enum only[t] {\n",
            "  sole(t)\n",
            "}\n",
            "\n",
            "fn make () -> only[res] | int {\n",
            "  const v: only[res] | int = sole(res { id: 9 })\n",
            "  println(\"made\")\n",
            "  v\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const h = make()\n",
            "  println(\"got ${h is only[res]}\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"made\ngot true\ndying 9\n",
    );
}

/// A spawn capture of an owned claim moves the claim into the child's
/// frame: the child's reads answer the live value, the hook fires at the
/// child's own death (after the body, before the join answers), and the
/// heap drains. The pre-fix fire ran at the hand-off, while the parent's
/// staged callable word flushed — the child read a dead value.
#[test]
fn a_spawn_capture_of_a_claimed_value_fires_at_the_childs_frame_end() {
    acceptance(
        "deinit_spawn_capture_frame_end",
        &source(concat!(
            "fn main () -> int {\n",
            "  const r = res { id: 9 }\n",
            "  const _ = nursery {\n",
            "    spawn {\n",
            "      println(\"child reads ${r.id}\")\n",
            "    }\n",
            "  }\n",
            "  println(\"joined\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"child reads 9\ndying 9\njoined\n",
    );
}

/// The string-carrying twin: the child's read lands before the hook's
/// fire, the label whole, the heap draining with the child's frame.
#[test]
fn a_spawn_capture_of_a_string_carrying_claim_fires_after_the_childs_read() {
    acceptance(
        "deinit_spawn_capture_string_label",
        &format!(
            "{ATOMS}{}",
            concat!(
                "struct labelled: ~Copyable {\n",
                "  id: int\n",
                "  label: string\n",
                "  deinit { println(\"deinit ${self.id} (${self.label})\") }\n",
                "}\n",
                "\n",
                "fn main () -> int {\n",
                "  const r = labelled { id: 9, label: \"child-owns-this\" }\n",
                "  const _ = nursery {\n",
                "    spawn {\n",
                "      println(\"child reads ${r.label}\")\n",
                "    }\n",
                "  }\n",
                "  println(\"joined\")\n",
                "  0\n",
                "}\n",
            )
        ),
        Value::I64(0),
        b"child reads child-owns-this\ndeinit 9 (child-owns-this)\njoined\n",
    );
}

/// The contract's refusal half: a second use of the capture inside the
/// spawned body is the affine walk's spanned moved-then-used pair, which
/// a clean check rides past and the lowering refuses — never a dead read.
#[test]
fn a_second_use_of_a_spawn_capture_refuses_at_the_lowering() {
    let probe = &source(concat!(
        "fn main () -> int {\n",
        "  const r = res { id: 9 }\n",
        "  const _ = nursery {\n",
        "    spawn {\n",
        "      println(\"a ${r.id}\")\n",
        "      println(\"b ${r.id}\")\n",
        "    }\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    let mut files = Files::new();
    let id = files.add_source("spawn_capture_twice.ds", probe);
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
    let Err(LowerError::NotLinear { count }) = lower(
        "spawn_capture_twice",
        Hash128::compute(probe.as_bytes()),
        &asts,
        &analyzed,
    ) else {
        panic!("a second use of the capture refuses the lowering");
    };
    assert_eq!(count, 1, "one violation per moved-then-used pair");
}
