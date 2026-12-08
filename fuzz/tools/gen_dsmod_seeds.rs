// Writes valid .dsmod seeds into fuzz/corpus/fuzz_read_dsmod so the
// fuzz_read_dsmod campaign can reach past the header checks into the
// accepted-module path (the write(read(x)) == x assert). The module
// builder mirrors crates/ds-mod/tests/fuzz_read.rs with a plain xorshift
// RNG instead of arbitrary, so the fuzz package needs no extra deps.
// The section-row-swap corpus reproducer is derived from the first seed
// here too. Usage: cargo run --manifest-path fuzz/Cargo.toml --bin gen_dsmod_seeds

use ds_abi::{
    FrameLayout, SlotType,
    uop::{ConstIdx, Uop},
};
use ds_mod::{Constant, Flags, FuncRefKey, Function, Hash128, Module, TargetClass, write};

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

fn random_string(rng: &mut Rng, max_len: u8) -> String {
    let len = usize::from(rng.byte() % (max_len + 1));
    (0..len)
        .map(|_| char::from(b'a' + rng.byte() % 26))
        .collect()
}

fn random_hash(rng: &mut Rng) -> Hash128 {
    let mut bytes = [0; 16];
    for b in &mut bytes {
        *b = rng.byte();
    }
    Hash128::new(bytes)
}

fn random_constant(rng: &mut Rng, dep_count: usize) -> Constant {
    match rng.byte() % 6 {
        0 => Constant::I64(rng.next_u64() as i64),
        1 => Constant::F64(f64::from_bits(rng.next_u64())),
        2 => Constant::Bool(rng.byte() & 1 == 1),
        3 => Constant::Str(random_string(rng, 16)),
        4 => Constant::FuncRef {
            // a position the header's dep list can address: 0 the
            // enclosing module, n the n-1-th entry
            key: FuncRefKey::Dep(
                u32::from(rng.byte()) % (u32::try_from(dep_count).expect("few deps") + 1),
            ),
            func: rng.next_u64() as u32,
        },
        _ => Constant::FuncRef {
            key: FuncRefKey::Native(random_string(rng, 8)),
            func: rng.next_u64() as u32,
        },
    }
}

fn random_uop(rng: &mut Rng, code_len: usize) -> Uop {
    let code_len = u32::try_from(code_len).expect("fits u32");
    let slot = |rng: &mut Rng| rng.byte();
    match rng.byte() % 9 {
        0 => Uop::Kimm {
            dst: slot(rng),
            kidx: ConstIdx(rng.next_u64() as u16),
        },
        1 => Uop::AddI64 {
            dst: slot(rng),
            lhs: slot(rng),
            rhs: slot(rng),
        },
        2 => Uop::Mov {
            dst: slot(rng),
            src: slot(rng),
        },
        3 => Uop::Ret { src: slot(rng) },
        4 => Uop::Halt { slot: slot(rng) },
        // frame_slots must stay at or below ds-abi's 256-slot frame cap:
        // arbitrary u16s would fail Function::new's encode validation.
        5 => Uop::Funcf {
            frame_slots: u16::from(rng.byte()),
        },
        6 => Uop::Jmp {
            target: u32::from(slot(rng)) % code_len,
        },
        7 => Uop::Jmpif {
            cond: slot(rng),
            target: u32::from(slot(rng)) % code_len,
        },
        _ => Uop::Callt {
            callee: ConstIdx(rng.next_u64() as u16),
            nargs: slot(rng),
        },
    }
}

fn random_function(rng: &mut Rng, dep_count: usize) -> (Function, usize) {
    let slot_count = usize::from(rng.byte() % 9);
    let mut slots = Vec::with_capacity(slot_count);
    for _ in 0..slot_count {
        slots.push(match rng.byte() % 6 {
            0 => SlotType::I32,
            1 => SlotType::I64,
            2 => SlotType::F64,
            3 => SlotType::Bool,
            4 => SlotType::Ref,
            _ => SlotType::Tag,
        });
    }
    let params_len = usize::from(rng.byte()) % (slot_count + 1);
    let arg_area_len = usize::from(rng.byte()) % (slot_count - params_len + 1);
    let layout =
        FrameLayout::new(slots, params_len, arg_area_len).expect("consistent by construction");
    let mut constants = Vec::new();
    for _ in 0..rng.byte() % 5 {
        constants.push(random_constant(rng, dep_count));
    }
    let code_len = usize::from(rng.byte() % 15) + 1;
    let code: Vec<Uop> = (0..code_len).map(|_| random_uop(rng, code_len)).collect();
    let function = Function::new(random_string(rng, 10), layout, constants, code)
        .expect("generator produces valid functions");
    (function, code_len)
}

