//! Multithread-executor fixtures: the host opt-in and worker-owned
//! fibers over the host nursery face
//! (`open_root_nursery`/`spawn_fiber_in`/`join_nursery`). The opt-in
//! rides every gate-passing Ready child of a frame in one batch — one
//! youpipe scope, the bounded pump carrying the per-cargo cancel and
//! shutdown doors. What the fixtures pin:
//!
//! - the ride: a scalar-entry child runs on a worker thread (the drive counter's non-vacuity, the
//!   returned thread's identity), comes home, and joins with the answer the sequential drive
//!   produces — byte-identical to the opt-in-off run of the same program.
//! - the shadow door: a child that reaches a channel seam parks the instruction Preempted on the
//!   worker, homes, and the host re-executes it; the child then completes host-side, whole.
//! - the gate: a child whose entry words name another fiber's store never rides (zero drives) — the
//!   sequential drive takes it, byte-identically — while a child whose `Ref` entry words name its
//!   own store, their store-reachable edges included, rides like any scalar-entry child.
//! - the homecoming tails: a child trapping on the worker homes through the fork-pool tails — the
//!   death walk, the ledger write, the first-failure flag — and a looping sibling stops at its
//!   first back edge exactly the sequential pin's shape.
//! - the walk shapes: a cyclic entry graph, a shared object two entry words reach, and every owned
//!   payload kind (closure captures, map rows, a cell's held span, arena slots) pass the gate like
//!   a plain own-store word.
//! - the bounce markers beyond the channel: the cell construction and an installed platform's op
//!   each park on the worker and re-enter host-side whole.
//! - default off: without the opt-in the same programs read zero drives and the single-thread
//!   executor's own answers.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use ds_abi::BoundRet;
use ds_vm::{
    BoundModule, Capability, ChildOutcome, Const, ConstFuncRef, FiberState, FrameAnswer,
    FunctionDef, JoinOutcome, ModuleRegistry, ModuleVersion, NurseryState, Platform,
    ReentrancyDoor, Trap, Value, Vm,
    abi::{
        BuiltinInstance, ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, I64, Raw, Ref},
        native::HOOK_STAMP,
        uop::Uop,
    },
    assemble,
    native::{
        BUILTIN_ARENA_INSERT, BUILTIN_ARENA_NEW, BUILTIN_BOX_GET, BUILTIN_BOX_NEW, BUILTIN_BOX_SET,
        BUILTIN_CHAN_NEW, BUILTIN_CHAN_RECV, BUILTIN_CHAN_SEND, BUILTIN_LIST_NEW,
        BUILTIN_LIST_PUSH, BUILTIN_MAP, BUILTIN_MAP_NEW, BUILTIN_MAP_SET, builtin_module,
    },
    platform::OP_UTC_OFFSET,
};

mod support;

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "builtin".into(),
        func: index,
    })
}

/// A same-module callee by function-table index (the fixture module "mx").
fn mx_ref(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "mx".into(),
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

/// The overlap witness's spin bound: long enough that the batch wall
/// separates max-of-two from sum-of-two above scheduler noise.
const OVERLAP_N: i64 = 3_000_000;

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
                // the widened recv answers the ok tag at overlay word 0
                // and the payload beside it
            },
            Uop::Mov { dst: 1, src: 4 }, // hold the payload in the body
            Uop::Kimm { dst: 4, kidx: k(2) }, // hundred
            Uop::AddI64 {
                dst: 0,
                lhs: 1,
                rhs: 4,
            }, // answer = payload + 100
            Uop::Ret { src: 0 },
        ],
    )
}

/// `(_foreign: ref) -> int`: a child whose entry frame holds a `Ref`
/// word naming the spawner's store — the sendability gate refuses it
/// and the sequential drive takes it, whatever the opt-in says.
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

/// `() -> ref`: loads its own-heap string const and completes with the
/// word — the word that makes a later spawn into this fiber's recycled
/// slot hold an own-store `Ref` entry word (the slot's store persists
/// across pool reuse, the count surviving the host's never-release
/// delivery).
fn own_str_maker_def() -> FunctionDef {
    def(
        "own_str_maker",
        &[Ref],
        0,
        0,
        vec![Const::Str("own-store".into())],
        &[
            Uop::Funcf { frame_slots: 1 },
            Uop::Kstr { dst: 0, kidx: k(0) },
            Uop::Ret { src: 0 },
        ],
    )
}

/// `(s: ref) -> bool`: reads its entry word's heap content-equal against
/// its own fresh copy (`EqStr` routes the word worker-side), then runs a
/// channel round trip — the shadow door bounces the ride at `chan_new`
/// and the host re-executes it. The entry word is the recycled slot's
/// own-store string, so the whole body routes the moved store.
fn own_ref_child_def() -> FunctionDef {
    def(
        "own_ref_child",
        &[Ref, Raw, Ref, Bool, Raw, Raw],
        1,
        2,
        vec![
            Const::Str("own-store".into()), // k0
            builtin(BUILTIN_CHAN_NEW),      // k1
            builtin(BUILTIN_CHAN_SEND),     // k2
            builtin(BUILTIN_CHAN_RECV),     // k3
            Const::I64(1),                  // k4: the cap
        ],
        &[
            Uop::Funcf { frame_slots: 6 },
            Uop::Kstr { dst: 2, kidx: k(0) },
            Uop::EqStr {
                dst: 3,
                lhs: 0,
                rhs: 2,
            },
            Uop::Kimm { dst: 4, kidx: k(4) }, // stage cap
            Uop::Call {
                callee: k(1),
                nargs: 1,
            }, /* chan_new parks this call on the worker; the
                                               * chan overlays slot 4 */
            Uop::Mov { dst: 1, src: 4 }, // hold the chan in the body
            Uop::Mov { dst: 5, src: 3 }, // stage send arg2: the eq word
            Uop::Call {
                callee: k(2),
                nargs: 2,
            }, // send's unit overlays slot 4
            Uop::Mov { dst: 4, src: 1 }, // re-stage the chan
            Uop::Call {
                callee: k(3),
                nargs: 1,
            }, // recv's payload overlays slot 4
            Uop::Ret { src: 3 },         // the eq result rides home whole
        ],
    )
}

