//! The pin-bake harness: a nextest-runnable bake of the gungraun pins.
//! The twenty pinned kernels live in nine `benches/` files and run
//! under `cargo bench` (the runner's model has no test target); this
//! companion compiles their fixtures into the test binary via
//! `#[path]` and measures the same `drive()` kernels under a raw
//! Callgrind child — so the committed pin table below is asserted on
//! every tree the gate runs,
//! and a worktree-vs-tree divergence fails the gate instead of
//! surfacing months later in an A/B.
//!
//! Measurement model: one child process per kernel, spawned as this
//! test binary itself with [`CHILD_ENV`] naming the kernel; Callgrind
//! counts the whole process (libtest startup, the registry build, and
//! the VM setup sit deterministically far below the 5M-iteration
//! kernel mass), so the count is a pure function of the binary and
//! Callgrind's simulation holds it exact run to run. The jitter floor
//! is per target: rebuilds on one host agree to single-digit Ir, and
//! one source builds across Linux hosts inside the per-kernel bands
//! (the wide rows below carry the host classes' libc and dispatch
//! spread, measured percents, not an assumption), a
//! toolchain flip can re-inline a hot arm and move whole percents on
//! a given source (so a toolchain roll re-baselines on its own
//! commit), and a table recorded off a foreign target — another OS,
//! or a build mixing stale artifacts — answers percents away from
//! every Linux tree the gate runs. Re-baselines record from a Linux
//! build under the gate job's pinned toolchain, and the run names the
//! valgrind release it rode ([`PIN_VALGRIND`] is the release the
//! committed table recorded under): the simulation's instruction
//! accounting moves between releases at measured fractions of a
//! percent, inside the bands but worth naming on every drift. The drifts the pins
//! exist to catch (an enum widening flipping an inlining decision, a
//! dispatch arm re-lowering its neighbors) move whole percents — the
//! 0.1% band sits an order below the smallest real signal and orders
//! above the noise floor. The children run one
//! per core at most ([`JOBS_ENV`] overrides), so a two-core runner
//! pays the kernels in waves instead of twenty simulated processes
//! contending for its cores.
//!
//! The kernel list carries the tier seam's row: the child's env names
//! the tier ([`ds_pins::TIER_ENV`], the same selector every gungraun
//! kernel reads at its `Vm::new` site), and the row's fixture rides the
//! dsmod install door so the load path builds the lowering and the
//! word-1 writer compiles what it covers. The fixture is the seam's own
//! shape — the Lehmer loop in a leaf, entered through an interpreted
//! root's call site, because the root frame a `run` drives always
//! interprets — so the row pins the compiled dispatch's committed count
//! beside the interpreted tier's. A build without the stencil target
//! keeps every descriptor interpreted, so that row's child would
//! measure the tier-1 shape twice: off the target the row is skipped
//! with a note, and the required leg refuses instead.
//!
//! The counts are only meaningful under an optimized profile (debug
//! codegen measures a different program): the gate runs
//! `cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake`,
//! and a debug-profile run skips with a note. Valgrind is a Linux
//! tool; hosts without it skip the same way. A change that moves a
//! count past the band fails the gate with the measured value —
//! re-baseline by running the same gate command with
//! `PIN_BAKE_RECORD=1` (it measures and prints the table instead of
//! asserting), then updating [`PINS`] in the same commit that changed
//! the codegen, so the table stays tree-verified.
//!
//! The absolute Ir numbers in the original pinning commit messages
//! were worktree-only measurements and never reproduced on a committed
//! tree (scalar_loop's message recorded 6,895,036,857 while the pin's
//! own commit and every tree since measure 7,295,037,7xx under cargo
//! bench): this table is the pins' authoritative baseline, recorded by
//! the harness itself on the committed tree.
// the Ir counts sit under 2^53, so the drift fractions' u64 casts are
// exact; clippy's blanket precision-loss lint would deny them
#![allow(clippy::cast_precision_loss)]

