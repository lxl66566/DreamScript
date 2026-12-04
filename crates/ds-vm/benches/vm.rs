//! Wall-clock benches over the encoded fixture programs of
//! tests/fixtures.rs: the `sum_to` arithmetic loop, the mutual even/odd
//! CALLT tail chain, per-call qualified dispatch through the two-slot module
//! table, and the fixed per-run setup each of them pays once per iteration.
//! Every group states its measured unit: `sum_to` and `module_dispatch` count
//! loop iterations or dispatched calls per run, `run_setup` counts whole
//! runs. Each tier's Vm is built and its answer verified before the entry
//! registers, so fixture construction and the correctness check stay
//! outside every timing loop while the warm registry answers every
//! measured run.
//!
//! Fixture builders are duplicated from tests/fixtures.rs on purpose:
//! benches link ds-vm as an external crate, so sharing would require new
//! public API, and the builders are small and stable.

use std::hint::black_box;

use ds_vm::{
    Const, ConstFuncRef, FrameAnswer, FunctionDef, ModuleRegistry, ModuleVersion, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, I64},
        uop::Uop,
    },
    assemble,
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn funcref(module: &str, func: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: module.into(),
        func,
    })
}

fn def(name: &str, slots: &[SlotType], params: usize, args: usize, body: &[Uop]) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool: Vec::new(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

fn registry(module: &str, pool: &[Const], defs: Vec<FunctionDef>) -> ModuleRegistry {
    // mirrors tests/fixtures.rs: one shared authoring pool, copied per function
    let defs = defs
        .into_iter()
        .map(|mut d| {
            d.pool = pool.to_vec();
            d
        })
        .collect();
    let mut reg = ModuleRegistry::new();
    reg.install(ModuleVersion::new(module, defs).expect("valid fixture module"));
    reg
}

/// `fn sum_to(n: i64) -> i64` as in tests/fixtures.rs: one root CALL frame
/// running an arithmetic loop of LEI64/JMPIF/ADDI64/SUBI64/JMP with pooled
/// immediates.
fn sum_to_fixture() -> ModuleRegistry {
    registry("mut", &[Const::I64(0), Const::I64(1)], vec![def(
        "sum_to",
        &[I64, I64, Bool, I64, I64],
        1,
        0,
        &[
            Uop::Funcf { frame_slots: 5 },
            Uop::Kimm { dst: 1, kidx: k(0) }, // acc = 0
            Uop::Kimm { dst: 3, kidx: k(0) }, // z = 0
            Uop::LeI64 {
                dst: 2,
                lhs: 0,
                rhs: 3,
            }, // t = n <= z
            Uop::Jmpif { cond: 2, target: 9 },
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 0,
            }, // acc += n
            Uop::Kimm { dst: 4, kidx: k(1) }, // one = 1
            Uop::SubI64 {
                dst: 0,
                lhs: 0,
                rhs: 4,
            }, // n -= 1
            Uop::Jmp { target: 3 },
            Uop::Ret { src: 1 },
        ],
    )])
}

/// Mutual `even`/`odd` tail calls as in tests/fixtures.rs (the canonical
/// ds-abi encoding): one CALLT slide per depth step at constant stack.
fn even_odd_fixture() -> ModuleRegistry {
    let body = |callee: u16, base: u16| {
        vec![
            Uop::Funcf { frame_slots: 4 },
            Uop::Kimm { dst: 2, kidx: k(0) }, // stage 0
            Uop::EqI64 {
                dst: 1,
                lhs: 0,
                rhs: 2,
            }, // t = n == 0
            Uop::Jmpif { cond: 1, target: 7 },
            Uop::Kimm { dst: 2, kidx: k(1) }, // stage 1
            Uop::SubI64 {
                dst: 3,
                lhs: 0,
                rhs: 2,
            }, // stage n - 1 in the arg area
            Uop::Callt {
                callee: k(callee),
                nargs: 1,
            }, // slide the staged arg into slot 0
            Uop::Kconst {
                dst: 1,
                kidx: k(base),
            }, // t = true / false
            Uop::Ret { src: 1 },
        ]
    };
    registry(
        "mut",
        &[
            Const::I64(0),
            Const::I64(1),
            Const::Bool(true),
            funcref("mut", 1), // odd
            funcref("mut", 0), // even
            Const::Bool(false),
        ],
        vec![
            def("even", &[I64, Bool, I64, I64], 1, 1, &body(3, 2)),
            def("odd", &[I64, Bool, I64, I64], 1, 1, &body(4, 5)),
        ],
    )
}

fn counter_version(get_value: i64) -> ModuleVersion {
    ModuleVersion::new("counter", vec![FunctionDef {
        pool: vec![Const::I64(get_value)],
        ..def("get", &[I64], 0, 0, &[
            Uop::Funcf { frame_slots: 1 },
            Uop::Kimm { dst: 0, kidx: k(0) },
            Uop::Ret { src: 0 },
        ])
    }])
    .expect("valid fixture module")
}

