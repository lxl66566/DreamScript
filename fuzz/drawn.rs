//! The deterministic module generator the nextest mirror and the corpus
//! seed tool share: typed straight-line bodies and their refusal shapes,
//! drawn from a plain xorshift PRNG so the committed seeds and the sweep
//! cannot drift apart. Included by `crates/ds-jit/tests/fuzz_lower.rs` and
//! `fuzz/tools/gen_lower_seeds.rs` via `#[path]`.

use ds_abi::{
    FrameLayout, SlotType,
    uop::{ConstIdx, Uop},
};
use ds_mod::{Constant, Function, Hash128, Module, TargetClass};

/// xorshift64* PRNG: deterministic, no dependency, good enough for byte noise.
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound).expect("bound fits u64").max(1);
        usize::try_from(self.next_u64() % bound).expect("remainder fits usize")
    }

    pub fn byte(&mut self) -> u8 {
        u8::try_from(self.next_u64() >> 56).expect("top 8 bits fit u8")
    }
}

pub fn drawn_module(rng: &mut Rng) -> Module {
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
