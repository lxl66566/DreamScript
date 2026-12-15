//! The span-answer boundary's differential leg: a fresh-Ref word riding
//! a span answer — the pair whose string field the callee concatenated
//! — must carry exactly one claim across every seam shape, and every
//! death path must run the same stream both tiers. The shapes are the
//! minimal carriers the tier2-span-ref-claims card named: the plain
//! call seam, the tail site's compiled span answer, the staged
//! callable-word seam, and the root entry's whole-span completion. Each
//! leg drives the real `ds run` chain's module in both tier states and
//! pins the answers, the printed bytes, the leftover liveness, and the
//! leftover claim ledger equal.

use ds_pins::kernel_chain;
use ds_vm::{ModuleRegistry, Platform, Value, Vm};

/// Installs one inline source in one tier state: the real compile chain
/// over the ambient, the platform ahead of the module, the switch armed
/// at creation, the output captured, and the cycle collector off — the
/// liveness comparison reads raw counts, not collected ones.
fn install_source(module: &str, source: &str, tier2: bool) -> Vm {
    let compiled = kernel_chain::compiled(module, source);
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::std());
    let mut vm = Vm::new(registry);
    vm.set_cycle_collection(false);
    vm.capture_output();
    if tier2 {
        vm.enable_tier2();
    }
    vm.install_dsmod(compiled).expect("the module installs");
    vm
}

/// Both tiers of one source, driven: `(tier-1 vm, tier-2 vm)`.
fn both_tiers(module: &str, source: &str) -> (Vm, Vm) {
    (
        install_source(module, source, false),
        install_source(module, source, true),
    )
}

/// Drives one entry and answers the frame's whole answer.
fn drive(vm: &mut Vm, module: &str, entry: &str, args: &[Value]) -> Vec<Value> {
    vm.run(module, entry, args)
        .unwrap_or_else(|trap| panic!("{module}.{entry} traps: {trap:?}"))
        .as_slice()
        .to_vec()
}

/// The boundary pin over one source: the answers, the printed bytes,
/// the leftover liveness, and the leftover claim ledger equal both
/// tiers, tier 2 green.
fn pin_identical(module: &str, source: &str, entry: &str, args: &[Value]) {
    let (mut off, mut on) = both_tiers(module, source);
    let off_answer = drive(&mut off, module, entry, args);
    let on_answer = drive(&mut on, module, entry, args);
    assert_eq!(
        off_answer, on_answer,
        "{module}: the tiers disagree on the answer"
    );
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()),
        String::from_utf8_lossy(on.captured_output()),
        "{module}: the tiers disagree on the printed bytes"
    );
    assert_eq!(
        off.objects().len(),
        on.objects().len(),
        "{module}: the tiers disagree on the drive's leftover liveness ({} vs {})",
        off.objects().len(),
        on.objects().len()
    );
    assert_eq!(
        off.claims_remaining(),
        on.claims_remaining(),
        "{module}: the tiers leave different claims on the ledger"
    );
}

/// The tail site's compiled span answer: the wrapper tail-calls the
/// pair maker, so the page's span answer rides the CALLT seam — the
/// shape whose discard-and-rerun released the borrowed mark twice (the
/// reference-N traps) and left the first run's pair leaked (the rc
/// underflow's feeder). The re-reads after both pairs live pin the
/// words' liveness past the crossing.
const TAIL_WRAPPER: &str = "spanwrap";

const TAIL_WRAPPER_SOURCE: &str = r#"
struct pair { s: string, n: int }

fn make(mark: string) -> pair {
  pair { s: "k${mark}", n: 1 }
}

fn wrap(mark: string) -> pair {
  make(mark)
}

fn main() -> () {
  const p = wrap("a")
  const q = make("b")
  println(p.s)
  println(q.s)
  println("${p.s}${q.s}")
  println("${p.n}${q.n}")
}
"#;

/// The staged callable-word seam's span answer: the lambda's pair rides
/// the CALLS staged entry (the page runs with the capture block staged,
/// the span answering past it) — the shape whose discard-and-rerun
/// re-claimed the capture block and re-ran the body's effects.
const STAGED_CALL: &str = "spancall";

const STAGED_CALL_SOURCE: &str = r#"
struct pair { s: string, n: int }

// the guard keeps the CALLS caller interpreted: the panic edge refuses
// the whole chain's pages, while the lambda's own body stays covered
fn opaque(k: int) -> int {
  if k < 0 { panic("neg") }
  k
}

fn call_it(f: fn(int) -> pair, k: int) -> pair {
  const guard = opaque(k)
  f(k)
}

fn main() -> () {
  const p = call_it((k: int) => pair { s: "n${k}", n: k }, 7)
  const q = call_it((k: int) => pair { s: "m${k}", n: k }, 8)
  println(p.s)
  println(q.s)
  println("${p.n}${q.n}")
}
"#;

/// The root entry's whole-span completion: main itself answers a pair,
/// so the entry's page answers the root seam with a span — the shape
/// whose fall-through re-ran the whole entry interpreted behind the
/// page's effects.
const SPAN_ENTRY: &str = "spanentry";

const SPAN_ENTRY_SOURCE: &str = r#"
struct pair { s: string, n: int }

// the concatenated field: the entry's double face (a page run's effects
// behind a discarded answer would leak the fresh row) reads loud
fn main() -> pair {
  pair { s: "r${1}", n: 3 }
}
"#;

#[test]
fn the_tail_site_span_answer_rides_the_boundary_identically() {
    pin_identical(TAIL_WRAPPER, TAIL_WRAPPER_SOURCE, "main", &[]);
}

#[test]
fn the_staged_callable_span_answer_rides_the_boundary_identically() {
    pin_identical(STAGED_CALL, STAGED_CALL_SOURCE, "main", &[]);
}

#[test]
fn the_root_entry_span_answer_completes_whole_identically() {
    pin_identical(SPAN_ENTRY, SPAN_ENTRY_SOURCE, "main", &[]);
}

/// The tier-2 side really rides the pages: the maker, the wrapper, and
/// the staged lambdas' callees flip where the stencil build verified a
/// target, so the pins above can never go green on an all-interpreted
/// tier-2 drive.
#[test]
fn the_span_boundary_pages_flip_behind_the_switch() {
    if !ds_jit::word1::available() {
        return;
    }
    let (_, on) = both_tiers(TAIL_WRAPPER, TAIL_WRAPPER_SOURCE);
    let version = on
        .registry()
        .current_version(TAIL_WRAPPER)
        .expect("the tier-2 install lands");
    let flipped: Vec<bool> = version
        .functions()
        .iter()
        .map(|f| f.entry.tier() == ds_vm::abi::Tier::Compiled)
        .collect();
    assert!(
        flipped.iter().filter(|flip| **flip).count() >= 3,
        "the maker, the wrapper, and main flip their pages: {flipped:?}"
    );

    let (_, on) = both_tiers(STAGED_CALL, STAGED_CALL_SOURCE);
    let version = on
        .registry()
        .current_version(STAGED_CALL)
        .expect("the tier-2 install lands");
    let flipped: Vec<bool> = version
        .functions()
        .iter()
        .map(|f| f.entry.tier() == ds_vm::abi::Tier::Compiled)
        .collect();
    let names: Vec<&str> = version
        .functions()
        .iter()
        .enumerate()
        .filter(|(at, _)| flipped[*at])
        .map(|(_, f)| f.name.as_str())
        .collect();
    assert!(
        names.iter().any(|name| name.starts_with("main")),
        "the span-answering entry flips its page: {names:?}"
    );
}
