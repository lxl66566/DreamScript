//! Randomized renderer property, the render-side companion of the parse
//! and checker mirrors: `human` and `to_json` never panic on any
//! diagnostic shape over any registered files — spans in bounds (empty, on
//! one line, across lines, and reaching the file's end), stale offsets past
//! the end of their file (clamped to the file's span), labels in a file the
//! registry never held (degraded to `<unknown file>`), labels crossing files
//! in any order (each label naming its own file), and every registered error
//! code. Rendering is data out, never an abort.

use ds_diag::{
    Diagnostic, ErrorCode, FileId, Files, LabeledSpan, Severity, Span, Suggestion, render,
};

/// xorshift64* PRNG: deterministic, no dependency (mirrors the other
/// fuzz mirrors).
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
}

/// Three registered files of different lengths and line shapes.
fn fixture_files() -> Files {
    let mut files = Files::new();
    files.add_source("main.ds", "fn main() -> () {\n  println(read(h))\n}\n");
    files.add_source("handle.ds", "const rows = read(h)\nfn take(x: file)\n");
    files.add_source("empty.ds", "");
    files
}

/// Candidate label files as (id, source length): every registered file read
/// from the registry the fixture just built, plus one id the registry never
/// holds, so the degrade path is exercised too. Deriving the lengths keeps
/// the spans the generator mints in the file they claim to address.
fn candidate_files(files: &Files) -> Vec<(u32, Option<usize>)> {
    let registered = (0..files.len()).map(|index| {
        let id = u32::try_from(index).expect("file count fits u32");
        (id, Some(files.source(FileId::new(id)).len()))
    });
    let unregistered = u32::try_from(files.len()).expect("file count fits u32");
    registered.chain([(unregistered, None)]).collect()
}

/// A random span for `file`: mostly in bounds (start at a line start, end
/// on the same or a later line up to the file's end), sometimes a stale
/// offset past the end, sometimes empty. An unregistered file answers
/// offsets from no registry read at all.
fn random_span(rng: &mut Rng, files: &Files, file: (u32, Option<usize>)) -> Span {
    let id = FileId::new(file.0);
    let Some(len) = file.1.map(|len| u32::try_from(len).expect("fits u32")) else {
        let start = u32::try_from(rng.below(64)).expect("fits u32");
        let reach = u32::try_from(rng.below(8)).expect("fits u32");
        return Span::new(id, start, start + reach);
    };
    match rng.below(6) {
        0 | 1 => {
            let start = u32::try_from(rng.below(usize::try_from(len).expect("fits usize") + 1))
                .expect("fits u32");
            Span::new(id, start, start)
        },
        2 => Span::new(id, len + 1, len + 7),
        3 => Span::new(id, len, len + 3),
        _ => {
            let starts = files.line_starts(id);
            let at = starts[rng.below(starts.len())];
            let reach = u32::try_from(rng.below(40)).expect("fits u32");
            let end = at.saturating_add(reach).min(len).max(at);
            Span::new(id, at, end)
        },
    }
}

/// One random diagnostic through both renderers.
fn property(rng: &mut Rng, files: &Files, candidates: &[(u32, Option<usize>)]) {
    let code = ErrorCode::ALL[rng.below(ErrorCode::ALL.len())];
    let severity = if rng.below(4) == 0 { Severity::Warning } else { Severity::Error };
    let mut diag = Diagnostic::new(severity, code, format!("msg {}", rng.next_u64() % 97));
    for label in 0..rng.below(5) {
        let file = candidates[rng.below(candidates.len())];
        let span = random_span(rng, files, file);
        let label = if label == rng.below(5) {
            LabeledSpan::primary(span, format!("primary {label}"))
        } else {
            LabeledSpan::secondary(span, String::new())
        };
        diag = diag.with_label(label);
    }
    for _ in 0..rng.below(3) {
        diag = diag.with_note(format!("note {}", rng.next_u64() % 89));
    }
    if rng.below(2) == 0 {
        let file = candidates[rng.below(candidates.len())];
        let span = random_span(rng, files, file);
        let suggestion = match rng.below(3) {
            0 => Suggestion::Replace {
                span,
                with: format!("fixed {}", rng.next_u64() % 31),
            },
            1 => Suggestion::Insert {
                span: Span::new(span.file, span.start, span.start),
                text: "inserted".to_owned(),
            },
            _ => Suggestion::Remove { span },
        };
        diag = diag.with_suggestion(suggestion);
    }
    std::hint::black_box(render::human(&diag, files));
    #[cfg(feature = "json")]
    std::hint::black_box(render::to_json(&diag, files));
}

/// Case count; a CI fuzz job can crank it with `FUZZ_RUNS=<n> cargo
/// nextest run`. Invalid or unset values keep the default.
fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(240)
}

#[test]
fn random_diagnostics_render_never_panic() {
    let files = fixture_files();
    let candidates = candidate_files(&files);
    for seed in 1..=fuzz_runs() {
        let mut rng = Rng(seed | 1);
        property(&mut rng, &files, &candidates);
    }
}