#[path = "../benches/arena_bypass.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod arena_bypass_bench;
#[path = "../benches/loop_claims.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod loop_claims_bench;
#[path = "../benches/mutation_kernel.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod mutation_kernel_bench;
#[path = "../benches/reentry_kernel.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod reentry_kernel_bench;
#[path = "../benches/ref_deref.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod ref_deref_bench;
#[path = "../benches/scalar_loop.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod scalar_loop_bench;
#[path = "../benches/strcat_temp.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod strcat_temp_bench;
#[path = "../benches/string_temp.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod string_temp_bench;
#[path = "../benches/wallclock_kernels.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod wallclock_kernels_bench;

use std::{
    hint::black_box,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};

use ds_pins::{ForcedTier, TIER_ENV, open_vm_forced};
use ds_vm::{Value, abi::Tier};

/// The child-mode selector: the harness parent sets this to a kernel
/// name from [`KERNELS`], and the child runs that kernel alone.
const CHILD_ENV: &str = "PIN_BAKE_KERNEL";

/// The re-baseline switch: with `PIN_BAKE_RECORD=1` the gate measures
/// and prints the pin table instead of asserting, for recording a new
/// tree-verified baseline in the same commit that legitimately changed
/// the codegen.
const RECORD_ENV: &str = "PIN_BAKE_RECORD";

/// The required-measurement switch: the leg that installs valgrind sets
/// `PIN_BAKE_REQUIRE=1`, where the two skips below fail instead of
/// answering green — on that leg a skip means the job's own setup
/// broke, so its green would claim counts it never measured.
const REQUIRE_ENV: &str = "PIN_BAKE_REQUIRE";

/// The concurrency knob: at most this many Callgrind children are in
/// flight, so a runner packs the twenty simulations into waves instead
/// of twenty processes contending for its cores. Unset means one per core.
const JOBS_ENV: &str = "PIN_BAKE_JOBS";

/// The valgrind major-minor the committed table recorded under: the
/// simulation's instruction accounting moves between releases, so a
/// foreign release answers percents away from the pins over a tree
/// whose codegen never changed. The gate and the re-baseline both
/// refuse a release the table never rode.
const PIN_VALGRIND: &str = "3.27";

/// The pin tolerance as a fraction of the recorded count: the
/// runner-class noise floor a kernel without a wide row rides. The
/// season's same-tree CI runs wander under 0.5%, so 0.8% sits above
/// the floor and an order below the smallest real signal.
const TOLERANCE: f64 = 0.008;

/// Wider per-kernel bands over [`TOLERANCE`], keyed by pin name; a
/// kernel without a row answers against the shared band. The two
/// strcat ids swing run to run with an unchanged binary because their
/// per-iteration EqStr compare lands in one of glibc's
/// `__memcmp_avx2_movbe` arms keyed on the two operands' low 12-bit
/// page offsets: `(a | b) & 0xfff > 0xfe0` serves the 4-byte compare
/// with the 26-Ir near-page-end scalar arm instead of the 18-Ir
/// single-vector arm — 8 Ir per call over the 5M-iteration loop, a
/// measured exactly-40.0M Ir bimodal split (claiming_cats
/// 14,756,129,848 and 14,756,127,978 against 14,796,130,820 and
/// 14,796,131,052 across four direct child runs, with every other
/// function's Ir bit-identical between the two regimes), 0.27% of
/// claiming_cats and 0.53% of serving_cats. Which arm serves is
/// decided by where the fresh temp block and the constant land in the
/// heap, set by the child's startup allocation sequence under process
/// entropy nothing in the harness controls, so the bands carry the
/// swing instead of the gate answering on it. The same mechanism
/// carries the cross-host spread: a child links the host's libc and
/// its dispatch tables (the glibc `__memcmp_avx2_movbe` arm is one
/// measured case), and a runner class whose libc or CPU picks other
/// arms answers percents away from a table a local Linux bake
/// recorded — 2026-12-08 measured the azure class -0.58%..-1.91%
/// against a same-tree local bake over five string-heavy kernels
/// while the local box sat +0.37%..+0.89% over them under valgrind
/// 3.26, so the string-heavy rows carry 2.2% and the two strcat ids 1.2% (the wallclock kernels'
/// string-heavy combinators and records ride the same class). A band still sits below the real
/// signal: the season's genuine codegen shifts moved whole percents and never under two.
const WIDE_BANDS: &[(&str, f64)] = &[
    ("strcat_temp::strcat_temp::claiming_cats", 0.012),
    ("strcat_temp::strcat_temp::serving_cats", 0.012),
    ("string_temp::string_temp::claiming_loads", 0.022),
    ("loop_claims::loop_claims::reset_released_at_use", 0.022),
    ("loop_claims::loop_claims::rebuild_held_to_overwrite", 0.022),
    ("loop_claims::loop_claims::rebuild_released_at_use", 0.022),
    (
        "wallclock_kernels::wallclock_kernels::combinators::combinators",
        0.022,
    ),
    (
        "wallclock_kernels::wallclock_kernels::records::records",
        0.022,
    ),
];

