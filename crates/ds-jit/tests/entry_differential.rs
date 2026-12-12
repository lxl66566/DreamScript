//! The entry seam's differential pins: a fiber's first dispatch consults
//! the entry frame's compiled page, staging the entry arguments from the
//! frame's own parameter slots (slot i at fp+1+i — never an
//! outgoing-argument tail). The fixtures' entry functions carry more
//! parameters than their outgoing-argument area can hold, the run door's
//! own compiled path refusing exactly that shape, so the tier-on drive
//! reaches the page through the dispatch hook's seam and must answer and
//! trap identically to the interpreted dispatch. The harness mirrors the
//! one `differential.rs` drives; the fixture DSL here is its minimal
//! subset.

use ds_abi::{ConstIdx, FrameLayout, SlotType, Tier, uop::Uop};
use ds_jit::word1::available;
use ds_mod::{Constant, Function, Hash128, Module, TargetClass};
use ds_vm::{FrameAnswer, ModuleRegistry, Value, Vm};

const MODULE: &str = "entrydiff";

/// One pool entry in the fixture DSL.
#[derive(Clone, Copy)]
enum Pool {
    Int(i64),
}

/// One hand-written fixture body: pure uops over the covered set.
struct FnFix {
    name: &'static str,
    slots: Vec<SlotType>,
    params: usize,
    args: usize,
    pool: Vec<Pool>,
    body: Vec<Uop>,
}

fn fix(
    name: &'static str,
    slots: &[SlotType],
    params: usize,
    args: usize,
    pool: Vec<Pool>,
    body: Vec<Uop>,
) -> FnFix {
    FnFix {
        name,
        slots: slots.to_vec(),
        params,
        args,
        pool,
        body,
    }
}

fn mod_pool(pool: &[Pool]) -> Vec<Constant> {
    pool.iter()
        .map(|entry| match entry {
            Pool::Int(v) => Constant::I64(*v),
        })
        .collect()
}

fn record_module(defs: &[FnFix]) -> Module {
    let mut built = Module::new(MODULE, TargetClass::Bytecode, Hash128::ZERO);
    for f in defs {
        let record = Function::new(
            f.name,
            FrameLayout::new(f.slots.clone(), f.params, f.args).expect("fixture layout"),
            mod_pool(&f.pool),
            f.body.iter().copied(),
        )
        .expect("fixture record builds");
        built = built.with_function(record);
    }
    built
}

fn kimm(dst: u8, k: u16) -> Uop {
    Uop::Kimm {
        dst,
        kidx: ConstIdx(k),
    }
}

fn mov(dst: u8, src: u8) -> Uop {
    Uop::Mov { dst, src }
}

fn ret(src: u8) -> Uop {
    Uop::Ret { src }
}

/// Asserts both tiers flipped (or kept) each fixture's descriptor per
/// `covered` and answered identically. The run door's compiled path
/// refuses an entry whose outgoing-argument area cannot carry its
/// parameters — every fixture here holds that shape (params over args) —
/// so the tier-on answer rides the dispatch hook's seam.
fn assert_tier_pair(defs: &[FnFix], entry: &str, args: &[Value], expected: Option<&[Value]>) {
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(record_module(defs))
        .expect("the fixture installs");
    let off_answer = off.run(MODULE, entry, args).expect("the off drive answers");

    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    let row = on
        .install_dsmod(record_module(defs))
        .expect("the fixture installs behind the switch");
    let version = on.registry().version(row).expect("the row is live");
    let compiled = available();
    for def in defs {
        let flipped = version
            .functions()
            .iter()
            .find(|f| f.name == def.name)
            .expect("the fixture function is in the table")
            .entry
            .tier();
        let want = compiled && def.name == entry;
        assert_eq!(
            flipped,
            if want { Tier::Compiled } else { Tier::Interpreted },
            "{}: the descriptor's flip disagrees with the writer's coverage",
            def.name
        );
    }
    // the entry parameters outrun the outgoing-argument area: the run
    // door's compiled path refuses the shape and the dispatch hook's seam
    // stages the words from the frame's own parameter slots
    let layout = &version.functions()[version
        .functions()
        .iter()
        .position(|f| f.name == entry)
        .expect("the entry")]
    .layout;
    assert!(
        layout.arg_area_len() < layout.params_len(),
        "the fixture's entry must hold the run door's refused shape"
    );
    let on_answer = on.run(MODULE, entry, args).expect("the on drive answers");
    assert_eq!(
        off_answer, on_answer,
        "{MODULE}.{entry}: the tier states disagree on the answer"
    );
    if let Some(expected) = expected {
        assert_eq!(
            on_answer,
            FrameAnswer::one(expected[0]),
            "the golden drifted"
        );
    }
}

