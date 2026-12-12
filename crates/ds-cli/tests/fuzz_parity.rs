//! The check-vs-run parity mirror, the nextest-runnable half of the
//! cargo-fuzz target `fuzz_parity` (the shared leg in
//! `fuzz/parity_leg.rs`, included by path so the target and the mirror
//! can never drift): every .ds source in the repo's corpora — the
//! conformance corpus, the probes, the examples, the benchmarks, the
//! fuzz seed corpora — runs the single-package pipeline (script parse,
//! the ambient registration, the derive-expanding analyze, the affine
//! walk and the compile gates, comptime, lowering to a dsmod artifact)
//! and any DS4xxx-class build refusal on a checker-clean program is a
//! parity gap. The corpus-owned staged refusals (a gap inside an item
//! the file's own `// items:` header stages away from `typecheck`) are
//! the corpus's record of the boundary, never findings; the carded gap
//! classes are pinned by path, code, and finding card in `carded`, and
//! `carded_gaps_stay_carded` reds the moment a fix lands so its entry
//! moves out the same commit. A gap outside the pin reds with the
//! refusal verbatim: the new class gets its own finding card and its
//! entry here.
//!
//! Scope notes: a file beside a `ds.pkg` is a package member — its
//! reading is the package graph's, outside the single-package pipeline —
//! so the sweep leaves it to the package probes. A source the check verb
//! exempts under its corpus staging still answers the build seam's own
//! all-fatal gate, whose `NotChecked` and `NoMain` refusals carry no
//! code: the census counts them, the differential never flags them.
//!
//! The raw-byte arm keeps the mutation face cheap in CI: generated
//! inputs answer the same pipeline, and the one refusal that must never
//! exist anywhere — the `DS4030` internal breach, a lowering invariant
//! bug rather than a boundary — panics. Other gap classes on generated
//! inputs count toward the census; the cargo-fuzz target is their
//! explorer, its artifacts the triage feed.

#[path = "../../../fuzz/parity_leg.rs"]
mod parity_leg;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use ds_check::corpus;
use ds_parse::parse;
use parity_leg::{Gap, Verdict};

/// The carded gap classes: the repo-relative source path, the DS4xxx
/// code the class refuses with, and the finding card that owns it. A fix
/// landing reds `carded_gaps_stay_carded`; its entry leaves in the same
/// commit the fix lands in.
fn carded() -> &'static [(&'static str, &'static str, &'static str)] {
    &[
        (
            "probes/lane-checkprobe2/a10b_list_get_linear_run.ds",
            "DS4009",
            "check-list-linear-get-ds4009",
        ),
        // the r2 batch's six lifts, one card
        (
            "probes/lane-checkprobe2/d1_suffixed_literal.ds",
            "DS4009",
            "check-clean-lower-refuses-r2",
        ),
        (
            "probes/lane-checkprobe2/d2_named_args_fn_call.ds",
            "DS4009",
            "check-clean-lower-refuses-r2",
        ),
        (
            "probes/lane-checkprobe2/d3_tuple_scrutinee_union.ds",
            "DS4009",
            "check-clean-lower-refuses-r2",
        ),
        (
            "probes/lane-checkprobe2/d4_union_list_equality.ds",
            "DS4009",
            "check-clean-lower-refuses-r2",
        ),
        (
            "probes/lane-checkprobe2/d5b_generic_fn_value_uncalled.ds",
            "DS4009",
            "check-clean-lower-refuses-r2",
        ),
        (
            "probes/lane-checkprobe2/d6_var_binding_box_borrow.ds",
            "DS4009",
            "check-clean-lower-refuses-r2",
        ),
        (
            "probes/lane-paritygap/a1_bareless_struct_impl.ds",
            "DS4009",
            "link-bareless-struct-impl-ds4009",
        ),
    ]
}

/// One corpus's census, for the failure message and the summary line.
#[derive(Default)]
struct Census {
    skipped: usize,
    parse_refused: usize,
    check_refused: usize,
    /// The check stage's total fatal diagnostics across its refusals.
    fatal_diags: usize,
    built: usize,
    build_refused: usize,
    /// The bare (codeless) build refusals by their own sentence, the
    /// census face of the NoMain/NotChecked class.
    bare_refusals: BTreeMap<String, usize>,
    staged_refused: usize,
    carded_gaps: usize,
    package_members: usize,
}

