//! The timer race e2e over the `timeout` seam (builtin 107): hand-
//! assembled programs staging a callable word beside the deadline's
//! nanoseconds, the clock itself as the witness — hermetic, bounds with
//! generous headroom (a concurrent lane shares the box). What the
//! fixtures pin:
//!
//! - the two-word answer span lands at the parked call: the ok discriminant with the racer's one
//!   answer word as the payload, the `timed_out` class tag with the inert unit word on expiry.
//! - a racer that parks wakes through the scheduler and still answers first.
//! - the wheel's deadline door over a parked racer: the racer is cut at its park (the long sleep
//!   never runs out) and the call answers the failure span.
//! - a looping racer whose body parks each iteration is cut at the same park door.
//! - a racer that never parks is cut at its back-edge by the interpreter's deadline poll — the
//!   wheel fires only between drives, so the poll is the never-parking racer's door.
//! - a deadline already past answers the failure span at once, no racer spawning, no park.
//! - a racer that parks on a race of its own is cut where it parks: the outer deadline reaches a
//!   nested owner through the same wheel door, its inner racer dying with the outer one.
//! - a racer whose body opens a nursery block, spawns a `Jmp`-only child, and joins is cut through
//!   the back-edge poll's owner-chain walk: the block nursery carries no race, the chain is what
//!   reaches the deadline from the running child, the step budget the bound.
//! - a trapping racer's trap re-raises on the caller.
//! - the wheel alone drives the race: with no reactor installed the identical program answers the
//!   same.

use std::time::{Duration, Instant};

