//! Gungraun instruction-count triple over the read-side aliasing
//! container's measurement workload: one logical kernel run three times
//! over ds source — once through the @std `arena[t]` face (`insert`/
//! `at`/`remove` over `mut` windows, tombstone and generation churn
//! included), once through the hand-rolled id-plus-table slab the
//! language forces beside it, and once through the checked reference
//! (`a.ref(h).deref()` per hop, the same slot check `at` runs plus the
//! O(1) generation check). The slab is the honest bypass, not a
//! strawman: parallel element, generation and free-list columns held by
//! the driver itself, the handle packed and unpacked by hand, every
//! access paying the checked table reads and the guard choreography the
//! checked-read surface requires. The Ir ratios between
//! the ids are the bypass tax the first-class-reference trigger case
//! quotes — the reference face is what the slab is bypassing; it is a
//! measurement, not a gate, and no bake asserts these counts.
//!
//! Kernel shape: 5,000 inserts, then 200,000 remove-plus-insert churn
//! rounds over a rotating slot (every retirement bumps the slot's
//! generation and the fresh insert reuses the retired slot), then 200
//! read passes over all 5,000 live handles — 1,405,000 logical
//! operations per face. The Lehmer generator seeds every element, so
//! every face stages identical values in identical slots and answers one
//! pinned checksum; a divergence between the faces fails the run
//! instead of measuring different workloads. All counts are plain i64
//! arithmetic with fixed seeds, so the fixture is deterministic and
//! cross-platform.
//!
//! The ds kernels compile through the chain `ds run` uses — the
//! ds-stdlib ambient, script-mode parse, the checker, the platform
//! check, the lowerer — inside the bench ids' setup arguments, which
//! Callgrind does not count; the measured region is the VM install plus
//! the run. Reproduce: `cargo bench -p ds-pins --bench arena_bypass`
//! runs the three ids once each; rerun the command and take each id's
//! median Ir over the repetitions for the quoted numbers.

// the attribute macro's expansion carries qualified std paths, which the
// workspace's unused_qualifications lint otherwise rejects
#![allow(unused_qualifications)]

use std::hint::black_box;

use ds_diag::Files;
use ds_lower::lower_with_comptime;
use ds_meta::analyze_owned;
use ds_mod::{Hash128, Module};
use ds_parse::{parse, parse_script};
use ds_stdlib::{AMBIENT_FILE, AMBIENT_SOURCE, world_caps};
use ds_vm::{ModuleRegistry, Platform, Value, Vm};
use gungraun::prelude::*;

/// The host provision's declaration member an entry session registers
/// beside the ambient: the `die` spelling the slab's guard branches
/// compose, verbatim the run path's own provision (every other name the
/// kernels use is ambient source).
const HOST_SOURCE: &str = "pub extern fn die(msg: string) -> never\n";

/// The entry session's declared rows: the ambient's table plus the host
/// provision's trap row, the same table the run path attributes with.
fn session_rows() -> ds_check::DeclaredRows {
    use ds_check::{Effect, EffectRow};
    ds_stdlib::declared_rows()
        .clone()
        .with("die", EffectRow::of(Effect::Trap))
}

/// The checksum both kernels must answer: the pinned sum over the live
/// elements after the churn, identical across the faces by construction.
const PINNED_SUM: i64 = 1_081_925_563_920_800;

/// The arena-face kernel: the container's own vocabulary end to end.
const ARENA_SOURCE: &str = r"
fn drive() -> int {
  const FILL_N = 5000
  const CHURN_N = 200000
  const PASSES = 200
  var a = arena[int]()
  var handles: list[int] = list[int]()
  var seed: int = 1234567
  var i: int = 0
  while i < FILL_N {
    seed = seed * 48271 % 2147483647
    handles.push(a.insert(seed))
    i += 1
  }
  var r: int = 0
  while r < CHURN_N {
    const slot = r % FILL_N
    a.remove(handles.get(slot).unwrap_or(0))
    seed = seed * 48271 % 2147483647
    handles.set(slot, a.insert(seed))
    r += 1
  }
  var acc: int = 0
  var p: int = 0
  while p < PASSES {
    var k: int = 0
    while k < FILL_N {
      acc += a.at(handles.get(k).unwrap_or(0))
      k += 1
    }
    p += 1
  }
  acc
}