/// One kernel: its pin-table name (the gungraun bench path it mirrors),
/// the tier its child measures, and the drive function the child
/// executes.
struct Kernel {
    name: &'static str,
    tier: ForcedTier,
    drive: fn() -> Value,
}

const KERNELS: &[Kernel] = &[
    Kernel {
        name: "scalar_loop::scalar_loop::scalar_dispatch",
        tier: ForcedTier::One,
        drive: || scalar_loop_bench::drive(),
    },
    Kernel {
        name: "kernel_vm::seam::seam_dispatch_tier2",
        tier: ForcedTier::Two,
        drive: ds_pins::drive_seam,
    },
    Kernel {
        name: "strcat_temp::strcat_temp::serving_cats",
        tier: ForcedTier::One,
        drive: || strcat_temp_bench::drive(true),
    },
    Kernel {
        name: "strcat_temp::strcat_temp::claiming_cats",
        tier: ForcedTier::One,
        drive: || strcat_temp_bench::drive(false),
    },
    Kernel {
        name: "string_temp::string_temp::borrowing_loads",
        tier: ForcedTier::One,
        drive: || string_temp_bench::drive(true),
    },
    Kernel {
        name: "string_temp::string_temp::claiming_loads",
        tier: ForcedTier::One,
        drive: || string_temp_bench::drive(false),
    },
    Kernel {
        name: "loop_claims::loop_claims::reset_held_to_overwrite",
        tier: ForcedTier::One,
        drive: || loop_claims_bench::drive(false, false),
    },
    Kernel {
        name: "loop_claims::loop_claims::reset_released_at_use",
        tier: ForcedTier::One,
        drive: || loop_claims_bench::drive(false, true),
    },
    Kernel {
        name: "loop_claims::loop_claims::rebuild_held_to_overwrite",
        tier: ForcedTier::One,
        drive: || loop_claims_bench::drive(true, false),
    },
    Kernel {
        name: "loop_claims::loop_claims::rebuild_released_at_use",
        tier: ForcedTier::One,
        drive: || loop_claims_bench::drive(true, true),
    },
    Kernel {
        name: "wallclock_kernels::wallclock_kernels::fib::fib",
        tier: ForcedTier::One,
        drive: || wallclock_kernels_bench::drive("fib"),
    },
    Kernel {
        name: "wallclock_kernels::wallclock_kernels::combinators::combinators",
        tier: ForcedTier::One,
        drive: || wallclock_kernels_bench::drive("combinators"),
    },
    Kernel {
        name: "wallclock_kernels::wallclock_kernels::records::records",
        tier: ForcedTier::One,
        drive: || wallclock_kernels_bench::drive("records"),
    },
    Kernel {
        name: "arena_bypass::arena_bypass::arena",
        tier: ForcedTier::One,
        drive: || arena_bypass_bench::drive(arena_bypass_bench::arena_module()),
    },
    Kernel {
        name: "arena_bypass::arena_bypass::reference",
        tier: ForcedTier::One,
        drive: || arena_bypass_bench::drive(arena_bypass_bench::reference_module()),
    },
    Kernel {
        name: "arena_bypass::arena_bypass::bypass",
        tier: ForcedTier::One,
        drive: || arena_bypass_bench::drive(arena_bypass_bench::slab_module()),
    },
    Kernel {
        name: "ref_deref::ref_deref::deref",
        tier: ForcedTier::One,
        drive: || ref_deref_bench::drive(ref_deref_bench::ref_module()),
    },
    Kernel {
        name: "ref_deref::ref_deref::guard",
        tier: ForcedTier::One,
        drive: || ref_deref_bench::drive(ref_deref_bench::slab_module()),
    },
    Kernel {
        name: "mutation_kernel::mutation_kernel::mutation",
        tier: ForcedTier::One,
        drive: || mutation_kernel_bench::drive(mutation_kernel_bench::kernel_module()),
    },
    Kernel {
        name: "reentry_kernel::reentry_kernel::reentry",
        tier: ForcedTier::One,
        drive: || reentry_kernel_bench::drive(reentry_kernel_bench::kernel_module()),
    },
];

