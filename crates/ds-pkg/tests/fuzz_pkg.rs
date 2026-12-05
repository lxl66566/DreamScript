//! Randomized ds.pkg parser property, the nextest-runnable stand-in for
//! the cargo-fuzz target `fuzz_pkg` (the shared leg in `fuzz/pkg_leg.rs`,
//! included by path so target and mirror can never drift): fuzz bytes
//! parse through the manifest parser (an accepted manifest re-parses its
//! canonical serialization to an equal model and frames a bundle the
//! decoder answers back to the same model) and land as a registry row
//! file (the fetch answers the structured taxonomy and never a found
//! bundle for a malformed listing). Every run also drives the
//! known-malformed classes the manifest and row grammars' own tests pin
//! — reordered inline fields, duplicate rows and keys, both dep shapes
//! for one name, a colon in a dep path segment, uppercase hex,
//! zero-prefixed components, non-canonical row versions, a missing
//! trailing newline, descending rows — through both parsers, each
//! refusing with its diagnostic. Every second seed
//! biases its bytes with a valid head and a line pool, so the
//! canonical-identity gate has a real acceptance rate; the census
//! asserts it stays drawn.

#[path = "../../../fuzz/pkg_leg.rs"]
mod pkg_leg;

use pkg_leg::exercise;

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

    fn byte(&mut self) -> u8 {
        u8::try_from(self.next_u64() >> 56).expect("top 8 bits fit u8")
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next_u64() % u64::try_from(n).expect("a positive bound fits u64"))
            .expect("the remainder is below n")
    }
}

fn rng_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut rng = Rng(seed | 1);
    (0..len).map(|_| rng.byte()).collect()
}

/// Case count for `biased_and_noise_inputs`; a CI fuzz job can crank it
/// with `FUZZ_RUNS=<n> cargo nextest run`. One run parses a dozen
/// manifest texts and walks a scratch registry, so the knob is capped.
/// Invalid or unset values keep the default.
fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(200)
        .min(2000)
}

/// Whole valid manifests the biased inputs draw from, so a biased input
/// accepts unless its one junk draw lands; section discipline makes
/// line-grain assembly refuse too often to keep the identity gate drawn.
const VALID_POOL: &[&str] = &[
    concat!(
        "name = \"acme/core\"\n",
        "version = \"0.9.0\"\n",
        "\n",
        "[deps]\n",
        "acme/base = { ver = \"0.3.0\", hash = \"blake3:22222222222222222222222222222222\" }\n",
    ),
    concat!(
        "name = \"acme/spare\"\n",
        "version = \"2.0.0\"\n",
        "\n",
        "[deps.spare/path]\n",
        "path = \"../spare\"\n",
    ),
    concat!(
        "name = \"acme/other\"\n",
        "version = \"1.0.0\"\n",
        "\n",
        "[artifacts]\n",
        "other = { ver = \"2.0.0\", target = \"aarch64-unknown-linux-gnu\", hash = \
         \"blake3:33333333333333333333333333333333\" }\n",
    ),
];

#[test]
fn biased_and_noise_inputs() {
    let runs = fuzz_runs();
    let mut accepted = 0u64;
    let mut identities = 0u64;
    let mut bundles = 0u64;
    let mut rows_refused = 0u64;
    let mut rows_structured = 0u64;
    for seed in 0..runs {
        let noise = rng_bytes(seed, 16 + usize::try_from(seed % 8).expect("len fits") * 11);
        let input = if seed % 2 == 0 {
            // a whole valid manifest, then usually one junk line: the
            // identity gate keeps a real acceptance rate while the
            // refusal path stays drawn
            let mut rng = Rng(seed ^ 0x9e37_79b9_7f4a_7c15);
            let mut text = VALID_POOL[rng.below(VALID_POOL.len())].to_owned();
            if rng.below(4) == 0 {
                let junk = (0..=rng.below(12))
                    .map(|_| char::from(rng.byte()))
                    .collect::<String>();
                text.push_str(&junk);
                text.push('\n');
            }
            text.into_bytes()
        } else {
            noise
        };
        let drawn = exercise(&input);
        accepted += u64::from(drawn.manifest_accepted);
        identities += u64::from(drawn.manifest_identities);
        bundles += u64::from(drawn.bundles_framed);
        rows_refused += u64::from(drawn.rows_refused);
        rows_structured += u64::from(drawn.rows_structured);
    }
    // every run drives the same malformed classes, so the refusals scale
    // with the sweep (a silent accept inside the mutation table would
    // panic in the leg before this census reads)
    assert!(rows_refused > 0, "the row mutations must refuse");
    assert!(
        rows_structured > 0,
        "the noise and valid row listings must answer the taxonomy"
    );
    // the biased heads keep a real acceptance rate: the canonical
    // identity gate must stay drawn, or the leg degrades to refusals
    assert!(
        accepted > runs / 4,
        "biased inputs must keep a real acceptance rate (got {accepted}/{runs})"
    );
    assert!(
        identities > 0,
        "accepted manifests must re-parses their canonical serialization"
    );
    assert!(
        bundles > 0,
        "accepted manifests must frame a bundle the decoder answers back"
    );
}
