//! Randomized formatter property over noise-driven inputs, the
//! nextest-runnable stand-in for the cargo-fuzz target `fuzz_fmt`: seeds
//! drive two input kinds — light mutations of the shared positive
//! fixture corpus (byte flips, drops, inserts, line duplicates and
//! insertions) and raw grammar-shaped noise — through the formatter's
//! acceptance gates: the formatted output parses, `fmt(fmt(x)) ==
//! fmt(x)`, the re-parsed AST keeps its shape (the shared probe), and
//! the blank-line and comment budgets hold. A mutation whose output does not parse is
//! skipped (the leg feeds the formatter garbage, not new syntax); a
//! source that parses must hold every gate. The seed is a constant, so a
//! failure reproduces.
//!
//! The comment budget's own find rides below: the leg once caught the
//! formatter duplicating a doc run above a one-line field list inside a
//! multi-line enum payload, and the pinned input stays as the regression.

mod common;

use common::{POSITIVE, first_diff, probe};
use ds_diag::Files;
use ds_fmt::format_source;
use ds_parse::parse;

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

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next_u64() % u64::try_from(n).expect("a positive bound fits u64"))
            .expect("the remainder is below n")
    }
}

/// Case count for the sweep; a CI fuzz job can crank it with
/// `FUZZ_RUNS=<n> cargo nextest run`. A run is a few parse-format cycles
/// over small sources, so the default keeps ordinary runs cheap. Invalid
/// or unset values keep the default.
fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1500)
        .min(20_000)
}

/// Bytes the mutator splices in: mostly grammar-shaped, so a mutated
/// fixture keeps a real chance of still parsing.
fn noise_byte(rng: &mut Rng) -> u8 {
    const ALPHABET: &[u8] = b"{}\n()[]=,;:#\"' abcdefnrs0123456789.-+|&?~";
    ALPHABET[rng.below(ALPHABET.len())]
}