impl Census {
    fn summarize(&self, dir: &str) -> String {
        format!(
            "{dir}: skipped {} parse-refused {} check-refused {} fatal-diags {} built {} \
             build-refused {} staged-refused {} carded-gaps {} package-members {}",
            self.skipped,
            self.parse_refused,
            self.check_refused,
            self.fatal_diags,
            self.built,
            self.build_refused,
            self.staged_refused,
            self.carded_gaps,
            self.package_members,
        )
    }
}

/// Every .ds file under `dir`, recursive, sorted for a stable sweep; a
/// file beside its own `ds.pkg` is a package member the single-package
/// reading never serves, so the walk leaves it out.
fn ds_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "ds")
                && !path
                    .parent()
                    .is_some_and(|parent| parent.join("ds.pkg").exists())
            {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Whether a gap's primary span sits inside an item the source's own
/// staging puts away from `typecheck`: the corpus's record of the
/// boundary, so the refusal is the corpus's own, never a finding.
fn staged_away(source: &str, gap: &Gap) -> bool {
    let Some((start, end)) = gap.at else {
        return false;
    };
    let mut files = ds_diag::Files::new();
    let id = files.add_source("staged.ds", source);
    let Ok(ast) = parse(&files, id) else {
        return false;
    };
    let Some(items) = corpus::item_stages(source, &ast) else {
        return false;
    };
    items
        .iter()
        .any(|item| start >= item.span.start && end <= item.span.end && item.stage != "typecheck")
}

/// Sweeps one corpus directory through the leg, the `skip` prefixes
/// (repo-relative) left out. A gap outside the carded pins reds with the
/// refusal verbatim and the source's path: the new class gets its own
/// finding card and a `carded` entry in the landing that pins it.
fn sweep(dir_rel: &str, root: &Path, skip: &[&str], require_builds: bool) -> Census {
    let mut census = Census::default();
    let dir = root.join(dir_rel);
    for path in ds_files(&dir) {
        let display = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        if skip.iter().any(|prefix| display.starts_with(prefix)) {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        match parity_leg::exercise(&source, &display) {
            Verdict::Skipped => census.skipped += 1,
            Verdict::ParseRefused => census.parse_refused += 1,
            Verdict::CheckRefused { fatal } => {
                census.check_refused += 1;
                census.fatal_diags += fatal;
            },
            Verdict::Built { artifact } => {
                let written = std::fs::metadata(&artifact)
                    .unwrap_or_else(|error| panic!("the artifact for {display} is gone: {error}"))
                    .len();
                assert!(written > 0, "the artifact for {display} carries bytes");
                census.built += 1;
            },
            Verdict::BuildRefused { code, text } => {
                census.build_refused += 1;
                let key = match code {
                    Some(code) => format!("{code} {text}"),
                    None => text,
                };
                *census.bare_refusals.entry(key).or_default() += 1;
            },
            Verdict::Gap(gap) => {
                if staged_away(&source, &gap) {
                    census.staged_refused += 1;
                    continue;
                }
                let pinned = carded().iter().find(|(at, ..)| *at == display);
                match pinned {
                    None => panic!(
                        "NEW PARITY GAP at {display}: {}\n{}\n--- the pipeline admitted the check \
                         and the build refused; card the class and pin it in `carded()`",
                        gap.code, gap.text,
                    ),
                    Some((_, code, _)) => assert_eq!(
                        gap.code.as_str(),
                        *code,
                        "the pinned class at {display} moved: pinned {code}, answered {}",
                        gap.code,
                    ),
                }
                census.carded_gaps += 1;
            },
        }
    }
    if require_builds {
        assert!(
            census.built > 0,
            "the corpus must build something: {}",
            census.summarize(dir_rel),
        );
    }
    eprintln!("{}", census.summarize(dir_rel));
    for (refusal, count) in &census.bare_refusals {
        eprintln!("  build-refused x{count}: {refusal}");
    }
    census
}

/// The checkout the binary runs from: the walk-up lands on the worktree
/// the target dir sits inside, the compile-time checkout the fallback
/// (`ds-corpus-path`'s own contract, anchored on a file every checkout
/// carries).
fn repo_root() -> PathBuf {
    let anchor = ds_corpus_path::resolve("../../Cargo.toml");
    anchor.parent().map(Path::to_path_buf).unwrap_or(anchor)
}

#[test]
fn conformance_corpus_in_parity() {
    sweep("conformance", &repo_root(), &[], true);
}

#[test]
fn probes_corpus_in_parity() {
    sweep("probes", &repo_root(), &[], true);
}

#[test]
fn examples_corpus_in_parity() {
    sweep("examples", &repo_root(), &[], true);
}

#[test]
fn benchmarks_corpus_in_parity() {
    sweep("benchmarks", &repo_root(), &[], true);
}

/// The fuzz seed corpora, the parity seeds subtree excluded — its files
/// are the corpora's own witnesses, swept at their origins above.
#[test]
fn fuzz_seed_corpus_in_parity() {
    let root = repo_root();
    let census = sweep("fuzz/corpus", &root, &["fuzz/corpus/parity"], false);
    assert_eq!(
        census.carded_gaps + census.staged_refused,
        0,
        "the seed corpora answer no gaps: {}",
        census.summarize("fuzz/corpus"),
    );
}

/// The carded classes stay where the cards put them: every pinned source
/// still checks clean and refuses at the build with its pinned code. A
/// fix landing turns one of these green — the pin reds, and the entry
/// leaves `carded()` in the fix's own commit.
#[test]
fn carded_gaps_stay_carded() {
    let root = repo_root();
    for (at, code, card) in carded() {
        let path = root.join(at);
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("the pinned source {at} is gone: {error}"));
        match parity_leg::exercise(&source, at) {
            Verdict::Gap(gap) => assert_eq!(
                gap.code.as_str(),
                *code,
                "the pinned class at {at} moved (card {card}): pinned {code}, answered {}",
                gap.code,
            ),
            other => panic!(
                "the pinned gap at {at} no longer answers a gap (card {card}, pinned {code}): \
                 {other:?}; the fix landed — remove the entry from `carded()` and close the card",
            ),
        }
    }
}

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
}