/// `(f: ref) -> ref`: builds a chan on its own heap around the foreign
/// word `f` — send stocks the buffer with it — and completes with the
/// chan word, so a later spawn into this recycled slot holds an
/// own-store `Ref` word whose store-reachable graph reaches a foreign
/// edge. The gate's walk must refuse that child.
fn chan_holder_def() -> FunctionDef {
    def(
        "chan_holder",
        &[Ref, Raw, Raw, Raw],
        1,
        2,
        vec![
            builtin(BUILTIN_CHAN_NEW),  // k0
            builtin(BUILTIN_CHAN_SEND), // k1
            builtin(BUILTIN_CHAN_RECV), // k2
            Const::I64(1),              // k3: the cap
        ],
        &[
            Uop::Funcf { frame_slots: 4 },
            Uop::Kimm { dst: 2, kidx: k(3) }, // stage cap
            Uop::Call {
                callee: k(0),
                nargs: 1,
            }, // the chan is this store's own object
            Uop::Mov { dst: 1, src: 2 },      // hold the chan
            Uop::Mov { dst: 3, src: 0 },      // stage send arg2: f
            Uop::Call {
                callee: k(1),
                nargs: 2,
            }, // the foreign word stocks the buffer
            Uop::Mov { dst: 2, src: 1 },      // re-stage the chan
            Uop::Ret { src: 2 },
        ],
    )
}

/// `(c: ref) -> int`: drains the buffered word and answers a constant —
/// the drainer whose entry word names its own store while the buffered
/// word inside names the host's, the walk-refusal fixture.
fn buffered_recv_child_def() -> FunctionDef {
    def(
        "buffered_recv_child",
        &[Ref, Raw, Raw],
        1,
        2,
        vec![Const::I64(7), builtin(BUILTIN_CHAN_RECV)], // k0, k1
        &[
            Uop::Funcf { frame_slots: 3 },
            Uop::Mov { dst: 1, src: 0 }, // stage c at the area's first word
            Uop::Call {
                callee: k(1),
                nargs: 1,
            }, /* the widened answer overlays slots 1..3: the ok tag,
                                          * the word */
            Uop::Kimm { dst: 2, kidx: k(0) },
            Uop::Ret { src: 2 },
        ],
    )
}

/// `(x: int) -> int`: builds a chan on its own store and parks on its
/// empty receive — the lambda whose park refuses a hosted drive, with
/// the door payload the refusal names.
fn parking_lambda_def() -> FunctionDef {
    def(
        "parking_lambda",
        &[I64, Raw, Raw, Raw],
        1,
        2,
        vec![
            Const::I64(1),              // k0: the cap
            builtin(BUILTIN_CHAN_NEW),  // k1
            builtin(BUILTIN_CHAN_RECV), // k2
        ],
        &[
            Uop::Funcf { frame_slots: 4 },
            Uop::Kimm { dst: 2, kidx: k(0) }, // stage the cap
            Uop::Call {
                callee: k(1),
                nargs: 1,
            }, // the chan overlays slot 2
            Uop::Mov { dst: 3, src: 2 },      // re-stage the chan
            Uop::Call {
                callee: k(2),
                nargs: 1,
            }, // recv on the empty chan parks the fiber
            Uop::Ret { src: 0 },
        ],
    )
}

/// `(v: int) -> ref`: builds a one-element list and maps the parking
/// lambda over it through CALLG — the lambda-driven generic tier whose
/// shadow-mode refusal must name the sequential drive's door.
fn map_park_child_def() -> FunctionDef {
    def(
        "map_park_child",
        &[I64, Ref, Raw, Raw, Raw, Raw, Raw],
        1,
        4,
        vec![
            builtin(BUILTIN_LIST_NEW),                // k0
            builtin(BUILTIN_LIST_PUSH),               // k1
            builtin(BUILTIN_MAP),                     // k2
            mx_ref(10),                               // k3: the parking lambda
            Const::I64(BuiltinInstance::List as i64), // k4: the evidence words
        ],
        &[
            Uop::Funcf { frame_slots: 7 },
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // fresh list → the arg area's word 0
            Uop::Mov { dst: 1, src: 3 }, // keep the list (push answers over the area)
            Uop::Mov { dst: 3, src: 1 }, // list_push: (list, element)
            Uop::Mov { dst: 4, src: 0 },
            Uop::Call {
                callee: k(1),
                nargs: 2,
            },
            Uop::Mov { dst: 3, src: 1 }, // map: (list, lambda) + evidence
            Uop::Kconst { dst: 4, kidx: k(3) },
            Uop::Kimm { dst: 5, kidx: k(4) },
            Uop::Kimm { dst: 6, kidx: k(4) },
            Uop::Callg {
                callee: k(2),
                nargs: 2,
            }, // the parked lambda refuses the hosted drive
            Uop::Mov { dst: 3, src: 3 }, // unreachable
            Uop::Ret { src: 3 },
        ],
    )
}

/// `() -> ref`: builds a one-element list holding the list itself — the
/// entry word an own-store cycle hangs off.
fn self_list_maker_def() -> FunctionDef {
    def(
        "self_list_maker",
        &[Ref, Raw, Raw],
        0,
        2,
        vec![builtin(BUILTIN_LIST_NEW), builtin(BUILTIN_LIST_PUSH)],
        &[
            Uop::Funcf { frame_slots: 3 },
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // the fresh list overlays the arg area's word 0
            Uop::Mov { dst: 0, src: 1 }, // hold the list
            Uop::Mov { dst: 1, src: 0 }, // list_push: (list, element)
            Uop::Mov { dst: 2, src: 0 }, // the element is the list itself
            Uop::Call {
                callee: k(1),
                nargs: 2,
            },
            Uop::Ret { src: 0 },
        ],
    )
}

