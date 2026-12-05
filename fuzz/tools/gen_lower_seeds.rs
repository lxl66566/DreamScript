// Regenerates the committed .dsmod seeds of fuzz/corpus/fuzz_lower over the
// current module format: a blocks-payload bump retires the old seed bytes at
// the reader's version gate, so the corpus redraws from the same deterministic
// generator the nextest mirror sweeps. The seed numbers below are the
// committed set; the census asserts pin that the set reaches both the accept
// and the refusal paths, so a future bump that breaks the balance fails here
// instead of in CI.
// Usage: from the fuzz/ directory, cargo run --bin gen_lower_seeds

#[path = "../ssa_leg.rs"]
mod ssa_leg;

#[path = "../drawn.rs"]
mod drawn;

use ds_mod::write;
use drawn::{Rng, drawn_module};
use ssa_leg::{Census, exercise};

fn main() {
    let out_dir = std::path::Path::new("corpus/fuzz_lower");
    std::fs::create_dir_all(out_dir).expect("create corpus dir");
    let mut census = Census::default();
    for seed in [1u64, 3, 4, 13, 16, 25, 30, 44] {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let bytes = write(&drawn_module(&mut rng));
        let per = exercise(&bytes);
        assert!(per.modules == 1, "a drawn module reads back");
        census.modules += per.modules;
        census.lowered += per.lowered;
        census.refused += per.refused;
        let path = out_dir.join(format!("seed-{seed:02}.dsmod"));
        std::fs::write(&path, bytes).expect("write seed");
        println!("wrote {}", path.display());
    }
    assert!(census.lowered > 0, "the seed set must reach the accept path");
    assert!(census.refused > 0, "the seed set must reach a typed refusal");
    println!("census: {census:?}");
}
