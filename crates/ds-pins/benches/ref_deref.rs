//! Gungraun instruction-count pair over the checked reference's read
//! path: the element read through `r.deref()` on one face, the
//! hand-rolled id-plus-table guard on the other — the two checked read
//! shapes a program under the arena pattern chooses between once it
//! needs to store a path to an element. The reference's recorded cost
//! is the tier-1 deref: three loads, two compares and one native call
//! per read, elided only where the JIT proves the check redundant. The
//! slab is the honest bypass, not a strawman: a struct of parallel
//! lists carrying the element and generation columns, the handle packed
//! and unpacked by hand, every access paying the checked table reads
//! and the guard choreography the checked-read surface requires.
//!
//! Kernel shape: 2,000 fills, one reference minted per element, then
//! 100 read passes over all 2,000 references — 200,000 derefs. The slab
//! face stages the same elements through its own fill and pays its guard
//! once per read in the same passes. The mint is outside the measured
//! passes on both sides of the comparison: the reference face's read
//! pass holds only `r.deref()` calls, the slab face's only `at` calls,
//! so the gap between the ids is the read passes'. The Lehmer generator
//! seeds every element, so both faces stage identical values in
//! identical slots and answer one pinned checksum; a divergence between
//! the faces fails the run instead of measuring two different
//! workloads. All counts are plain i64 arithmetic with fixed seeds, so
//! the fixture is deterministic and cross-platform.
//!
//! Measured over three `cargo bench -p ds-pins --bench ref_deref` passes:
//! median 706,315,023 Ir through the reference against
//! 1,885,043,601 Ir through the guard — 3,532 against 9,425 Ir per read
//! over the 200,000 reads, a 2.67x read path in the reference's favour,
//! with the two fills under 1% of either total. The guard id's spread
//! stayed under 0.01% over its three passes; the reference id's one pass
//! measured 0.20% above its median (an occasional process-level
//! variance the kernel does not explain), so the quoted figure is the
//! median. The tier-1 check lands cheaper than the guard a program writes
//! by hand because the guard's check is interpreted bytecode plus two
//! native table reads while the deref's three loads and two compares sit
//! inside one native call: the check's own arithmetic is not the read
//! cost's bulk, so no wall-clock A/B accompanies the pin (the host is
//! shared across lanes, so wall would measure the load).
//!
//! The ds kernels compile through the chain `ds run` uses — the
//! ds-stdlib ambient, script-mode parse, the checker, the platform
//! check, the lowerer — inside the bench ids' setup arguments, which
//! Callgrind does not count; the measured region is the VM install plus
//! the run. Reproduce: `cargo bench -p ds-pins --bench ref_deref` runs
//! both ids once each; rerun the command and take each id's median Ir
//! over the repetitions for the quoted numbers.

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
/// compose, verbatim the run path's own provision.
const HOST_SOURCE: &str = r"
pub extern fn die(msg: string) -> never
";

/// The entry session's declared rows: the ambient's table plus the host
/// provision's row, the same table the run path attributes with.
fn session_rows() -> ds_check::DeclaredRows {
    use ds_check::{Effect, EffectRow};
    ds_stdlib::declared_rows()
        .clone()
        .with("die", EffectRow::of(Effect::Trap))
}

/// The checksum both kernels must answer: the pinned sum over the live
/// elements across the read passes, identical across the faces by
/// construction.
const PINNED_SUM: i64 = 213_409_756_956_700;

/// The reference-face kernel: the arena's vocabulary plus the stored
/// reference's read. The mint happens once per element ahead of the read
/// passes, so the measured passes carry the deref alone.
const REF_SOURCE: &str = r"
fn drive() -> int {
  const FILL_N = 2000
  const PASSES = 100
  var a = arena[int]()
  var refs: list[ref[int]] = list[ref[int]]()
  var seed: int = 1234567
  var i: int = 0
  while i < FILL_N {
    seed = seed * 48271 % 2147483647
    const h = a.insert(seed)
    refs.push(a.ref(h))
    i += 1
  }
  var acc: int = 0
  var p: int = 0
  while p < PASSES {
    for r in refs {
      acc += r.deref()
    }
    p += 1
  }
  acc
}

fn main() -> int {
  drive()
}
";

/// The guard-face kernel: the same driver over the hand-rolled slab. The
/// two tables are filled through their own place windows, since a
/// `mut self` member's re-seat stays body-internal in the current
/// lowering (the caller's binding never observes it) — the fill spelling
/// a program must write today. The guard's trap branches never fire on
/// this workload (every handle is fresh); their choreography is the
/// per-read cost being measured.
const SLAB_SOURCE: &str = r#"
struct slab {
  elems: list[int]
  gens: list[int]
}

fn fresh_slab() -> slab {
  slab { elems: list[int](), gens: list[int]() }
}

impl slab {
  fn at(self, h: int) -> int {
    const slot = h >> 31
    const g = h & 2147483647
    const gs = self.gens
    const cur = gs.get(slot).err((_: none) => die("dangling handle"))
    const live = if cur == g { cur } else { none }
    live.err((_: none) => die("stale handle"))
    const es = self.elems
    es.get(slot).unwrap_or(0)
  }
}

fn drive() -> int {
  const FILL_N = 2000
  const PASSES = 100
  var s = fresh_slab()
  var handles: list[int] = list[int]()
  var seed: int = 1234567
  var i: int = 0
  while i < FILL_N {
    seed = seed * 48271 % 2147483647
    const slot = s.elems.len()
    s.elems.push(seed)
    s.gens.push(0)
    handles.push(slot << 31)
    i += 1
  }
  var acc: int = 0
  var p: int = 0
  while p < PASSES {
    for h in handles {
      acc += s.at(h)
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
/// the run path's analyze entry (the derive expansion over the raw trees),
/// the platform check, the affine walk, the comptime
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
pub(crate) fn ref_module() -> Module {
    compiled("ref_face", REF_SOURCE)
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
#[bench::deref(ref_module())]
#[bench::guard(slab_module())]
fn faces(module: Module) -> Value {
    black_box(drive(module))
}

library_benchmark_group!(name = ref_deref, benchmarks = faces);

main!(library_benchmark_groups = ref_deref);