use ds_vm::{
    Const, ConstFuncRef, FrameAnswer, FunctionDef, ModuleRegistry, ModuleVersion, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{I64, Raw},
        uop::Uop,
    },
    assemble,
    fiber::{FIBER_ROOT, FiberId, FiberState},
    native::{
        BUILTIN_NURSERY_BOUNDARY, BUILTIN_NURSERY_OPEN, BUILTIN_NURSERY_SPAWN, BUILTIN_TIMEOUT,
        PLATFORM_IO_OK, PLATFORM_IO_TIMED_OUT,
    },
    nursery::{NurseryId, NurseryState},
    platform::{Capability, OP_SLEEP, Platform, STD_NAME},
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn native(module: &str, func: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: module.into(),
        func,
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

/// The racer bodies, `(x: int) -> int`-shaped entry frames with no
/// parameters: the plain answer, the short and the long park, the loop
/// that parks each iteration, and the division by zero.
const THUNK: u32 = 0;
const NAPPER: u32 = 1;
const SLEEPER: u32 = 2;
const PARKED_LOOPER: u32 = 3;
const TRAPPER: u32 = 4;
const SPIN_LOOPER: u32 = 5;
/// The tail looper: its own pool word names its own index.
const TAIL_LOOPER: u32 = 6;
/// The nested racer: its body opens a race of its own over `INNER`.
const NESTED_RACER: u32 = 8;
/// The nested racer's own thunk: a park far past the inner deadline.
const NESTED_INNER: u32 = 7;
/// The block racer: its body opens a nursery, spawns the spinner, and
/// joins — the block nursery carries no race, so the deadline reaches
/// the running child only through the poll's owner-chain walk.
const BLOCK_RACER: u32 = 9;
/// The block racer's spawned child: a tight `Jmp` loop, no park and no
/// tail transfer anywhere.
const SPINNER: u32 = 10;
/// The cancelled-ancestor racer: its body opens a block, spawns the
/// trapper and then the block racer of its own, and joins — the first
/// child's trap cancels the ancestor before the deeper drive starts,
/// the shape the deadline only reaches through the poll's walk
/// continuing past the cancelled hop.
const CANCEL_RACER: u32 = 11;
/// The napper's park: far inside every generous deadline the tests arm.
const NAP: i64 = 20_000_000;
/// The sleeper's park: far past every deadline, and the bound a runaway
/// wait surfaces under.
const LONG: i64 = 2_000_000_000;

fn racer_defs() -> Vec<FunctionDef> {
    vec![
        def("thunk", &[I64], 0, 0, vec![Const::I64(42)], &[
            Uop::Funcf { frame_slots: 1 },
            Uop::Kimm { dst: 0, kidx: k(0) },
            Uop::Ret { src: 0 },
        ]),
        def("napper", &[I64, Raw], 0, 1, park_pool(NAP), &park_body()),
        def("sleeper", &[I64, Raw], 0, 1, park_pool(LONG), &park_body()),
        // the parking looper: a backward branch around one park each
        // iteration, so the deadline's wheel meets it parked every time
        def("parked_looper", &[I64, Raw], 0, 1, park_pool(NAP), &[
            Uop::Funcf { frame_slots: 2 },
            Uop::Kimm { dst: 1, kidx: k(1) },
            Uop::Call {
                callee: k(0),
                nargs: 1,
            },
            Uop::Jmp { target: 1 },
        ]),
        def(
            "trapper",
            &[I64, I64, I64],
            0,
            0,
            vec![Const::I64(42), Const::I64(0)],
            &[
                Uop::Funcf { frame_slots: 3 },
                Uop::Kimm { dst: 0, kidx: k(0) },
                Uop::Kimm { dst: 1, kidx: k(1) },
                Uop::DivI64 {
                    dst: 2,
                    lhs: 0,
                    rhs: 1,
                },
                Uop::Ret { src: 2 },
            ],
        ),
        // the spinner: a backward branch per iteration and no park
        // anywhere, so no wheel door ever meets it — the back-edge
        // deadline poll is the cut it answers
        def("spin_looper", &[I64, Raw], 0, 1, vec![Const::I64(42)], &[
            Uop::Funcf { frame_slots: 2 },
            Uop::Kimm { dst: 1, kidx: k(0) },
            Uop::Jmp { target: 1 },
        ]),
        // the tail looper: one self tail call per iteration — no
        // backward branch and no park anywhere, so neither the wheel
        // nor the back-edge poll ever meets it — the transfer's own
        // observation is the cut it answers
        def(
            "tail_looper",
            &[I64, Raw],
            0,
            1,
            vec![Const::FuncRef(ConstFuncRef::Named {
                module: "to".into(),
                func: 6,
            })],
            &[Uop::Funcf { frame_slots: 2 }, Uop::Callt {
                callee: k(0),
                nargs: 0,
            }],
        ),
        // the nested racer's thunk: a long park inside the inner race
        def(
            "nested_inner",
            &[I64, Raw],
            0,
            1,
            park_pool(LONG),
            &park_body(),
        ),
        // the nested racer: one race of its own over the inner thunk,
        // its own answer discarded — the racer parks on the inner
        // deadline, which is the park the outer wheel meets
        def(
            "nested_racer",
            &[I64, Raw],
            0,
            2,
            vec![
                native("builtin", BUILTIN_TIMEOUT),
                native("to", NESTED_INNER),
                Const::I64(LONG),
            ],
            &[
                Uop::Funcf { frame_slots: 2 },
                Uop::Kimm { dst: 0, kidx: k(2) },
                Uop::Kconst { dst: 1, kidx: k(1) },
                Uop::Call {
                    callee: k(0),
                    nargs: 2,
                },
                Uop::Ret { src: 0 },
            ],
        ),
        // the block racer: open, spawn, join — the join parks the racer
        // while its child loops on `Jmp` back edges alone, the shape the
        // deadline only reaches through the poll's owner-chain walk
        def(
            "block_racer",
            &[I64, I64, Raw, Raw],
            0,
            3,
            vec![
                native("builtin", BUILTIN_NURSERY_OPEN),
                Const::FuncRef(ConstFuncRef::Named {
                    module: "to".into(),
                    func: SPINNER,
                }),
                native("builtin", BUILTIN_NURSERY_SPAWN),
                Const::I64(0),
                native("builtin", BUILTIN_NURSERY_BOUNDARY),
            ],
            &[
                Uop::Funcf { frame_slots: 4 },
                Uop::Call {
                    callee: k(0),
                    nargs: 0,
                },
                Uop::Mov { dst: 0, src: 1 },
                Uop::Kconst { dst: 2, kidx: k(1) },
                Uop::Call {
                    callee: k(2),
                    nargs: 2,
                },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Kimm { dst: 2, kidx: k(3) },
                Uop::Call {
                    callee: k(4),
                    nargs: 2,
                },
                Uop::Ret { src: 1 },
            ],
        ),
        // the spinner: a backward branch per iteration, no park and no
        // transfer anywhere — the block child the deadline must reach
        // through its racer's chain
        def("spinner", &[I64], 0, 0, vec![Const::I64(0)], &[
            Uop::Funcf { frame_slots: 1 },
            Uop::Jmp { target: 1 },
        ]),
        // the cancelled-ancestor racer: open, spawn the trapper, spawn
        // the block racer, join — the trapper's trap cancels this
        // racer's own block first, so the deeper spinner's chain holds
        // a cancelled hop below the race
        def(
            "cancel_racer",
            &[I64, I64, Raw, Raw],
            0,
            3,
            vec![
                native("builtin", BUILTIN_NURSERY_OPEN),     // k0
                native("to", TRAPPER),                       // k1
                native("builtin", BUILTIN_NURSERY_SPAWN),    // k2
                native("to", BLOCK_RACER),                   // k3
                Const::I64(0),                               // k4
                native("builtin", BUILTIN_NURSERY_BOUNDARY), // k5
            ],
            &[
                Uop::Funcf { frame_slots: 4 },
                Uop::Call {
                    callee: k(0),
                    nargs: 0,
                },
                Uop::Mov { dst: 0, src: 1 },
                Uop::Kconst { dst: 2, kidx: k(1) },
                Uop::Call {
                    callee: k(2),
                    nargs: 2,
                },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Kconst { dst: 2, kidx: k(3) },
                Uop::Call {
                    callee: k(2),
                    nargs: 2,
                },
                Uop::Mov { dst: 1, src: 0 },
                Uop::Kimm { dst: 2, kidx: k(4) },
                Uop::Call {
                    callee: k(5),
                    nargs: 2,
                },
                Uop::Ret { src: 1 },
            ],
        ),
    ]
}

fn park_pool(span: i64) -> Vec<Const> {
    vec![native(STD_NAME, OP_SLEEP), Const::I64(span), Const::I64(42)]
}

fn park_body() -> Vec<Uop> {
    vec![
        Uop::Funcf { frame_slots: 2 },
        Uop::Kimm { dst: 1, kidx: k(1) },
        Uop::Call {
            callee: k(0),
            nargs: 1,
        },
        Uop::Kimm { dst: 0, kidx: k(2) },
        Uop::Ret { src: 0 },
    ]
}

/// `(nanos: int) -> tag` over a plain `CALL` of the race, answering the
/// span's discriminant word: the ok tag when the racer answered, the
/// `timed_out` class tag when the deadline did. The deadline and the
/// racer's scalar function word stage into the two-word area, the
/// discriminant read back out of its first word.
fn race_disc_def(name: &str, racer: u32) -> FunctionDef {
    def(name, &[I64, Raw, Raw], 1, 2, race_pool(racer), &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kconst { dst: 2, kidx: k(1) },
        Uop::Call {
            callee: k(0),
            nargs: 2,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `(nanos: int) -> int` over the same call, answering the span's
/// payload word: the racer's answer when it landed, the inert unit word
/// on expiry.
fn race_word_def(name: &str, racer: u32) -> FunctionDef {
    def(name, &[I64, I64, Raw, Raw], 1, 2, race_pool(racer), &[
        Uop::Funcf { frame_slots: 4 },
        Uop::Mov { dst: 2, src: 0 },
        Uop::Kconst { dst: 3, kidx: k(1) },
        Uop::Call {
            callee: k(0),
            nargs: 2,
        },
        Uop::Mov { dst: 1, src: 3 },
        Uop::Ret { src: 1 },
    ])
}

fn race_pool(racer: u32) -> Vec<Const> {
    vec![native("builtin", BUILTIN_TIMEOUT), native("to", racer)]
}

/// The whole fixture: five racers, one discriminant site per racer, one
/// payload site for the plain answer.
fn defs() -> Vec<FunctionDef> {
    let mut defs = racer_defs();
    for (name, racer) in [
        ("race_thunk", THUNK),
        ("race_napper", NAPPER),
        ("race_sleeper", SLEEPER),
        ("race_parked_looper", PARKED_LOOPER),
        ("race_trapper", TRAPPER),
        ("race_spin_looper", SPIN_LOOPER),
        ("race_tail_looper", TAIL_LOOPER),
        ("race_nested", NESTED_RACER),
        ("race_block_child", BLOCK_RACER),
        ("race_cancel_block_child", CANCEL_RACER),
    ] {
        defs.push(race_disc_def(name, racer));
    }
    defs.push(race_word_def("race_thunk_word", THUNK));
    defs
}

fn registry() -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install_platform(Platform::new("std", &[Capability::Time]));
    reg.install(ModuleVersion::new("to", defs()).expect("valid fixture module"));
    reg
}

/// A VM over the fixture with the platform's reactor installed (the
/// parking discipline).
fn scheduled_vm() -> Vm {
    let mut vm = Vm::new(registry());
    if let Some(reactor) = ds_vm::reactor::platform_default() {
        vm.install_reactor(reactor);
    }
    vm
}

/// Whether this host parks (a reactor driver exists): the parked-racer
/// tests ride it, the rest run everywhere.
fn parks() -> bool {
    ds_vm::reactor::platform_default().is_some()
}

fn answer(vm: &mut Vm, func: &str, nanos: i64) -> Result<FrameAnswer, Trap> {
    let run = vm.run("to", func, &[Value::I64(nanos)]);
    if run.is_err() {
        // the trapped root's frames stay for a backtrace no test reads:
        // the release door drains them here
        vm.release_interrupted(FIBER_ROOT);
    }
    run
}

/// A deadline far past every fast fixture's completion.
const SPARE: i64 = 5_000_000_000;
/// A deadline far inside the long park and the loop's parks.
const SOON: i64 = 20_000_000;
/// The block-child pin's step budget: the deadline, not the budget, is the fixed run's stop
/// (the cut spends a quanta of edges past the 20ms mark, orders of magnitude under this), while
/// an unfixed tree burns the whole budget to `OutOfFuel` — or, on a host too slow to exhaust it
/// inside the CI test bound, meets that kill — never the failure span either way.
const BLOCK_BUDGET: u64 = 20_000_000;

#[test]
fn the_answer_span_lands_at_the_parked_call() {
    // no reactor installed: the wheel alone drives the race
    let mut vm = Vm::new(registry());
    assert_eq!(
        answer(&mut vm, "race_thunk", SPARE),
        Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_OK))),
        "the ok discriminant at the span's first word"
    );
    assert_eq!(
        answer(&mut vm, "race_thunk_word", SPARE),
        Ok(FrameAnswer::one(Value::I64(42))),
        "the racer's answer word at the span's payload word"
    );
}

