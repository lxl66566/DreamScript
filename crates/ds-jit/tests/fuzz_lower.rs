//! Randomized lowering property, the nextest-runnable stand-in for the
//! cargo-fuzz target `fuzz_lower` (the shared leg in `fuzz/ssa_leg.rs`,
//! included by path so target and mirror cannot drift): the dsmod reader
//! and [`ds_jit::lower`] never panic, an accepted module's SSA re-reads
//! consistently, lowering the same module again answers the identical IR,
//! and every refusal is a typed `LowerError`.
//!
//! The reader's hash gate makes arbitrary bytes useless past the never-panic
//! half, so the dense half draws structurally valid modules — typed
//! straight-line bodies and their refusal shapes — writes them, reads them
//! back, and lowers the result. The census keeps that draw honest: a sweep
//! that lowered every module or refused every module would pass one half of
//! the property alone.

#[path = "../../../fuzz/ssa_leg.rs"]
mod ssa_leg;

use ds_abi::{
    FrameLayout, SlotType,
    uop::{ConstIdx, Uop},
};
use ds_mod::{Constant, Function, Hash128, Module, TargetClass, write};
use ssa_leg::{Census, exercise, inspect, record};

/// xorshift64* PRNG: deterministic, no dependency, good enough for byte noise.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound).expect("bound fits u64").max(1);
        usize::try_from(self.next_u64() % bound).expect("remainder fits usize")
    }

    fn byte(&mut self) -> u8 {
        u8::try_from(self.next_u64() >> 56).expect("top 8 bits fit u8")
    }
}

/// Case count for the drawn-module sweep; a CI fuzz job can crank it with
/// `FUZZ_RUNS=<n> cargo nextest run`. Invalid or unset values keep the
/// default. One case is a handful of blocks, so the default stays cheap.
fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(120)
        .min(20_000)
}

/// The never-panic half over arbitrary bytes, module-header scale included.
#[test]
fn arbitrary_bytes_never_panic() {
    for seed in 0..96u64 {
        let len = usize::try_from(seed % 16).expect("fits") * 71;
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let bytes: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        // pure noise answers at the reader's framing, hash and directory
        // gates; the never-panic half is the whole claim here
        std::hint::black_box(exercise(&bytes));
    }
}

/// The dense half: drawn modules lower or refuse, and both verdicts occur.
#[test]
fn drawn_modules_lower_or_refuse_typed() {
    let runs = fuzz_runs();
    let mut total = Census::default();
    for seed in 0..runs {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let bytes = write(&drawn_module(&mut rng));
        let module = ds_mod::read(&bytes).expect("a drawn module reads back");
        record(&mut total, inspect(&module));
    }
    assert!(
        total.modules == runs,
        "every drawn module reaches the lowering (got {})",
        total.modules
    );
    assert_eq!(
        total.modules,
        total.lowered + total.refused,
        "each accepted module answers exactly one verdict"
    );
    assert!(
        total.lowered * 4 > total.modules,
        "the typed draw must lower (got {}/{})",
        total.lowered,
        total.modules
    );
    assert!(total.refused > 0, "the draw must reach the refusal paths");
}

