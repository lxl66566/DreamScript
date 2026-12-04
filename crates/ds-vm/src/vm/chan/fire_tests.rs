//! The channel-fire doors' pins: every door that ends a parked sender's wait
//! queues its fact exactly once, and a boundary drain drives a
//! collector-staged fact exactly when its span still names live words.
//!
//! Each fixture hand-assembles the state the door reads — a sender queue entry
//! no live parked frame owns, a death door's fact-free buffer beside a queued
//! sender fact, and a garbage channel whose buffer row carries a fact — and
//! reads the fire through its hook body's console line. The console capture
//! makes a lost fire the missing line and a double fire the repeated one, so no
//! assertion waits on a clock.

use super::*;
use crate::{
    FIBER_ROOT,
    abi::{FrameLayout, SlotType, uop::Uop},
    module::{ModuleRegistry, ModuleVersion, VersionIdx},
    platform::Platform,
    program::{Const, ConstFuncRef, FunctionDef, assemble},
};

/// The fixture module's function indices: the one-argument observer, its
/// two-argument twin, and the hook that dies instead of returning.
const OBSERVER: u32 = 0;
const WIDE_OBSERVER: u32 = 1;
const HALTING: u32 = 2;

const MESSAGE: &str = "fired";
/// The hook's console line: the platform's print appends the newline.
const FIRED: &str = "fired\n";

/// Forces one collector pass through the real allocation cadence: the gate is
/// store-private, so the fixture churns allocations until the pass consumes the
/// candidate buffer, bounded well past the cadence.
fn force_scan(objects: &mut Objects) {
    for _ in 0..2 * 8192 {
        let id = objects.alloc_str("scan".to_owned());
        let _ = objects.dec(id);
        if objects.candidates_buffered() == 0 {
            return;
        }
    }
    panic!("the collector pass never ran");
}

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

/// The observer hook `$deinit`: one borrowed `Ref` parameter per argument (the
/// dying payload's span, ignored), one constant line printed through the
/// platform console, a scalar answer — the fire door spends the drive's
/// hand-off.
fn hook_def(name: &str, params: usize) -> FunctionDef {
    let mut slots = vec![SlotType::Ref; params];
    let answer = u8::try_from(params).expect("the fixture arity fits u8");
    slots.push(SlotType::Bool);
    slots.push(SlotType::Raw);
    let out = answer + 1;
    let body = [
        Uop::Funcf {
            frame_slots: u16::from(out) + 1,
        },
        Uop::KstrBorrow {
            dst: out,
            kidx: k(1),
        },
        Uop::Call {
            callee: k(0),
            nargs: 1,
        },
        Uop::Kconst {
            dst: answer,
            kidx: k(2),
        },
        Uop::Ret { src: answer },
    ];
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots, params, params).expect("valid hook layout"),
        pool: vec![
            Const::FuncRef(ConstFuncRef::Named {
                module: "std".into(),
                func: 0,
            }),
            Const::Str(MESSAGE.into()),
            Const::Bool(false),
        ],
        code: assemble(&body).expect("the hook body encodes"),
    }
}

/// The hook that dies instead of returning: its `HALT` ends the hosted drive,
/// the fire door reads a refusal and ends the pass.
fn halting_def() -> FunctionDef {
    FunctionDef {
        name: "halt$deinit".into(),
        layout: FrameLayout::new(vec![SlotType::Ref, SlotType::Raw], 1, 1)
            .expect("valid hook layout"),
        pool: Vec::new(),
        code: assemble(&[Uop::Funcf { frame_slots: 2 }, Uop::Halt { slot: 0 }])
            .expect("the hook body encodes"),
    }
}

/// A VM whose row 0 is the fixture module holding the hook bodies, with the
/// output captured and the running fiber's store in the context slot — the seat
/// every routed seam reads.
fn hook_vm() -> (Vm, VersionIdx) {
    let mut reg = ModuleRegistry::new();
    reg.install_platform(Platform::std());
    let row = reg.install(
        ModuleVersion::new("ch", vec![
            hook_def("res$deinit", 1),
            hook_def("wide$deinit", 2),
            halting_def(),
        ])
        .expect("valid fixture module"),
    );
    let mut vm = Vm::new(reg);
    vm.ctx_live = true;
    vm.capture_output();
    (vm, row)
}