#[test]
fn a_parked_racer_wakes_and_still_answers() {
    if !parks() {
        return;
    }
    let mut vm = scheduled_vm();
    let started = Instant::now();
    assert_eq!(
        answer(&mut vm, "race_napper", SPARE),
        Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_OK))),
        "the racer's park woke inside the deadline"
    );
    assert!(
        started.elapsed().as_nanos() >= u128::try_from(NAP).expect("test span fits") * 3 / 4,
        "the racer parked for its span"
    );
}

#[test]
fn the_deadline_cuts_a_parked_racer_at_its_park() {
    if !parks() {
        return;
    }
    let mut vm = scheduled_vm();
    let started = Instant::now();
    assert_eq!(
        answer(&mut vm, "race_sleeper", SOON),
        Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_TIMED_OUT))),
        "the deadline answers the failure span"
    );
    let elapsed = started.elapsed().as_nanos();
    assert!(
        elapsed >= u128::try_from(SOON).expect("test span fits") * 3 / 4,
        "the deadline was waited out"
    );
    assert!(
        elapsed < u128::try_from(LONG).expect("test span fits") / 4,
        "the racer was cut at its park, the long sleep never ran out"
    );
    // the racer died at the cut and its slot stands free again
    assert_eq!(vm.fiber_state(FiberId(1)), Some(FiberState::Dead));
}