fn random_module(rng: &mut Rng) -> Module {
    let name = random_string(rng, 12);
    let target = match rng.byte() % 3 {
        0 => TargetClass::Bytecode,
        1 => TargetClass::Wasm,
        _ => TargetClass::Triple(random_string(rng, 24)),
    };
    let mut module = Module::new(name, target, random_hash(rng));
    let bits = rng.byte() & Flags::KNOWN_BITS;
    module = module.with_flags(Flags::from_bits(bits).expect("masked to known bits"));
    let mut dep_count = 0usize;
    for _ in 0..rng.byte() % 5 {
        module = module.with_dep(random_string(rng, 8), random_hash(rng));
        dep_count += 1;
    }
    let mut code_lens = Vec::new();
    for _ in 0..rng.byte() % 3 {
        let (function, code_len) = random_function(rng, dep_count);
        module = module.with_function(function);
        code_lens.push(code_len);
    }
    // the blocks payload's tag table: dense first-use ids by construction,
    // the declaring declaration's name beside the label
    for id in 0..rng.byte() % 5 {
        module = module.with_tag(random_string(rng, 10), random_string(rng, 10), id);
    }
    // the templates section: each declared generic body's tree and
    // checked-records payloads are opaque to this format
    for index in 0..rng.byte() % 3 {
        let tree_len = rng.byte() % 8;
        let tree: Vec<u8> = (0..tree_len).map(|_| rng.byte()).collect();
        let records_len = rng.byte() % 8;
        let records: Vec<u8> = (0..records_len).map(|_| rng.byte()).collect();
        module = module.with_template(format!("generic{index}"), "fuzz.ds", tree, records);
    }
    // the span table names only a function the table holds, its regions
    // inside that function's code: a row past the table or a pc past the
    // code rejects the module, and a seed the reader refuses never
    // reaches the canonical write-back path the campaign targets
    let rows = usize::from(rng.byte() % 9);
    if let Some(&code_len) = code_lens.first()
        && rows > 0
    {
        let rows = rows.min(code_len);
        let mut regions = Vec::new();
        for row_index in 0..rows {
            regions.push(ds_mod::SpanRegion {
                pc: u32::try_from(row_index).expect("fixture index fits u32"),
                at: ds_mod::SpanLocation {
                    file: 0,
                    line: u32::from(rng.byte()).max(1),
                    col: 1,
                },
            });
        }
        module = module.with_pc_spans(ds_mod::SpanTable {
            files: vec!["fuzz.ds".to_owned()],
            funcs: vec![ds_mod::FuncSpans { func: 0, regions }],
        });
    }
    module
}

fn main() {
    let out_dir = std::path::Path::new("corpus/fuzz_read_dsmod");
    std::fs::create_dir_all(out_dir).expect("create corpus dir");
    let mut first = None;
    for seed in 1..=48u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let bytes = write(&random_module(&mut rng));
        if seed == 1 {
            first = Some(bytes.clone());
        }
        let path = out_dir.join(format!("seed-{seed:02}.dsmod"));
        std::fs::write(&path, bytes).expect("write seed");
        println!("wrote {}", path.display());
    }
    write_row_swap_reproducer(out_dir, &first.expect("the loop writes seed 1"));
}

/// The campaign-found reproducer, derived from the first seed: the
/// type-metadata and effect-rows directory rows' kind bytes transposed
/// over their identical payloads, the body digest restamped over the
/// swapped bytes — a validly digested artifact whose directory is not
/// the writer's, which the reader must refuse as a non-canonical order,
/// never accept and re-serialize differently.
fn write_row_swap_reproducer(out_dir: &std::path::Path, seed_one: &[u8]) {
    let mut bytes = seed_one.to_vec();
    let dir = directory_at(&bytes);
    // the generated first seed carries exactly the four required rows,
    // every offset and length under 128, so each row is three bytes
    assert_eq!(bytes[dir], ds_mod::SectionKind::Blocks.tag());
    assert_eq!(bytes[dir + 3], ds_mod::SectionKind::TypeMetadata.tag());
    assert_eq!(bytes[dir + 6], ds_mod::SectionKind::EffectRows.tag());
    assert_eq!(bytes[dir + 9], ds_mod::SectionKind::Templates.tag());
    let (head, tail) = bytes.split_at_mut(dir + 6);
    std::mem::swap(&mut head[dir + 3], &mut tail[0]);
    restamp_digest(&mut bytes);
    let path = out_dir.join("section-row-swap.dsmod");
    std::fs::write(&path, &bytes).expect("write reproducer");
    println!("wrote {}", path.display());
}

/// The first directory row's kind byte: the fixed header prefix, then the
/// variable header fields walked by their own lengths (name, dependency
/// entries, source hash, row count).
fn directory_at(bytes: &[u8]) -> usize {
    let mut at = ds_mod::BODY_AT;
    at += 1 + usize::from(bytes[at]);
    let dep_count = usize::from(bytes[at]);
    at += 1;
    for _ in 0..dep_count {
        at += 1 + usize::from(bytes[at]) + 16;
    }
    at + 16 + 1
}

/// Stamps the body digest over the bytes behind its slot.
fn restamp_digest(bytes: &mut [u8]) {
    let digest = ds_mod::Hash128::compute(&bytes[ds_mod::BODY_AT..]);
    let at = ds_mod::BODY_AT - ds_mod::BODY_DIGEST_LEN;
    bytes[at..ds_mod::BODY_AT].copy_from_slice(digest.as_bytes());
}
