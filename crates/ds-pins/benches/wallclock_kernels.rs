//! Gungraun instruction-count pins over the wallclock suite's
//! biggest-C-gap kernels: `fib` (naive recursion, call dispatch per
//! call), `combinators` (CALLG hosted reentry per element per round),
//! and `records` (the checked span channel per read pass) — the three
//! kernels the cross-language table measures at one to two orders of C,
//! whose only standing guard was the informational wallclock gate. Each
//! kernel runs its real source through the `ds run` chain (the setup
//! argument, uncounted) and drives `main` to the committed golden line,
//! the same discipline the other kernels' drives apply; the compile
//! sits in the bench ids' setup arguments, which Callgrind does not
//! count, so the measured half is the install, the run, and the golden
//! check alone.
//!
//! Reproduce: `cargo bench -p ds-pins --bench wallclock_kernels`; the
//! committed counts live in `tests/pin_bake.rs`'s table, recorded by
//! that harness (its tree-verified numbers are the baseline, the bake
//! asserts them on every gate run).

// the attribute macro's expansion carries qualified std paths, which the
// workspace's unused_qualifications lint otherwise rejects
#![allow(unused_qualifications)]

use std::hint::black_box;

use ds_mod::Module;
use ds_pins::kernel_chain;
use ds_vm::{ModuleRegistry, Platform, Value, Vm};
use gungraun::prelude::*;

/// Builds one kernel's module through the real chain: the setup half.
fn kernel_module(kernel: &str) -> Module {
    kernel_chain::compiled(kernel, &kernel_chain::source(kernel))
}

/// The measured half: install through the run path's own order (the
/// platform ahead of the module, so the loader validates the world call
/// sites), run `main` under the captured output, and require the
/// committed golden byte-for-byte — the kernel's identity. The print's
/// string stays live past the drive with the collector off, so there is
/// no clean-store assert here; the golden is the check. The drive
/// answers the output's length as the token black_box keeps alive.
fn measured(module: Module, golden: &str) -> Value {
    let name = module.name().to_owned();
    let mut registry = ModuleRegistry::new();
    registry.install_platform(Platform::std());
    // the collector's allocation-side gate reads one word per alloc; the
    // pin kernels opt out so the committed Ir tables stay deterministic
    let mut vm = Vm::new(registry);
    vm.set_cycle_collection(false);
    vm.install_dsmod(module)
        .expect("the kernel module installs");
    vm.capture_output();
    let _answer = vm.run(&name, "main", &[]).expect("the kernel runs");
    let output = String::from_utf8_lossy(vm.captured_output()).into_owned();
    assert_eq!(
        output.trim_end(),
        golden,
        "the kernel's result drifted from the committed golden"
    );
    Value::I64(i64::try_from(output.len()).expect("the output length fits"))
}

/// The bake's child half: the whole drive for one kernel stem — the
/// chain compile included, the child process counting it the way it
/// counts every other fixture build.
#[allow(dead_code)]
pub(crate) fn drive(kernel: &'static str) -> Value {
    let module = kernel_module(kernel);
    let golden = kernel_chain::golden_line(kernel);
    measured(module, &golden)
}

#[library_benchmark]
#[bench::fib(kernel_module("fib"), kernel_chain::golden_line("fib"))]
fn fib(module: Module, golden: String) -> Value {
    black_box(measured(module, &golden))
}

#[library_benchmark]
#[bench::combinators(kernel_module("combinators"), kernel_chain::golden_line("combinators"))]
fn combinators(module: Module, golden: String) -> Value {
    black_box(measured(module, &golden))
}

#[library_benchmark]
#[bench::records(kernel_module("records"), kernel_chain::golden_line("records"))]
fn records(module: Module, golden: String) -> Value {
    black_box(measured(module, &golden))
}

library_benchmark_group!(
    name = wallclock_kernels,
    benchmarks = [fib, combinators, records]
);

main!(library_benchmark_groups = wallclock_kernels);
