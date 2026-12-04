//! Wall-clock A/B pair over the validating dsmod reader on one fixture module
//! built in-process: the `plain` arm is the structural `read` pass alone,
//! the `checked` arm adds the blake3 source-hash verification, and the
//! interleaved ratio answers what share of a plain read that verification
//! costs while each arm keeps its own solo row. The writer runs once before
//! the pair registers, so both arms measure the reader alone over the same
//! bytes; contrast with the write-then-read round trip, which is the
//! writer's bench. The plain arm is the candidate on purpose: the
//! verification is a known standing cost, so the expected verdict reads
//! `improved` and a `regressed` verdict stays reserved for an actual reader
//! regression. The pair body sits in the microsecond band, where the
//! cost-adaptive confirmation would skip and a single unconfirmed draw
//! can read `regressed` on placement luck; `.confirm_draws(1)` forces
//! the fresh-process redraw that keeps the verdict stable.

use std::hint::black_box;

use ds_abi::{
    ConstIdx, FrameLayout,
    SlotType::{Bool, I64},
    uop::Uop,
};
use ds_mod::{
    Constant, FuncRefKey, Function, Hash128, Module, TargetClass, read, read_checked, write,
};

const SOURCE: &[u8] = b"module reader round trip\n";

/// The number of function records the fixture module carries: enough code
/// words, names, and pools that the per-uop and per-string validation paths
/// dominate the section-directory paperwork.
const FUNCTIONS: usize = 256;

/// The fixture function's code length in uops: each span region's pc must
/// stay below the reader's per-function code bound.
const CODE_WORDS: u32 = 10;

/// One `sum_to`-shaped arithmetic loop: pool k0 = 0, k1 = 1, slots
/// `[n, acc, t, z, one]`.
fn function(index: usize) -> Function {
    Function::new(
        format!("fn_{index}"),
        FrameLayout::new(vec![I64, I64, Bool, I64, I64], 1, 0).expect("valid fixture layout"),
        vec![Constant::I64(0), Constant::I64(1)],
        [
            Uop::Funcf { frame_slots: 5 },
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(0),
            }, // acc = 0
            Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(0),
            }, // z = 0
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
            Uop::Kimm {
                dst: 4,
                kidx: ConstIdx(1),
            }, // one = 1
            Uop::SubI64 {
                dst: 0,
                lhs: 0,
                rhs: 4,
            }, // n -= 1
            Uop::Jmp { target: 3 },
            Uop::Ret { src: 1 },
        ],
    )
    .expect("the fixture function encodes")
}

/// The serialized fixture: a triple-target module with `FUNCTIONS` records,
/// module-level constants of every kind, two dependencies, and debug spans.
fn fixture_bytes() -> Vec<u8> {
    let mut module = Module::new(
        "reader_fixture",
        TargetClass::Triple("x86_64-unknown-linux-gnu".to_owned()),
        Hash128::compute(SOURCE),
    )
    .with_dep("std", Hash128::compute(b"std package content"))
    .with_dep("csv", Hash128::compute(b"csv package content"))
    .with_constant(Constant::I64(-42))
    .with_constant(Constant::F64(3.25))
    .with_constant(Constant::Bool(true))
    .with_constant(Constant::Str("h\u{e9}llo reader".to_owned()))
    .with_constant(Constant::FuncRef {
        key: FuncRefKey::Dep(2), // the "csv" dependency entry
        func: 2,
    });
    let mut funcs = Vec::new();
    for index in 0..FUNCTIONS {
        let pc = u32::try_from(index).expect("fixture index fits u32");
        module = module.with_function(function(index));
        funcs.push(ds_mod::FuncSpans {
            func: pc,
            regions: vec![ds_mod::SpanRegion {
                pc: pc % CODE_WORDS,
                at: ds_mod::SpanLocation {
                    file: 0,
                    line: 1,
                    col: 1,
                },
            }],
        });
    }
    module = module.with_pc_spans(ds_mod::SpanTable {
        files: vec!["bench.ds".to_owned()],
        funcs,
    });
    write(&module)
}

fn main() {
    let bytes = fixture_bytes();
    let len = bytes.len() as u64;
    // the fixture is what both arms claim to read
    assert_eq!(
        read(&bytes)
            .expect("the fixture reads back")
            .functions()
            .len(),
        FUNCTIONS
    );
    let registry = tourbillon::RegistryBuilder::new().ab_pair(
        tourbillon::ab_pair(
            "dsmod_read/read",
            move || bytes,
            |bytes| {
                black_box(read(bytes).expect("the fixture reads back"));
            },
            |bytes| {
                black_box(read_checked(bytes, SOURCE).expect("the fixture reads back checked"));
            },
        )
        .with_arm_names("plain", "checked")
        .group(["dsmod_read"])
        .throughput(tourbillon::Throughput::Bytes(len))
        .confirm_draws(1),
    );
    tourbillon::main_with(registry);
}
