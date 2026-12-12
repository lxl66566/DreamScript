//! The bounded channel e2e: a
//! heap-object channel whose buffer lives on the creating fiber's store,
//! hand-assembled programs over the three builtin seams (`chan_new` 87,
//! `chan_send` 88, `chan_recv` 89), and the host nursery face to drive
//! children. What the fixtures pin:
//!
//! - the fast paths: send stocks the buffer, recv drains it FIFO, the answers land at the call
//!   sites like any native's.
//! - park on empty: a child recv'ing an empty channel parks (the drive never blocks), a later
//!   sibling's send wakes it through the scheduler's delivery, and the received word lands at the
//!   parked call site.
//! - park on full: a sender past the bound parks, the receiving sibling's drain refills the freed
//!   slot from the parked sender's staged payload.
//! - the tail shapes: a child whose entry frame tail-calls recv parks with the final-delivery
//!   sentinel, the wake completing the fiber with the received word as its answer.
//! - cross-heap payloads: a child's own-heap string deposits into the parent-owned buffer (the
//!   foreign-post funnel's edge count) and the receiving fiber reads it back content-equal.
//! - the guarded stamp strip: a guarded send stages its guard band, window word, deinit index, and
//!   guarded tag after the value span, and the strip leaves exactly the value span — the recv's
//!   answer stops at the value's last word, a tight overlay frame taking it with no spare word and
//!   the word past a wider overlay area keeping its own content.
//! - the stall guard: a recv with no live sender is the honest deadlock (`SchedulerDeadlock`), and
//!   `chan_new` refuses a bound below one.
//! - cancellation: a channel-parked child under a sibling's first failure is cut at the
//!   resume-shaped point, the boundary reporting it `Cancelled`.
//! - the refusal doors: a deposit or park the seam refuses (a disagreeing element stride, a word
//!   that names no channel), the drain's refill onto a disagreeing stride, and the rendezvous
//!   deposit all answer their trap after the staging minted the payload's hook fact — the fact
//!   fires at the trap's teardown, exactly once.
//! - the eager start: a spawned-but-unentered nursery child runs while its joiner parks on the
//!   empty channel's recv (the in-language nursery block's own child the only sender), and a first
//!   child's trap stays contained to the boundary while the later sibling's send still lands.

use ds_vm::{
    ChildOutcome, Const, ConstFuncRef, FIBER_ROOT, FiberState, FrameAnswer, FunctionDef, IoDrive,
    JoinOutcome, ModuleRegistry, ModuleVersion, Trap, Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{Bool, I64, Raw, Ref},
        native::{HOOK_STAMP, HOOK_STAMP_GUARDED},
        uop::Uop,
    },
    assemble,
    native::{
        BUILTIN_CHAN_NEW, BUILTIN_CHAN_RECV, BUILTIN_CHAN_SEND, BUILTIN_CHAN_SEND_DEADLINE,
        BUILTIN_NURSERY_JOIN, BUILTIN_NURSERY_OPEN, BUILTIN_NURSERY_SPAWN,
    },
    platform::{Capability, Platform, STD_NAME},
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

/// A deadline far past every refusal fixture's completion.
const SPARE: i64 = 5_000_000_000;

fn builtin(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "builtin".into(),
        func: index,
    })
}

/// The shared pool: the three seams, then the int payloads.
fn pool() -> Vec<Const> {
    vec![
        builtin(BUILTIN_CHAN_NEW),  // k0
        builtin(BUILTIN_CHAN_SEND), // k1
        builtin(BUILTIN_CHAN_RECV), // k2
        Const::I64(41),             // k3
        Const::I64(77),             // k4
        Const::I64(100),            // k5: the FIFO fold's radix
        Const::I64(0),              // k6: the rendezvous bound
    ]
}

fn def(name: &str, slots: &[SlotType], params: usize, args: usize, body: &[Uop]) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool: pool(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

fn registry(defs: Vec<FunctionDef>) -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install(ModuleVersion::new("ch", defs).expect("valid fixture module"));
    reg
}