fn rng_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut rng = Rng(seed | 1);
    (0..len).map(|_| rng.byte()).collect()
}

/// Case count for `generated_inputs_stay_parity`; a CI fuzz job cranks it
/// with `FUZZ_RUNS=<n>`. One input pays a full pipeline pass (the ambient
/// registration dominates; measured 242ms/input on the loaded lane
/// host), so the knob refuses a count above its 80-input budget — the
/// two-core class factor 2.5x puts 80 inputs at 48.4s, inside the 60s
/// slow period, and a silently-capped knob would run fewer programs than
/// the campaign asked (the run-diff pitfall). Invalid or unset values
/// keep the default.
fn fuzz_runs() -> u64 {
    let runs = std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(40);
    assert!(
        runs <= 80,
        "the parity knob refuses {runs}: its 80-input budget is the 60s slow period's arithmetic",
    );
    runs
}

#[test]
fn generated_inputs_stay_parity() {
    let runs = fuzz_runs();
    let mut census = Census::default();
    for seed in 0..runs {
        let len = 24 + usize::try_from(seed % 16).expect("len fits") * 13;
        let data = rng_bytes(seed, len);
        let source = String::from_utf8_lossy(&data).into_owned();
        match parity_leg::exercise(&source, "gen.ds") {
            Verdict::Gap(gap) => {
                assert_ne!(
                    gap.code, "DS4030",
                    "a lowering invariant breach answered the parity run — a compiler bug, never \
                     a boundary: {}\n--- source ---\n{source}",
                    gap.text,
                );
                census.carded_gaps += 1;
            },
            verdict => match verdict {
                Verdict::Skipped => census.skipped += 1,
                Verdict::ParseRefused => census.parse_refused += 1,
                Verdict::CheckRefused { fatal } => {
                    census.check_refused += 1;
                    census.fatal_diags += fatal;
                },
                Verdict::Built { .. } => census.built += 1,
                Verdict::BuildRefused { .. } => census.build_refused += 1,
                Verdict::Gap(_) => unreachable!("the gap arm answered above"),
            },
        }
    }
    eprintln!(
        "generated inputs: {}",
        census.summarize(&format!("{runs} raw-byte runs")),
    );
}
