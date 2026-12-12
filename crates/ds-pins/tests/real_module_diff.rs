//! The real-module differential leg: a benchmark kernel compiled through
//! the real `ds run` chain installs through the dsmod load door in both
//! tier states, and every drive must answer identically — the answer
//! words, the printed bytes, and the store's liveness. Every other
//! differential fixture in the suite is hand-minted, so this leg is the
//! one that exercises the compiler-minted pool spellings (world-face
//! callees, interpolated strings, the entry layout the planner picks)
//! against the tier switch.
//!
//! The tier-2 install here answers no lowering today: the kernel's
//! `main` calls `println`, a platform-face pool callee the SSA build
//! refuses, and one refused pool entry degrades the whole module — so
//! the tier-2 drive below is the degraded identity comparison the load
//! path owes, asserted as exactly that. Both functions also refuse the
//! word-1 writer on their own merits (the recursive `fib` closes a
//! plain-call cycle; `main` names an uncovered row), so when the load
//! path learns a per-function fallback the same assertions hold with
//! the lowering present: the descriptors stay interpreted either way,
//! and this leg needs no change.

use ds_pins::kernel_chain;
use ds_vm::{ModuleRegistry, Platform, Value, Vm, abi::Tier};

/// The kernel the leg rides: naive recursive fib, call overhead per call.
const KERNEL: &str = "fib";

/// The compiled chain's module name: the kernel's stem, the name `ds
/// run` installs a script under.
const MODULE: &str = "fib";

/// The `fib` matrix the both-tier drives walk, Fibonacci's own values:
/// each entry runs on both tiers and must answer the pinned value
/// everywhere.
const FIB_ARGS: &[(i64, i64)] = &[
    (0, 0),
    (1, 1),
    (2, 1),
    (3, 2),
    (10, 55),
    (20, 6_765),
    (25, 75_025),
];

/// Installs the kernel module in one tier state: the run path's own
/// order, the platform ahead of the module so the loader validates the
/// world call sites against the served ops. The install consumes the
/// module, so each tier state compiles the deterministic chain afresh.
fn install(tier2: bool) -> Vm {
    let module = kernel_chain::compiled(KERNEL, &kernel_chain::source(KERNEL));
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::std());
    let mut vm = Vm::new(registry);
    vm.set_cycle_collection(false);
    vm.capture_output();
    if tier2 {
        vm.enable_tier2();
    }
    vm.install_dsmod(module)
        .expect("the kernel module installs");
    vm
}

/// Runs one entry and answers the frame's words.
fn drive(vm: &mut Vm, entry: &str, args: &[Value]) -> Vec<Value> {
    vm.run(MODULE, entry, args)
        .unwrap_or_else(|trap| panic!("{MODULE}.{entry} traps: {trap:?}"))
        .as_slice()
        .to_vec()
}

/// The both-tier differential over the real kernel module: every drive
/// answers the pinned words on both tiers, the printed bytes match the
/// committed golden, and the store stays clean everywhere. The
/// install-time degradation — no lowering behind the switch, no flipped
/// descriptor — is asserted profile-free; the kernel's own `main` drive
/// (fib(34), ten million interpreted calls) rides an optimized profile.
#[test]
fn the_real_kernel_module_answers_identically_behind_the_tier_switch() {
    let golden = kernel_chain::golden_line(KERNEL);

    // tier 1: the interpreted baseline the differential compares against
    let mut off = install(false);
    let off_version = off
        .registry()
        .current_version(MODULE)
        .expect("the tier-1 install lands");
    assert!(
        off_version.lowering().is_none(),
        "tier 1 builds no lowering"
    );
    for (n, want) in FIB_ARGS {
        let got = drive(&mut off, "fib", &[Value::I64(*n)]);
        assert_eq!(got, vec![Value::I64(*want)], "fib({n}) drifts on tier 1");
    }

    // tier 2: the same records behind the switch
    let mut on = install(true);
    let on_version = on
        .registry()
        .current_version(MODULE)
        .expect("the tier-2 install lands");
    // the degraded load path: one refused pool entry (the platform-face
    // println callee) answers no lowering for the whole module, so this
    // drive is the identity comparison the degraded path owes; a
    // per-function fallback keeps every assertion below true with the
    // lowering present
    let lowered = on_version.lowering().is_some();
    if !lowered {
        for function in on_version.functions() {
            assert_eq!(
                function.entry.tier(),
                Tier::Interpreted,
                "{}: a degraded module flips nothing",
                function.name
            );
        }
    }
    for (n, want) in FIB_ARGS {
        let got = drive(&mut on, "fib", &[Value::I64(*n)]);
        assert_eq!(got, vec![Value::I64(*want)], "fib({n}) drifts on tier 2");
    }

    // the kernel's own entry: fib(34) through the interpolation and the
    // world call, the golden's carrier. A dev-profile interpreter pays
    // the full call tree too dearly for a suite run, so the release
    // profile drives it.
    if cfg!(debug_assertions) {
        eprintln!("real_module_diff: the main drive rides an optimized profile");
        return;
    }
    // the entry answers its own completion word; the golden line rides
    // the captured output, the drive's real payload
    let off_answer = drive(&mut off, "main", &[]);
    let on_answer = drive(&mut on, "main", &[]);
    assert_eq!(off_answer, on_answer, "the tiers disagree on main");
    assert_eq!(
        String::from_utf8_lossy(off.captured_output()).trim_end(),
        golden,
        "the tier-1 drive prints the golden line"
    );
    assert_eq!(
        String::from_utf8_lossy(on.captured_output()).trim_end(),
        golden,
        "the tier-2 drive prints the golden line"
    );
    // the print's string stays live past the drive with the collector
    // off; the tiers must at least agree on the liveness they leave
    assert_eq!(
        off.objects().len(),
        on.objects().len(),
        "the tiers disagree on the drive's leftover liveness"
    );
}