/// The committed pin table: the whole-process Callgrind Ir of each
/// kernel's 5M-iteration drive under the harness's own test binary,
/// recorded by `PIN_BAKE_RECORD=1` on the committed tree. Every
/// [`KERNELS`] entry must appear here exactly once — a kernel without
/// a pin or a pin without a kernel fails the gate.
const PINS: &[(&str, u64)] = &[
    ("scalar_loop::scalar_loop::scalar_dispatch", 4_854_244_962),
    ("kernel_vm::seam::seam_dispatch_tier2", 736_909_198),
    ("strcat_temp::strcat_temp::serving_cats", 7_521_610_265),
    ("strcat_temp::strcat_temp::claiming_cats", 14_396_651_538),
    ("string_temp::string_temp::borrowing_loads", 3_791_630_300),
    ("string_temp::string_temp::claiming_loads", 6_651_624_011),
    (
        "loop_claims::loop_claims::reset_held_to_overwrite",
        3_906_724_777,
    ),
    (
        "loop_claims::loop_claims::reset_released_at_use",
        3_906_743_273,
    ),
    (
        "loop_claims::loop_claims::rebuild_held_to_overwrite",
        10_426_650_741,
    ),
    (
        "loop_claims::loop_claims::rebuild_released_at_use",
        10_426_754_544,
    ),
    (
        "wallclock_kernels::wallclock_kernels::fib::fib",
        16_909_506_947,
    ),
    (
        "wallclock_kernels::wallclock_kernels::combinators::combinators",
        6_832_584_614,
    ),
    (
        "wallclock_kernels::wallclock_kernels::records::records",
        5_037_173_199,
    ),
    ("arena_bypass::arena_bypass::arena", 5_359_535_862),
    ("arena_bypass::arena_bypass::reference", 6_207_481_431),
    ("arena_bypass::arena_bypass::bypass", 11_335_764_468),
    ("ref_deref::ref_deref::deref", 1_004_307_171),
    ("ref_deref::ref_deref::guard", 2_041_411_894),
    ("mutation_kernel::mutation_kernel::mutation", 752_729_769),
    ("reentry_kernel::reentry_kernel::reentry", 560_623_720),
];

/// The child half: run the named kernel once on a full-size stack (the
/// libtest thread's default is too thin for the VM's frames) and exit
/// with the client's status, never reaching the assertion half.
fn run_child(name: &str) -> ! {
    let Some(kernel) = KERNELS.iter().find(|k| k.name == name) else {
        eprintln!("pin_bake: unknown kernel {name}");
        std::process::exit(2);
    };
    let drive = kernel.drive;
    let handle = thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(move || black_box(drive()))
        .expect("the kernel thread spawns");
    let got = handle.join().expect("the kernel runs to completion");
    black_box(got);
    std::process::exit(0);
}