/// `main(cap: int) -> int`: new, two sends, two recvs, the sum — the fast
/// paths with no fiber ever parking, FIFO order pinned by the summands.
fn fast_main_def() -> FunctionDef {
    def("main", &[I64, Ref, I64, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 5 },
        Uop::Mov { dst: 3, src: 0 },
        Uop::Call {
            callee: k(0),
            nargs: 1,
        },
        // slot 1 keeps the channel word across the overlay-clobbering calls
        Uop::Mov { dst: 1, src: 3 },
        Uop::Mov { dst: 3, src: 1 },
        Uop::Kimm { dst: 4, kidx: k(3) },
        Uop::Call {
            callee: k(1),
            nargs: 2,
        },
        Uop::Mov { dst: 3, src: 1 },
        Uop::Kimm { dst: 4, kidx: k(4) },
        Uop::Call {
            callee: k(1),
            nargs: 2,
        },
        // the widened recv answers the ok tag at overlay word 0 and the
        // payload beside it: the element reads off word 1
        Uop::Mov { dst: 3, src: 1 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        Uop::Mov { dst: 2, src: 4 },
        Uop::Mov { dst: 3, src: 1 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        Uop::Mov { dst: 3, src: 4 },
        // first*100 + second: 41 then 77 answers 4177, order-sensitive
        Uop::Kimm { dst: 4, kidx: k(5) },
        Uop::MulI64 {
            dst: 2,
            lhs: 2,
            rhs: 4,
        },
        Uop::AddI64 {
            dst: 2,
            lhs: 2,
            rhs: 3,
        },
        Uop::Ret { src: 2 },
    ])
}

#[test]
fn the_fast_paths_round_trip_fifo() {
    let mut vm = Vm::new(registry(vec![fast_main_def()]));
    let answer = vm
        .run("ch", "main", &[Value::I64(2)])
        .expect("fast paths run");
    assert_eq!(
        answer,
        FrameAnswer::one(Value::I64(4177)),
        "41 then 77 drain in order"
    );
}

/// `recv_child(ch) -> int`: one recv — the parking probe at a plain call.
fn recv_child_def() -> FunctionDef {
    def("recv_child", &[Ref, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        Uop::Ret { src: 2 },
    ])
}

/// `send_child(ch) -> int`: one send of 77, the unit answered — the waker.
fn send_child_def() -> FunctionDef {
    def("send_child", &[Ref, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(4) },
        Uop::Call {
            callee: k(1),
            nargs: 2,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `make(cap: int) -> chan`: the host-held construction seam.
fn make_def() -> FunctionDef {
    def("make", &[I64, Raw], 1, 1, &[
        Uop::Funcf { frame_slots: 2 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Call {
            callee: k(0),
            nargs: 1,
        },
        Uop::Ret { src: 1 },
    ])
}

fn channel_of(vm: &mut Vm, cap: i64) -> Value {
    vm.run("ch", "make", &[Value::I64(cap)])
        .expect("construction runs")
        .as_slice()
        .first()
        .copied()
        .expect("the channel word")
}

#[test]
fn a_parked_recv_wakes_through_the_siblings_send() {
    let mut vm = Vm::new(registry(vec![
        make_def(),
        recv_child_def(),
        send_child_def(),
    ]));
    let ch = channel_of(&mut vm, 1);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "recv_child", &[ch])
        .expect("spawn the receiver");
    vm.spawn_fiber_in(nursery, "ch", "send_child", &[ch])
        .expect("spawn the sender");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(77)),
                "the parked receiver's answer landed at its call site"
            );
            assert_eq!(
                spans[1],
                FrameAnswer::one(Value::I64(0)),
                "the sender's unit"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

/// `sender2(ch) -> int`: two sends past a bound of one — the second parks.
fn sender2_def() -> FunctionDef {
    def("sender2", &[Ref, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(3) },
        Uop::Call {
            callee: k(1),
            nargs: 2,
        },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(4) },
        Uop::Call {
            callee: k(1),
            nargs: 2,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `recvr2(ch) -> int`: two recvs, the pair folded — the refiller.
fn recvr2_def() -> FunctionDef {
    def("recvr2", &[Ref, I64, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 4 },
        Uop::Mov { dst: 2, src: 0 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        Uop::Mov { dst: 1, src: 3 },
        Uop::Mov { dst: 2, src: 0 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        Uop::Mov { dst: 2, src: 3 },
        // first*100 + second: 41 then 77 answers 4177 across the park
        Uop::Kimm { dst: 3, kidx: k(5) },
        Uop::MulI64 {
            dst: 1,
            lhs: 1,
            rhs: 3,
        },
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 2,
        },
        Uop::Ret { src: 1 },
    ])
}

#[test]
fn a_parked_sender_refills_from_the_receivers_drain() {
    let mut vm = Vm::new(registry(vec![make_def(), sender2_def(), recvr2_def()]));
    let ch = channel_of(&mut vm, 1);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "sender2", &[ch])
        .expect("spawn the sender");
    vm.spawn_fiber_in(nursery, "ch", "recvr2", &[ch])
        .expect("spawn the receiver");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(0)),
                "the parked sender woke with the unit word"
            );
            assert_eq!(
                spans[1],
                FrameAnswer::one(Value::I64(4177)),
                "both payloads crossed in order, the parked one refilled into the freed slot"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

/// `tail_recv(ch) -> int`: one recv at the entry frame — the park
/// delivers the tagged answer at the parked call site and the payload
/// returns the fiber's answer (the widened union's span re-spans at the
/// call site, so the recv is no tail call).
fn tail_recv_def() -> FunctionDef {
    def("tail_recv", &[Ref, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        Uop::Ret { src: 2 },
    ])
}

#[test]
fn an_entry_frame_recv_parks_and_completes_with_the_delivered_word() {
    let mut vm = Vm::new(registry(vec![
        make_def(),
        tail_recv_def(),
        send_child_def(),
    ]));
    let ch = channel_of(&mut vm, 1);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "tail_recv", &[ch])
        .expect("spawn the tail receiver");
    vm.spawn_fiber_in(nursery, "ch", "send_child", &[ch])
        .expect("spawn the sender");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(77)),
                "the sentinel park completed with the delivered word as the fiber's answer"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

/// `str_send_child(ch) -> int`: loads its own-heap string const and sends
/// it — the cross-heap deposit through the foreign-post funnel.
fn str_send_child_def() -> FunctionDef {
    FunctionDef {
        name: "str_send_child".into(),
        layout: FrameLayout::new(vec![Ref, Raw, Raw, Raw], 1, 2).expect("valid fixture layout"),
        pool: vec![
            builtin(BUILTIN_CHAN_NEW),
            builtin(BUILTIN_CHAN_SEND),
            builtin(BUILTIN_CHAN_RECV),
            Const::I64(41),
            Const::Str("cross-heap".into()),
        ],
        code: assemble(&[
            Uop::Funcf { frame_slots: 4 },
            Uop::Mov { dst: 2, src: 0 },
            Uop::Kstr { dst: 3, kidx: k(4) },
            Uop::Call {
                callee: k(1),
                nargs: 2,
            },
            Uop::Ret { src: 2 },
        ])
        .expect("fixture body encodes"),
    }
}

/// `str_recv_child(ch) -> bool`: recvs the foreign string and compares it
/// content-equal against its own heap's interned copy — the payload
/// crossed heaps intact.
fn str_recv_child_def() -> FunctionDef {
    FunctionDef {
        name: "str_recv_child".into(),
        layout: FrameLayout::new(vec![Ref, Raw, Raw, Raw], 1, 2).expect("valid fixture layout"),
        pool: vec![
            builtin(BUILTIN_CHAN_NEW),
            builtin(BUILTIN_CHAN_SEND),
            builtin(BUILTIN_CHAN_RECV),
            Const::I64(41),
            Const::Str("cross-heap".into()),
        ],
        code: assemble(&[
            Uop::Funcf { frame_slots: 4 },
            Uop::Mov { dst: 2, src: 0 },
            Uop::Call {
                callee: k(2),
                nargs: 1,
            },
            Uop::Mov { dst: 1, src: 3 },
            Uop::Kstr { dst: 3, kidx: k(4) },
            Uop::EqStr {
                dst: 1,
                lhs: 1,
                rhs: 3,
            },
            Uop::Ret { src: 1 },
        ])
        .expect("fixture body encodes"),
    }
}

#[test]
fn a_childs_own_heap_string_crosses_through_the_channel() {
    let mut vm = Vm::new(registry(vec![
        make_def(),
        str_recv_child_def(),
        str_send_child_def(),
    ]));
    let ch = channel_of(&mut vm, 1);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "str_recv_child", &[ch])
        .expect("spawn the receiver");
    vm.spawn_fiber_in(nursery, "ch", "str_send_child", &[ch])
        .expect("spawn the sender");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::Bool(true)),
                "the foreign payload read back content-equal on the receiving heap"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

#[test]
fn a_recv_with_no_live_sender_is_the_honest_deadlock() {
    // a dedicated module: the make+recv pair never stocks the buffer
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("dl", vec![
            make_def(),
            recv_child_def(),
            def("main", &[I64, Ref, Raw, Raw], 0, 2, &[
                Uop::Funcf { frame_slots: 4 },
                Uop::Kimm { dst: 0, kidx: k(3) },
                Uop::Mov { dst: 2, src: 0 },
                Uop::Call {
                    callee: k(0),
                    nargs: 1,
                },
                Uop::Mov { dst: 1, src: 2 },
                Uop::Mov { dst: 2, src: 1 },
                Uop::Call {
                    callee: k(2),
                    nargs: 1,
                },
                Uop::Ret { src: 2 },
            ]),
        ])
        .expect("valid fixture module"),
    );
    let mut vm = Vm::new(reg);
    match vm.run("dl", "main", &[]) {
        Err(Trap::SchedulerDeadlock) => {},
        other => panic!("the stall guard answers the channel deadlock: {other:?}"),
    }
}

#[test]
fn a_negative_bound_refuses() {
    let mut vm = Vm::new(registry(vec![make_def()]));
    match vm.run("ch", "make", &[Value::I64(-1)]) {
        Err(Trap::ChanCapacity { cap }) => assert_eq!(cap, -1),
        other => panic!("the constructor refuses a negative bound: {other:?}"),
    }
}

#[test]
fn a_rendezvous_sender_parks_until_a_receive_takes_the_staged_span() {
    // bound zero: the buffer holds nothing, so the sender parks with
    // its staged span in the channel's own queue and the arriving
    // receive takes it whole — the waking peer the resumer, exactly the
    // buffered park's discipline
    let mut vm = Vm::new(registry(vec![
        make_def(),
        recv_child_def(),
        send_child_def(),
    ]));
    let ch = channel_of(&mut vm, 0);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "send_child", &[ch])
        .expect("spawn the sender");
    vm.spawn_fiber_in(nursery, "ch", "recv_child", &[ch])
        .expect("spawn the receiver");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(0)),
                "the parked rendezvous sender woke with the unit word"
            );
            assert_eq!(
                spans[1],
                FrameAnswer::one(Value::I64(77)),
                "the receiver took the staged span whole"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

#[test]
fn a_rendezvous_receiver_parks_and_the_send_pairs_directly() {
    // the other door: the receive parks first, and the send — with no
    // buffer room ever — hands its element straight to the parked
    // receiver through the deposit's edge counts and the release's
    // claim transfer
    let mut vm = Vm::new(registry(vec![
        make_def(),
        recv_child_def(),
        send_child_def(),
    ]));
    let ch = channel_of(&mut vm, 0);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "recv_child", &[ch])
        .expect("spawn the receiver");
    vm.spawn_fiber_in(nursery, "ch", "send_child", &[ch])
        .expect("spawn the sender");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(77)),
                "the parked receiver's answer landed at its call site"
            );
            assert_eq!(
                spans[1],
                FrameAnswer::one(Value::I64(0)),
                "the pairing send answered the unit word"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

#[test]
fn a_rendezvous_pair_answers_in_staged_order_across_a_reparking_sender() {
    // both of the sender's sends park (its own fiber re-parks after the
    // first wake), and the two receives take the staged spans in park
    // order — the queue is the channel's own, FIFO exactly the buffered
    // sender queue's
    let mut vm = Vm::new(registry(vec![make_def(), sender2_def(), recvr2_def()]));
    let ch = channel_of(&mut vm, 0);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "sender2", &[ch])
        .expect("spawn the sender");
    vm.spawn_fiber_in(nursery, "ch", "recvr2", &[ch])
        .expect("spawn the receiver");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(0)),
                "the twice-parked sender woke with the unit word both times"
            );
            assert_eq!(
                spans[1],
                FrameAnswer::one(Value::I64(4177)),
                "both payloads crossed in staged order"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

#[test]
fn a_parked_rendezvous_multi_word_span_crosses_whole() {
    // the staged span machinery the full-buffer park already owns: the
    // rendezvous take deposits the staged element (fixing the buffer's
    // element stride) and the pop answers the tag-less total of its
    // words — a wider payload needs no new seam
    let mut vm = Vm::new(registry(vec![
        make_def(),
        pair_recv_child_def(),
        pair_send_child_def(),
    ]));
    let ch = channel_of(&mut vm, 0);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "pair_send_child", &[ch])
        .expect("spawn the sender");
    vm.spawn_fiber_in(nursery, "ch", "pair_recv_child", &[ch])
        .expect("spawn the receiver");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(0)),
                "the parked rendezvous sender woke with the unit word"
            );
            assert_eq!(
                spans[1],
                FrameAnswer::one(Value::I64(4_177_001)),
                "the staged two-word span crossed word-for-word at the rendezvous"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

/// The guarded-stamp fixtures' pool: the channel seams beside the stamp's
/// staged words — the member value, the band's packed member word, the
/// window word, the deinit index, the sentinel staged past the value span,
/// and the fold's radix.
fn guard_pool() -> Vec<Const> {
    vec![
        builtin(BUILTIN_CHAN_NEW),  // k0
        builtin(BUILTIN_CHAN_SEND), // k1
        builtin(BUILTIN_CHAN_RECV), // k2
        Const::I64(41),             // k3: the member value's payload word
        Const::I64(7),              // k4: the member word (tag 7 at word 0)
        Const::I64(257),            // k5: the window word (span 1, width 1, one member)
        Const::I64(3),              // k6: the deinit index
        Const::I64(99),             // k7: the sentinel past the value span
        Const::I64(100),            // k8: the fold's radix
    ]
}

/// `guarded_sender(ch: Ref) -> int`: one guarded send of the two-word
/// member value `[tag 7, 41]` — the stamp stages the member word, the
/// window word, the deinit index, and the guarded tag after the value
/// span, the lowering's own staging order (the delivery discards the
/// fact, so the deinit index names no real function).
fn guarded_sender_def() -> FunctionDef {
    eager_def(
        "guarded_sender",
        &[Ref, Raw, Raw, Raw, Raw, Raw, Raw, Raw],
        1,
        7,
        guard_pool(),
        &[
            Uop::Funcf { frame_slots: 8 },
            Uop::Mov { dst: 1, src: 0 },
            Uop::TagNew { dst: 2, tag: 7 },
            Uop::Kimm { dst: 3, kidx: k(3) },
            Uop::Kimm { dst: 4, kidx: k(4) },
            Uop::Kimm { dst: 5, kidx: k(5) },
            Uop::Kimm { dst: 6, kidx: k(6) },
            Uop::TagNew {
                dst: 7,
                tag: HOOK_STAMP_GUARDED,
            },
            Uop::Call {
                callee: k(1),
                nargs: 7,
            },
            Uop::Ret { src: 1 },
        ],
    )
}

/// `nested_sender(ch: Ref) -> int`: one guarded send of the two-word
/// value `[5, 6]` under a two-member band — each union nesting level
/// stages its own member word, so the strip must drop one word per
/// level beside the window, index, and tag.
fn nested_sender_def() -> FunctionDef {
    eager_def(
        "nested_sender",
        &[Ref, Raw, Raw, Raw, Raw, Raw, Raw, Raw, Raw],
        1,
        8,
        vec![
            builtin(BUILTIN_CHAN_NEW),            // k0
            builtin(BUILTIN_CHAN_SEND),           // k1
            builtin(BUILTIN_CHAN_RECV),           // k2
            Const::I64(5),                        // k3: the value's first word
            Const::I64(6),                        // k4: the value's second word
            Const::I64(7),                        // k5: the outer member word (tag 7 at word 0)
            Const::I64(8 | (1 << 8)),             // k6: the inner member word (tag 8 at word 1)
            Const::I64(2 | (2 << 8) | (1 << 16)), // k7: the window (span 2, width 2, two members)
            Const::I64(3),                        // k8: the deinit index
        ],
        &[
            Uop::Funcf { frame_slots: 9 },
            Uop::Mov { dst: 1, src: 0 },
            Uop::Kimm { dst: 2, kidx: k(3) },
            Uop::Kimm { dst: 3, kidx: k(4) },
            Uop::Kimm { dst: 4, kidx: k(5) },
            Uop::Kimm { dst: 5, kidx: k(6) },
            Uop::Kimm { dst: 6, kidx: k(7) },
            Uop::Kimm { dst: 7, kidx: k(8) },
            Uop::TagNew {
                dst: 8,
                tag: HOOK_STAMP_GUARDED,
            },
            Uop::Call {
                callee: k(1),
                nargs: 8,
            },
            Uop::Ret { src: 1 },
        ],
    )
}

/// `wide_recv(ch: Ref) -> int`: one recv into an overlay area one word
/// wider than the value span — the word past the span stages a sentinel
/// the answer must leave alone, the fold reading the delivered width.
fn wide_recv_def() -> FunctionDef {
    eager_def(
        "wide_recv",
        &[Ref, Raw, Raw, Raw, Raw],
        1,
        4,
        guard_pool(),
        &[
            Uop::Funcf { frame_slots: 5 },
            Uop::Mov { dst: 1, src: 0 },
            Uop::Kimm { dst: 4, kidx: k(8) },
            Uop::Call {
                callee: k(2),
                nargs: 1,
            },
            // the tagged answer lands at slots 1..3 — the ok tag, the
            // member tag, the payload word — and the frame's last word
            // (the radix, staged before the call) keeps its own: the
            // fold reads the strip leaves the member span exactly
            Uop::MulI64 {
                dst: 3,
                lhs: 3,
                rhs: 4,
            },
            Uop::Kimm { dst: 4, kidx: k(4) },
            Uop::AddI64 {
                dst: 3,
                lhs: 3,
                rhs: 4,
            },
            Uop::Ret { src: 3 },
        ],
    )
}

/// `tight_recv(ch: Ref) -> int`: one recv into an overlay area sized
/// exactly to the value span — the widened union's tagged answer needs
/// the discriminant word beside it, so the exact-fit area refuses the
/// overlay write (`RetSpanTooWide`).
fn tight_recv_def() -> FunctionDef {
    eager_def("tight_recv", &[Ref, Raw, Raw], 1, 2, guard_pool(), &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        Uop::Ret { src: 2 },
    ])
}