#[test]
fn the_deadline_cuts_a_parking_looper_at_its_park() {
    if !parks() {
        return;
    }
    // a racer that loops around a park each iteration: the wheel meets
    // it parked, so the deadline cuts it at that park and the answer is
    // the failure span, the loop never running out
    let mut vm = scheduled_vm();
    let started = Instant::now();
    assert_eq!(
        answer(&mut vm, "race_parked_looper", SOON),
        Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_TIMED_OUT))),
        "the deadline answers the failure span over the looping racer"
    );
    let elapsed = started.elapsed().as_nanos();
    assert!(
        elapsed >= u128::try_from(SOON).expect("test span fits") * 3 / 4,
        "the deadline was waited out"
    );
    assert!(
        elapsed < u128::try_from(LONG).expect("test span fits") / 4,
        "the loop was cut at its park, never run out"
    );
    assert_eq!(vm.fiber_state(FiberId(1)), Some(FiberState::Dead));
}

#[test]
fn the_deadline_cuts_a_spinning_racer_at_its_back_edge() {
    // a racer that never parks: the wheel fires only between drives,
    // so the deadline answers through the back-edge poll — the same
    // failure span, the racer a cancelled death, the drive never hung
    let mut vm = Vm::new(registry());
    let started = Instant::now();
    assert_eq!(
        answer(&mut vm, "race_spin_looper", SOON),
        Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_TIMED_OUT))),
        "the deadline answers the failure span over the never-parking racer"
    );
    let elapsed = started.elapsed().as_nanos();
    assert!(
        elapsed >= u128::try_from(SOON).expect("test span fits") * 3 / 4,
        "the deadline was waited out"
    );
    assert!(
        elapsed < Duration::from_secs(5).as_nanos(),
        "the racer was cut at its back-edge, the loop never run out"
    );
    assert_eq!(vm.fiber_state(FiberId(1)), Some(FiberState::Dead));
}