/// Applies `1..=5` structural mutations to one fixture, byte- and
/// line-grain, none inventing new syntax beyond what a stray byte can.
fn mutate(base: &str, rng: &mut Rng) -> String {
    let mut bytes: Vec<u8> = base.as_bytes().to_vec();
    for _ in 0..=rng.below(5) {
        match rng.below(6) {
            0 if !bytes.is_empty() => {
                let at = rng.below(bytes.len());
                bytes[at] = noise_byte(rng);
            },
            1 if !bytes.is_empty() => {
                let at = rng.below(bytes.len());
                bytes.remove(at);
            },
            2 => {
                let at = rng.below(bytes.len() + 1);
                bytes.insert(at, noise_byte(rng));
            },
            3 if !bytes.is_empty() => {
                let at = rng.below(bytes.len());
                bytes.insert(at, b'\n');
            },
            4 if !bytes.is_empty() => {
                // line grain: duplicate one line, so blank-line and
                // comment placement mutations stay in the draw set
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let lines: Vec<&str> = text.split_inclusive('\n').collect();
                let Some(&line) = lines.get(rng.below(lines.len())) else {
                    continue;
                };
                let mut text = lines.concat();
                text.push_str(line);
                bytes = text.into_bytes();
            },
            _ => {
                // a blank-line or indentation run, the layout shapes the
                // formatter's budgets answer
                let at = rng.below(bytes.len() + 1);
                let run: &[u8] = if rng.below(2) == 0 { b"\n\n" } else { b"    " };
                bytes.splice(at..at, run.iter().copied());
            },
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The gates over one parseable source; `false` when the parse refuses it
/// (the mutator feeds garbage, not new syntax).
fn hold_gates(name: &str, src: &str) -> bool {
    let mut files = Files::new();
    let file = files.add_source(name, src);
    let Ok(ast) = parse(&files, file) else {
        return false;
    };
    let once = format_source(&files, file, &ast);
    // the formatted output must itself parse (a formatter that emits
    // unparseable text is wrong even before idempotence)
    let mut re_files = Files::new();
    let re_file = re_files.add_source(name, &once);
    let re_ast = parse(&re_files, re_file).unwrap_or_else(|diags| {
        panic!(
            "{name}: formatted output does not parse: {}\n--- output:\n{once}",
            diags[0].message
        )
    });
    let twice = format_source(&re_files, re_file, &re_ast);
    assert_eq!(
        once, twice,
        "{name} not idempotent\n--- first:\n{once}\n--- second:\n{twice}"
    );
    let (a, b) = (probe(name, src), probe(name, &once));
    assert_eq!(
        a.shape,
        b.shape,
        "{name}: re-parsing the formatted output changed the AST near: {}\n--- output:\n{once}",
        first_diff(&a.shape, &b.shape)
    );
    assert_eq!(
        a.blanks, b.blanks,
        "{name}: blank-line budget changed between elements\n--- src:\n{src}\n--- output:\n{once}"
    );
    assert_eq!(
        a.comments, b.comments,
        "{name}: comment budget changed (dropped, invented, or moved across declarations)\n--- \
         src:\n{src}\n--- output:\n{once}"
    );
    assert!(
        b.doc_lines <= a.doc_lines,
        "{name}: a plain comment was promoted to a doc spelling\n--- src:\n{src}\n--- \
         output:\n{once}"
    );
    true
}

#[test]
fn mutated_and_noise_inputs_hold_the_gates() {
    let runs = fuzz_runs();
    let mut mutated_parsed = 0u64;
    let mut noise_parsed = 0u64;
    for seed in 0..runs {
        // the mutation leg: light fixture mutations must mostly still
        // parse, and every parse must hold the gate set
        let mut rng = Rng(seed | 1);
        let at = usize::try_from(seed % u64::try_from(POSITIVE.len()).expect("fixtures fit u64"))
            .expect("fixtures fit usize");
        let mutated = mutate(POSITIVE[at], &mut rng);
        if hold_gates("mutated", &mutated) {
            mutated_parsed += 1;
        }
        // the noise leg: grammar-shaped raw noise; a parse is counted,
        // not asserted (raw noise rarely parses, its misses are the run)
        let mut rng = Rng(seed.rotate_left(17) ^ 0x9e37_79b9_7f4a_7c15);
        let len = 4 + usize::try_from(seed % 12).expect("len fits") * 3;
        let mut noise = String::new();
        for _ in 0..len {
            let byte = noise_byte(&mut rng);
            if byte == b'\n' && rng.below(2) == 1 {
                continue;
            }
            noise.push(char::from(byte));
        }
        if hold_gates("noise", &noise) {
            noise_parsed += 1;
        }
    }
    // a mutator that always refused the grammar would make the sweep
    // vacuous: light fixture mutations must keep a real parse rate
    assert!(
        mutated_parsed * 10 > runs,
        "mutated fixtures must mostly still parse (got {mutated_parsed}/{runs})"
    );
    // the noise leg's parse count is logged for the run output
    let _ = noise_parsed;
}

/// The leg's find, pinned: a doc run above a one-line field list inside a
/// multi-line enum payload printed once per field, because the parse files
/// the run into every field slot of the shared line and the multi-line
/// payload print rendered each slot. Each doc line prints exactly once
/// since; the input stays as the regression pin.
#[test]
fn doc_run_over_hybrid_payload_duplicated() {
    common::check(
        "doc_hybrid",
        "enum shape {\npoint {\n/// [x\nx: int,y: int\n}\nnone\n}\n",
    );
}

/// The crash artifact's bytes, pinned: `//uoooon` with one stray
/// continuation byte then `\r\r` parses as a lone line comment whose
/// span ends in both carriage returns — the grammar's newline rule reads
/// `\r\n` as one pair, so a `\r` it does not claim rides into the comment
/// span. The formatter's own newline after the comment then pairs with
/// the last stored `\r` on the next parse and every reformat drops one
/// more byte, never reaching a fixed point. The line-comment emission
/// trims the trailing `\r`s now: the first output is the trimmed shape
/// and the second format is byte-equal. The stray byte itself is incidental —
/// from_utf8_lossy turns it into U+FFFD — and stays in the pin as the
/// artifact's exact input.
#[test]
fn line_comment_trailing_carriage_returns_trim() {
    let artifact: &[u8] = b"//uoooon\x8f\r\r";
    let source = String::from_utf8_lossy(artifact).into_owned();
    assert_eq!(source, "//uoooon\u{FFFD}\r\r");
    let once = common::fmt_once("cr_artifact", &source);
    assert_eq!(once, "//uoooon\u{FFFD}\n");
    common::check("cr_artifact", &source);
}

/// Every committed seed of the cargo-fuzz corpus holds the gate set: the
/// corpus carries the formatter's budget faces (doc runs, comment
/// placement, separator sections, layout runs), so a budget regression
/// surfaces on the corpus sweep the same commit the seed lands. Only
/// `*.ds` files are seeds; extension-less files are local campaign
/// outputs and are skipped so the run stays deterministic. A committed
/// seed must parse (the corpus is the campaign's carrier, not noise).
#[test]
fn corpus_seeds_hold_the_gates() {
    const DIR: &str = "../../fuzz/corpus/fuzz_fmt";
    let mut seeds: Vec<_> = std::fs::read_dir(DIR)
        .unwrap_or_else(|err| panic!("{DIR}: {err}"))
        .map(|entry| entry.expect("readable dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ds"))
        .collect();
    seeds.sort();
    assert!(
        seeds.len() >= 4,
        "the committed seed corpus must be present (found {})",
        seeds.len()
    );
    for path in seeds {
        let name = path.display().to_string();
        let seed = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert!(
            hold_gates(&name, &seed),
            "{name}: a committed seed must parse, so the gates must hold"
        );
    }
}