/// The hook fact naming `func` of the fixture module for a payload span of
/// `width` words.
fn fact(vm: &Vm, row: VersionIdx, func: u32, width: u8) -> ChanHook {
    ChanHook {
        version: row,
        module: vm
            .registry
            .module_id("ch")
            .expect("the fixture module is installed"),
        func,
        width,
        guard: None,
    }
}

/// One staged fire whose span still holds the buffer's edge count: the shape
/// `stage_fire` mints, with the count taken here exactly as a deposit takes it.
fn held_fire(vm: &mut Vm, row: VersionIdx, func: u32, payload: RefId) -> ChanFire {
    vm.objects.inc(payload.id()).expect("the buffer's edge");
    ChanFire {
        hook: fact(vm, row, func, 1),
        words: vec![Value::Ref(payload)],
        held: vec![Value::Ref(payload)],
        collected: false,
    }
}

/// Queues one fact-carrying sender entry on `chan` whose owner never parks:
/// the stale shape a loss door that skipped the lease sweep leaves behind, and
/// the refill's skip is the only door left that owns the fact.
#[test]
fn a_stale_sender_entries_fact_fires_once_at_the_refills_skip() {
    let (mut vm, row) = hook_vm();
    let chan = RefId::new(FIBER_ROOT, vm.objects.alloc_chan(1));
    let payload = RefId::new(FIBER_ROOT, vm.objects.alloc_str("payload".to_owned()));
    let hook = fact(&vm, row, OBSERVER, 1);
    vm.heaps()
        .chan_park_sender(chan, FIBER_ROOT, vec![Value::Ref(payload)], Some(hook))
        .expect("the sender entry stages");
    vm.chan_refill(chan).expect("the stale skip runs");
    vm.drain_chan_fires().expect("the queued fact fires");
    assert_eq!(
        vm.captured_output(),
        FIRED.as_bytes(),
        "the fact fired once"
    );
    assert_eq!(
        vm.objects.rc_at(payload.id()),
        Ok(1),
        "the fired span's hand-off balanced: the test's own claim is the count left"
    );
    // one fact, one fire: the entry left the queue, so a second refill answers
    // nothing and no fire stays queued
    vm.chan_refill(chan).expect("the empty refill answers");
    assert!(!vm.chan_fires_pending(), "no fire stays queued");
    vm.drain_chan_fires().expect("the empty drain answers");
    assert_eq!(
        vm.captured_output(),
        FIRED.as_bytes(),
        "the fact never fires twice"
    );
}

/// The channel's death door owes the parked senders' facts whatever the buffer
/// holds: a channel that never carried a fact-carrying element (an empty buffer
/// and a fact-free one) still queues the one entry its sender queue holds.
#[test]
fn a_fact_free_channels_death_fires_its_parked_senders_fact() {
    for buffered in [None, Some(Value::I64(7))] {
        let (mut vm, row) = hook_vm();
        let chan = vm.objects.alloc_chan(2);
        if let Some(word) = buffered {
            vm.objects
                .chan_deposit(chan, &[word], None)
                .expect("the fact-free element deposits");
        }
        let payload = RefId::new(FIBER_ROOT, vm.objects.alloc_str("payload".to_owned()));
        let hook = fact(&vm, row, OBSERVER, 1);
        vm.heaps()
            .chan_park_sender(
                RefId::new(FIBER_ROOT, chan),
                FIBER_ROOT,
                vec![Value::Ref(payload)],
                Some(hook),
            )
            .expect("the sender entry stages");
        // the buffer holds no fact row, so the death takes the empty-hooks arm
        vm.objects
            .dec(chan)
            .expect("the channel's last count drops");
        assert!(
            vm.objects.fires_pending(),
            "the death door queued the sender fact with buffer {buffered:?}"
        );
        vm.drain_chan_fires().expect("the queued fact fires");
        assert_eq!(
            vm.captured_output(),
            FIRED.as_bytes(),
            "the fact fired once with buffer {buffered:?}"
        );
        assert_eq!(
            vm.objects.rc_at(payload.id()),
            Ok(1),
            "the fired span's hand-off balanced with buffer {buffered:?}"
        );
    }
}

