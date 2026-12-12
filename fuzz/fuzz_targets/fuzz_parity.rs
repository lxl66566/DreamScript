#![no_main]

// Property: a program the checker admits must build — the parity
// differential leg drives one input through the single-package pipeline
// (the script parse, the ambient registration, the derive-expanding
// analyze, the affine walk and the compile gates, comptime, lowering to a
// dsmod artifact) and a DS4xxx-class build refusal on a checker-clean
// program is the parity gap the leg's `Verdict::Gap` answers, panicked
// with the refusal verbatim beside the source. Parse refusals, check
// refusals, the codeless package-level refusals, and the comptime fence's
// non-module refusals are in parity. Termination rests on the pipeline's
// own budgets (the parser's nesting caps, the comptime fence's caps);
// smoke the target with an explicit `-timeout=` and `-rss_limit_mb=`.
#[path = "../parity_leg.rs"]
mod parity_leg;

use libfuzzer_sys::fuzz_target;
use parity_leg::Verdict;

fuzz_target!(|data: &[u8]| {
    let source = String::from_utf8_lossy(data);
    match parity_leg::exercise(&source, "fuzz.ds") {
        Verdict::Gap(gap) => panic!(
            "parity gap {}: {}\n--- source ---\n{source}",
            gap.code, gap.text
        ),
        verdict => {
            std::hint::black_box(std::mem::discriminant(&verdict));
        },
    }
});