fn main() -> int {
  drive()
}
";

/// The reference kernel: the arena face's own driver with the read pass
/// hopping through the checked reference — one mint (the same slot check
/// `at` runs) plus one deref (the O(1) mint-and-generation check) per
/// read, no count moved on either side, the element never copied out of
/// its slot. This is the read side the slab's guarded table reads
/// bypass.
const REFERENCE_SOURCE: &str = r"
fn drive() -> int {
  const FILL_N = 5000
  const CHURN_N = 200000
  const PASSES = 200
  var a = arena[int]()
  var handles: list[int] = list[int]()
  var seed: int = 1234567
  var i: int = 0
  while i < FILL_N {
    seed = seed * 48271 % 2147483647
    handles.push(a.insert(seed))
    i += 1
  }
  var r: int = 0
  while r < CHURN_N {
    const slot = r % FILL_N
    a.remove(handles.get(slot).unwrap_or(0))
    seed = seed * 48271 % 2147483647
    handles.set(slot, a.insert(seed))
    r += 1
  }
  var acc: int = 0
  var p: int = 0
  while p < PASSES {
    var k: int = 0
    while k < FILL_N {
      acc += a.ref(handles.get(k).unwrap_or(0)).deref()
      k += 1
    }
    p += 1
  }
  acc
}

fn main() -> int {
  drive()
}
";

/// The bypass kernel: the same driver over the hand-rolled slab - the
/// element, generation and free-list columns as the driver's own locals,
/// the handle packed and unpacked by hand, the checked table reads and
/// their guard choreography spelled out per access (a `mut self` member
/// cannot carry the columns: its field writes stay in the callee's copy,
/// so the slab is the driver's own state). The guard's trap branches
/// never fire on this workload (every handle is fresh); their
/// choreography is the per-access cost being measured.
const SLAB_SOURCE: &str = r#"
fn drive() -> int {
  const FILL_N = 5000
  const CHURN_N = 200000
  const PASSES = 200
  var es: list[int] = list[int]()
  var gs: list[int] = list[int]()
  var fl: list[int] = list[int]()
  var handles: list[int] = list[int]()
  var seed: int = 1234567
  var i: int = 0
  while i < FILL_N {
    seed = seed * 48271 % 2147483647
    const slot = es.len()
    es.push(seed)
    gs.push(0)
    handles.push(slot << 31)
    i += 1
  }
  var r: int = 0
  while r < CHURN_N {
    const at = r % FILL_N
    const h = handles.get(at).unwrap_or(0)
    const slot = h >> 31
    const g = h & 2147483647
    const cur = gs.get(slot).err((_: none) => die("dangling handle"))
    const live = if cur == g { cur } else { none }
    live.err((_: none) => die("stale handle"))
    gs.set(slot, g + 1)
    fl.push(slot)
    seed = seed * 48271 % 2147483647
    var fresh = 0
    if fl.len() > 0 {
      const last = fl.len() - 1
      const reuse = fl.get(last).unwrap_or(0)
      fl.remove(last)
      es.set(reuse, seed)
      fresh = (reuse << 31) + gs.get(reuse).unwrap_or(0)
    } else {
      const grown = es.len()
      es.push(seed)
      gs.push(0)
      fresh = grown << 31
    }
    handles.set(at, fresh)
    r += 1
  }
  var acc: int = 0
  var p: int = 0
  while p < PASSES {
    var k: int = 0
    while k < FILL_N {
      const h = handles.get(k).unwrap_or(0)
      const slot = h >> 31
      const g = h & 2147483647
      const cur = gs.get(slot).err((_: none) => die("dangling handle"))
      const live = if cur == g { cur } else { none }
      live.err((_: none) => die("stale handle"))
      acc += es.get(slot).unwrap_or(0)
      k += 1
    }
    p += 1
  }
  acc
}

fn main() -> int {
  drive()
}
"#;