/// `(w: ref) -> ref`: builds a closure over `plain` with `w` as its one
/// capture — the closure payload's capture edge.
fn closure_holder_def() -> FunctionDef {
    def(
        "closure_holder",
        &[Ref, Raw, Raw, Raw],
        1,
        2,
        vec![mx_ref(5)],
        &[
            Uop::Funcf { frame_slots: 4 },
            Uop::Kconst { dst: 1, kidx: k(0) }, // the wrapped function
            Uop::Mov { dst: 2, src: 0 },        // the capture, at arg word 0
            Uop::ClosureNew {
                dst: 0,
                func: 1,
                n: 1,
            },
            Uop::Ret { src: 0 },
        ],
    )
}

/// `(w: ref) -> ref`: builds a map holding an integer key beside `w` as
/// its one value — the map's row edges. The key stays local: a foreign
/// key word refuses at the store.
fn map_holder_def() -> FunctionDef {
    def(
        "map_holder",
        &[Ref, Ref, Raw, Raw, Raw],
        1,
        3,
        vec![
            builtin(BUILTIN_MAP_NEW),
            builtin(BUILTIN_MAP_SET),
            Const::I64(1),
        ],
        &[
            Uop::Funcf { frame_slots: 5 },
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // the fresh map overlays the arg area's word 0
            Uop::Mov { dst: 1, src: 2 }, // hold the map
            Uop::Mov { dst: 2, src: 1 }, // map_set: (map, key, value)
            Uop::Kimm { dst: 3, kidx: k(2) },
            Uop::Mov { dst: 4, src: 0 }, // the value is `w`
            Uop::Call {
                callee: k(1),
                nargs: 3,
            },
            Uop::Ret { src: 1 },
        ],
    )
}

/// `(w: ref) -> ref`: builds a cell holding `w` — the held span's edge.
/// The construction is the dispatcher's step, so this holder bounces home
/// mid-fiber.
fn cell_holder_def() -> FunctionDef {
    def(
        "cell_holder",
        &[Ref, Raw, Raw],
        1,
        2,
        vec![builtin(BUILTIN_BOX_NEW)],
        &[
            Uop::Funcf { frame_slots: 3 },
            Uop::Mov { dst: 1, src: 0 }, // the held span, at arg word 0
            Uop::Call {
                callee: k(0),
                nargs: 1,
            }, // the cell word overlays arg word 0
            Uop::Mov { dst: 0, src: 1 },
            Uop::Ret { src: 0 },
        ],
    )
}

/// `(w: ref) -> ref`: builds an arena with `w` as its one live slot — the
/// arena's slot edge.
fn arena_holder_def() -> FunctionDef {
    def(
        "arena_holder",
        &[Ref, Ref, Raw, Raw],
        1,
        2,
        vec![builtin(BUILTIN_ARENA_NEW), builtin(BUILTIN_ARENA_INSERT)],
        &[
            Uop::Funcf { frame_slots: 4 },
            Uop::Call {
                callee: k(0),
                nargs: 0,
            }, // the arena overlays the arg area's word 0
            Uop::Mov { dst: 1, src: 2 }, // hold the arena
            Uop::Mov { dst: 2, src: 1 }, // arena_insert: (arena, element)
            Uop::Mov { dst: 3, src: 0 }, // the element is `w`
            Uop::Call {
                callee: k(1),
                nargs: 2,
            },
            Uop::Ret { src: 1 },
        ],
    )
}

/// `(a: ref, b: ref) -> int`: the reader of two entry words — no body
/// work, so whatever the gate decides is the whole pin.
fn ref_pair_child_def() -> FunctionDef {
    def(
        "ref_pair_child",
        &[Ref, Ref, I64],
        2,
        0,
        vec![Const::I64(7)],
        &[
            Uop::Funcf { frame_slots: 3 },
            Uop::Kimm { dst: 2, kidx: k(0) },
            Uop::Ret { src: 2 },
        ],
    )
}

/// `(v: int) -> int`: `box_new(v)` then `box_get(cell)` — the round trip
/// a cell construction answers, and the seam that parks a worker.
fn cell_child_def() -> FunctionDef {
    def(
        "cell_child",
        &[I64, Raw, Raw],
        1,
        2,
        vec![builtin(BUILTIN_BOX_NEW), builtin(BUILTIN_BOX_GET)],
        &[
            Uop::Funcf { frame_slots: 3 },
            Uop::Mov { dst: 1, src: 0 }, // stage the held word
            Uop::Call {
                callee: k(0),
                nargs: 1,
            }, // the cell word overlays arg word 0
            Uop::Call {
                callee: k(1),
                nargs: 1,
            }, // the held word overlays arg word 0
            Uop::Mov { dst: 0, src: 1 },
            Uop::Ret { src: 0 },
        ],
    )
}

/// `(t: int) -> int`: the installed platform's `utc_offset(t)` — the
/// world table a worker cannot resolve, so the call parks and the host
/// re-executes it.
fn platform_child_def() -> FunctionDef {
    def(
        "platform_child",
        &[I64, Raw],
        1,
        1,
        vec![Const::FuncRef(ConstFuncRef::Named {
            module: "probe".into(),
            func: OP_UTC_OFFSET,
        })],
        &[
            Uop::Funcf { frame_slots: 2 },
            Uop::Mov { dst: 1, src: 0 },
            Uop::Call {
                callee: k(0),
                nargs: 1,
            },
            Uop::Mov { dst: 0, src: 1 },
            Uop::Ret { src: 0 },
        ],
    )
}

fn mx_registry() -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    // one time-capability platform installed beside the fixture module:
    // the world table the sender's own name addresses
    reg.install_platform(Platform::new("probe", &[Capability::Time]));
    reg.install(ModuleVersion::new("mx", mx_functions()).expect("valid fixture module"));
    reg
}

/// The fixture module's functions, the shared vec the bound-value
/// extension appends past.
fn mx_functions() -> Vec<FunctionDef> {
    vec![
        spin_down_def(),
        chan_child_def(),
        ref_child_def(),
        trap_child_def(),
        loop_forever_def(),
        plain_def(),
        own_str_maker_def(),
        own_ref_child_def(),
        chan_holder_def(),
        buffered_recv_child_def(),
        parking_lambda_def(),
        map_park_child_def(),
        self_list_maker_def(),
        closure_holder_def(),
        map_holder_def(),
        cell_holder_def(),
        arena_holder_def(),
        ref_pair_child_def(),
        cell_child_def(),
        platform_child_def(),
    ]
}

