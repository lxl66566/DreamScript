//! The parse-to-run differential leg, shared by the cargo-fuzz target
//! `fuzz_run_diff` and its nextest mirror
//! (`crates/ds-lower/tests/fuzz_run_diff.rs`). The generator is the
//! execution leg's own (`exec_gen.rs` — the check_gen-style generator
//! whose programs are well-typed by construction and whose oracle the
//! pipeline is asserted against), so the leg's teeth are two: the
//! stage-agreement seam ([`exec_gen::exercise_program`] already refuses
//! a lowering refusal on a checker-accepted program — the Unsupported
//! family's own text names the DS4009 class — and the oracle output
//! equality), and the formatter twin: the generated consumer's source is
//! formatted, and the twin program — identical members, the consumer
//! swapped for the formatted text — must answer at its own seams exactly
//! like the original and run the whole chain (parse, check, lower, round
//! trip, install, run) to the same oracle stdout. Formatting that turns
//! a run into a refusal, breaks the check, or shifts an answer is the
//! differential failure. Runs terminate by construction: the
//! generator's vocabulary is straight-line episodes over bounded loops,
//! and the drawn honest refusals stop their inputs at their own seams.

#[path = "exec_gen.rs"]
mod exec_gen;

use std::hint::black_box;

use ds_diag::Files;
use ds_fmt::format_source;
use ds_parse::parse;

/// The per-run outcome, for the mirror's census.
#[derive(Default)]
pub struct RunDiff {
    /// The original program ran to its oracle.
    pub ran: bool,
    /// The formatted twin was compiled through the whole chain.
    pub twin_checked: bool,
    /// The formatted twin ran to its oracle too.
    pub twin_ran: bool,
}

/// Drives one input through the differential: the generated program runs
/// the whole chain against its oracle, then the formatted twin of its
/// consumer runs it again. Panics are the bug signal.
pub fn exercise(data: &[u8]) -> RunDiff {
    let mut outcome = RunDiff::default();
    let program = exec_gen::generate(data);
    let original = exec_gen::exercise_program(program.clone());
    outcome.ran = original.ran;

    // the formatter twin: the consumer's source formats, and the twin —
    // every other member byte-identical — must answer at its own seams
    // exactly like the original and run to the same oracle
    let mut files = Files::new();
    let id = files.add_source("gen_exec.ds", &program.source);
    let ast = match parse(&files, id) {
        Ok(ast) => ast,
        Err(diags) => {
            // the drawn past-budget refusals land here on both sides:
            // the twin's exercise asserts the same parse refusal
            black_box(diags.len());
            return outcome;
        },
    };
    let formatted = format_source(&files, id, &ast);
    let twin = exec_gen::Program {
        source: formatted,
        ..program
    };
    let twin = exec_gen::exercise_program(twin);
    outcome.twin_checked = true;
    outcome.twin_ran = twin.ran;
    assert_eq!(
        original.ran, twin.ran,
        "the formatted program answered at a different seam than the original"
    );
    outcome
}