/// Compiles one kernel through the `ds run` chain over the real ambient:
/// the fresh analyze, the platform check, the affine walk, the comptime
/// fence, and the comptime lowering whose module carries the ambient's
/// own bodies spliced into the kernel's table (the fresh cold-compile
/// shape, no serve tier, so the artifact cache plays no part).
fn compiled(name: &str, source: &str) -> Module {
    let mut files = Files::new();
    let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let mut asts = vec![std::sync::Arc::new(
        parse(&files, ambient).expect("the ambient parses"),
    )];
    let id = files.add_source(format!("{name}.ds"), source);
    asts.push(std::sync::Arc::new(
        parse_script(&files, id)
            .unwrap_or_else(|diags| panic!("{name} has syntax errors: {diags:?}")),
    ));
    let host = files.add_source("$host.ds", HOST_SOURCE);
    asts.push(std::sync::Arc::new(
        parse(&files, host).expect("the host member parses"),
    ));
    let analyzed = analyze_owned(&files, asts, &[]);
    assert!(
        analyzed.checked.diags.is_empty(),
        "{name} does not check clean: {:?}",
        analyzed.checked.diags
    );
    let effects = ds_check::effects_of(&analyzed.asts[..], &session_rows(), world_caps());
    assert!(
        ds_check::check_platform(&analyzed.asts[..], &effects).is_empty(),
        "{name} fails the platform check"
    );
    let linear = ds_check::linearity_check(
        &analyzed.asts[..],
        &analyzed.package,
        &analyzed.resolutions,
        &analyzed.decls,
        &analyzed.checked,
    );
    assert!(
        linear.diags.is_empty(),
        "{name} fails the linearity check: {:?}",
        linear.diags
    );
    let hash = Hash128::compute(source.as_bytes());
    let values = ds_comptime::evaluate(name, hash, &analyzed.asts[..], &analyzed, &effects)
        .unwrap_or_else(|diags| panic!("{name} fails the comptime fence: {diags:?}"));
    lower_with_comptime(
        name,
        hash,
        &analyzed.asts[..],
        &analyzed,
        Some(&linear),
        &values,
    )
    .unwrap_or_else(|error| panic!("{name} does not lower: {error}"))
    .into_module()
}

/// The uncounted setup halves: one compile per bench id.
pub(crate) fn arena_module() -> Module {
    compiled("arena_face", ARENA_SOURCE)
}

pub(crate) fn reference_module() -> Module {
    compiled("reference_face", REFERENCE_SOURCE)
}

pub(crate) fn slab_module() -> Module {
    compiled("slab_face", SLAB_SOURCE)
}

/// The measured half: install, run to the pinned checksum, and require a
/// clean store — the same discipline the scalar pin's drive applies.
pub(crate) fn drive(module: Module) -> Value {
    let name = module.name().to_owned();
    let mut registry = ModuleRegistry::new();
    // the run path's own order: the platform installs ahead of the module
    // so the loader validates any world call site against the served ops
    registry.install_platform(Platform::std());
    // the collector's allocation-side gate reads one word per alloc; the
    // pin kernels opt out so the committed Ir tables stay deterministic
    let mut vm = Vm::new(registry);
    vm.set_cycle_collection(false);
    vm.install_dsmod(module)
        .expect("the kernel module installs");
    let answer = vm.run(&name, "main", &[]).expect("the kernel runs");
    let [got] = answer.as_slice() else {
        panic!("the kernel answers one word");
    };
    assert_eq!(
        got,
        &Value::I64(PINNED_SUM),
        "the {name} kernel's checksum drifted from the pinned sum"
    );
    assert!(
        vm.objects().is_empty(),
        "the kernel claims nothing: {} live",
        vm.objects().len()
    );
    *got
}

#[library_benchmark]
#[bench::arena(arena_module())]
#[bench::reference(reference_module())]
#[bench::bypass(slab_module())]
fn faces(module: Module) -> Value {
    black_box(drive(module))
}

library_benchmark_group!(name = arena_bypass, benchmarks = faces);

main!(library_benchmark_groups = arena_bypass);