/// The concurrency bound over an explicit knob and core count: a set
/// [`JOBS_ENV`] wins over the cores, and a bound clamps to the kernel count
/// so no worker is spawned with nothing to run.
fn jobs_bound(knob: Option<&str>, cores: usize) -> usize {
    let requested = match knob {
        Some(value) => value
            .parse::<usize>()
            .unwrap_or_else(|err| panic!("pin_bake: {JOBS_ENV} did not parse ({value}): {err}")),
        None => cores,
    };
    requested.clamp(1, KERNELS.len())
}

/// The band a kernel's drift answers against: a [`WIDE_BANDS`] row when
/// the kernel carries one, [`TOLERANCE`] otherwise.
fn band_of(name: &str) -> f64 {
    WIDE_BANDS
        .iter()
        .find(|(pin, _)| *pin == name)
        .map_or(TOLERANCE, |&(_, band)| band)
}

/// The number of Callgrind children in flight: [`JOBS_ENV`] when set,
/// else the host's core count. Callgrind simulates on one thread, so one
/// child per core keeps the cell's wall a sum of per-kernel walls rather
/// than a contention tax.
fn jobs() -> usize {
    let knob = match std::env::var(JOBS_ENV) {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            panic!("pin_bake: {JOBS_ENV} is not unicode")
        },
    };
    let cores = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    jobs_bound(knob.as_deref(), cores)
}

/// One kernel's Callgrind report path under the measurement dir.
fn report_path(tmp: &Path, name: &str) -> PathBuf {
    tmp.join(format!("{}.out", name.rsplit("::").next().unwrap_or(name)))
}

