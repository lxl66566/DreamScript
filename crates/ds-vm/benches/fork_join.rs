//! The fork-join scheduler backend measurement: the parked-CALLG
//! slice's own per-child fork overhead — one spawned child plus the
//! interlock drive's join per element, the whole sequential single-thread
//! cost — against the candidate parallel backends' per-element dispatch
//! overhead over the same trivial element body: youpipe's fused scoped
//! pipeline and std's scoped threads (the naive bracket of any
//! hand-rolled work-stealing pool's spawn/steal/wakeup floor), plus the
//! landed worker pool's own pairs — the trivial-slice pair pricing the
//! pool's per-child ownership transfer on trivial bodies (a small cost
//! that lands near the pair's noise band, so the pair forces both rigor
//! overrides the cost-adaptive defaults would drop there), and the
//! heavy pair where the pool's parallelism pays (the
//! acceptance witness: real speedup with byte-identical answers). These
//! numbers are the backend decision's reproducible record:
//! per-child and per-element costs are the totals' difference over the
//! 64-element span, and each pair's interleaved ratio is the drift-free
//! form of that difference.

use std::hint::black_box;

use ds_vm::{
    Const, ConstFuncRef, FunctionDef, ModuleRegistry, ModuleVersion, Vm,
    abi::{BuiltinInstance, ConstIdx, FrameLayout, SlotType, SlotType::Raw, uop::Uop},
    assemble,
    native::{BUILTIN_LIST_NEW, BUILTIN_LIST_PUSH, BUILTIN_PAR_MAP},
};

/// The elements one measurement run forks over.
const ELEMENTS: u32 = 64;

/// The heavy element body's iteration count: sized so one element runs
/// well past the pool's per-child transfer cost (~200k dispatched uops),
/// making the heavy pair's delta a parallelism measurement, not a
/// dispatch-overhead one.
const HEAVY_ITERATIONS: i64 = 20_000;

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "builtin".into(),
        func: index,
    })
}

/// `(x: i64) -> i64`: the trivial element body (the backend's dispatch
/// overhead, not the child's work, is the measured cost).
fn passthrough_def() -> FunctionDef {
    FunctionDef {
        name: "pass".into(),
        layout: FrameLayout::new(vec![SlotType::I64], 1, 0).expect("valid fixture layout"),
        pool: vec![],
        code: assemble(&[Uop::Funcf { frame_slots: 1 }, Uop::Ret { src: 0 }])
            .expect("fixture body encodes"),
    }
}

/// `(x: i64) -> i64`: the heavy element body — `HEAVY_ITERATIONS` loop
/// turns of `acc = (acc + i) * x`, the loop carried through taken
/// backward branches (the same shape any lowered loop produces).
fn heavy_def() -> FunctionDef {
    FunctionDef {
        name: "heavy".into(),
        layout: FrameLayout::new(
            vec![
                SlotType::I64,
                SlotType::I64,
                SlotType::I64,
                SlotType::Bool,
                SlotType::I64,
                SlotType::I64,
            ],
            1,
            0,
        )
        .expect("valid fixture layout"),
        pool: vec![Const::I64(0), Const::I64(1), Const::I64(HEAVY_ITERATIONS)],
        code: assemble(&[
            Uop::Funcf { frame_slots: 6 },    // pc0
            Uop::Kimm { dst: 1, kidx: k(0) }, // pc1  acc = 0
            Uop::Kimm { dst: 2, kidx: k(0) }, // pc2  i = 0
            Uop::Kimm { dst: 4, kidx: k(2) }, // pc3  N
            Uop::Kimm { dst: 5, kidx: k(1) }, // pc4  one
            Uop::LtI64 {
                dst: 3,
                lhs: 2,
                rhs: 4,
            }, // pc5  i < N
            Uop::JmpifNot {
                cond: 3,
                target: 11,
            }, // pc6
            Uop::WrapAddI64 {
                dst: 1,
                lhs: 1,
                rhs: 2,
            }, // pc7  acc +%= i
            Uop::WrapMulI64 {
                dst: 1,
                lhs: 1,
                rhs: 0,
            }, // pc8  acc *%= x
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            }, // pc9  i += 1
            Uop::Jmp { target: 5 },           // pc10 the back edge
            Uop::Ret { src: 1 },              // pc11
        ])
        .expect("fixture body encodes"),
    }
}

/// `() -> i64 Ref`: `par_map` over `elems` i64s through the `callable`
/// function; the result list's word answers, nothing else runs.
fn par_main_def(name: &str, elems: &[i64], callable: u32) -> FunctionDef {
    let mut pool = vec![
        builtin(BUILTIN_LIST_NEW),
        builtin(BUILTIN_LIST_PUSH),
        builtin(BUILTIN_PAR_MAP),
        Const::FuncRef(ConstFuncRef::Named {
            module: "bm".into(),
            func: callable,
        }),
        Const::I64(BuiltinInstance::List as i64),
    ];
    let word_at = |pool: &mut Vec<Const>, word: i64| {
        pool.push(Const::I64(word));
        k(u16::try_from(pool.len() - 1).expect("pool index fits u16"))
    };
    let mut body = vec![Uop::Funcf { frame_slots: 9 }];
    body.push(Uop::Call {
        callee: k(0),
        nargs: 0,
    });
    body.push(Uop::Mov { dst: 0, src: 5 }); // the fresh list
    for &elem in elems {
        let word = word_at(&mut pool, elem);
        body.push(Uop::Mov { dst: 5, src: 0 });
        body.push(Uop::Kimm { dst: 6, kidx: word });
        body.push(Uop::Call {
            callee: k(1),
            nargs: 2,
        });
    }
    body.push(Uop::Mov { dst: 5, src: 0 });
    body.push(Uop::Kconst { dst: 6, kidx: k(3) });
    body.push(Uop::Kimm { dst: 7, kidx: k(4) });
    body.push(Uop::Kimm { dst: 8, kidx: k(4) });
    body.push(Uop::Callg {
        callee: k(2),
        nargs: 2,
    });
    body.push(Uop::Mov { dst: 1, src: 5 });
    body.push(Uop::Ret { src: 1 });
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(
            vec![SlotType::Ref, Raw, Raw, Raw, Raw, Raw, Raw, Raw, Raw],
            0,
            4,
        )
        .expect("valid fixture layout"),
        pool,
        code: assemble(&body).expect("fixture body encodes"),
    }
}