#[test]
fn a_guarded_send_strips_its_stamp_to_the_value_span() {
    let mut vm = Vm::new(registry(vec![
        make_def(),
        guarded_sender_def(),
        wide_recv_def(),
    ]));
    let ch = channel_of(&mut vm, 1);
    assert_eq!(
        vm.run("ch", "guarded_sender", &[ch]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the guarded send answered the unit word"
    );
    // the strip leaves exactly the value span: the recv's answer stops
    // at the value's last word (payload 41 beside the member tag 7,
    // folded 41*100 + 7), the frame's own word untouched
    assert_eq!(
        vm.run("ch", "wide_recv", &[ch]),
        Ok(FrameAnswer::one(Value::I64(4107))),
        "the delivered element spans the two-word value exactly"
    );
}

#[test]
fn a_guarded_send_receives_into_a_tight_frame() {
    let mut vm = Vm::new(registry(vec![
        make_def(),
        guarded_sender_def(),
        tight_recv_def(),
    ]));
    let ch = channel_of(&mut vm, 1);
    assert_eq!(
        vm.run("ch", "guarded_sender", &[ch]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the guarded send answered the unit word"
    );
    // the tagged answer needs the discriminant word beside the value's
    // span — an area sized to the span alone refuses the overlay write
    // here instead of overwriting past it
    match vm.run("ch", "tight_recv", &[ch]) {
        Err(Trap::RetSpanTooWide {
            span: 3,
            caller_area: 2,
        }) => {},
        other => panic!("the exact-fit area refuses the tagged answer: {other:?}"),
    }
}

#[test]
fn a_nested_guard_band_strips_every_members_word() {
    let mut vm = Vm::new(registry(vec![
        make_def(),
        nested_sender_def(),
        tight_recv_def(),
    ]));
    let ch = channel_of(&mut vm, 1);
    assert_eq!(
        vm.run("ch", "nested_sender", &[ch]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the nested guarded send answered the unit word"
    );
    match vm.run("ch", "tight_recv", &[ch]) {
        Err(Trap::RetSpanTooWide {
            span: 3,
            caller_area: 2,
        }) => {},
        other => panic!("the exact-fit area refuses the tagged answer: {other:?}"),
    }
}

#[test]
fn a_rendezvous_send_with_no_receiver_is_the_honest_deadlock() {
    // the stall guard's channel report covers the rendezvous door too:
    // a sender parked on a channel no live fiber serves deadlocks by
    // design, exactly the empty receive's own degenerate
    let mut reg = ModuleRegistry::new();
    reg.install(
        ModuleVersion::new("dl", vec![
            make_def(),
            def("main", &[I64, Ref, Raw, Raw], 0, 2, &[
                Uop::Funcf { frame_slots: 4 },
                Uop::Kimm { dst: 0, kidx: k(6) },
                Uop::Mov { dst: 2, src: 0 },
                Uop::Call {
                    callee: k(0),
                    nargs: 1,
                },
                // send 41 onto the rendezvous channel: no receiver ever
                // arrives, so the one fiber parks on the send
                Uop::Mov { dst: 1, src: 2 },
                Uop::Kimm { dst: 3, kidx: k(3) },
                Uop::Mov { dst: 2, src: 1 },
                Uop::Call {
                    callee: k(1),
                    nargs: 2,
                },
                Uop::Ret { src: 2 },
            ]),
        ])
        .expect("valid fixture module"),
    );
    let mut vm = Vm::new(reg);
    match vm.run("dl", "main", &[]) {
        Err(Trap::SchedulerDeadlock) => {},
        other => panic!("the stall guard answers the rendezvous deadlock: {other:?}"),
    }
}

/// `trapper() -> int`: an immediate division by zero — the first failure.
fn trapper_def() -> FunctionDef {
    FunctionDef {
        name: "trapper".into(),
        layout: FrameLayout::new(vec![I64, I64], 0, 0).expect("valid fixture layout"),
        pool: vec![
            builtin(BUILTIN_CHAN_NEW),
            builtin(BUILTIN_CHAN_SEND),
            builtin(BUILTIN_CHAN_RECV),
            Const::I64(1),
            Const::I64(0),
        ],
        code: assemble(&[
            Uop::Funcf { frame_slots: 2 },
            Uop::Kimm { dst: 0, kidx: k(3) },
            Uop::Kimm { dst: 1, kidx: k(4) },
            Uop::DivI64 {
                dst: 0,
                lhs: 0,
                rhs: 1,
            },
            Uop::Ret { src: 0 },
        ])
        .expect("fixture body encodes"),
    }
}

#[test]
fn a_channel_parked_child_is_cut_under_a_siblings_first_failure() {
    let mut vm = Vm::new(registry(vec![make_def(), recv_child_def(), trapper_def()]));
    let ch = channel_of(&mut vm, 1);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "recv_child", &[ch])
        .expect("spawn the parked receiver");
    vm.spawn_fiber_in(nursery, "ch", "trapper", &[])
        .expect("spawn the failing sibling");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Failed(outcomes) => {
            assert!(
                matches!(outcomes[0], ChildOutcome::Cancelled),
                "the channel-parked child cut at its resume point: {:?}",
                outcomes[0]
            );
            assert!(
                matches!(outcomes[1], ChildOutcome::Trapped(Trap::DivideByZero)),
                "the first failure ledgers its trap: {:?}",
                outcomes[1]
            );
        },
        other @ JoinOutcome::Joined(_) => panic!("a failed join: {other:?}"),
    }
}

/// The eager-start fixtures' pool: the channel seams, the nursery seams,
/// the join, the payload, and the spawnees' function words.
fn eager_pool() -> Vec<Const> {
    vec![
        builtin(BUILTIN_CHAN_NEW),      // k0
        builtin(BUILTIN_CHAN_SEND),     // k1
        builtin(BUILTIN_CHAN_RECV),     // k2
        builtin(BUILTIN_NURSERY_OPEN),  // k3
        builtin(BUILTIN_NURSERY_SPAWN), // k4
        builtin(BUILTIN_NURSERY_JOIN),  // k5
        Const::I64(77),                 // k6: the sent payload
    ]
}

fn eager_ref(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: "ch".into(),
        func: index,
    })
}

