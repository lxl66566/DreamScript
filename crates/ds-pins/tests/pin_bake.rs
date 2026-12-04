//! The pin-bake harness: a nextest-runnable bake of the gungraun pins.
//! The nine pinned kernels live in four `benches/` files and run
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
//! Callgrind's simulation holds it exact run to run. Cross-build
//! jitter of identical source measured in single-digit Ir, while the
//! drifts the pins exist to catch (an enum widening flipping an
//! inlining decision, a dispatch arm re-lowering its neighbors) move
//! whole percents — the 0.1% band sits an order below the smallest
//! real signal and orders above the noise floor. The children run one
//! per core at most ([`JOBS_ENV`] overrides), so a two-core runner
//! pays the kernels in waves instead of nine simulated processes
//! contending for its cores.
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

#[path = "../benches/loop_claims.rs"]
// the gungraun registration mains are dead in this binary; the drive
// fns below are the harness's entry
#[allow(dead_code)]
mod loop_claims_bench;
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

use ds_vm::Value;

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
/// flight, so a runner packs the nine simulations into waves instead of
/// nine processes contending for its cores. Unset means one per core.
const JOBS_ENV: &str = "PIN_BAKE_JOBS";

/// The pin tolerance as a fraction of the recorded count.
const TOLERANCE: f64 = 0.001;

/// One kernel: its pin-table name (the gungraun bench path it mirrors)
/// and the drive function the child executes.
struct Kernel {
    name: &'static str,
    drive: fn() -> Value,
}

const KERNELS: &[Kernel] = &[
    Kernel {
        name: "scalar_loop::scalar_loop::scalar_dispatch",
        drive: || scalar_loop_bench::drive(),
    },
    Kernel {
        name: "strcat_temp::strcat_temp::serving_cats",
        drive: || strcat_temp_bench::drive(true),
    },
    Kernel {
        name: "strcat_temp::strcat_temp::claiming_cats",
        drive: || strcat_temp_bench::drive(false),
    },
    Kernel {
        name: "string_temp::string_temp::borrowing_loads",
        drive: || string_temp_bench::drive(true),
    },
    Kernel {
        name: "string_temp::string_temp::claiming_loads",
        drive: || string_temp_bench::drive(false),
    },
    Kernel {
        name: "loop_claims::loop_claims::reset_held_to_overwrite",
        drive: || loop_claims_bench::drive(false, false),
    },
    Kernel {
        name: "loop_claims::loop_claims::reset_released_at_use",
        drive: || loop_claims_bench::drive(false, true),
    },
    Kernel {
        name: "loop_claims::loop_claims::rebuild_held_to_overwrite",
        drive: || loop_claims_bench::drive(true, false),
    },
    Kernel {
        name: "loop_claims::loop_claims::rebuild_released_at_use",
        drive: || loop_claims_bench::drive(true, true),
    },
];

/// The committed pin table: the whole-process Callgrind Ir of each
/// kernel's 5M-iteration drive under the harness's own test binary,
/// recorded by `PIN_BAKE_RECORD=1` on the committed tree. Every
/// [`KERNELS`] entry must appear here exactly once — a kernel without
/// a pin or a pin without a kernel fails the gate.
const PINS: &[(&str, u64)] = &[
    ("scalar_loop::scalar_loop::scalar_dispatch", 4_993_568_629),
    ("strcat_temp::strcat_temp::serving_cats", 7_581_058_581),
    ("strcat_temp::strcat_temp::claiming_cats", 14_286_059_175),
    ("string_temp::string_temp::borrowing_loads", 3_901_054_187),
    ("string_temp::string_temp::claiming_loads", 17_446_051_959),
    (
        "loop_claims::loop_claims::reset_held_to_overwrite",
        4_116_052_406,
    ),
    (
        "loop_claims::loop_claims::reset_released_at_use",
        9_111_052_390,
    ),
    (
        "loop_claims::loop_claims::rebuild_held_to_overwrite",
        10_446_059_644,
    ),
    (
        "loop_claims::loop_claims::rebuild_released_at_use",
        10_446_058_599,
    ),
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

/// One measured kernel: Callgrind's summary Ir of the child run.
fn measure(name: &str, out_file: &Path) -> Result<u64, String> {
    let exe = std::env::current_exe().expect("the test binary knows its own path");
    let output = Command::new("valgrind")
        .arg("--tool=callgrind")
        .arg("--cache-sim=no")
        .arg(format!("--callgrind-out-file={}", out_file.display()))
        .env(CHILD_ENV, name)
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
    if Command::new("valgrind").arg("--version").output().is_err() {
        assert!(
            !require,
            "pin_bake: the required measurement has no valgrind"
        );
        eprintln!("pin_bake: skipped, no valgrind on this host");
        return;
    }
    let record = std::env::var_os(RECORD_ENV).is_some();
    let tmp = std::env::temp_dir().join(format!("pin_bake-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("the measurement dir creates");
    let jobs = jobs();
    // one child per job, each taking the next unclaimed kernel: the runner's
    // cores bound the simulations in flight instead of nine contending for
    // them, and the answers are read back in kernel order whatever order
    // the children finish in
    let next = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel();
    let mut workers = Vec::with_capacity(jobs);
    for _ in 0..jobs {
        let next = Arc::clone(&next);
        let tx = tx.clone();
        let tmp = tmp.clone();
        workers.push(
            thread::Builder::new()
                .stack_size(1 << 20)
                .spawn(move || {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(kernel) = KERNELS.get(index) else {
                            break;
                        };
                        let name = kernel.name;
                        let count = measure(name, &report_path(&tmp, name));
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
        results.len() == KERNELS.len(),
        "pin_bake: {} of {} kernels answered",
        results.len(),
        KERNELS.len()
    );
    for (_, name, _) in &results {
        let _ = std::fs::remove_file(report_path(&tmp, name));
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
        if drift.abs() > TOLERANCE {
            failures.push(format!(
                "{name}: measured {count} Ir, pinned {recorded} Ir, drift {:+.2}% past the band",
                drift * 100.0
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "pin-bake divergences: {}\nre-baseline with PIN_BAKE_RECORD=1 and update PINS in the same \
         commit that changed the codegen",
        failures.join("; ")
    );
}