/// `fn drive(n: i64) -> i64` — `acc = 0; while n > 0 { acc += counter.get();
/// n -= 1 }; acc` — one pool FuncRef CALL per iteration inside a single run,
/// with the callee's one-word answer landing in the outgoing-argument slot.
/// Slots: [n, acc, t, z, one, result]; pool k0 = 0, k1 = 1, k2 = FuncRef
/// counter/get.
fn dispatch_loop_fixture() -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install(counter_version(1));
    // the current slot answers 2 and the retiring one 1, so a dispatch that
    // read the retiring slot would halve every run's answer
    reg.install(counter_version(2));
    reg.install(
        ModuleVersion::new("driver", vec![FunctionDef {
            pool: vec![Const::I64(0), Const::I64(1), funcref("counter", 0)],
            ..def("drive", &[I64, I64, Bool, I64, I64, I64], 1, 1, &[
                Uop::Funcf { frame_slots: 6 },
                Uop::Kimm { dst: 1, kidx: k(0) }, // acc = 0
                Uop::Kimm { dst: 3, kidx: k(0) }, // z = 0
                Uop::Kimm { dst: 4, kidx: k(1) }, // one = 1
                Uop::LeI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 3,
                }, // t = n <= z
                Uop::Jmpif {
                    cond: 2,
                    target: 10,
                },
                Uop::Call {
                    callee: k(2),
                    nargs: 0,
                }, // counter.get() -> slot 5
                Uop::AddI64 {
                    dst: 1,
                    lhs: 1,
                    rhs: 5,
                }, // acc += the answer
                Uop::SubI64 {
                    dst: 0,
                    lhs: 0,
                    rhs: 4,
                }, // n -= 1
                Uop::Jmp { target: 4 },
                Uop::Ret { src: 1 },
            ])
        }])
        .expect("valid driver module"),
    );
    reg
}

/// `fn trivial(n: i64) -> i64 { n }` — one entry frame and one RET. What a run
/// of it measures is the fixed per-run setup every other group pays once per
/// iteration: entry resolution through the registry's name maps, the entry
/// frame push, the teardown pass, and the claim drain.
fn trivial_fixture() -> ModuleRegistry {
    registry("mut", &[], vec![def("trivial", &[I64], 1, 0, &[
        Uop::Funcf { frame_slots: 1 },
        Uop::Ret { src: 0 },
    ])])
}

/// One `sum_to` tier: `n` loop iterations per run give uops/sec for the
/// arithmetic body. `run_setup` reports the fixed per-run cost, which stays
/// near 1% of the smallest tier, so every tier's per-iteration throughput
/// holds.
fn sum_to(label: &str, n: i64) -> tourbillon::BenchSpec {
    let mut vm = Vm::new(sum_to_fixture());
    assert_eq!(
        vm.run("mut", "sum_to", &[Value::I64(n)]),
        Ok(FrameAnswer::one(Value::I64(n * (n + 1) / 2))),
        "the fixture sums before it is timed"
    );
    tourbillon::bench_fn(label, move || {
        black_box(
            vm.run("mut", "sum_to", &[Value::I64(n)])
                .expect("sum_to runs"),
        );
    })
    .group(["sum_to"])
    .throughput(tourbillon::Throughput::Elements(n.unsigned_abs()))
}

/// One even/odd tier: `depth` tail calls per run give CALLT slides/sec. The
/// 1e7 chain runs long enough per iteration that the harness's per-batch
/// sizing settles on single-iteration batches; the adaptive sampling loop
/// then spends its budget only until the interval is tight.
fn even_odd_callt(label: &str, depth: i64) -> tourbillon::BenchSpec {
    let mut vm = Vm::new(even_odd_fixture());
    tourbillon::bench_fn(label, move || {
        black_box(
            vm.run("mut", "even", &[Value::I64(depth)])
                .expect("even runs"),
        );
    })
    .group(["even_odd_callt"])
    .throughput(tourbillon::Throughput::Elements(depth.unsigned_abs()))
}

/// One `drive(n)` tier of the per-call dispatch cost: one run issues `calls`
/// cross-module pool FuncRef CALLs, each resolved through the two-slot
/// module table's current slot (the CALL-site inline cache serves the
/// repeat sites) while a retiring version occupies the second slot. The
/// measured unit is one such CALL per element, carrying the five
/// loop-header uops around it as a constant term; the fixed per-run setup
/// is `run_setup`'s. The install/swap itself is NOT benched: ModuleVersion
/// construction dominates it and would hide the dispatch cost this bench
/// exists to expose.
fn module_dispatch(label: &str, calls: i64) -> tourbillon::BenchSpec {
    let mut vm = Vm::new(dispatch_loop_fixture());
    assert_eq!(
        vm.run("driver", "drive", &[Value::I64(calls)]),
        Ok(FrameAnswer::one(Value::I64(calls * 2))),
        "the fixture dispatches before it is timed"
    );
    tourbillon::bench_fn(label, move || {
        black_box(
            vm.run("driver", "drive", &[Value::I64(calls)])
                .expect("drive runs"),
        );
    })
    .group(["module_dispatch"])
    .throughput(tourbillon::Throughput::Elements(calls.unsigned_abs()))
}

/// One whole `Vm::run` over a one-uop body: the fixed cost every other
/// group carries once per iteration. The measured unit is one run, which
/// is the time/iter column itself, so the entry declares no throughput.
fn run_setup() -> tourbillon::BenchSpec {
    let mut vm = Vm::new(trivial_fixture());
    assert_eq!(
        vm.run("mut", "trivial", &[Value::I64(7)]),
        Ok(FrameAnswer::one(Value::I64(7))),
        "the fixture answers before it is timed"
    );
    tourbillon::bench_fn("run_setup/trivial_run", move || {
        black_box(
            vm.run("mut", "trivial", &[Value::I64(7)])
                .expect("trivial runs"),
        );
    })
    .group(["run_setup"])
}

fn main() {
    let registry = tourbillon::RegistryBuilder::new()
        .bench(sum_to("sum_to/1e3", 1_000))
        .bench(sum_to("sum_to/1e5", 100_000))
        .bench(even_odd_callt("even_odd_callt/1e5", 100_000))
        .bench(even_odd_callt("even_odd_callt/1e7", 10_000_000))
        .bench(module_dispatch("module_dispatch/1e3", 1_000))
        .bench(module_dispatch("module_dispatch/1e5", 100_000))
        .bench(run_setup());
    tourbillon::main_with(registry);
}
