//! Multithread-executor slice 1 fixtures: the host opt-in and one
//! worker-owned fiber over the host nursery face
//! (`open_root_nursery`/`spawn_fiber_in`/`join_nursery`). What the
//! fixtures pin:
//!
//! - the ride: a scalar-entry child runs on a worker thread (the drive counter's non-vacuity, the
//!   returned thread's identity), comes home, and joins with the answer the sequential drive
//!   produces — byte-identical to the opt-in-off run of the same program.
//! - the shadow door: a child that reaches a channel seam parks the instruction Preempted on the
//!   worker, homes, and the host re-executes it; the child then completes host-side, whole.
//! - the gate: a child whose entry frame holds a `Ref` word never rides (zero drives) — the
//!   sequential drive takes it, byte-identically.
//! - the homecoming tails: a child trapping on the worker homes through the fork-pool tails — the
//!   death walk, the ledger write, the first-failure flag — and a looping sibling stops at its
//!   first back edge exactly the sequential pin's shape.
//! - default off: without the opt-in the same programs read zero drives and the single-thread
//!   executor's own answers.

use ds_vm::{
    ChildOutcome, Const, ConstFuncRef, FiberState, FrameAnswer, FunctionDef, JoinOutcome,
    ModuleRegistry, ModuleVersion, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, I64, Raw, Ref},
        uop::Uop,
    },
    assemble,
    native::{BUILTIN_CHAN_NEW, BUILTIN_CHAN_RECV, BUILTIN_CHAN_SEND},
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "builtin".into(),
        func: index,
    })
}

fn def(
    name: &str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    pool: Vec<Const>,
    body: &[Uop],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool,
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// How many loop iterations the spin child runs: real work for a ride
/// (the ride is the point; its length stays in the milliseconds).
const SPIN_N: i64 = 100_000;

/// The sum a `spin_down` child with bound `n` answers: `sum(0 .. n-1)`.
fn spin_answer(n: i64) -> i64 {
    let top = n - 1;
    top * (top + 1) / 2
}

/// `(n: int) -> int`: a bounded backward-branch loop summing `0 .. n-1`.
/// The loop's back edge is the drive's preemption point, so a raised
/// cancel flag cuts it there exactly the sequential pin's looper.
fn spin_down_def() -> FunctionDef {
    def(
        "spin_down",
        &[I64, I64, I64, I64, I64, Bool],
        1,
        0,
        vec![Const::I64(1), Const::I64(0)],
        &[
            Uop::Funcf { frame_slots: 6 },
            Uop::Kimm { dst: 3, kidx: k(0) }, // one
            Uop::Kimm { dst: 4, kidx: k(1) }, // zero
            Uop::Kimm { dst: 1, kidx: k(1) }, // acc = 0
            Uop::EqI64 {
                dst: 5,
                lhs: 0,
                rhs: 4,
            }, /* n == 0                                      <-
                                               * loop head */
            Uop::Jmpif {
                cond: 5,
                target: 10,
            },
            Uop::SubI64 {
                dst: 2,
                lhs: 0,
                rhs: 3,
            }, // tmp = n - 1
            Uop::Mov { dst: 0, src: 2 }, // n = tmp
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 2,
            }, // acc += tmp
            Uop::Jmp { target: 4 },      // the back edge
            Uop::Ret { src: 1 },
        ],
    )
}