/// Round one of the recycled-slot construction: `func` completes with a
/// word from its own store and its slot dies; the caller's next spawn
/// reuses the slot, and the host-held word then names that child's own
/// store.
fn recycled_slot_word(vm: &mut Vm, func: &str, args: &[Value]) -> Value {
    let n = vm.open_root_nursery();
    vm.spawn_fiber_in(n, "mx", func, args)
        .expect("spawn the maker");
    match vm.join_nursery(n) {
        Ok(JoinOutcome::Joined(spans)) => spans[0].as_slice()[0],
        outcome => panic!("the maker joins: {outcome:?}"),
    }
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
    // driving — the rides are strictly sequential)
    assert_eq!(on.worker_owned_drives(), 2);
    let worker = on.last_worker_thread().expect("a worker drove");
    assert_ne!(worker, thread::current().id(), "a worker thread drove");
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

/// A scalar-entry child maps a lambda over a one-element list and the
/// lambda parks on an empty chan: the refusal the hosted drive raises
/// must land with the same door on both sides of the opt-in. The
/// shadow door parks the whole lambda-driven generic call home at the
/// CALLG dispatch, so the batched run answers the sequential run's
/// own world-park door — never a worker-side host-park door.
#[test]
fn a_lambda_parking_inside_list_map_refuses_the_same_door_across_the_opt_in() {
    let program = |vm: &mut Vm| -> Result<Vec<FrameAnswer>, Vec<ChildOutcome>> {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "map_park_child", &[Value::I64(5)])
            .expect("spawn");
        match vm.join_nursery(n) {
            Ok(JoinOutcome::Joined(spans)) => Ok(spans),
            Ok(JoinOutcome::Failed(children)) => Err(children),
            outcome => panic!("the join answers: {outcome:?}"),
        }
    };

    let mut off = Vm::new(mx_registry());
    let off_outcome = program(&mut off);
    assert_eq!(off.worker_owned_drives(), 0);

    let mut on = Vm::new(mx_registry());
    on.enable_multithread_executor();
    let on_outcome = program(&mut on);

    let refused = Trap::ReentrancyRefused {
        door: ReentrancyDoor::LambdaWorldPark,
    };
    assert_eq!(
        off_outcome,
        Err(vec![ChildOutcome::Trapped(refused)]),
        "the sequential drive refuses the parking lambda at the world door"
    );
    assert_eq!(
        on_outcome, off_outcome,
        "the parked generic call homes whole, its door with it"
    );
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
    // the trapping child dies trapped in the batch and the batch pump
    // turns its published death into every running sibling's cancel:
    // the looper stops at the next quanta edge after the raise and the
    // sweep cuts it at its resume point; the lander has no back edge,
    // so it never observes a door and lands (its straight-line work).
    // The whole honest deadlock answers in the bounded time — the pump
    // is the only path out of a batch holding an infinite looper.
    let started = Instant::now();
    assert_eq!(
        on.join_nursery(n),
        Ok(JoinOutcome::Failed(vec![
            ChildOutcome::Trapped(Trap::DivideByZero),
            ChildOutcome::Cancelled,
            ChildOutcome::Completed(FrameAnswer::one(Value::I64(7))),
        ]))
    );
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(10),
        "the pump bounds the trapped batch: {elapsed:?}"
    );
    assert_eq!(
        on.worker_owned_drives(),
        3,
        "the whole frame rode one batch"
    );
    assert_eq!(on.fiber_state(looper), Some(FiberState::Dead));
    assert_eq!(on.nursery_cancelled(n), Some(true), "the flag stays up");
}

#[test]
fn two_compute_siblings_overlap_in_one_batch() {
    // the baseline: one child's batched ride alone
    let single = |vm: &mut Vm| {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "spin_down", &[Value::I64(OVERLAP_N)])
            .expect("spawn");
        let started = Instant::now();
        vm.join_nursery(n).expect("the single ride joins");
        started.elapsed()
    };
    let mut vm = Vm::new(mx_registry());
    vm.enable_multithread_executor();
    let t1 = single(&mut vm);
    assert_eq!(vm.worker_owned_drives(), 1);
    // the sequential baseline: a second single ride back-to-back, both
    // walls measured under the same load the batch's wall reads — the
    // comparison never spans a load change between its two sides
    let t_seq = t1 + single(&mut vm);

    // two identical children batch together: the wall is the siblings'
    // max, not their sum — the batch must beat the sequential pair by
    // a factor a strictly sequential scheduler cannot reach under any
    // load, with headroom on both sides of the line
    let mut vm = Vm::new(mx_registry());
    vm.enable_multithread_executor();
    let n = vm.open_root_nursery();
    vm.spawn_fiber_in(n, "mx", "spin_down", &[Value::I64(OVERLAP_N)])
        .expect("spawn c1");
    vm.spawn_fiber_in(n, "mx", "spin_down", &[Value::I64(OVERLAP_N)])
        .expect("spawn c2");
    let started = Instant::now();
    let answers = match vm.join_nursery(n) {
        Ok(JoinOutcome::Joined(spans)) => spans,
        outcome => panic!("the join joins: {outcome:?}"),
    };
    let t2 = started.elapsed();
    assert_eq!(answers, vec![
        FrameAnswer::one(Value::I64(spin_answer(OVERLAP_N))),
        FrameAnswer::one(Value::I64(spin_answer(OVERLAP_N))),
    ]);
    assert_eq!(vm.worker_owned_drives(), 2, "one batch, two rides");
    assert!(
        t2 * 3 < t_seq * 2,
        "the siblings overlapped: two sequential rides {t_seq:?}, the batch {t2:?}"
    );
}