/// The garbage pair the collector commits: a self-referential list holding the
/// channel, and the channel's buffer naming `payload` (and, when `mixed`, the
/// garbage list beside it) under the one fact. Both members are unreachable, so
/// the pass stages the fact with `collected` set and filters its held span.
fn garbage_pair(vm: &mut Vm, row: VersionIdx, mixed: bool) -> RefId {
    let chan = vm.objects.alloc_chan(4);
    let payload = vm.objects.alloc_str("payload".to_owned());
    let list = vm.objects.alloc_list(Vec::new());
    let mut words = vec![Value::Ref(RefId::new(FIBER_ROOT, payload))];
    if mixed {
        words.push(Value::Ref(RefId::new(FIBER_ROOT, list)));
    }
    let width = u8::try_from(words.len()).expect("the fixture span fits u8");
    vm.objects
        .chan_deposit(
            chan,
            &words,
            Some(fact(
                vm,
                row,
                if mixed { WIDE_OBSERVER } else { OBSERVER },
                width,
            )),
        )
        .expect("the fact-carrying element deposits");
    vm.objects
        .push_list(list, &[
            Value::Ref(RefId::new(FIBER_ROOT, list)),
            Value::Ref(RefId::new(FIBER_ROOT, chan)),
        ])
        .expect("the self edge and the channel edge store");
    vm.objects.dec(chan).expect("the channel's binding drops");
    vm.objects.dec(list).expect("the list's binding drops");
    force_scan(&mut vm.objects);
    assert_eq!(
        vm.objects.rc_at(chan),
        Err(Trap::UnknownObject { obj: chan }),
        "the pass freed the channel"
    );
    RefId::new(FIBER_ROOT, payload)
}

/// The collector-staged fact a boundary drain drives: the hook body runs once
/// and the fire's held edge count — the buffer's, filtered to the survivor at
/// staging — releases after it.
#[test]
fn a_collector_staged_fact_fires_its_hook_at_the_boundary() {
    let (mut vm, row) = hook_vm();
    let payload = garbage_pair(&mut vm, row, false);
    assert!(vm.chan_fires_pending(), "the fact survived the pass");
    vm.drain_chan_fires().expect("the collector fact fires");
    assert_eq!(
        vm.captured_output(),
        FIRED.as_bytes(),
        "the hook body ran once"
    );
    assert_eq!(
        vm.objects.rc_at(payload.id()),
        Ok(1),
        "the fire released the buffer's edge count"
    );
    assert!(!vm.chan_fires_pending(), "the queue drained with the drive");
}

/// A collector-staged span naming a member the same pass freed cannot be
/// driven: the hook's own drive incs one count per `Ref` argument, and a freed
/// member has none to give. The door drops that fact and releases the filtered
/// held count instead of trapping the run and stranding both.
#[test]
fn a_collector_staged_fact_naming_a_freed_member_fires_nothing() {
    let (mut vm, row) = hook_vm();
    let payload = garbage_pair(&mut vm, row, true);
    assert!(vm.chan_fires_pending(), "the fact survived the pass");
    assert_eq!(
        vm.drain_chan_fires(),
        Ok(()),
        "an undrivable span reports no trap"
    );
    assert_eq!(
        vm.captured_output(),
        b"",
        "no hook runs on a span naming a freed member"
    );
    assert_eq!(
        vm.objects.rc_at(payload.id()),
        Ok(1),
        "the held survivor's edge count released at the gate"
    );
    assert!(!vm.chan_fires_pending(), "the gate consumed the fire");
}