fn eager_def(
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

/// `(ch: Ref) -> int`: one send of 77 — the waker the joiner parks on.
fn eager_sender_def() -> FunctionDef {
    eager_def("eager_sender", &[Ref, Raw, Raw], 1, 2, eager_pool(), &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(6) },
        Uop::Call {
            callee: k(1),
            nargs: 2,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `() -> int`: an immediate division by zero — the first failure.
fn eager_trapper_def() -> FunctionDef {
    eager_def(
        "eager_trapper",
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

/// `(cap: int) -> int`: the in-language nursery block — open the
/// nursery, spawn `trapper` first when staged (the first failure in
/// spawn order), then the sender closure (the channel its one capture),
/// park on the empty channel's recv, then the debug join answering the
/// failed-children count. The joiner's recv alone never wakes: only the
/// eagerly started children do.
fn eager_main_def(trapper: Option<u32>) -> FunctionDef {
    let mut pool = eager_pool();
    let spawn_trapper: &[Uop] = if let Some(idx) = trapper {
        pool.push(eager_ref(idx)); // k7: the trapper's scalar word
        pool.push(eager_ref(0)); // k8: the sender's word for the closure
        &[
            Uop::Kconst { dst: 2, kidx: k(7) },
            Uop::Mov { dst: 5, src: 0 },
            Uop::Mov { dst: 6, src: 2 },
            Uop::Call {
                callee: k(4),
                nargs: 2,
            },
        ]
    } else {
        pool.push(eager_ref(0)); // k7: the sender's word for the closure
        &[]
    };
    let sender_kidx = k(7 + u16::from(trapper.is_some()));
    let mut body = vec![
        Uop::Funcf { frame_slots: 7 },
        // chan_new(cap): the channel word lands on overlay word 5
        Uop::Mov { dst: 5, src: 0 },
        Uop::Call {
            callee: k(0),
            nargs: 1,
        },
        Uop::Mov { dst: 1, src: 5 },
        // the open: the nursery id lands on word 5
        Uop::Call {
            callee: k(3),
            nargs: 0,
        },
        Uop::Mov { dst: 0, src: 5 },
    ];
    body.extend_from_slice(spawn_trapper);
    body.extend_from_slice(&[
        // the sender closure over the channel, then its spawn
        Uop::Kconst {
            dst: 2,
            kidx: sender_kidx,
        },
        Uop::Mov { dst: 5, src: 1 },
        Uop::ClosureNew {
            dst: 3,
            func: 2,
            n: 1,
        },
        Uop::Mov { dst: 5, src: 0 },
        Uop::Mov { dst: 6, src: 3 },
        Uop::Call {
            callee: k(4),
            nargs: 2,
        },
        // the joiner parks on the empty channel; the wake's payload
        // rides overlay word 1
        Uop::Mov { dst: 5, src: 1 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        Uop::Mov { dst: 4, src: 6 },
        // the scope-exit join: the failed-children count answers
        Uop::Mov { dst: 5, src: 0 },
        Uop::Call {
            callee: k(5),
            nargs: 1,
        },
        Uop::AddI64 {
            dst: 4,
            lhs: 4,
            rhs: 5,
        },
        Uop::Ret { src: 4 },
    ]);
    eager_def(
        "eager_main",
        &[I64, Ref, SlotType::Fn, Ref, Raw, Raw, Raw],
        1,
        2,
        pool,
        &body,
    )
}
/// The eagerly started child wakes its own parked joiner: the main fiber
/// parks on an empty channel's recv, and only the spawned-but-unentered
/// child's send can wake it — the executor starts the Ready child while
/// the joiner parks instead of deadlocking on the stall guard.
#[test]
fn an_eagerly_started_child_wakes_its_own_parked_joiner() {
    let mut vm = Vm::new(registry(vec![eager_sender_def(), eager_main_def(None)]));
    let answer = vm
        .run("ch", "eager_main", &[Value::I64(1)])
        .expect("the eagerly started child woke its joiner");
    assert_eq!(
        answer,
        FrameAnswer::one(Value::I64(77)),
        "the parked recv answered the child's send beside the clean count"
    );
}

/// The eager containment: a first child that traps while the joiner
/// parks is the nursery's first failure — the boundary counts it, the
/// host run never sees the trap — and the later sibling's straight-line
/// send still lands, so the woken recv answers beside the trapped count.
#[test]
fn an_eager_childs_trap_is_contained_and_counted_at_the_join() {
    let mut vm = Vm::new(registry(vec![
        eager_sender_def(),
        eager_trapper_def(),
        eager_main_def(Some(1)),
    ]));
    let answer = vm
        .run("ch", "eager_main", &[Value::I64(1)])
        .expect("the trapped child contained, the joiner woke anyway");
    assert_eq!(
        answer,
        FrameAnswer::one(Value::I64(78)),
        "the recv answered 77 beside the boundary's trapped count 1"
    );
}

/// The multi-word fixtures' pool: the three seams, then the fold's
/// constants (41 and 77 the heads, 1 and 2 the tail words, the radixes).
fn pair_pool() -> Vec<Const> {
    vec![
        builtin(BUILTIN_CHAN_NEW),  // k0
        builtin(BUILTIN_CHAN_SEND), // k1
        builtin(BUILTIN_CHAN_RECV), // k2
        Const::I64(41),             // k3: the first element's head word
        Const::I64(77),             // k4: the second element's head word
        Const::I64(1),              // k5: the first element's tail word
        Const::I64(2),              // k6: the second element's tail word
        Const::I64(100),            // k7: the head fold's radix
        Const::I64(1000),           // k8: the tail fold's radix
        Const::I64(10),             // k9: the drain fold's tail radix
    ]
}

fn pair_def(
    name: &str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    body: &[Uop],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool: pair_pool(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// `pair_main(cap: int) -> int`: new, two two-word sends, two recvs, the
/// fold — the multi-word fast paths with no fiber ever parking, the
/// buffer's element stride fixed by the first deposit and the recv's
/// answer the tag-less total of the element's words. The fold mixes both
/// words of both elements, so a dropped or reordered word flips it.
fn pair_main_def() -> FunctionDef {
    pair_def(
        "pair_main",
        &[I64, Ref, I64, I64, Raw, Raw, Raw, Raw],
        1,
        4,
        &[
            Uop::Funcf { frame_slots: 8 },
            Uop::Mov { dst: 4, src: 0 },
            Uop::Call {
                callee: k(0),
                nargs: 1,
            },
            // slot 1 keeps the channel word across the overlay-clobbering calls
            Uop::Mov { dst: 1, src: 4 },
            // send (41, 1): the payload's whole two-word span staged past the
            // channel word
            Uop::Mov { dst: 4, src: 1 },
            Uop::Kimm { dst: 5, kidx: k(3) },
            Uop::Kimm { dst: 6, kidx: k(5) },
            Uop::Call {
                callee: k(1),
                nargs: 3,
            },
            // send (77, 2)
            Uop::Mov { dst: 4, src: 1 },
            Uop::Kimm { dst: 5, kidx: k(4) },
            Uop::Kimm { dst: 6, kidx: k(6) },
            Uop::Call {
                callee: k(1),
                nargs: 3,
            },
            // recv one element: the tagged answer lands at overlay words
            // 4..6 — the ok tag, then the total's two words — moved out
            // ahead of the next call's staging
            Uop::Mov { dst: 4, src: 1 },
            Uop::Call {
                callee: k(2),
                nargs: 1,
            },
            Uop::Mov { dst: 2, src: 5 },
            Uop::Mov { dst: 3, src: 6 },
            // recv the second element
            Uop::Mov { dst: 4, src: 1 },
            Uop::Call {
                callee: k(2),
                nargs: 1,
            },
            // (41*100 + 77) * 1000 + 1*10 + 2 = 4177012: head order, tail
            // words, and word-in-span all folded (slot 7 the radix
            // scratch, the second element's words at slots 5 and 6)
            Uop::Kimm { dst: 7, kidx: k(7) },
            Uop::MulI64 {
                dst: 2,
                lhs: 2,
                rhs: 7,
            },
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 5,
            },
            Uop::Kimm { dst: 7, kidx: k(8) },
            Uop::MulI64 {
                dst: 2,
                lhs: 2,
                rhs: 7,
            },
            Uop::Kimm { dst: 7, kidx: k(9) },
            Uop::MulI64 {
                dst: 3,
                lhs: 3,
                rhs: 7,
            },
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            },
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 6,
            },
            Uop::Ret { src: 2 },
        ],
    )
}

#[test]
fn the_multi_word_fast_paths_round_trip_whole_spans() {
    let mut vm = Vm::new(registry(vec![pair_main_def()]));
    let answer = vm
        .run("ch", "pair_main", &[Value::I64(2)])
        .expect("multi-word fast paths run");
    assert_eq!(
        answer,
        FrameAnswer::one(Value::I64(4_177_012)),
        "both two-word elements crossed whole, FIFO, word-in-span sensitive"
    );
}

/// `pair_send_child(ch) -> int`: one send of the two-word element
/// (41, 1) — the multi-word waker.
fn pair_send_child_def() -> FunctionDef {
    pair_def("pair_send_child", &[Ref, Raw, Raw, Raw], 1, 3, &[
        Uop::Funcf { frame_slots: 4 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(3) },
        Uop::Kimm { dst: 3, kidx: k(5) },
        Uop::Call {
            callee: k(1),
            nargs: 3,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `pair_recv_child(ch) -> int`: one recv of a two-word element, folded —
/// the parking probe's multi-word shape at a plain call, the answer
/// (41*100 + 77)*1000 + 1 = 4177001 over the delivered total's words.
fn pair_recv_child_def() -> FunctionDef {
    pair_def("pair_recv_child", &[Ref, I64, Raw, Raw, Raw], 1, 3, &[
        Uop::Funcf { frame_slots: 5 },
        Uop::Mov { dst: 2, src: 0 },
        Uop::Call {
            callee: k(2),
            nargs: 1,
        },
        // the tagged answer lands at overlay words 2..4: the ok
        // tag, the total's head at 3, its tail at 4
        Uop::Mov { dst: 1, src: 3 },
        Uop::Mov { dst: 2, src: 4 },
        Uop::Kimm { dst: 3, kidx: k(7) },
        Uop::MulI64 {
            dst: 1,
            lhs: 1,
            rhs: 3,
        },
        Uop::Kimm { dst: 3, kidx: k(4) },
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 3,
        },
        Uop::Kimm { dst: 3, kidx: k(8) },
        Uop::MulI64 {
            dst: 1,
            lhs: 1,
            rhs: 3,
        },
        Uop::AddI64 {
            dst: 1,
            lhs: 1,
            rhs: 2,
        },
        Uop::Ret { src: 1 },
    ])
}

#[test]
fn a_parked_multi_word_recv_wakes_through_the_siblings_send() {
    let mut vm = Vm::new(registry(vec![
        make_def(),
        pair_recv_child_def(),
        pair_send_child_def(),
    ]));
    let ch = channel_of(&mut vm, 1);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "pair_recv_child", &[ch])
        .expect("spawn the receiver");
    vm.spawn_fiber_in(nursery, "ch", "pair_send_child", &[ch])
        .expect("spawn the sender");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(4_177_001)),
                "the parked receiver's total landed word-for-word at its call site"
            );
            assert_eq!(
                spans[1],
                FrameAnswer::one(Value::I64(0)),
                "the sender's unit"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

/// `pair_sender2(ch) -> int`: two two-word sends past a bound of one —
/// the second parks with its whole staged span.
fn pair_sender2_def() -> FunctionDef {
    pair_def("pair_sender2", &[Ref, Raw, Raw, Raw], 1, 3, &[
        Uop::Funcf { frame_slots: 4 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(3) },
        Uop::Kimm { dst: 3, kidx: k(5) },
        Uop::Call {
            callee: k(1),
            nargs: 3,
        },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(4) },
        Uop::Kimm { dst: 3, kidx: k(6) },
        Uop::Call {
            callee: k(1),
            nargs: 3,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `pair_recvr2(ch) -> int`: two recvs of two-word elements, folded to
/// 4177012 — the multi-word refiller.
fn pair_recvr2_def() -> FunctionDef {
    pair_def(
        "pair_recvr2",
        &[Ref, I64, I64, Raw, Raw, Raw, Raw],
        1,
        3,
        &[
            Uop::Funcf { frame_slots: 7 },
            Uop::Mov { dst: 4, src: 0 },
            Uop::Call {
                callee: k(2),
                nargs: 1,
            },
            Uop::Mov { dst: 1, src: 5 },
            Uop::Mov { dst: 2, src: 6 },
            Uop::Mov { dst: 4, src: 0 },
            Uop::Call {
                callee: k(2),
                nargs: 1,
            },
            // (41*100 + 77) * 1000 + 1*10 + 2 over both elements'
            // words: the second element's tagged answer holds its head
            // at 5 and its tail at 6
            Uop::Kimm { dst: 3, kidx: k(7) },
            Uop::MulI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            },
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 5,
            },
            Uop::Kimm { dst: 3, kidx: k(8) },
            Uop::MulI64 {
                dst: 1,
                lhs: 1,
                rhs: 3,
            },
            Uop::Kimm { dst: 3, kidx: k(9) },
            Uop::MulI64 {
                dst: 2,
                lhs: 2,
                rhs: 3,
            },
            Uop::AddI64 {
                dst: 2,
                lhs: 2,
                rhs: 6,
            },
            Uop::AddI64 {
                dst: 1,
                lhs: 1,
                rhs: 2,
            },
            Uop::Ret { src: 1 },
        ],
    )
}

#[test]
fn a_parked_multi_word_send_refills_from_the_receivers_drain() {
    let mut vm = Vm::new(registry(vec![
        make_def(),
        pair_sender2_def(),
        pair_recvr2_def(),
    ]));
    let ch = channel_of(&mut vm, 1);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "ch", "pair_sender2", &[ch])
        .expect("spawn the sender");
    vm.spawn_fiber_in(nursery, "ch", "pair_recvr2", &[ch])
        .expect("spawn the receiver");
    match vm.join_nursery(nursery).expect("the drive consumes") {
        JoinOutcome::Joined(spans) => {
            assert_eq!(
                spans[0],
                FrameAnswer::one(Value::I64(0)),
                "the parked sender woke with the unit word"
            );
            assert_eq!(
                spans[1],
                FrameAnswer::one(Value::I64(4_177_012)),
                "both spans crossed in order, the parked one refilled whole into the freed slot"
            );
        },
        other @ JoinOutcome::Failed(_) => panic!("a clean join: {other:?}"),
    }
}

/// The refusal fixtures' pool: the channel seams beside the console, the
/// hook's line and scalar answer, the payload words, the hook's table index,
/// the generous deadline, and a string word that names no channel.
fn refuse_pool() -> Vec<Const> {
    vec![
        Const::FuncRef(ConstFuncRef::Named {
            module: STD_NAME.into(),
            func: 0,
        }), // k0: println
        Const::Str("fired".into()),          // k1
        Const::Bool(false),                  // k2: the hook's scalar answer
        builtin(BUILTIN_CHAN_NEW),           // k3
        builtin(BUILTIN_CHAN_SEND),          // k4
        builtin(BUILTIN_CHAN_RECV),          // k5
        builtin(BUILTIN_CHAN_SEND_DEADLINE), // k6
        Const::I64(41),                      // k7: the first payload word
        Const::I64(9),                       // k8: the second payload word
        Const::I64(0),                       // k9: the hook's table index
        Const::I64(SPARE),                   // k10: the generous deadline
        Const::Str("not a channel".into()),  // k11
        builtin(BUILTIN_NURSERY_OPEN),       // k12
        builtin(BUILTIN_NURSERY_SPAWN),      // k13
    ]
}

/// The refusal pool's nursery seam indices.
const NURSERY_OPEN: u16 = 12;
const NURSERY_SPAWN: u16 = 13;

fn refuse_def(
    name: &str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    body: &[Uop],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool: refuse_pool(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// The fixture's `$deinit`: its staged span arrives as two `I64` parameters it
/// never reads, its console line is the fire the test reads, and its answer is
/// the scalar the fire door hands back.
fn refuse_hook_def() -> FunctionDef {
    refuse_def("refuse$deinit", &[I64, I64, Bool, Raw], 2, 1, &[
        Uop::Funcf { frame_slots: 4 },
        Uop::KstrBorrow { dst: 3, kidx: k(1) },
        Uop::Call {
            callee: k(0),
            nargs: 1,
        },
        Uop::Kconst { dst: 2, kidx: k(2) },
        Uop::Ret { src: 2 },
    ])
}

/// `send_plain(ch: Ref, x: int) -> int`: one plain send of `x`, the unit
/// answered — the fill and the waker.
fn refuse_send_plain_def() -> FunctionDef {
    refuse_def("send_plain", &[Ref, I64, Raw, Raw], 2, 2, &[
        Uop::Funcf { frame_slots: 4 },
        Uop::Mov { dst: 2, src: 0 },
        Uop::Mov { dst: 3, src: 1 },
        Uop::Call {
            callee: k(4),
            nargs: 2,
        },
        Uop::Ret { src: 2 },
    ])
}

/// `send_pair(ch: Ref) -> int`: one send of the deinit-carrying two-word
/// payload (41, 9), the flat stamp trailing the span in the lowering's order —
/// the payload words, the hook's function index, the tag. Parks on a full
/// channel with its whole staged span.
fn refuse_send_pair_def() -> FunctionDef {
    refuse_def("send_pair", &[Ref, Raw, Raw, Raw, Raw, Raw], 1, 5, &[
        Uop::Funcf { frame_slots: 6 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(7) },
        Uop::Kimm { dst: 3, kidx: k(8) },
        Uop::Kimm { dst: 4, kidx: k(9) },
        Uop::TagNew {
            dst: 5,
            tag: HOOK_STAMP,
        },
        Uop::Call {
            callee: k(4),
            nargs: 5,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `recv_one(ch: Ref) -> int`: one plain recv — the receiver a rendezvous
/// probe pairs the first staged sender with.
fn refuse_recv_one_def() -> FunctionDef {
    refuse_def("recv_one", &[Ref, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Call {
            callee: k(5),
            nargs: 1,
        },
        Uop::Ret { src: 1 },
    ])
}

/// One capture word of a spawned child's closure: a source slot of the
/// spawning frame or a pool constant.
enum Capture {
    Slot(u8),
    Const(u16),
}

/// Stages `captures` at the closure's overlay positions and spawns the child
/// over them: the FuncRef word at the frame's `Fn` slot, the closure at its
/// `Ref` slot, the spawn arguments at the overlay's two slots.
fn refuse_spawn_ops(func: ConstIdx, captures: &[Capture]) -> Vec<Uop> {
    let mut ops = vec![Uop::Kconst { dst: 2, kidx: func }];
    for (index, capture) in captures.iter().enumerate() {
        let dst = u8::try_from(5 + index).expect("overlay slot fits u8");
        ops.push(match *capture {
            Capture::Slot(src) => Uop::Mov { dst, src },
            Capture::Const(kidx) => Uop::Kimm {
                dst,
                kidx: ConstIdx(kidx),
            },
        });
    }
    ops.push(Uop::ClosureNew {
        dst: 3,
        func: 2,
        n: u8::try_from(captures.len()).expect("capture count fits u8"),
    });
    ops.push(Uop::Mov { dst: 5, src: 4 });
    ops.push(Uop::Mov { dst: 6, src: 3 });
    ops.push(Uop::Call {
        callee: k(NURSERY_SPAWN),
        nargs: 2,
    });
    ops
}

/// `refuse_nursery_main(wake: Ref, ch: Ref) -> int`: the in-language nursery
/// block — spawn each child over its captured channel, park on the wake
/// channel, then recv `ch` as the refusal probe. The children are this
/// fiber's own, so the eager start runs them once it parks, in spawn order.
fn refuse_nursery_main_def(children: &[(u32, &[Capture])]) -> FunctionDef {
    let mut pool = refuse_pool();
    let mut body = vec![
        Uop::Funcf { frame_slots: 7 },
        Uop::Call {
            callee: k(NURSERY_OPEN),
            nargs: 0,
        },
        Uop::Mov { dst: 4, src: 5 },
    ];
    for (func, captures) in children {
        let kidx = u16::try_from(pool.len()).expect("pool index fits u16");
        pool.push(Const::FuncRef(ConstFuncRef::Named {
            module: "ch".into(),
            func: *func,
        }));
        body.extend(refuse_spawn_ops(ConstIdx(kidx), captures));
    }
    body.extend([
        Uop::Mov { dst: 5, src: 0 },
        Uop::Call {
            callee: k(5),
            nargs: 1,
        },
        Uop::Mov { dst: 5, src: 1 },
        Uop::Call {
            callee: k(5),
            nargs: 1,
        },
        // the probe recv's payload rides overlay word 1
        Uop::Ret { src: 6 },
    ]);
    FunctionDef {
        name: "refuse_nursery_main".into(),
        layout: FrameLayout::new(vec![Ref, Ref, SlotType::Fn, Ref, I64, Raw, Raw], 2, 2)
            .expect("valid fixture layout"),
        pool,
        code: assemble(&body).expect("fixture body encodes"),
    }
}

/// `refuse_send_stride(cap: int) -> int`: a one-word fill fixes the channel's
/// element stride, then a two-word deinit-carrying send disagrees with it.
fn refuse_send_stride_def() -> FunctionDef {
    refuse_def(
        "refuse_send_stride",
        &[I64, Ref, Raw, Raw, Raw, Raw, Raw],
        1,
        5,
        &[
            Uop::Funcf { frame_slots: 7 },
            Uop::Mov { dst: 2, src: 0 },
            Uop::Call {
                callee: k(3),
                nargs: 1,
            },
            Uop::Mov { dst: 1, src: 2 },
            Uop::Mov { dst: 2, src: 1 },
            Uop::Kimm { dst: 3, kidx: k(7) },
            Uop::Call {
                callee: k(4),
                nargs: 2,
            },
            Uop::Mov { dst: 2, src: 1 },
            Uop::Kimm { dst: 3, kidx: k(7) },
            Uop::Kimm { dst: 4, kidx: k(8) },
            Uop::Kimm { dst: 5, kidx: k(9) },
            Uop::TagNew {
                dst: 6,
                tag: HOOK_STAMP,
            },
            Uop::Call {
                callee: k(4),
                nargs: 5,
            },
            Uop::Ret { src: 2 },
        ],
    )
}

/// `refuse_send_deadline_stride(cap: int) -> int`: the deadline twin's path —
/// a word span the buffer's stride disagrees with under a generous deadline
/// the servable channel never reads.
fn refuse_send_deadline_stride_def() -> FunctionDef {
    refuse_def(
        "refuse_send_deadline_stride",
        &[I64, Ref, Raw, Raw, Raw, Raw, Raw, Raw],
        1,
        6,
        &[
            Uop::Funcf { frame_slots: 8 },
            Uop::Mov { dst: 2, src: 0 },
            Uop::Call {
                callee: k(3),
                nargs: 1,
            },
            Uop::Mov { dst: 1, src: 2 },
            Uop::Mov { dst: 2, src: 1 },
            Uop::Kimm { dst: 3, kidx: k(7) },
            Uop::Call {
                callee: k(4),
                nargs: 2,
            },
            Uop::Mov { dst: 2, src: 1 },
            Uop::Kimm {
                dst: 3,
                kidx: k(10),
            },
            Uop::Kimm { dst: 4, kidx: k(7) },
            Uop::Kimm { dst: 5, kidx: k(8) },
            Uop::Kimm { dst: 6, kidx: k(9) },
            Uop::TagNew {
                dst: 7,
                tag: HOOK_STAMP,
            },
            Uop::Call {
                callee: k(6),
                nargs: 6,
            },
            Uop::Ret { src: 2 },
        ],
    )
}

/// `refuse_off_channel_send() -> int`: a deinit-carrying two-word send whose
/// receiver word names a string — the channel lookup refuses before any
/// deposit or park.
fn refuse_off_channel_send_def() -> FunctionDef {
    refuse_def(
        "refuse_off_channel_send",
        &[I64, Ref, Raw, Raw, Raw, Raw, Raw],
        1,
        5,
        &[
            Uop::Funcf { frame_slots: 7 },
            Uop::Kstr {
                dst: 2,
                kidx: k(11),
            },
            Uop::Kimm { dst: 3, kidx: k(7) },
            Uop::Kimm { dst: 4, kidx: k(8) },
            Uop::Kimm { dst: 5, kidx: k(9) },
            Uop::TagNew {
                dst: 6,
                tag: HOOK_STAMP,
            },
            Uop::Call {
                callee: k(4),
                nargs: 5,
            },
            Uop::Ret { src: 2 },
        ],
    )
}

/// `refuse_off_channel_send_deadline() -> int`: the deadline twin's lookup
/// refusal — a deinit-carrying two-word send whose receiver word names a
/// string, the channel lookup refusing before the deadline is ever read.
fn refuse_off_channel_send_deadline_def() -> FunctionDef {
    refuse_def(
        "refuse_off_channel_send_deadline",
        &[I64, Ref, Raw, Raw, Raw, Raw, Raw, Raw],
        1,
        6,
        &[
            Uop::Funcf { frame_slots: 8 },
            Uop::Kstr {
                dst: 2,
                kidx: k(11),
            },
            Uop::Kimm {
                dst: 3,
                kidx: k(10),
            },
            Uop::Kimm { dst: 4, kidx: k(7) },
            Uop::Kimm { dst: 5, kidx: k(8) },
            Uop::Kimm { dst: 6, kidx: k(9) },
            Uop::TagNew {
                dst: 7,
                tag: HOOK_STAMP,
            },
            Uop::Call {
                callee: k(6),
                nargs: 6,
            },
            Uop::Ret { src: 2 },
        ],
    )
}

/// A VM over the refusal fixtures: the hook body at the module's first table
/// index (the staged fact names it there), the console serving the hook's
/// line, and the output captured.
fn refuse_vm(defs: Vec<FunctionDef>) -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install_platform(Platform::new(STD_NAME, &[
        Capability::Console,
        Capability::Time,
    ]));
    let mut all = vec![refuse_hook_def()];
    all.extend(defs);
    reg.install(ModuleVersion::new("ch", all).expect("valid fixture module"));
    let mut vm = Vm::new(reg);
    vm.capture_output();
    vm
}

/// The staged fact a refused channel seam minted fires at the trap's teardown:
/// the claim spent at the staging, so a refusal that answers the trap without
/// queueing the fact loses the payload's deinit outright. The hook's console
/// line makes a lost fire the empty capture and a double fire the repeated
/// line.
#[test]
fn a_refused_send_deposit_fires_its_staged_fact() {
    let mut vm = refuse_vm(vec![refuse_send_stride_def()]);
    let got = vm.run("ch", "refuse_send_stride", &[Value::I64(4)]);
    let Err(trap) = got else {
        panic!("the disagreed stride refuses the deposit: {got:?}")
    };
    assert!(
        matches!(trap, Trap::ElementStride {
            stride: 1,
            given: 2,
            ..
        }),
        "the refusal names the buffer's stride and the staged span: {trap:?}"
    );
    vm.release_interrupted(FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"fired\n",
        "the refused payload's hook fired exactly once"
    );
}

#[test]
fn a_refused_send_deadline_deposit_fires_its_staged_fact() {
    let mut vm = refuse_vm(vec![refuse_send_deadline_stride_def()]);
    let got = vm.run("ch", "refuse_send_deadline_stride", &[Value::I64(4)]);
    let Err(trap) = got else {
        panic!("the disagreed stride refuses the deadline deposit: {got:?}")
    };
    assert!(
        matches!(trap, Trap::ElementStride {
            stride: 1,
            given: 2,
            ..
        }),
        "the refusal names the buffer's stride and the staged span: {trap:?}"
    );
    vm.release_interrupted(FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"fired\n",
        "the refused payload's hook fired exactly once"
    );
}

#[test]
fn a_refused_off_channel_send_fires_its_staged_fact() {
    let mut vm = refuse_vm(vec![refuse_off_channel_send_def()]);
    let got = vm.run("ch", "refuse_off_channel_send", &[Value::I64(0)]);
    let Err(trap) = got else {
        panic!("a string names no channel: {got:?}")
    };
    assert!(
        matches!(trap, Trap::UnknownObject { .. }),
        "the refusal names the non-channel object: {trap:?}"
    );
    vm.release_interrupted(FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"fired\n",
        "the refused payload's hook fired exactly once"
    );
}

#[test]
fn a_refused_off_channel_send_deadline_fires_its_staged_fact() {
    let mut vm = refuse_vm(vec![refuse_off_channel_send_deadline_def()]);
    let got = vm.run("ch", "refuse_off_channel_send_deadline", &[Value::I64(0)]);
    let Err(trap) = got else {
        panic!("a string names no channel: {got:?}")
    };
    assert!(
        matches!(trap, Trap::UnknownObject { .. }),
        "the refusal names the non-channel object: {trap:?}"
    );
    vm.release_interrupted(FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"fired\n",
        "the refused payload's hook fired exactly once"
    );
}

/// The refill's refusal: the drain frees a slot of the one-word stride the
/// fill fixed and the refill moves the parked two-word sender in — the
/// disagreeing span answers the trap, its fact firing at the teardown.
#[test]
fn a_refused_refill_fires_its_staged_fact() {
    let mut vm = refuse_vm(vec![
        make_def(),
        refuse_send_plain_def(),
        refuse_send_pair_def(),
        refuse_nursery_main_def(&[
            (3, &[Capture::Slot(1)]),
            (2, &[Capture::Slot(0), Capture::Const(7)]),
        ]),
    ]);
    let ch = channel_of(&mut vm, 1);
    vm.run("ch", "send_plain", &[ch, Value::I64(41)])
        .expect("the fill deposits");
    let wake = channel_of(&mut vm, 1);
    let got = vm.run("ch", "refuse_nursery_main", &[wake, ch]);
    let Err(trap) = got else {
        panic!("the refill refuses the parked span: {got:?}")
    };
    assert!(
        matches!(trap, Trap::ElementStride {
            stride: 1,
            given: 2,
            ..
        }),
        "the refusal names the buffer's stride and the parked span: {trap:?}"
    );
    vm.release_interrupted(FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"fired\n",
        "the refused parked payload's hook fired exactly once"
    );
}

/// The rendezvous deposit's refusal: a first staged sender fixes the
/// zero-bound channel's stride through its direct hand-off, the next parked
/// two-word sender disagrees with it, and the pairing receive answers the
/// trap instead of widening the channel.
#[test]
fn a_refused_rendezvous_deposit_fires_its_staged_fact() {
    let mut vm = refuse_vm(vec![
        make_def(),
        refuse_recv_one_def(),
        refuse_send_plain_def(),
        refuse_send_pair_def(),
        refuse_nursery_main_def(&[
            (2, &[Capture::Slot(1)]),
            (3, &[Capture::Slot(1), Capture::Const(7)]),
            (4, &[Capture::Slot(1)]),
            (3, &[Capture::Slot(0), Capture::Const(7)]),
        ]),
    ]);
    let ch = channel_of(&mut vm, 0);
    let wake = channel_of(&mut vm, 1);
    let got = vm.run("ch", "refuse_nursery_main", &[wake, ch]);
    let Err(trap) = got else {
        panic!("the rendezvous deposit refuses the parked span: {got:?}")
    };
    assert!(
        matches!(trap, Trap::ElementStride {
            stride: 1,
            given: 2,
            ..
        }),
        "the refusal names the buffer's stride and the parked span: {trap:?}"
    );
    vm.release_interrupted(FIBER_ROOT);
    assert_eq!(
        vm.captured_output(),
        b"fired\n",
        "the refused parked payload's hook fired exactly once"
    );
}

/// The lease fixtures' pool: the channel seams, the hook's scalar answer,
/// the payload word, the hook's table index, the two short deadlines, and
/// the channel bound.
fn lease_pool() -> Vec<Const> {
    vec![
        builtin(BUILTIN_CHAN_NEW),           // k0
        builtin(BUILTIN_CHAN_SEND_DEADLINE), // k1
        Const::Bool(false),                  // k2: the hook's scalar answer
        Const::I64(41),                      // k3: the payload word
        Const::I64(0),                       // k4: the hook's table index
        Const::I64(40_000_000),              // k5: the first loss's deadline
        Const::I64(200_000_000),             // k6: the re-park's deadline
        Const::I64(0),                       // k7: the rendezvous bound
    ]
}

fn lease_def(
    name: &str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    body: &[Uop],
) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool: lease_pool(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

/// The fixture's `$deinit`: its staged span arrives as the one `I64`
/// parameter it never reads, its answer the scalar the fire door hands
/// back.
fn lease_hook_def() -> FunctionDef {
    lease_def("lease$deinit", &[I64, Bool, Raw], 1, 1, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Kconst { dst: 1, kidx: k(2) },
        Uop::Ret { src: 1 },
    ])
}

/// `loser() -> int`: builds a rendezvous channel, then two deadline sends
/// of a deinit-carrying payload — with no buffer room and no receiver each
/// send parks, each loss must lift its own row, and the second loss's
/// span answers.
fn loser_def() -> FunctionDef {
    lease_def("loser", &[I64, Ref, Raw, Raw, Raw, Raw, Raw], 0, 5, &[
        Uop::Funcf { frame_slots: 7 },
        // the rendezvous channel: the ref overlays the first staged word,
        // body slot 1 keeps it — no buffer room, no live receiver, so
        // every send parks
        Uop::Kimm { dst: 2, kidx: k(7) },
        Uop::Call {
            callee: k(0),
            nargs: 1,
        },
        Uop::Mov { dst: 1, src: 2 },
        // the first deadline park: the loss door's lease
        Uop::Mov { dst: 2, src: 1 },
        Uop::Kimm { dst: 3, kidx: k(5) },
        Uop::Kimm { dst: 4, kidx: k(3) },
        Uop::Kimm { dst: 5, kidx: k(4) },
        Uop::TagNew {
            dst: 6,
            tag: HOOK_STAMP,
        },
        Uop::Call {
            callee: k(1),
            nargs: 5,
        },
        // the re-park: exactly one row stands again
        Uop::Mov { dst: 2, src: 1 },
        Uop::Kimm { dst: 3, kidx: k(6) },
        Uop::Kimm { dst: 4, kidx: k(3) },
        Uop::Kimm { dst: 5, kidx: k(4) },
        Uop::TagNew {
            dst: 6,
            tag: HOOK_STAMP,
        },
        Uop::Call {
            callee: k(1),
            nargs: 5,
        },
        Uop::Ret { src: 2 },
    ])
}

/// A VM over the lease fixtures: the hook body at the module's first table
/// index (the staged fact names it there).
fn lease_vm(defs: Vec<FunctionDef>) -> Vm {
    let mut reg = ModuleRegistry::new();
    reg.install_platform(Platform::new(STD_NAME, &[Capability::Time]));
    let mut all = vec![lease_hook_def()];
    all.extend(defs);
    reg.install(ModuleVersion::new("cl", all).expect("valid fixture module"));
    Vm::new(reg)
}

/// The loss door lifts its own lease: a deadline loser that re-parks on
/// the same channel holds exactly one live row at the re-park — the first
/// park's row went with its loss, not with the fiber's death — and the
/// second loss completes the loser with no row left standing.
#[test]
fn a_deadline_loser_reparking_leaves_exactly_one_live_lease_row() {
    let mut vm = lease_vm(vec![loser_def()]);
    let fiber = vm.spawn_fiber("cl", "loser", &[]).expect("spawn the loser");
    // the first park loses inside the budget, the re-park stands past it
    match vm.resume_fiber_io(
        fiber,
        Value::I64(0),
        Some(std::time::Duration::from_millis(80)),
    ) {
        Ok(IoDrive::Parked) => {},
        other => panic!("the budget expires mid-repark: {other:?}"),
    }
    assert_eq!(
        vm.fiber_state(fiber),
        Some(FiberState::WorldParked),
        "the loser re-parked on its second deadline"
    );
    assert_eq!(
        vm.chan_lease_rows(),
        1,
        "the re-park's lease is the only row standing: the first loss lifted its own"
    );
    match vm.pump_io(fiber, Some(std::time::Duration::from_secs(5))) {
        Ok(IoDrive::Answer(_)) => {},
        other => panic!("the second loss completes the loser: {other:?}"),
    }
    assert_eq!(
        vm.chan_lease_rows(),
        0,
        "the completed loser left no row standing"
    );
}