#[test]
fn the_shutdown_flag_cuts_a_running_batch() {
    let mut vm = Vm::new(mx_registry());
    vm.enable_multithread_executor();
    let stop = Arc::new(AtomicBool::new(false));
    vm.set_shutdown_flag(Arc::clone(&stop));
    let n = vm.open_root_nursery();
    let c1 = vm
        .spawn_fiber_in(n, "mx", "loop_forever", &[])
        .expect("spawn c1");
    let c2 = vm
        .spawn_fiber_in(n, "mx", "loop_forever", &[])
        .expect("spawn c2");
    // the flag flips while the batch holds the host: the pump reads the
    // host's own door, raises the per-cargo shutdown bits, the rides
    // park at their next quanta edge, and the sweep's standing door
    // observation cuts the homed loopers — the whole answer bounded
    let setter_stop = Arc::clone(&stop);
    let setter = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        setter_stop.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let outcome = vm.join_nursery(n);
    let elapsed = started.elapsed();
    setter.join().expect("the flag's setter lands");
    assert_eq!(
        outcome,
        Ok(JoinOutcome::Failed(vec![
            ChildOutcome::Cancelled,
            ChildOutcome::Cancelled,
        ]))
    );
    assert!(
        vm.shutdown_observed(),
        "the observation is the host's to read"
    );
    assert_eq!(vm.worker_owned_drives(), 2, "the loopers rode one batch");
    assert!(
        elapsed < Duration::from_secs(10),
        "the pump bounds the shutdown batch: {elapsed:?}"
    );
    assert_eq!(vm.fiber_state(c1), Some(FiberState::Dead));
    assert_eq!(vm.fiber_state(c2), Some(FiberState::Dead));
    assert_eq!(
        vm.nursery_state(n),
        Some(NurseryState::Dead),
        "the nursery consumed"
    );
    assert_eq!(vm.nursery_cancelled(n), Some(true), "the flag stays up");
}

#[test]
fn the_reactor_wake_cuts_a_running_batch() {
    use ds_vm::reactor::{Direction, IoHandle, Reactor, ReactorError, TokenEvent};

    // the signalfd host's stand-in: one externally flipped wake
    // answering the reserved shutdown token, its registration rows
    // no-ops because the pump and the drive's own drain read the
    // wake alone
    struct WakeReactor(Arc<AtomicBool>);

    impl Reactor for WakeReactor {
        fn register(
            &mut self,
            _handle: IoHandle,
            _dir: Direction,
            _token: u64,
        ) -> Result<(), ReactorError> {
            Ok(())
        }

        fn deregister(&mut self, _handle: IoHandle) -> Result<(), ReactorError> {
            Ok(())
        }

        fn poll(
            &mut self,
            _timeout: Option<Duration>,
            events: &mut Vec<TokenEvent>,
        ) -> Result<(), ReactorError> {
            events.clear();
            if self.0.load(Ordering::Relaxed) {
                events.push(TokenEvent {
                    token: ds_vm::reactor::SHUTDOWN_TOKEN,
                    read: true,
                    write: false,
                    hup: false,
                });
            }
            Ok(())
        }
    }

    // the reactor-only host: no flag door stands, the interest's wake
    // is the one source, and it lands while the batch holds the host —
    // only the pump's own drain can see it there
    let wake = Arc::new(AtomicBool::new(false));
    let mut vm = Vm::new(mx_registry());
    vm.install_reactor(Box::new(WakeReactor(Arc::clone(&wake))));
    vm.watch_shutdown(IoHandle(0))
        .expect("the interest stands on the reactor");
    vm.enable_multithread_executor();
    let n = vm.open_root_nursery();
    let c1 = vm
        .spawn_fiber_in(n, "mx", "loop_forever", &[])
        .expect("spawn c1");
    let c2 = vm
        .spawn_fiber_in(n, "mx", "loop_forever", &[])
        .expect("spawn c2");
    let setter_wake = Arc::clone(&wake);
    let setter = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        setter_wake.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let outcome = vm.join_nursery(n);
    let elapsed = started.elapsed();
    setter.join().expect("the wake's setter lands");
    assert_eq!(
        outcome,
        Ok(JoinOutcome::Failed(vec![
            ChildOutcome::Cancelled,
            ChildOutcome::Cancelled,
        ]))
    );
    assert!(
        vm.shutdown_observed(),
        "the wake flowed through the host's observation"
    );
    assert_eq!(vm.worker_owned_drives(), 2, "the loopers rode one batch");
    assert!(
        elapsed < Duration::from_secs(10),
        "the pump bounds the shutdown batch: {elapsed:?}"
    );
    assert_eq!(vm.fiber_state(c1), Some(FiberState::Dead));
    assert_eq!(vm.fiber_state(c2), Some(FiberState::Dead));
    assert_eq!(
        vm.nursery_state(n),
        Some(NurseryState::Dead),
        "the nursery consumed"
    );
}

#[test]
fn a_bouncing_sibling_and_a_computing_sibling_share_one_batch() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "chan_child", &[Value::I64(5)])
            .expect("spawn chan");
        vm.spawn_fiber_in(n, "mx", "spin_down", &[Value::I64(SPIN_N)])
            .expect("spawn spin");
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

    assert_eq!(off_answers, vec![
        FrameAnswer::one(Value::I64(1100)),
        FrameAnswer::one(Value::I64(spin_answer(SPIN_N))),
    ]);
    assert_eq!(
        on_answers, off_answers,
        "the batched bounce's re-entry is invisible"
    );
    assert_eq!(
        on.worker_owned_drives(),
        2,
        "both children rode the one batch"
    );
    let worker = on.last_worker_thread().expect("a worker drove");
    assert_ne!(worker, thread::current().id(), "a worker thread drove");
}