/// `(v: int) -> int`: the pure spin (v counts up to 1000), then a
/// channel round trip — `c = chan(1); c.send(v); answer = recv() + 100`.
/// The channel natives are the shadow door: the worker parks the
/// `chan_new` call Preempted and the host re-executes it.
fn chan_child_def() -> FunctionDef {
    def(
        "chan_child",
        &[I64, Raw, Bool, Raw, Raw, Raw],
        1,
        3,
        vec![
            Const::I64(1),              // k0: one / the cap
            Const::I64(1000),           // k1: the spin bound
            Const::I64(100),            // k2: hundred
            builtin(BUILTIN_CHAN_NEW),  // k3
            builtin(BUILTIN_CHAN_SEND), // k4
            builtin(BUILTIN_CHAN_RECV), // k5
        ],
        // the outgoing-argument area is the slot list's TAIL (slots
        // 3..=6): every staged word and every native overlay lives
        // there; slot 1 is the body's raw hold for the channel word
        &[
            Uop::Funcf { frame_slots: 6 },
            Uop::Kimm { dst: 1, kidx: k(0) }, // one
            Uop::Kimm { dst: 4, kidx: k(1) }, // the bound, pre-staged
            Uop::AddI64 {
                dst: 0,
                lhs: 0,
                rhs: 1,
            }, // v += 1                              <- loop head
            Uop::EqI64 {
                dst: 2,
                lhs: 0,
                rhs: 4,
            }, // v == bound
            Uop::Jmpif { cond: 2, target: 8 },
            Uop::Jmp { target: 3 }, // the back edge
            Uop::Ret { src: 0 },    // unreachable
            // the channel round trip over the staging area (slots 3..=6)
            Uop::Kimm { dst: 3, kidx: k(0) }, // stage cap = 1
            Uop::Call {
                callee: k(3),
                nargs: 1,
                // the shadow door parks this call on the worker; the
                // channel Ref overlays slot 3
            },
            Uop::Mov { dst: 1, src: 3 }, // hold the chan in the body
            Uop::Mov { dst: 4, src: 0 }, // stage send arg1: v
            Uop::Call {
                callee: k(4),
                nargs: 2,
            }, // send(slot3 chan, slot4 v); its unit overlays slot 3
            Uop::Mov { dst: 3, src: 1 }, // re-stage the chan
            Uop::Call {
                callee: k(5),
                nargs: 1,
                // recv's payload overlays slot 3
            },
            Uop::Kimm { dst: 4, kidx: k(2) }, // hundred
            Uop::AddI64 {
                dst: 0,
                lhs: 3,
                rhs: 4,
            }, // answer = x + 100
            Uop::Ret { src: 0 },
        ],
    )
}

/// `(_secret: ref) -> int`: a child whose entry frame holds a `Ref`
/// word — the scalar-entry gate refuses it and the sequential drive
/// takes it, whatever the opt-in says.
fn ref_child_def() -> FunctionDef {
    def("ref_child", &[Ref, I64], 1, 0, vec![Const::I64(7)], &[
        Uop::Funcf { frame_slots: 2 },
        Uop::Kimm { dst: 1, kidx: k(0) },
        Uop::Ret { src: 1 },
    ])
}

/// `() -> int`: `1 / 0` — dies trapped at the DIVI64, on whatever
/// thread drives it.
fn trap_child_def() -> FunctionDef {
    def(
        "trap_child",
        &[I64, I64],
        0,
        0,
        vec![Const::I64(1), Const::I64(0)],
        &[
            Uop::Funcf { frame_slots: 2 },
            Uop::Kimm { dst: 0, kidx: k(0) },
            Uop::Kimm { dst: 1, kidx: k(1) },
            Uop::DivI64 {
                dst: 0,
                lhs: 0,
                rhs: 1,
            },
            Uop::Ret { src: 0 },
        ],
    )
}

/// `() -> int`: add one and jump back — the backward-branch looper only
/// the cancel flag can stop.
fn loop_forever_def() -> FunctionDef {
    def("loop_forever", &[I64, I64], 0, 0, vec![Const::I64(1)], &[
        Uop::Funcf { frame_slots: 2 },
        Uop::Kimm { dst: 1, kidx: k(0) },
        Uop::AddI64 {
            dst: 0,
            lhs: 0,
            rhs: 1,
        },
        Uop::Jmp { target: 2 },
    ])
}

/// `(v: int) -> int`: echo — the child that lands under the flag.
fn plain_def() -> FunctionDef {
    def("plain", &[I64], 1, 0, vec![], &[
        Uop::Funcf { frame_slots: 1 },
        Uop::Ret { src: 0 },
    ])
}

fn mx_registry() -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("mx", vec![
            spin_down_def(),
            chan_child_def(),
            ref_child_def(),
            trap_child_def(),
            loop_forever_def(),
            plain_def(),
        ])
        .expect("valid fixture module"),
    );
    reg
}