fn fork_registry(elems: &[i64]) -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("bm", vec![
            par_main_def("main", elems, 3),
            par_main_def("main_heavy", elems, 4),
            par_main_def("main_empty", &[], 3),
            passthrough_def(),
            heavy_def(),
        ])
        .expect("valid bench module"),
    );
    reg
}

fn main() {
    let elems: Vec<i64> = (1..=ELEMENTS).map(i64::from).collect();
    // the empty slice's floor: the slice pair's arms both fork over the
    // 64 elements, so the 0-child run isolates the parked-slice floor the
    // 64-child arms sit on
    let mut empty_vm = Vm::new(fork_registry(&elems));
    let registry = tourbillon::RegistryBuilder::new()
        .bench(
            tourbillon::bench_fn("fork_join_backend/vm_slice_0_children", move || {
                black_box(
                    empty_vm
                        .run("bm", "main_empty", &[])
                        .expect("the empty slice lands"),
                );
            })
            .group(["fork_join_backend"]),
        )
        .bench(
            tourbillon::bench_fn("fork_join_backend/youpipe_pipe_64", || {
                black_box(youpipe::scope(|s| {
                    s.pipe(1..=ELEMENTS as usize).map(|x: usize| x + 1).count()
                }));
            })
            .group(["fork_join_backend"]),
        )
        .bench(
            tourbillon::bench_fn("fork_join_backend/std_scoped_threads_64", || {
                black_box(std::thread::scope(|scope| {
                    let handles: Vec<_> = (1..=ELEMENTS)
                        .map(|x| scope.spawn(move || u64::from(x) + 1))
                        .collect();
                    let mut total = 0u64;
                    for handle in handles {
                        total = total.wrapping_add(handle.join().expect("the thread answers"));
                    }
                    total
                }));
            })
            .group(["fork_join_backend"]),
        )
        .ab_pair(slice_pair(elems.clone()))
        .ab_pair(heavy_pair(elems));
    tourbillon::main_with(registry);
}

/// The trivial-slice pair: the plain slice against the pooled slice over
/// the same 64 passthrough children. The pool's per-child ownership
/// transfer is expected to lose on trivial bodies, so the plain slice is
/// the candidate — the expected verdict reads `improved`, and a
/// `regressed` verdict stays reserved for a real backend regression. Each
/// factory builds its own Vm per measurement draw, untimed, so every draw
/// starts from fresh fork state over the same shared elements (the
/// registry builder is deterministic, and `ModuleRegistry` carries no
/// `Clone`, so each draw rebuilds identical fixture bytes instead of
/// sharing one). The pair body sits in the microsecond band, where the
/// cost-adaptive confirmation would skip and a single unconfirmed draw
/// can read `regressed` on placement luck, so `.confirm_draws(1)` forces
/// the fresh-process redraw that keeps the verdict stable.
fn slice_pair(elems: Vec<i64>) -> tourbillon::AbPairSpec {
    tourbillon::ab_pair_state(
        "fork_join_backend/slice_64_children",
        move || elems,
        |elems| {
            let mut vm = Vm::new(fork_registry(&elems));
            Box::new(move || {
                black_box(vm.run("bm", "main", &[]).expect("the slice join lands"));
            })
        },
        |elems| {
            let mut vm = Vm::new(fork_registry(&elems));
            vm.enable_fork_pool();
            Box::new(move || {
                black_box(vm.run("bm", "main", &[]).expect("the pooled join lands"));
            })
        },
    )
    .with_arm_names("slice", "pool")
    .group(["fork_join_backend"])
    // the pair's effect sits near the noise band and moves with the
    // binary's link layout across rebuilds (a confirmed +0.2% on one
    // build read -2.6% on the next), so both rigor overrides apply:
    // the layout sweep samples the placement component the
    // cheap-and-micro default would drop, and the confirmation redraw
    // checks the verdict in fresh processes
    .layout_copies(4)
    .confirm_draws(1)
}

/// The heavy pair — the acceptance witness: the pooled backend against the
/// sequential slice over element bodies sized past the pool's per-child
/// transfer cost, so the interleaved ratio is the parallelism itself and
/// a pool that loses it reads as a regression.
fn heavy_pair(elems: Vec<i64>) -> tourbillon::AbPairSpec {
    tourbillon::ab_pair_state(
        "fork_join_backend/heavy_64_children",
        move || elems,
        |elems| {
            let mut vm = Vm::new(fork_registry(&elems));
            vm.enable_fork_pool();
            Box::new(move || {
                black_box(
                    vm.run("bm", "main_heavy", &[])
                        .expect("the pooled heavy join lands"),
                );
            })
        },
        |elems| {
            let mut vm = Vm::new(fork_registry(&elems));
            Box::new(move || {
                black_box(
                    vm.run("bm", "main_heavy", &[])
                        .expect("the heavy join lands"),
                );
            })
        },
    )
    .with_arm_names("pool", "seq")
    .group(["fork_join_backend"])
}