#[test]
fn an_own_store_ref_entry_child_rides_the_batch() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let word = recycled_slot_word(vm, "own_str_maker", &[]);
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "own_ref_child", &[word])
            .expect("spawn the rider");
        match vm.join_nursery(n) {
            Ok(JoinOutcome::Joined(spans)) => spans,
            outcome => panic!("the join joins: {outcome:?}"),
        }
    };

    // the default-off run: the single-thread executor, zero rides
    let mut off = Vm::new(mx_registry());
    let off_answers = program(&mut off);
    assert_eq!(off.worker_owned_drives(), 0);

    let mut on = Vm::new(mx_registry());
    on.enable_multithread_executor();
    let on_answers = program(&mut on);

    assert_eq!(off_answers, vec![FrameAnswer::one(Value::Bool(true))]);
    assert_eq!(on_answers, off_answers, "the ride is invisible");
    // the maker (scalar entry) and the rider (own-store `Ref` entry,
    // its heap read routing the moved store worker-side before the
    // channel seam bounces it home) both rode
    assert_eq!(on.worker_owned_drives(), 2);
    let worker = on.last_worker_thread().expect("a worker drove");
    assert_ne!(worker, thread::current().id(), "a worker thread drove");
}

#[test]
fn a_mixed_frame_ships_the_own_store_children_and_gates_the_foreign_one() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let word = recycled_slot_word(vm, "own_str_maker", &[]);
        let foreign = vm.intern_str("hello");
        let n = vm.open_root_nursery();
        // the rider spawns first: the recycled slot is the first dead
        // slot, and the own-store word names exactly that slot
        vm.spawn_fiber_in(n, "mx", "own_ref_child", &[word])
            .expect("spawn c1");
        vm.spawn_fiber_in(n, "mx", "spin_down", &[Value::I64(SPIN_N)])
            .expect("spawn c2");
        vm.spawn_fiber_in(n, "mx", "ref_child", &[foreign])
            .expect("spawn c3");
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

    assert_eq!(off_answers, vec![
        FrameAnswer::one(Value::Bool(true)),
        FrameAnswer::one(Value::I64(spin_answer(SPIN_N))),
        FrameAnswer::one(Value::I64(7)),
    ]);
    assert_eq!(on_answers, off_answers);
    // the maker, then the one batch carrying the two gate-passing
    // children of the mixed frame; the foreign-word child the sweep
    // drives sequentially
    assert_eq!(on.worker_owned_drives(), 3);
    let worker = on.last_worker_thread().expect("a worker drove");
    assert_ne!(worker, thread::current().id(), "a worker thread drove");
}

#[test]
fn an_own_store_word_with_a_foreign_edge_inside_stays_on_the_host() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        // stage one: the holder builds an own-store chan around the
        // foreign word — the send stocks the buffer, the holder
        // completes with the chan word, its slot dies
        let foreign = vm.intern_str("hello");
        let n1 = vm.open_root_nursery();
        vm.spawn_fiber_in(n1, "mx", "chan_holder", &[foreign])
            .expect("spawn the holder");
        let chan = match vm.join_nursery(n1) {
            Ok(JoinOutcome::Joined(spans)) => spans[0].as_slice()[0],
            outcome => panic!("the holder joins: {outcome:?}"),
        };
        // stage two: the drainer at the recycled slot holds the
        // own-store chan word, but the store-reachable graph reaches the
        // buffered foreign edge — the walk refuses it (a worker-runnable
        // block read would hand the foreign word into its possession)
        let n2 = vm.open_root_nursery();
        vm.spawn_fiber_in(n2, "mx", "buffered_recv_child", &[chan])
            .expect("spawn the drainer");
        match vm.join_nursery(n2) {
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

    assert_eq!(off_answers, vec![FrameAnswer::one(Value::I64(7))]);
    assert_eq!(on_answers, off_answers);
    assert_eq!(
        on.worker_owned_drives(),
        0,
        "the walk refuses the foreign edge and the sequential drive takes both children"
    );
}

/// The walk's cycle safety: the entry word names a list holding itself,
/// so a walk without a seen set never terminates. The child must ride —
/// neither hang nor refuse — and answer the sequential run's own word.
#[test]
fn a_cyclic_entry_graph_rides_the_batch() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let word = recycled_slot_word(vm, "self_list_maker", &[]);
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "ref_child", &[word])
            .expect("spawn the rider");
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

    assert_eq!(off_answers, vec![FrameAnswer::one(Value::I64(7))]);
    assert_eq!(on_answers, off_answers, "the cycle's ride is invisible");
    assert_eq!(on.worker_owned_drives(), 2, "the maker and the rider rode");
}

/// The walk's diamond: two entry words name one object, so the walk
/// reaches it twice. The second visit must neither re-walk the graph nor
/// refuse the child.
#[test]
fn a_shared_object_reached_by_two_entry_words_rides_the_batch() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let word = recycled_slot_word(vm, "self_list_maker", &[]);
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "ref_pair_child", &[word, word])
            .expect("spawn the rider");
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

    assert_eq!(off_answers, vec![FrameAnswer::one(Value::I64(7))]);
    assert_eq!(
        on_answers, off_answers,
        "the shared root's ride is invisible"
    );
    assert_eq!(on.worker_owned_drives(), 2, "the maker and the rider rode");
}

/// The walk's per-kind descent, the accepting direction: a closure's
/// captures, a map's rows, a cell's held span, and an arena's live slots
/// each hold an own-store `Ref` edge, so the holder's word must pass the
/// gate and ride exactly like the chan-element and string pins.
#[test]
fn the_walk_descends_every_owned_payload_kind() {
    for kind in [
        "closure_holder",
        "map_holder",
        "cell_holder",
        "arena_holder",
    ] {
        let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
            let own = recycled_slot_word(vm, "own_str_maker", &[]);
            // the holder takes the slot the word names, so `own` is its
            // own store's word
            let held = recycled_slot_word(vm, kind, &[own]);
            let n = vm.open_root_nursery();
            vm.spawn_fiber_in(n, "mx", "ref_child", &[held])
                .expect("spawn the rider");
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

        assert_eq!(off_answers, vec![FrameAnswer::one(Value::I64(7))], "{kind}");
        assert_eq!(on_answers, off_answers, "{kind}: the ride is invisible");
        assert_eq!(
            on.worker_owned_drives(),
            3,
            "{kind}: the maker, the holder, and the rider rode"
        );
    }
}