/// A refusing hook ends the boundary drain, and every fire the door took still
/// releases the edge count it held back from the plain dec: the hooks behind
/// the refusal never run, so nothing else could release them.
#[test]
fn a_refusing_hook_ends_the_boundary_drain_without_stranding_a_count() {
    let (mut vm, row) = hook_vm();
    let refused = RefId::new(FIBER_ROOT, vm.objects.alloc_str("refused".to_owned()));
    let behind = RefId::new(FIBER_ROOT, vm.objects.alloc_str("behind".to_owned()));
    let first = held_fire(&mut vm, row, HALTING, refused);
    let second = held_fire(&mut vm, row, OBSERVER, behind);
    vm.chan_fires.extend([first, second]);
    assert_eq!(
        vm.drain_chan_fires(),
        Err(Trap::ReentrancyRefused {
            door: ReentrancyDoor::LambdaEnded,
        }),
        "the dying hook refuses the drive"
    );
    assert_eq!(
        vm.captured_output(),
        b"",
        "the hook behind the refusal never ran"
    );
    // the refused drive's frames keep its argument hand-off (a trapped hosted
    // call's own accounting), so the refused payload reads its claim plus that
    // one count: the held count is the fire's and released by the door
    assert_eq!(
        vm.objects.rc_at(refused.id()),
        Ok(2),
        "the refused fire's held count released, the hand-off stays kept"
    );
    assert_eq!(
        vm.objects.rc_at(behind.id()),
        Ok(1),
        "the fire behind the refusal released its held count too"
    );
}

/// The teardown round's pending fires: a refusing hook ends the pass, and the
/// drives behind it never fire — but each one's held edge count releases, so a
/// single unresolvable fact strands nothing.
#[test]
fn a_refusing_teardown_hook_releases_every_pending_fires_count() {
    let (mut vm, row) = hook_vm();
    let refused = RefId::new(FIBER_ROOT, vm.objects.alloc_str("refused".to_owned()));
    let behind = RefId::new(FIBER_ROOT, vm.objects.alloc_str("behind".to_owned()));
    let first = held_fire(&mut vm, row, HALTING, refused);
    let second = held_fire(&mut vm, row, OBSERVER, behind);
    vm.chan_fires.extend([first, second]);
    vm.fire_teardown_hooks_past(FIBER_ROOT, &[], None, None, false);
    assert_eq!(
        vm.captured_output(),
        b"",
        "the hook behind the refusal never ran"
    );
    // the refused drive's frames keep its argument hand-off; the held counts
    // are the fires' own and release drive by drive
    assert_eq!(
        vm.objects.rc_at(refused.id()),
        Ok(2),
        "the refused drive's held count released, the hand-off stays kept"
    );
    assert_eq!(
        vm.objects.rc_at(behind.id()),
        Ok(1),
        "the drive behind the refusal released its held count too"
    );
}

/// The channel's death door inside the collector's pass: a channel that dies as
/// garbage with no element fact row still queues its parked sender's fact, and
/// the pass's mark does not stop it firing over its live payload.
#[test]
fn a_collected_channels_death_fires_its_parked_senders_fact() {
    let (mut vm, row) = hook_vm();
    let chan = vm.objects.alloc_chan(4);
    let list = vm.objects.alloc_list(Vec::new());
    let payload = RefId::new(FIBER_ROOT, vm.objects.alloc_str("payload".to_owned()));
    let hook = fact(&vm, row, OBSERVER, 1);
    vm.heaps()
        .chan_park_sender(
            RefId::new(FIBER_ROOT, chan),
            FIBER_ROOT,
            vec![Value::Ref(payload)],
            Some(hook),
        )
        .expect("the sender entry stages");
    vm.objects
        .push_list(list, &[
            Value::Ref(RefId::new(FIBER_ROOT, list)),
            Value::Ref(RefId::new(FIBER_ROOT, chan)),
        ])
        .expect("the self edge and the channel edge store");
    vm.objects.dec(chan).expect("the channel's binding drops");
    vm.objects.dec(list).expect("the list's binding drops");
    force_scan(&mut vm.objects);
    assert_eq!(
        vm.objects.rc_at(chan),
        Err(Trap::UnknownObject { obj: chan }),
        "the pass freed the channel"
    );
    vm.drain_chan_fires().expect("the collected fact fires");
    assert_eq!(
        vm.captured_output(),
        FIRED.as_bytes(),
        "the sender's fact fired once"
    );
    assert_eq!(
        vm.objects.rc_at(payload.id()),
        Ok(1),
        "the fired span's hand-off balanced"
    );
}