/// One measured kernel: Callgrind's summary Ir of the child run, the
/// child's env naming the kernel and the tier it measures.
fn measure(kernel: &Kernel, out_file: &Path) -> Result<u64, String> {
    let name = kernel.name;
    let tier = match kernel.tier {
        ForcedTier::One => "1",
        ForcedTier::Two => "2",
    };
    let exe = std::env::current_exe().expect("the test binary knows its own path");
    let output = Command::new("valgrind")
        .arg("--tool=callgrind")
        .arg("--cache-sim=no")
        .arg(format!("--callgrind-out-file={}", out_file.display()))
        .env(CHILD_ENV, name)
        .env(TIER_ENV, tier)
        .arg(&exe)
        .output()
        .map_err(|err| format!("valgrind did not run: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "the kernel child failed ({:?}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let report = std::fs::read_to_string(out_file)
        .map_err(|err| format!("callgrind wrote no report: {err}"))?;
    let summary = report
        .lines()
        .rev()
        .find_map(|line| {
            let rest = line.strip_prefix("summary:")?;
            rest.trim().split_ascii_whitespace().next()
        })
        .ok_or_else(|| "callgrind wrote no summary line".to_owned())?;
    summary
        .parse::<u64>()
        .map_err(|err| format!("callgrind's summary did not parse ({summary}): {err}"))
}

/// The table's shape, checked on every profile and every host: the
/// counts need an optimized profile and valgrind, the pairing does not,
/// so a kernel added without its committed row (or a row whose kernel
/// moved) fails the workspace gate rather than only the bake leg.
#[test]
fn the_pin_table_names_every_kernel_exactly_once() {
    let mut failures = Vec::new();
    for kernel in KERNELS {
        match PINS.iter().filter(|(pin, _)| *pin == kernel.name).count() {
            1 => {},
            0 => failures.push(format!("{}: no committed row", kernel.name)),
            rows => failures.push(format!("{}: {rows} committed rows", kernel.name)),
        }
    }
    for (pin, _) in PINS {
        if !KERNELS.iter().any(|kernel| kernel.name == *pin) {
            failures.push(format!("{pin}: no kernel"));
        }
    }
    assert!(
        failures.is_empty(),
        "the pin table and the kernel list disagree: {}",
        failures.join("; ")
    );
}

/// The concurrency knob answers the host's cores when unset, its own value
/// when set, and never a bound the kernel list cannot fill.
#[test]
fn the_job_bound_reads_its_knob_and_clamps_to_the_kernel_count() {
    assert_eq!(jobs_bound(None, 2), 2);
    assert_eq!(jobs_bound(None, 64), KERNELS.len());
    assert_eq!(jobs_bound(Some("3"), 64), 3);
    assert_eq!(jobs_bound(Some("0"), 4), 1);
    assert_eq!(jobs_bound(Some("99"), 4), KERNELS.len());
}

/// A knob that is not a count refuses instead of silently measuring serially.
#[test]
#[should_panic(expected = "did not parse")]
fn the_job_bound_refuses_a_knob_that_is_not_a_count() {
    jobs_bound(Some("two"), 4);
}

/// The forced-tier pin: tier 2 arms the load path, so the fixture's
/// lowering builds and the word-1 writer flips what it covers —
/// scalar_loop is the i64-only shape the writer compiles today — while
/// the same fixture under tier 1 builds no lowering and stays
/// interpreted, the committed table's tier. Both drives answer the
/// pinned Lehmer sum, so a compiled kernel that mis-answers cannot hide
/// behind the selector.
#[test]
fn the_forced_tier_promotes_the_compilable_kernel_and_tier_1_keeps_it_interpreted() {
    // a Callgrind child measures its kernel's whole process, so this
    // pin answers without building any VM there
    if std::env::var_os(CHILD_ENV).is_some() {
        return;
    }
    let mut off = open_vm_forced(
        "scalar_loop",
        vec![scalar_loop_bench::fixture()],
        ForcedTier::One,
    );
    off.set_cycle_collection(false);
    let off_version = off
        .registry()
        .current_version("scalar_loop")
        .expect("the tier-1 fixture installs");
    assert!(
        off_version.lowering().is_none(),
        "tier 1 builds no lowering"
    );
    assert_eq!(
        off_version
            .function("main")
            .expect("the kernel's main")
            .entry
            .tier(),
        Tier::Interpreted,
        "tier 1 compiles nothing"
    );
    let off_answer = off
        .run("scalar_loop", "main", &[])
        .expect("the tier-1 drive answers");

    let mut on = open_vm_forced(
        "scalar_loop",
        vec![scalar_loop_bench::fixture()],
        ForcedTier::Two,
    );
    on.set_cycle_collection(false);
    let on_version = on
        .registry()
        .current_version("scalar_loop")
        .expect("the fixture installs behind the selector");
    assert!(
        on_version.lowering().is_some(),
        "the tier-2 load builds the lowering"
    );
    let compiled = ds_jit::word1::available();
    assert_eq!(
        on_version
            .function("main")
            .expect("the kernel's main")
            .entry
            .tier(),
        if compiled { Tier::Compiled } else { Tier::Interpreted },
        "the writer's coverage alone decides the flip"
    );
    let on_answer = on
        .run("scalar_loop", "main", &[])
        .expect("the tier-2 drive answers");

    let pinned = [Value::I64(230_047_953)];
    assert_eq!(
        off_answer.as_slice(),
        pinned,
        "the tier-1 drive answers the pinned sum"
    );
    assert_eq!(
        on_answer.as_slice(),
        pinned,
        "the tier-2 drive answers the pinned sum"
    );
}
/// The seam fixture's own pin: the dsmod door flips the called leaf
/// and the root's call site rides the seam — the root stays
/// interpreted by its own frame spelling (an untouched slot kind the
/// writer's covered set lacks), the pairing the baked tier-2 row
/// records, on both tiers' answers to the pinned sum. A target
/// without a verified stencil build keeps both functions interpreted
/// and answers the same.
#[test]
fn the_seam_fixture_flips_through_the_dsmod_door() {
    // a Callgrind child measures its kernel's whole process, so this
    // pin answers without building any VM there
    if std::env::var_os(CHILD_ENV).is_some() {
        return;
    }
    let compiled = ds_jit::word1::available();

    let mut off =
        ds_pins::open_vm_module_forced(ds_pins::kernel_vm::seam_fixture(), ForcedTier::One);
    off.set_cycle_collection(false);
    let off_version = off
        .registry()
        .current_version(ds_pins::SEAM_MODULE)
        .expect("the tier-1 install lands");
    assert!(
        off_version.lowering().is_none(),
        "tier 1 builds no lowering"
    );
    assert_eq!(
        off.run(ds_pins::SEAM_MODULE, "main", &[])
            .expect("the tier-1 drive answers")
            .as_slice(),
        [Value::I64(ds_pins::SEAM_SUM)],
        "the tier-1 drive answers the pinned sum"
    );

    let mut on =
        ds_pins::open_vm_module_forced(ds_pins::kernel_vm::seam_fixture(), ForcedTier::Two);
    on.set_cycle_collection(false);
    let on_version = on
        .registry()
        .current_version(ds_pins::SEAM_MODULE)
        .expect("the tier-2 install lands");
    assert!(
        on_version.lowering().is_some(),
        "the tier-2 load builds the lowering"
    );
    for function in on_version.functions() {
        let want = compiled && function.name == "hot";
        assert_eq!(
            function.entry.tier(),
            if want { Tier::Compiled } else { Tier::Interpreted },
            "{}: the descriptor's flip disagrees with the writer's coverage",
            function.name
        );
    }
    assert_eq!(
        on.run(ds_pins::SEAM_MODULE, "main", &[])
            .expect("the tier-2 drive answers")
            .as_slice(),
        [Value::I64(ds_pins::SEAM_SUM)],
        "the tier-2 drive answers the pinned sum"
    );
}

/// The wide band answers exactly its listed rows and leaves every other
/// kernel on the shared band.
#[test]
fn the_wide_band_covers_only_its_listed_rows() {
    assert_eq!(band_of("string_temp::string_temp::claiming_loads"), 0.022);
    assert_eq!(band_of("strcat_temp::strcat_temp::claiming_cats"), 0.012);
    assert_eq!(band_of("strcat_temp::strcat_temp::serving_cats"), 0.012);
    assert_eq!(
        band_of("scalar_loop::scalar_loop::scalar_dispatch"),
        TOLERANCE
    );
}

#[test]
fn bakes_the_gungraun_pins_against_the_committed_table() {
    if let Some(name) = std::env::var_os(CHILD_ENV) {
        run_child(name.to_string_lossy().as_ref());
    }
    let require = std::env::var_os(REQUIRE_ENV).is_some();
    if cfg!(debug_assertions) {
        assert!(
            !require,
            "pin_bake: the required measurement needs an optimized profile"
        );
        eprintln!("pin_bake: skipped, the counts need an optimized profile");
        eprintln!("pin_bake: cargo nextest run --cargo-profile bench -p ds-pins --test pin_bake");
        return;
    }
    let valgrind_version = match Command::new("valgrind").arg("--version").output() {
        Err(_) => {
            assert!(
                !require,
                "pin_bake: the required measurement has no valgrind"
            );
            eprintln!("pin_bake: skipped, no valgrind on this host");
            return;
        },
        Ok(output) => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
    };
    let major_minor = valgrind_version
        .strip_prefix("valgrind-")
        .unwrap_or("")
        .split('.')
        .take(2)
        .collect::<Vec<&str>>()
        .join(".");
    if major_minor != PIN_VALGRIND {
        // The release shift rides the same code paths as the host spread
        // below the bands, so this is a note, never a refusal: a gate
        // that reds on the runner's own valgrind bump would bury real
        // codegen drift under tooling noise.
        eprintln!(
            "pin_bake: note, valgrind {valgrind_version} is not the table's {PIN_VALGRIND} \
             release; the bands carry release shifts at the measured percents"
        );
    }
    let record = std::env::var_os(RECORD_ENV).is_some();
    let tmp = std::env::temp_dir().join(format!("pin_bake-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("the measurement dir creates");
    // the tier-2 row needs the stencil target: a build without it keeps
    // every descriptor interpreted, so the child would measure the
    // tier-1 shape twice
    let stencil = ds_jit::word1::available();
    if !stencil {
        assert!(
            !require,
            "pin_bake: the required measurement needs the stencil target for the tier-2 row"
        );
        eprintln!(
            "pin_bake: note, the word-1 writer is unavailable here; the tier-2 row is skipped"
        );
    }
    let dispatch = Arc::new(
        KERNELS
            .iter()
            .filter(|kernel| stencil || kernel.tier == ForcedTier::One)
            .collect::<Vec<&Kernel>>(),
    );
    let jobs = jobs();
    // one child per job, each taking the next unclaimed kernel: the runner's
    // cores bound the simulations in flight instead of twenty contending
    // for them, and the answers are read back in kernel order whatever
    // order the children finish in
    let next = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel();
    let mut workers = Vec::with_capacity(jobs);
    for _ in 0..jobs {
        let next = Arc::clone(&next);
        let dispatch = Arc::clone(&dispatch);
        let tx = tx.clone();
        let tmp = tmp.clone();
        workers.push(
            thread::Builder::new()
                .stack_size(1 << 20)
                .spawn(move || {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(kernel) = dispatch.get(index) else {
                            break;
                        };
                        let name = kernel.name;
                        let count = measure(kernel, &report_path(&tmp, name));
                        tx.send((index, name, count))
                            .expect("the result channel stays open");
                    }
                })
                .expect("the measurement thread spawns"),
        );
    }
    drop(tx);
    let mut results = rx.iter().collect::<Vec<_>>();
    for worker in workers {
        worker.join().expect("the measurement thread joins");
    }
    results.sort_by_key(|(index, ..)| *index);
    assert!(
        results.len() == dispatch.len(),
        "pin_bake: {} of {} kernels answered",
        results.len(),
        dispatch.len()
    );
    for (_, name, _) in &results {
        let _ = std::fs::remove_file(report_path(&tmp, name));
    }
    // the tier-2 row's sanity: the compiled page must engage — a child
    // that measured at or above the interpreted tier's count measured
    // the degradation, not the compiled dispatch
    let summary = |name: &str| {
        results.iter().find_map(|(_, n, count)| {
            (*n == name).then(|| *count.as_ref().expect("the kernel answered"))
        })
    };
    if let (Some(compiled), Some(interpreted)) = (
        summary("kernel_vm::seam::seam_dispatch_tier2"),
        summary("scalar_loop::scalar_loop::scalar_dispatch"),
    ) {
        assert!(
            compiled < interpreted,
            "the tier-2 row measured {compiled} Ir at or above the interpreted tier's              {interpreted} Ir: the compiled page did not engage"
        );
    }
    let _ = std::fs::remove_dir(&tmp);
    if record {
        eprintln!(
            "pin_bake: {} kernels measured; the committed table has {} pins",
            results.len(),
            PINS.len()
        );
        eprintln!("pin_bake: the tree-verified pin table:");
        for (_, name, count) in &results {
            let count = count.as_ref().unwrap_or_else(|e| panic!("{name}: {e}"));
            eprintln!("    (\"{name}\", {count}),");
        }
        return;
    }
    let mut failures = Vec::new();
    for (_, name, count) in &results {
        let count = count.as_ref().unwrap_or_else(|e| panic!("{name}: {e}"));
        let recorded = PINS
            .iter()
            .find(|(pin, _)| pin == name)
            .unwrap_or_else(|| panic!("the pin table lost {name}"))
            .1;
        let drift = (*count as f64 - recorded as f64) / recorded as f64;
        if drift.abs() > band_of(name) {
            failures.push(format!(
                "{name}: measured {count} Ir, pinned {recorded} Ir, drift {:+.2}% past the band",
                drift * 100.0
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "pin-bake divergences: {}\nre-baseline with PIN_BAKE_RECORD=1 under the gate's Linux \
         toolchain and update PINS in the same commit that changed the codegen",
        failures.join("; ")
    );
}