/// The walk's per-kind descent, the refusing direction: the same four
/// payload kinds holding a foreign word keep the rider on the host — the
/// walk must reach the edge inside the payload, not only the payload's own
/// word.
#[test]
fn the_walk_refuses_a_foreign_edge_inside_every_owned_payload_kind() {
    for kind in [
        "closure_holder",
        "map_holder",
        "cell_holder",
        "arena_holder",
    ] {
        let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
            // the holder's own entry word is the foreign one, so it stays
            // on the host; its answer still names the recycled slot the
            // rider then takes
            let foreign = vm.intern_str("hello");
            let held = recycled_slot_word(vm, kind, &[foreign]);
            let n = vm.open_root_nursery();
            vm.spawn_fiber_in(n, "mx", "ref_child", &[held])
                .expect("spawn the rider");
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

        assert_eq!(off_answers, vec![FrameAnswer::one(Value::I64(7))], "{kind}");
        assert_eq!(on_answers, off_answers, "{kind}: the ride is invisible");
        assert_eq!(
            on.worker_owned_drives(),
            0,
            "{kind}: the walk refuses the edge inside the payload"
        );
    }
}

/// The cell seam's bounce: the construction is the dispatcher's own step,
/// so a worker parks it and the host re-executes it — the round trip
/// answers whole, never a worker-side cell.
#[test]
fn a_cell_construction_bounces_home_whole() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let n = vm.open_root_nursery();
        vm.spawn_fiber_in(n, "mx", "cell_child", &[Value::I64(41)])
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

    // non-vacuous: the answer is the word the construction took, read
    // back out of the cell
    assert_eq!(off_answers, vec![FrameAnswer::one(Value::I64(41))]);
    assert_eq!(on_answers, off_answers, "the bounce re-entry is invisible");
    assert_eq!(on.worker_owned_drives(), 1, "the child rode once");
}

/// The world surface's bounce: a worker holds no platform table, so the
/// call's resolution parks and the host re-executes it — the op answers
/// whole, the sequential run's own word.
#[test]
fn a_platform_native_bounces_home_whole() {
    let program = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let n = vm.open_root_nursery();
        // the epoch: a fixed instant, so both drives read the one host
        // offset
        vm.spawn_fiber_in(n, "mx", "platform_child", &[Value::I64(0)])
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

    assert_eq!(on_answers, off_answers, "the bounce re-entry is invisible");
    assert_eq!(on.worker_owned_drives(), 1, "the child rode once");
    // non-vacuous: the answer is a real UTC offset, not a stale word
    let offset = match off_answers[0].as_slice()[0] {
        Value::I64(offset) => offset,
        other => panic!("utc_offset answers an int: {other:?}"),
    };
    assert!(
        (-14 * 3600..=14 * 3600).contains(&offset),
        "the answer is a UTC offset: {offset}"
    );
}

/// The fixture's bound module over the real cdylib, plus `ds_add`'s
/// export enumeration index. One build, two loads — the loader's
/// reference counting keeps both live.
fn bound_math() -> (BoundModule, BoundModule, u32) {
    let (bytes, path) = support::bound_cdylib_bytes("ds-mx-bound-");
    let names = ds_ffi::enumerate(&bytes).expect("the export tables read");
    let index = names
        .iter()
        .position(|name| name == "ds_add")
        .expect("the fixture exports ds_add");
    let bind = || {
        let library = ds_ffi::Library::open(&path).expect("the loader takes the fixture");
        BoundModule::bind(library, &bytes).expect("the fixture binds")
    };
    (
        bind(),
        bind(),
        u32::try_from(index).expect("the export index fits u32"),
    )
}

/// The registry with the bound-value fixtures: the standard module
/// extended with the callable-value child and the stub it names, and
/// the real cdylib installed as `math`.
fn mx_registry_with_bound(bound: BoundModule, ds_add: u32) -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install_platform(Platform::new("probe", &[Capability::Time]));
    let mut fns = mx_functions();
    let stub_index = u32::try_from(fns.len() + 1).expect("the stub index fits u32");
    fns.push(bound_value_child_def(stub_index));
    fns.push(bound_stub_def(ds_add));
    reg.install(ModuleVersion::new("mx", fns).expect("valid fixture module"));
    reg.install_bound("math", bound);
    reg
}

/// `(x: int) -> int`: the callable-value word staged in the child's own
/// frame calling through it — `CALLS` resolves the plain function word
/// naming the bound extern's stub, `ds_add(x, 22)`. The scalar entry
/// rides the executor's gate like any scalar child.
fn bound_value_child_def(stub: u32) -> FunctionDef {
    def(
        "bound_value_child",
        &[I64, SlotType::Fn, I64, I64],
        1,
        2,
        vec![
            Const::FuncRef(ConstFuncRef::Named {
                module: "mx".into(),
                func: stub,
            }), // k0: the callable value
            Const::I64(22), // k1: the constant second argument
        ],
        &[
            Uop::Funcf { frame_slots: 4 },
            Uop::Kconst { dst: 1, kidx: k(0) }, // the value word materializes
            Uop::Mov { dst: 2, src: 0 },        // stage x
            Uop::Kimm { dst: 3, kidx: k(1) },   // stage 22
            Uop::Calls {
                callee_slot: 1,
                nargs: 2,
            }, /* the call through the value; the answer
                                                 * overlays slot 2 */
            Uop::Ret { src: 2 },
        ],
    )
}

/// The bound extern's callable-value stub, hand-assembled: the plain
/// one-CALL body the plan-time mint spells — the parameters stage into
/// the argument area, the CALL names the bound constant, the answer
/// returns.
fn bound_stub_def(ds_add: u32) -> FunctionDef {
    def(
        "ds_add$stub",
        &[I64, I64, I64, I64],
        2,
        2,
        vec![Const::FuncRef(ConstFuncRef::Bound {
            module: "math".into(),
            index: ds_add,
            ret: BoundRet::Int,
            params: Vec::new(),
        })],
        &[
            Uop::Funcf { frame_slots: 4 },
            Uop::Mov { dst: 2, src: 0 }, // the parameters stage
            Uop::Mov { dst: 3, src: 1 },
            Uop::Call {
                callee: k(0),
                nargs: 2,
            }, // the one bound CALL: the answer overlays slot 2
            Uop::Ret { src: 2 },
        ],
    )
}