/// Every committed seed of the fuzz corpus holds the property and the whole
/// corpus reaches the accept path. Only `*.dsmod` files are seeds; other
/// files in the directory are local campaign outputs and are skipped.
#[test]
fn corpus_seeds_hold_the_property() {
    const DIR: &str = "../../fuzz/corpus/fuzz_lower";
    let mut seeds: Vec<_> = std::fs::read_dir(DIR)
        .unwrap_or_else(|err| panic!("{DIR}: {err}"))
        .map(|entry| entry.expect("readable dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "dsmod"))
        .collect();
    seeds.sort();
    assert!(
        seeds.len() >= 3,
        "the committed seed corpus must be present (found {})",
        seeds.len()
    );
    let seed_count = u64::try_from(seeds.len()).expect("seed count fits u64");
    let mut total = Census::default();
    for path in seeds {
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        record(
            &mut total,
            inspect(&ds_mod::read(&bytes).expect("a seed is a module")),
        );
    }
    assert_eq!(total.modules, seed_count, "every seed reaches the lowering");
    assert!(
        total.lowered > 0,
        "the seed corpus must reach the accept path"
    );
    assert!(
        total.refused > 0,
        "the seed corpus must reach a typed refusal"
    );
}

fn drawn_module(rng: &mut Rng) -> Module {
    let mut module = Module::new(
        format!("fuzz{}", rng.below(16)),
        TargetClass::Bytecode,
        Hash128::new([rng.byte(); 16]),
    );
    for index in 0..rng.below(3) {
        module = module.with_function(drawn_function(rng, index));
    }
    module
}

/// A function whose body is drawn from the typed straight-line vocabulary
/// plus its refusal shapes: a wrong-kind operand, a read past the frame's
/// slots, an empty body, or a missing terminator.
fn drawn_function(rng: &mut Rng, index: usize) -> Function {
    if rng.below(8) == 0 {
        let layout = FrameLayout::new(vec![SlotType::I64], 0, 0).expect("fixture layout");
        return Function::new(format!("fn{index}"), layout, Vec::new(), Vec::<Uop>::new())
            .expect("an empty body is a valid record");
    }
    let slot_count = 1 + rng.below(5);
    let slots: Vec<SlotType> = (0..slot_count).map(|_| drawn_kind(rng)).collect();
    let params_len = rng.below(slot_count + 1);
    let arg_area_len = rng.below(slot_count - params_len + 1);
    let layout =
        FrameLayout::new(slots, params_len, arg_area_len).expect("consistent by construction");
    // indices 0..4 address a pool the generator always carries: i64, f64,
    // bool, then a string constant a KCONST cannot materialize
    let pool = vec![
        Constant::I64(rng.next_u64().cast_signed()),
        Constant::F64(f64::from_bits(rng.next_u64())),
        Constant::Bool(rng.byte() & 1 == 1),
        Constant::Str(format!("s{}", rng.below(8))),
    ];
    let mut body: Vec<Uop> = vec![Uop::Funcf {
        frame_slots: u16::try_from(slot_count).expect("the frame fits u16"),
    }];
    let ops = rng.below(5);
    for _ in 0..ops {
        body.push(drawn_op(rng, &layout, &pool));
    }
    if rng.below(8) != 0 {
        body.push(drawn_term(rng, &layout));
    }
    Function::new(format!("fn{index}"), layout, pool, body)
        .expect("the generator draws in-body jumps and encodable words")
}

fn drawn_kind(rng: &mut Rng) -> SlotType {
    match rng.below(4) {
        0 | 1 => SlotType::I64,
        2 => SlotType::Bool,
        _ => SlotType::F64,
    }
}

/// A slot of the demanded kind, or a drawn index when the frame holds none
/// (the refusal path).
fn drawn_slot(rng: &mut Rng, layout: &FrameLayout, want: SlotType) -> u8 {
    let matching: Vec<usize> = layout
        .slots()
        .iter()
        .enumerate()
        .filter(|(_, kind)| **kind == want)
        .map(|(index, _)| index)
        .collect();
    let picked = if matching.is_empty() {
        rng.below(layout.slots().len())
    } else {
        matching[rng.below(matching.len())]
    };
    u8::try_from(picked).expect("the frame fits u8")
}

fn drawn_index(rng: &mut Rng, layout: &FrameLayout) -> u8 {
    u8::try_from(rng.below(layout.slots().len())).expect("the frame fits u8")
}

fn drawn_op(rng: &mut Rng, layout: &FrameLayout, pool: &[Constant]) -> Uop {
    let i64_dst = |rng: &mut Rng| drawn_slot(rng, layout, SlotType::I64);
    match rng.below(10) {
        0 => Uop::Kimm {
            dst: i64_dst(rng),
            kidx: ConstIdx(u16::try_from(rng.below(pool.len())).expect("the pool fits u16")),
        },
        1 => Uop::AddI64 {
            dst: i64_dst(rng),
            lhs: i64_dst(rng),
            rhs: i64_dst(rng),
        },
        2 => Uop::WrapAddI64 {
            dst: i64_dst(rng),
            lhs: i64_dst(rng),
            rhs: i64_dst(rng),
        },
        3 => Uop::EqI64 {
            dst: drawn_slot(rng, layout, SlotType::Bool),
            lhs: i64_dst(rng),
            rhs: i64_dst(rng),
        },
        4 => Uop::CvtI2F {
            dst: drawn_slot(rng, layout, SlotType::F64),
            src: i64_dst(rng),
        },
        5 => Uop::CvtF2I {
            dst: i64_dst(rng),
            src: drawn_slot(rng, layout, SlotType::F64),
        },
        6 => Uop::EqF64 {
            dst: drawn_slot(rng, layout, SlotType::Bool),
            lhs: drawn_slot(rng, layout, SlotType::F64),
            rhs: drawn_slot(rng, layout, SlotType::F64),
        },
        7 => Uop::Mov {
            dst: drawn_index(rng, layout),
            src: drawn_index(rng, layout),
        },
        // the refusal shapes: a wrong-kind operand and a read past the
        // frame's own slot list
        8 => Uop::AddI64 {
            dst: drawn_index(rng, layout),
            lhs: u8::MAX,
            rhs: drawn_index(rng, layout),
        },
        _ => Uop::Call {
            callee: ConstIdx(u16::try_from(rng.below(pool.len())).expect("the pool fits u16")),
            nargs: u8::try_from(rng.below(4)).expect("fits u8"),
        },
    }
}

fn drawn_term(rng: &mut Rng, layout: &FrameLayout) -> Uop {
    match rng.below(4) {
        0 | 1 => Uop::Ret {
            src: drawn_index(rng, layout),
        },
        2 => Uop::Halt {
            slot: drawn_index(rng, layout),
        },
        // a span past the frame's tail is a typed refusal, not a panic
        _ => Uop::RetSpan {
            src: u8::try_from(rng.below(layout.slots().len())).expect("the frame fits u8"),
            n: u8::try_from(1 + rng.below(4)).expect("fits u8"),
        },
    }
}
