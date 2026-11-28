//! The checked reference's read-side grant end to end: `a.ref(h)`
//! mints the two-slot reference through the same slot check `at` runs,
//! a struct field holds it, and `r.deref()` reads the element back
//! through the O(1) check the arena object's identity mint and the
//! slot's generation make. A removed element traps `StaleReference`
//! (the remembered generation against the slot's current one, the
//! backtrace naming the trapping frame) and the arena's death traps
//! `UnknownObject` — never a stale read. The deref answers the element
//! borrowed: a `Ref`-kind element crosses the read with no count moved,
//! the arena's own edge keeping it alive, and the heap drains once the
//! element and its arena are gone.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Trap, Value, Vm, loader, native};

/// Parse -> check -> lower -> write -> read back -> install -> run,
/// answering `main`'s answer value and asserting the heap drains (the
/// count balance across the mint, the borrowed reads and the removals).
fn runs(source: &str) -> FrameAnswer {
    let mut files = Files::new();
    let id = files.add_source("reference_probe.ds", source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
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
        "reference_probe",
        Hash128::compute(source.as_bytes()),
        &asts,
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
    let answer = vm
        .run("reference_probe", "main", &[])
        .unwrap_or_else(|trap| panic!("the probe runs: {trap:?}"));
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
    answer
}

/// Same pipeline, expecting the run to trap: the report's backtrace
/// names the trapping `main` frame the way the handle trap's does.
fn traps(source: &str) -> Trap {
    let mut files = Files::new();
    let id = files.add_source("reference_probe.ds", source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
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
        "reference_probe",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the trap probe lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    let trap = match vm.run("reference_probe", "main", &[]) {
        Err(trap) => trap,
        Ok(answer) => panic!("the probe traps, answered {answer:?}"),
    };
    assert!(
        vm.backtrace().iter().any(|frame| frame.func == "main"),
        "the backtrace names the trapping frame: {:?}",
        vm.backtrace()
    );
    trap
}

/// One probe's source over the shared reference ambient.
fn with_ambient(body: &str) -> String {
    format!("{ATOMS}{body}")
}

/// The ambient every probe shares: the arena's member tier with the
/// reference's mint and read, over the scalar and record elements the
/// read-back walks.
const ATOMS: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag none\n",
    "trait Copyable { }\n",
    "struct arena[t]\n",
    "struct ref[t]\n",
    "struct list[t]\n",
    "extern fn println (msg: string) -> ()\n",
    "extern fn arena_new[t] () -> arena[t]\n",
    "extern fn arena_insert[t] (a: mut arena[t], x: t) -> int\n",
    "extern fn arena_remove[t] (a: mut arena[t], h: int) -> ()\n",
    "extern fn arena_at[t] (a: mut arena[t], h: int) -> t\n",
    "extern fn arena_ref[t] (a: arena[t], h: int) -> ref[t]\n",
    "extern fn ref_deref[t] (r: ref[t]) -> t\n",
    "extern fn list_new[t] () -> list[t]\n",
    "\n",
    "impl[t] arena[t] {\n",
    "  fn insert (mut self, x: t) -> int\n",
    "  fn remove (mut self, h: int) -> ()\n",
    "  fn at (mut self, h: int) -> t\n",
    "  fn ref (self, h: int) -> ref[t]\n",
    "}\n",
    "\n",
    "impl[t] ref[t] {\n",
    "  fn deref (self) -> t\n",
    "}\n",
    "\n",
);

/// The mint names the element behind a live handle and the deref reads it
/// back: a struct field holds the reference, the element survives the
/// field's copy (the reference carries no count of its own), and a
/// `Ref`-kind element crosses the read borrowed — no count moved, the
/// arena's own edge keeping it alive, and the heap draining at the end.
#[test]
fn a_field_holds_the_reference_and_the_deref_reads_the_element_back() {
    let out = runs(&with_ambient(concat!(
        "struct node { r: ref[int], label: string }\n",
        "fn main() -> int {\n",
        "  var a = arena[int]()\n",
        "  const h = a.insert(41)\n",
        "  const node = node { r: a.ref(h), label: \"first\" }\n",
        "  if node.r.deref() != 41 { return 1 }\n",
        "  println(\"read ${node.r.deref()}\")\n",
        "  a.remove(h)\n",
        "  const fresh = a.insert(7)\n",
        "  if a.at(fresh) != 7 { return 2 }\n",
        "  0\n",
        "}\n",
    )));
    assert_eq!(out, FrameAnswer::one(Value::I64(0)));
    // a `Ref`-kind element: the deref's answer stages borrowed, so the
    // read moves no count and the arena still owns the element's edge
    let out = runs(&with_ambient(concat!(
        "fn main() -> int {\n",
        "  var a = arena[string]()\n",
        "  const h = a.insert(\"node\")\n",
        "  const r = a.ref(h)\n",
        "  println(r.deref())\n",
        "  a.remove(h)\n",
        "  0\n",
        "}\n",
    )));
    assert_eq!(out, FrameAnswer::one(Value::I64(0)));
}

/// A wider element crosses the borrow whole: the element's span reads back
/// field for field through the reference, and the arena's own edge keeps
/// each word alive for the statement the answer's reach ends at.
#[test]
fn a_record_element_reads_back_whole_through_the_reference() {
    let out = runs(&with_ambient(concat!(
        "struct pair { left: int, right: int }\n",
        "fn main() -> int {\n",
        "  var a = arena[pair]()\n",
        "  const h = a.insert(pair { left: 3, right: 4 })\n",
        "  const r = a.ref(h)\n",
        "  const read = r.deref()\n",
        "  if read.left != 3 || read.right != 4 { return 1 }\n",
        "  println(\"pair ${read.left} ${read.right}\")\n",
        "  0\n",
        "}\n",
    )));
    assert_eq!(out, FrameAnswer::one(Value::I64(0)));
}

/// A removed element goes stale at once: the deref traps with the
/// remembered generation against the slot's current one (the reference
/// names the arena object it was minted against, so the id reuse the
/// removal allows cannot serve it).
#[test]
fn a_retired_element_traps_the_stale_reference() {
    let trap = traps(&with_ambient(concat!(
        "fn main() -> int {\n",
        "  var a = arena[int]()\n",
        "  const h = a.insert(41)\n",
        "  const r = a.ref(h)\n",
        "  a.remove(h)\n",
        "  const fresh = a.insert(7)\n",
        "  const v = r.deref()\n",
        "  v\n",
        "}\n",
    )));
    assert_eq!(trap, Trap::StaleReference {
        arena: 0,
        slot: 0,
        mint: 0,
        generation: 0,
        cause: ds_vm::StaleReferenceCause::Retired { current: 1 },
    });
}

/// The backing arena's death answers `UnknownObject`: the id names no
/// live object, so the check refuses before any slot is read — a later
/// arena takes a fresh id all the same.
#[test]
fn the_arenas_death_traps_the_unknown_object() {
    let trap = traps(&with_ambient(concat!(
        "fn main() -> int {\n",
        "  var a = arena[int]()\n",
        "  const h = a.insert(41)\n",
        "  const r = a.ref(h)\n",
        "  a = arena[int]()\n",
        "  const v = r.deref()\n",
        "  v\n",
        "}\n",
    )));
    let Trap::UnknownObject { .. } = trap else {
        panic!("the dead arena answers UnknownObject, got {trap:?}")
    };
}