/// The bound seam's bounce: a worker holds no bound table, so the
/// stub's CALL resolution parks the instruction and the host re-executes
/// it — the call through the value answers whole, the sequential run's
/// own word. The plain-pool twin of this shape (the fork pool's refusal)
/// is the fork-pool suite's pin.
#[test]
fn a_bound_call_through_the_value_bounces_home_whole() {
    let (bound, pool_bound, ds_add) = bound_math();
    let drive = |vm: &mut Vm| -> Vec<FrameAnswer> {
        let nursery = vm.open_root_nursery();
        vm.spawn_fiber_in(nursery, "mx", "bound_value_child", &[Value::I64(20)])
            .expect("spawn the bound child");
        match vm.join_nursery(nursery) {
            Ok(JoinOutcome::Joined(spans)) => spans,
            outcome => panic!("the join joins: {outcome:?}"),
        }
    };

    let mut off = Vm::new(mx_registry_with_bound(bound, ds_add));
    let off_answers = drive(&mut off);
    assert_eq!(off.worker_owned_drives(), 0);
    assert_eq!(
        off_answers,
        vec![FrameAnswer::one(Value::I64(42))],
        "the sequential drive answers ds_add(20, 22)"
    );

    let mut on = Vm::new(mx_registry_with_bound(pool_bound, ds_add));
    on.enable_multithread_executor();
    let on_answers = drive(&mut on);
    assert_eq!(on_answers, off_answers, "the bounce re-entry is invisible");
    assert_eq!(on.worker_owned_drives(), 1, "the child rode once");
    let worker = on.last_worker_thread().expect("a worker drove");
    assert_ne!(worker, thread::current().id(), "a worker thread drove");
}

/// The resolution refusal under the opt-in: a scalar-entry child calls
/// its own module name shadowed by a native table's row (the box store's
/// staging prefix) with an arity the module's own function refuses, the
/// staged span carrying a deinit stamp — the call site mints the hook
/// fact a refusal owes. A worker-owned drive bounces the whole
/// resolution to the host without minting (the shadow door's mint skip),
/// so the host redo mints the fact once and the trap's teardown fires it
/// once; a stranded worker-side duplicate would fire twice or gate out
/// against a replaced slot. The opt-in-off run answers byte-identically.
#[test]
fn a_refused_stamped_call_fires_its_fact_once_across_the_opt_in() {
    fn refused_call_child_def() -> FunctionDef {
        def(
            "refused_call",
            &[I64, Raw, Raw, Raw, Raw, Raw],
            1,
            4,
            vec![
                Const::FuncRef(ConstFuncRef::Named {
                    module: "mxb".into(),
                    func: 0,
                }),
                Const::Str("payload".into()),
                Const::I64(1),
                Const::I64(9),
            ],
            &[
                Uop::Funcf { frame_slots: 6 },
                // the staged span: the prefix word, the payload, the
                // hook's function-table index, the stamp
                Uop::Kimm { dst: 2, kidx: k(3) },
                Uop::KstrBorrow { dst: 3, kidx: k(1) },
                Uop::Kimm { dst: 4, kidx: k(2) },
                Uop::TagNew {
                    dst: 5,
                    tag: HOOK_STAMP,
                },
                // four words against the module's own one-parameter
                // entry: the resolution refuses, the staged stamp minting
                // the refusal's hook fact
                Uop::Call {
                    callee: k(0),
                    nargs: 4,
                },
                Uop::Ret { src: 0 },
            ],
        )
    }

    fn refused_call_hook_def() -> FunctionDef {
        def(
            "res$deinit",
            &[Ref, Bool, Raw],
            1,
            1,
            vec![
                Const::FuncRef(ConstFuncRef::Named {
                    module: "std".into(),
                    func: 0,
                }),
                Const::Str("fired".into()),
                Const::Bool(false),
            ],
            &[
                Uop::Funcf { frame_slots: 3 },
                Uop::KstrBorrow { dst: 2, kidx: k(1) },
                Uop::Call {
                    callee: k(0),
                    nargs: 1,
                },
                Uop::Kconst { dst: 1, kidx: k(2) },
                Uop::Ret { src: 1 },
            ],
        )
    }

    let refused_registry = || {
        let mut reg = ModuleRegistry::new();
        reg.install_native("builtin", builtin_module());
        reg.install_platform(Platform::std());
        reg.install(
            ModuleVersion::new("mxb", vec![
                refused_call_child_def(),
                refused_call_hook_def(),
            ])
            .expect("valid fixture module"),
        );
        // the module's own name shadowed by a native table: row 0 is the
        // box store's, whose prefix names the payload boundary the
        // refusal's fact strip reads
        let mut table = builtin_module();
        table.swap(0, BUILTIN_BOX_SET as usize);
        reg.install_native("mxb", table);
        reg
    };

    let program = |vm: &mut Vm| -> Vec<ChildOutcome> {
        let nursery = vm.open_root_nursery();
        vm.spawn_fiber_in(nursery, "mxb", "refused_call", &[Value::I64(1)])
            .expect("spawn the refusing child");
        match vm.join_nursery(nursery) {
            Ok(JoinOutcome::Failed(outcomes)) => outcomes,
            outcome => panic!("the refused call fails the join: {outcome:?}"),
        }
    };

    let mut off = Vm::new(refused_registry());
    off.capture_output();
    let off_outcomes = program(&mut off);
    assert_eq!(off.worker_owned_drives(), 0);
    assert_eq!(
        off.captured_output(),
        b"fired\n",
        "the refusal's fact fires once"
    );

    let mut on = Vm::new(refused_registry());
    on.capture_output();
    on.enable_multithread_executor();
    let on_outcomes = program(&mut on);
    assert_eq!(on.worker_owned_drives(), 1, "the child rode once");
    assert_eq!(
        on_outcomes, off_outcomes,
        "the bounce and the host redo answer the sequential trap"
    );
    assert_eq!(
        on.captured_output(),
        b"fired\n",
        "the fact fires exactly once: no worker-side duplicate rides the bounce"
    );
}