/// The same shape ending in a trap: the whole backtrace must agree, the
/// standing entry frame rendering the trapping page's own row at its
/// trapping word.
fn assert_tier_trap_pair(defs: &[FnFix], entry: &str, args: &[Value]) {
    let mut off = Vm::new(ModuleRegistry::new());
    off.install_dsmod(record_module(defs))
        .expect("the fixture installs");
    let off_trap = off
        .run(MODULE, entry, args)
        .expect_err("the switch-off drive traps");
    let mut on = Vm::new(ModuleRegistry::new());
    on.enable_tier2();
    on.install_dsmod(record_module(defs))
        .expect("the fixture installs behind the switch");
    let on_trap = on
        .run(MODULE, entry, args)
        .expect_err("the switch-on drive traps");
    assert_eq!(
        off_trap, on_trap,
        "{MODULE}.{entry}: the tier states disagree on the trap"
    );
    assert_eq!(
        off.backtrace(),
        on.backtrace(),
        "{MODULE}.{entry}: the tier states disagree on the trap's report"
    );
}

/// `main(a, b)`: `r = a; while i > 0 { r += 10; i -= 1 }` over `i = b` —
/// the loop's back edges run in the page, the answer folding `a + b*10`.
fn loop_entry() -> FnFix {
    fix(
        "main",
        &[
            SlotType::I64,  // 0: a
            SlotType::I64,  // 1: b
            SlotType::Bool, // 2: t
            SlotType::I64,  // 3: r
            SlotType::I64,  // 4: k
            SlotType::I64,  // 5: i
            SlotType::I64,  // 6: one
            SlotType::I64,  // 7: zero
        ],
        2,
        0,
        vec![Pool::Int(10), Pool::Int(1), Pool::Int(0)],
        vec![
            Uop::Funcf { frame_slots: 8 }, // 0
            mov(3, 0),                     // 1: r = a
            kimm(4, 0),                    // 2: k = 10
            kimm(6, 1),                    // 3: one = 1
            kimm(7, 2),                    // 4: zero = 0
            mov(5, 1),                     // 5: i = b
            Uop::Jmp { target: 9 },        // 6: enter at the condition
            Uop::WrapAddI64 {
                dst: 3,
                lhs: 3,
                rhs: 4,
            }, // 7: r += k
            Uop::WrapSubI64 {
                dst: 5,
                lhs: 5,
                rhs: 6,
            }, // 8: i -= 1
            Uop::LtI64 {
                dst: 2,
                lhs: 7,
                rhs: 5,
            }, // 9: t = 0 < i
            Uop::JmpifNot {
                cond: 2,
                target: 12,
            }, // 10
            Uop::Jmp { target: 7 },        // 11: the back edge
            ret(3),                        // 12
        ],
    )
}

#[test]
fn an_entry_args_page_answers_tier1() {
    let defs = vec![loop_entry()];
    assert_tier_pair(
        &defs,
        "main",
        &[Value::I64(3), Value::I64(4)],
        Some(&[Value::I64(43)]),
    );
    assert_tier_pair(
        &defs,
        "main",
        &[Value::I64(-2), Value::I64(3)],
        Some(&[Value::I64(28)]),
    );
    assert_tier_pair(
        &defs,
        "main",
        &[Value::I64(9), Value::I64(0)],
        Some(&[Value::I64(9)]),
    );
}

/// The same entry trapping at its own page's word: `main(a, b) = a / b`
/// over a zero divisor — the standing entry frame renders the trapping
/// row at the trapping word both tiers.
#[test]
fn an_entry_args_trap_rides_the_whole_backtrace() {
    let defs = vec![fix(
        "main",
        &[
            SlotType::I64, // 0: a
            SlotType::I64, // 1: b
            SlotType::I64, // 2: r
        ],
        2,
        0,
        vec![],
        vec![
            Uop::Funcf { frame_slots: 3 }, // 0
            Uop::DivI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }, // 1
            ret(2),                        // 2
        ],
    )];
    assert_tier_trap_pair(&defs, "main", &[Value::I64(7), Value::I64(0)]);
}
