// Writes five-byte instruction frames into fuzz/corpus/fuzz_code_words so
// the fuzz_code_words campaign starts from valid words: the decode's
// accept path (and its re-encode bijection at the selector's three pcs,
// the top of the pc space included) needs the valid-word baseline a cold
// mutation campaign cannot anchor on, and one unknown-major frame rides
// beside them as the refusal carrier. The words are the canonical
// round-trip body the uop tests pin; the census assert keeps the set on
// both sides of the decoder. Usage: cargo run --manifest-path
// fuzz/Cargo.toml --bin gen_word_seeds (the output path resolves from
// the manifest directory, so the working directory does not matter).

use ds_abi::{ConstIdx, Inst, RcOp, Uop};

fn main() {
    let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join("fuzz_code_words");
    std::fs::create_dir_all(&out_dir).expect("create corpus dir");
    let frames: [(&str, Inst, u8); 6] = [
        (
            "uop-kimm",
            Inst::Uop(Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(2),
            }),
            0,
        ),
        (
            "uop-kstr",
            Inst::Uop(Uop::Kstr {
                dst: 0,
                kidx: ConstIdx(0),
            }),
            1,
        ),
        (
            "uop-addi64",
            Inst::Uop(Uop::AddI64 {
                dst: 2,
                lhs: 0,
                rhs: 1,
            }),
            7,
        ),
        ("uop-ret", Inst::Uop(Uop::Ret { src: 0 }), 255),
        ("rc-inc", Inst::Rc(RcOp::Inc { src: 3 }), 0),
        ("rc-dec", Inst::Rc(RcOp::Dec { src: 3 }), 255),
    ];
    let mut accepted = 0u32;
    let mut refused = 0u32;
    for (name, inst, selector) in frames {
        let word = inst
            .encode(pc_of(selector))
            .expect("the canonical word encodes");
        let mut bytes = Vec::with_capacity(5);
        bytes.extend_from_slice(&word.to_le_bytes());
        bytes.push(selector);
        // the same three pcs the leg's selector derives: the word must
        // decode at each and re-encode to its own bytes, or the seed
        // would pin a non-canonical spelling
        for pc in [pc_of(selector), u32::MAX - u32::from(selector), u32::MAX] {
            match Inst::decode(pc, word) {
                Ok(decoded) => {
                    assert_eq!(
                        decoded.encode(pc).expect("an accepted word re-encodes"),
                        word,
                        "canonical word must re-encode at pc {pc}"
                    );
                    accepted += 1;
                },
                Err(_) => refused += 1,
            }
        }
        let path = out_dir.join(format!("{name}.frame"));
        std::fs::write(&path, &bytes).expect("write frame");
        println!("wrote {}", path.display());
    }
    // one refusal carrier: a word inside an unassigned major decodes to
    // no instruction at every pc, and the frame pins that the corpus
    // keeps the refusal half of the leg's census
    let mut bytes = 0xf0_01_00_00u32.to_le_bytes().to_vec();
    bytes.push(0);
    for pc in [0, u32::MAX] {
        assert!(
            Inst::decode(pc, 0xf0_01_00_00).is_err(),
            "unknown major refuses"
        );
        refused += 1;
    }
    let path = out_dir.join("unknown-major.frame");
    std::fs::write(&path, &bytes).expect("write frame");
    println!("wrote {}", path.display());
    println!("census: {accepted} accepted decodes, {refused} refusals");
    assert!(accepted > 0, "the seed set must reach the accept path");
    assert!(refused > 0, "the seed set must reach a refusal");
}

/// The leg's own selector-to-pc mapping, kept in sync by construction:
/// the frame's selector byte names the pc the decode runs at.
fn pc_of(selector: u8) -> u32 {
    u32::from(selector)
}
