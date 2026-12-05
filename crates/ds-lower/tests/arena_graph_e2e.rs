//! The checked reference as an arena element: a node struct holds `ref[node]`
//! members, the graph is built through the arena's own `mut` windows, and the
//! walk hops slot to slot through `deref` alone - the element's whole span
//! stays in the slot, so a hop mints no copy and moves no count. A dead
//! node traps `StaleReference` on its next hop and the arena's death answers
//! `UnknownObject` mid-walk, never a stale read; the heap drains once the
//! last arena dies (the node's counted `string` field rides the slot's own
//! edge across every hop, so the drain is the count witness) and no deinit
//! hook fires since a reference carries no count and no claim row.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::lower;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{
    FrameAnswer, ModuleRegistry, Platform, StaleReferenceCause, Trap, Value, Vm, loader, native,
};

/// Parse -> check -> lower -> write -> read back -> install -> run, answering
/// `main`'s answer value, asserting the printed golden and the drained
/// heap (the count balance across the minted references, the nodes'
/// counted fields and the removals).
fn runs(source: &str, stdout: &[u8]) -> FrameAnswer {
    let mut files = Files::new();
    let id = files.add_source("graph_probe.ds", source);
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
        "graph_probe",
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
        .run("graph_probe", "main", &[])
        .unwrap_or_else(|trap| panic!("the probe runs: {trap:?}"));
    assert_eq!(vm.captured_output(), stdout, "the golden stdout");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
    answer
}

/// Same pipeline, expecting the run to trap: the report's backtrace names
/// the trapping `main` frame.
fn traps(source: &str) -> Trap {
    let mut files = Files::new();
    let id = files.add_source("graph_probe.ds", source);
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
        "graph_probe",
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
    let trap = match vm.run("graph_probe", "main", &[]) {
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
/// reference's mint and read.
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
    // the graph's node: the payload, a counted field and the next hop,
    // `none` ending the chain; the hop is a reference, so a link mints no
    // owning word
    "struct node { value: int, label: string, next: ref[node] | none }\n",
    "\n",
);

/// The linked graph built through the arena's `mut` windows walks hop by
/// hop: every hop reads one `deref` answer inside its own statement (the
/// borrowed answer's reach), the multi-word node stays in its slot, and the
/// chain answers its payload sum with the reads moving no count — each
/// hop's counted `string` field reaches the output line, so the drained
/// heap is the count witness for the slot's own edge.
#[test]
fn a_graph_built_through_the_plain_self_inserts_walks_its_deref_chains() {
    let out = runs(
        &with_ambient(concat!(
            "fn main() -> int {\n",
            "  var a = arena[node]()\n",
            "  const leaf = a.insert(node { value: 3, label: \"three\", next: none })\n",
            "  const mid = a.insert(node { value: 2, label: \"two\", next: a.ref(leaf) })\n",
            "  const root = a.insert(node { value: 1, label: \"one\", next: a.ref(mid) })\n",
            "  var cur = a.ref(root)\n",
            "  var sum = 0\n",
            "  var hops = 0\n",
            "  while hops < 3 {\n",
            "    sum += cur.deref().value\n",
            "    println(\"${cur.deref().label}\")\n",
            "    const nxt = cur.deref().next\n",
            "    if nxt is ref[node] {\n",
            "      cur = nxt\n",
            "      hops += 1\n",
            "    } else {\n",
            "      hops = 3\n",
            "    }\n",
            "  }\n",
            "  if sum != 6 { return 1 }\n",
            "  println(\"walked ${sum}\")\n",
            "  sum\n",
            "}\n",
        )),
        b"one\ntwo\nthree\nwalked 6\n",
    );
    assert_eq!(out, FrameAnswer::one(Value::I64(6)));
}

/// A dead node traps on its next hop: the walk crosses the root and then
/// the middle node's slot goes, so the reference the walk already holds
/// disagrees with the slot's bumped generation.
#[test]
fn a_retired_node_traps_on_its_next_deref() {
    let trap = traps(&with_ambient(concat!(
        "fn main() -> int {\n",
        "  var a = arena[node]()\n",
        "  const leaf = a.insert(node { value: 3, label: \"three\", next: none })\n",
        "  const mid = a.insert(node { value: 2, label: \"two\", next: a.ref(leaf) })\n",
        "  const root = a.insert(node { value: 1, label: \"one\", next: a.ref(mid) })\n",
        "  var cur = a.ref(root)\n",
        "  var sum = cur.deref().value\n",
        "  const nxt = cur.deref().next\n",
        "  if nxt is ref[node] { cur = nxt } else { return 1 }\n",
        "  a.remove(mid)\n",
        "  sum += cur.deref().value\n",
        "  sum\n",
        "}\n",
    )));
    assert_eq!(trap, Trap::StaleReference {
        arena: 0,
        slot: 1,
        mint: 0,
        generation: 0,
        cause: StaleReferenceCause::Retired { current: 1 },
    });
}

/// The backing arena's death answers `UnknownObject` mid-walk: the walk
/// holds a live reference, the arena word is re-seated, and the next hop
/// resolves the remembered id to no object.
#[test]
fn the_arenas_death_answers_the_unknown_object_mid_walk() {
    let trap = traps(&with_ambient(concat!(
        "fn main() -> int {\n",
        "  var a = arena[node]()\n",
        "  const leaf = a.insert(node { value: 3, label: \"three\", next: none })\n",
        "  const mid = a.insert(node { value: 2, label: \"two\", next: a.ref(leaf) })\n",
        "  const root = a.insert(node { value: 1, label: \"one\", next: a.ref(mid) })\n",
        "  var cur = a.ref(root)\n",
        "  var sum = cur.deref().value\n",
        "  const nxt = cur.deref().next\n",
        "  if nxt is ref[node] { cur = nxt } else { return 1 }\n",
        "  a = arena[node]()\n",
        "  sum += cur.deref().value\n",
        "  sum\n",
        "}\n",
    )));
    let Trap::UnknownObject { .. } = trap else {
        panic!("the dead arena answers UnknownObject, got {trap:?}")
    };
}
