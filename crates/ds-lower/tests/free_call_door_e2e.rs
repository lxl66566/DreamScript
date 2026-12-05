//! The free-call door pins: the ambient door members' free spellings
//! (`list_push(xs, r)`, and the dot-call reading the free fn keeps)
//! stage the same element claims their member spellings do. A
//! `~Copyable` binding pushed twice refuses at the check (DS3001, the
//! member-call precedent), one push spends the claim at the staging and
//! the container's own death fires the hook exactly once, and a
//! shared-word container element stays a borrowing share.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

const SOURCE_PREAMBLE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "extern fn list_new[t] () -> list[t]\n",
    "extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
    "struct res: ~Copyable {\n",
    "  id: int\n",
    "  deinit { println(\"res ${self.id} gone\") }\n",
    "}\n",
    "\n",
    "extern fn println (msg: string) -> ()\n",
    "\n",
);

fn source(body: &str) -> String {
    format!("{SOURCE_PREAMBLE}{body}")
}

/// Runs one source end to end: parse -> check -> lower -> write -> read
/// back -> install -> run, asserting the check is clean so failures are
/// the lowerer's or the VM's.
fn run_source(name: &str, src: &str) -> (Vm, Result<FrameAnswer, ds_vm::Trap>) {
    let mut files = Files::new();
    let id = files.add_source("free_call_door_probe.ds", src);
    let asts = [parse(&files, id)
        .unwrap_or_else(|e| panic!("the source does not parse ({e:?}); SOURCE:\n{src}"))];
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
    let lowered =
        lower(name, Hash128::compute(src.as_bytes()), &asts, &analyzed).expect("the source lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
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
fn acceptance(name: &str, src: &str, result: Value, stdout: &[u8]) {
    let (vm, got) = run_source(name, src);
    assert_eq!(got, Ok(FrameAnswer::one(result)), "the run result");
    assert_eq!(vm.captured_output(), stdout, "the golden stdout");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// One affine-refusal probe: the type pass must accept the source and
/// the affine walk must report the named diagnostic, so the door refuses
/// before any lowering (the lowerer's own re-walk turns it into the
/// NotLinear refusal).
fn refused_at_check(src: &str, needle: &str) {
    let mut files = Files::new();
    let id = files.add_source("refusal_probe.ds", src);
    let asts = [parse(&files, id).expect("the probe parses")];
    let (checked, lin) = ds_check::check(&files, &asts);
    assert!(
        checked.diags.is_empty(),
        "the probe checks clean: {}",
        checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let rendered = lin
        .diags
        .iter()
        .map(|diag| human(diag, &files))
        .collect::<String>();
    assert!(
        rendered.contains(needle),
        "the probe refuses at the affine walk naming the seam: {rendered}"
    );
}

/// The card's probe: one `~Copyable` binding pushed through the free
/// spelling twice checks clean no more — the second use refuses DS3001
/// the way the member spelling's second push does, so the spent-claim
/// staging the lowering used to emit (plain words, no hook fact) never
/// lowers again.
#[test]
fn a_claim_carrying_binding_pushed_twice_through_the_free_spelling_refuses_ds3001() {
    refused_at_check(
        &source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  var ys = list[res]()\n",
            "  const r = res { id: 1 }\n",
            "  xs.list_push(r)\n",
            "  ys.list_push(r)\n",
            "  0\n",
            "}\n",
        )),
        "DS3001",
    );
    refused_at_check(
        &source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  var ys = list[res]()\n",
            "  const r = res { id: 1 }\n",
            "  list_push(xs, r)\n",
            "  list_push(ys, r)\n",
            "  0\n",
            "}\n",
        )),
        "DS3001",
    );
}

/// One claim-carrying element through the free spelling stages with its
/// hook fact: the claim spends at the push, and the list's own death —
/// here the frame exit — fires the hook exactly once while the heap
/// drains.
#[test]
fn a_free_push_fires_the_hook_once_at_the_lists_death() {
    acceptance(
        "free_call_door_push",
        &source(concat!(
            "fn main() -> int {\n",
            "  var xs = list[res]()\n",
            "  const r = res { id: 3 }\n",
            "  list_push(xs, r)\n",
            "  println(\"pushed\")\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"res 3 gone\npushed\n",
    );
}

/// The dot-call reading the free fn keeps stages the same way: the hook
/// fires once at the enclosing scope's death, before the caller resumes.
#[test]
fn a_free_dot_push_fires_the_hook_once_at_the_scope_death() {
    acceptance(
        "free_call_door_dot_push",
        &source(concat!(
            "fn load() -> int {\n",
            "  var xs = list[res]()\n",
            "  const r = res { id: 5 }\n",
            "  xs.list_push(r)\n",
            "  0\n",
            "}\n",
            "\n",
            "fn main() -> int {\n",
            "  const code = load()\n",
            "  println(\"after load\")\n",
            "  code\n",
            "}\n",
        )),
        Value::I64(0),
        b"res 5 gone\nafter load\n",
    );
}

/// A shared-word container element stays a borrowing share at the free
/// door: the same binding stores twice, the aliased list drains with its
/// element's one hook, and the heap drains whole.
#[test]
fn a_shared_container_element_stays_a_share_at_the_free_door() {
    acceptance(
        "free_call_door_shared",
        &source(concat!(
            "fn main() -> int {\n",
            "  var outer = list[list[res]]()\n",
            "  var inner = list[res]()\n",
            "  const r = res { id: 7 }\n",
            "  inner.list_push(r)\n",
            "  outer.list_push(inner)\n",
            "  outer.list_push(inner)\n",
            "  0\n",
            "}\n",
        )),
        Value::I64(0),
        b"res 7 gone\n",
    );
}