#[test]
fn the_deadline_cuts_a_tail_looping_racer_at_its_transfer() {
    // a racer whose loop is one self tail call per iteration: no
    // backward branch and no park anywhere, so neither the wheel nor
    // the back-edge poll ever meets it — the transfer's own quanta
    // observation is the cut it answers, the same failure span
    let mut vm = Vm::new(registry());
    let started = Instant::now();
    assert_eq!(
        answer(&mut vm, "race_tail_looper", SOON),
        Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_TIMED_OUT))),
        "the deadline answers the failure span over the tail-looping racer"
    );
    let elapsed = started.elapsed().as_nanos();
    assert!(
        elapsed >= u128::try_from(SOON).expect("test span fits") * 3 / 4,
        "the deadline was waited out"
    );
    assert!(
        elapsed < Duration::from_secs(5).as_nanos(),
        "the racer was cut at its transfer, the loop never run out"
    );
    assert_eq!(vm.fiber_state(FiberId(1)), Some(FiberState::Dead));
}

#[test]
fn a_deadline_already_past_answers_the_failure_at_once() {
    // no reactor installed, and the failure answers in place: the drive
    // never parks, no racer ever spawns
    let mut vm = Vm::new(registry());
    for nanos in [0, -7] {
        assert_eq!(
            answer(&mut vm, "race_thunk", nanos),
            Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_TIMED_OUT))),
            "{nanos}: the failure span answered at once"
        );
        // no racer ever spawned: the pool holds the root alone
        assert_eq!(vm.fiber_state(FiberId(1)), None, "{nanos}");
    }
    assert_eq!(
        answer(&mut vm, "race_thunk_word", 0),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the failure span's payload is the inert unit word"
    );
}

/// A racer parked on a race of its own: the outer deadline's wheel door cuts it where it parks, its
/// inner racer dying with the outer one — the same door the flat racer answers at, one owner level
/// down.
#[test]
fn the_deadline_cuts_a_racer_parked_on_its_own_race() {
    if !parks() {
        return;
    }
    let mut vm = scheduled_vm();
    let started = Instant::now();
    assert_eq!(
        answer(&mut vm, "race_nested", SOON),
        Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_TIMED_OUT))),
        "the outer deadline answers the failure span over the nested racer"
    );
    let elapsed = started.elapsed().as_nanos();
    assert!(
        elapsed >= u128::try_from(SOON).expect("test span fits") * 3 / 4,
        "the deadline was waited out"
    );
    assert!(
        elapsed < u128::try_from(LONG).expect("test span fits") / 4,
        "the nested racer was cut at its inner park, the inner span never ran out"
    );
    // both racers died at the cut: the outer's child and the inner
    // race's, no parked fiber of either level left behind
    for slot in 0..4 {
        let state = vm.fiber_state(FiberId(slot));
        assert!(
            matches!(state, None | Some(FiberState::Dead)),
            "slot {slot} left {state:?}"
        );
    }
}