#[test]
fn a_scalar_entry_child_rides_a_worker_and_joins_identically() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "spin_down", &[Value::I64(SPIN_N)])
            .expect("spawn c1");
        vm.spawn_fiber_in(n, "mx", "spin_down", &[Value::I64(SPIN_N / 2)])
            .expect("spawn c2");
        match vm.join_nursery(n) {
            Ok(JoinOutcome::Joined(spans)) => spans,
            outcome => panic!("the join joins: {outcome:?}"),
        }
    };

    // the default-off run: the single-thread executor, zero rides
    let mut off = Vm::new(mx_registry());
    let off_answers = program(&mut off);
    assert_eq!(off.worker_owned_drives(), 0);
    assert_eq!(off.last_worker_thread(), None);

    // the opt-in run: the same registry, the same program
    let mut on = Vm::new(mx_registry());
    on.enable_multithread_executor();
    let on_answers = program(&mut on);

    let expected = vec![
        FrameAnswer::one(Value::I64(spin_answer(SPIN_N))),
        FrameAnswer::one(Value::I64(spin_answer(SPIN_N / 2))),
    ];
    assert_eq!(off_answers, expected);
    // byte-identical across the opt-in
    assert_eq!(on_answers, off_answers);
    // the non-vacuity witness: both children rode (one thread did the
    // driving — the rides are strictly sequential in slice 1)
    assert_eq!(on.worker_owned_drives(), 2);
    let worker = on.last_worker_thread().expect("a worker drove");
    assert_ne!(worker, std::thread::current().id(), "a worker thread drove");
}

#[test]
fn a_child_bouncing_at_a_channel_seam_completes_whole() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "chan_child", &[Value::I64(5)])
            .expect("spawn");
        match vm.join_nursery(n) {
            Ok(JoinOutcome::Joined(spans)) => spans,
            outcome => panic!("the join joins: {outcome:?}"),
        }
    };

    let mut off = Vm::new(mx_registry());
    let off_answers = program(&mut off);
    assert_eq!(off.worker_owned_drives(), 0);

    let mut on = Vm::new(mx_registry());
    on.enable_multithread_executor();
    let on_answers = program(&mut on);

    let expected = vec![FrameAnswer::one(Value::I64(1100))];
    assert_eq!(off_answers, expected);
    assert_eq!(on_answers, off_answers, "the bounce re-entry is invisible");
    assert_eq!(on.worker_owned_drives(), 1, "the child rode once");
}

#[test]
fn a_foreign_word_entry_stays_on_the_host() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let n = vm.open_root_nursery();
        let hello = vm.intern_str("hello");
        vm.spawn_fiber_in(n, "mx", "ref_child", &[hello])
            .expect("spawn");
        match vm.join_nursery(n) {
            Ok(JoinOutcome::Joined(spans)) => spans,
            outcome => panic!("the join joins: {outcome:?}"),
        }
    };

    let mut off = Vm::new(mx_registry());
    let off_answers = program(&mut off);

    let mut on = Vm::new(mx_registry());
    on.enable_multithread_executor();
    let on_answers = program(&mut on);

    assert_eq!(off_answers, vec![FrameAnswer::one(Value::I64(7))]);
    assert_eq!(on_answers, off_answers);
    assert_eq!(
        on.worker_owned_drives(),
        0,
        "the gate refuses the Ref word and the sequential drive takes it"
    );
}

#[test]
fn a_worker_trap_homes_through_the_death_tails() {
    let mut on = Vm::new(mx_registry());
    on.enable_multithread_executor();
    let n = on.open_root_nursery();
    on.spawn_fiber_in(n, "mx", "trap_child", &[])
        .expect("spawn");
    let looper = on
        .spawn_fiber_in(n, "mx", "loop_forever", &[])
        .expect("spawn looper");
    on.spawn_fiber_in(n, "mx", "plain", &[Value::I64(7)])
        .expect("spawn lander");
    // the trapping child rides, dies trapped on the worker, and homes
    // through the tails: the ledger write, the flag raise, the death
    // walk. The looper stops at its first back edge under the flag;
    // the lander lands (its straight-line work).
    assert_eq!(
        on.join_nursery(n),
        Ok(JoinOutcome::Failed(vec![
            ChildOutcome::Trapped(Trap::DivideByZero),
            ChildOutcome::Cancelled,
            ChildOutcome::Completed(FrameAnswer::one(Value::I64(7))),
        ]))
    );
    assert_eq!(on.worker_owned_drives(), 1);
    assert_eq!(on.fiber_state(looper), Some(FiberState::Dead));
    assert_eq!(on.nursery_cancelled(n), Some(true), "the flag stays up");
}