/// A racer whose body opens a nursery block, spawns a `Jmp`-only child, and joins: the block
/// nursery carries no race, so the deadline reaches the running child only through the poll's
/// owner-chain walk — the step budget the bound, the unfixed tree answering `OutOfFuel` where the
/// fixed one answers the failure span.
#[test]
fn the_deadline_cuts_a_block_nursery_child_the_racer_spawned() {
    let mut vm = Vm::new(registry());
    let started = Instant::now();
    let run = vm.run_with_budget(
        "to",
        "race_block_child",
        &[Value::I64(SOON)],
        BLOCK_BUDGET,
        0,
    );
    assert_eq!(
        run,
        Ok(FrameAnswer::one(Value::Tag(PLATFORM_IO_TIMED_OUT))),
        "the deadline answers the failure span over the block's running child"
    );
    let elapsed = started.elapsed().as_nanos();
    assert!(
        elapsed >= u128::try_from(SOON).expect("test span fits") * 3 / 4,
        "the deadline was waited out"
    );
    assert!(
        elapsed < Duration::from_secs(5).as_nanos(),
        "the cut landed at the deadline, the budget never exhausted"
    );
    // every fiber of the race died at the cut: the racer and the
    // block's child, no looping fiber left behind
    for slot in 0..4 {
        let state = vm.fiber_state(FiberId(slot));
        assert!(
            matches!(state, None | Some(FiberState::Dead)),
            "slot {slot} left {state:?}"
        );
    }
    // the race nursery and the block nursery both consumed
    assert_eq!(vm.nursery_state(NurseryId(0)), Some(NurseryState::Dead));
    assert_eq!(vm.nursery_state(NurseryId(1)), Some(NurseryState::Dead));
}

/// A race deadline above an already-cancelled ancestor: the racer's block
/// spawns the trapper first, so the first failure cancels the ancestor
/// before the deeper drive starts, and the deeper block's spinner answers
/// the deadline only through the poll's walk continuing past the
/// cancelled hop — a walk that stops there spins to the budget, where the
/// fixed tree unwinds the cascade at the deadline and the first failure
/// re-raises on the caller.
#[test]
fn the_deadline_cuts_a_spinning_child_below_a_cancelled_nursery() {
    let mut vm = Vm::new(registry());
    let started = Instant::now();
    let run = vm.run_with_budget(
        "to",
        "race_cancel_block_child",
        &[Value::I64(SOON)],
        BLOCK_BUDGET,
        0,
    );
    vm.release_interrupted(FIBER_ROOT);
    assert_eq!(
        run,
        Err(Trap::DivideByZero),
        "the deadline's cut unwinds the cascade, the sibling trap re-raised on the caller"
    );
    let elapsed = started.elapsed().as_nanos();
    assert!(
        elapsed >= u128::try_from(SOON).expect("test span fits") * 3 / 4,
        "the deadline was waited out"
    );
    assert!(
        elapsed < u128::try_from(LONG).expect("test span fits") / 4,
        "the cascade landed at the deadline, the budget never exhausted"
    );
    // every fiber of the race died at the cut: the racer, the two block
    // levels, the trapper and the spinner, no looping fiber left behind
    for slot in 0..5 {
        let state = vm.fiber_state(FiberId(slot));
        assert!(
            matches!(state, None | Some(FiberState::Dead)),
            "slot {slot} left {state:?}"
        );
    }
    // the race nursery and both block nurseries consumed
    for slot in 0..3 {
        assert_eq!(
            vm.nursery_state(NurseryId(slot)),
            Some(NurseryState::Dead),
            "nursery {slot} consumed"
        );
    }
}

#[test]
fn a_trapping_racers_trap_is_re_raised_on_the_caller() {
    let mut vm = Vm::new(registry());
    assert_eq!(
        answer(&mut vm, "race_trapper", SPARE),
        Err(Trap::DivideByZero)
    );
    assert_eq!(vm.fiber_state(FiberId(1)), Some(FiberState::Dead));
}
