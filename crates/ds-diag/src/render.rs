//! Human-readable diagnostic rendering: plain text, no color, no UI
//! dependencies.
//!
//! Shape:
//!
//! ```text
//! error[DS3001]: value `h` is no longer usable
//!  --> main.ds:2:5
//!   |
//! 2 | log(h.path)
//!   |     ^ used again here after move
//!   |
//! 1 | const rows = read(h)
//!   |                    - moved here
//!   |
//!   = note: `h` is `~Copyable` and was consumed
//!   = help: replace with `h2` at main.ds:2:5
//! ```

#[cfg(feature = "json")]
pub mod json;

use std::fmt::Write as _;

#[cfg(feature = "json")]
pub use json::{JsonDiagnostic, JsonLoc, JsonSpan, JsonSuggestion, to_json};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    diagnostic::{Diagnostic, LabelStyle, LabeledSpan, Suggestion},
    files::{FileId, Files, Span},
};

/// The last offset inside `span` a location lookup may use: `end - 1` for
/// non-empty spans (locations are point queries, and `end` is one past the
/// last byte), the start itself when empty.
fn last_offset(span: Span) -> u32 {
    if span.is_empty() { span.start } else { span.end - 1 }
}

/// `write_fmt` into a `String`; formatting into a String cannot fail.
macro_rules! emit {
    ($out:expr, $($arg:tt)*) => {
        $out.write_fmt(format_args!($($arg)*)).expect("formatting into a String cannot fail")
    };
}

/// Excerpt lines one label may show before truncating to head and tail
/// lines around an ellipsis: a whole-construct span cannot turn one
/// diagnostic into a file dump.
const MAX_EXCERPT_LINES_PER_LABEL: u32 = 6;

/// Placeholder name both renderers give a span whose file was never
/// registered: the registry cannot resolve a position there, so the
/// rendering refuses to invent one.
const UNKNOWN_FILE: &str = "<unknown file>";

/// `span` folded into its file's current bounds, or `None` when its file
/// was never registered. A stale offset degrades to the file's end instead
/// of panicking; an unregistered file degrades to [`UNKNOWN_FILE`] with no
/// excerpt, so one broken label never aborts the whole report.
fn resolved(files: &Files, span: Span) -> Option<Span> {
    files
        .is_registered(span.file)
        .then(|| files.clamp_span(span))
}

/// Index of the label the header points at: the first primary label, else
/// the first, among labels whose file is registered. A span in an
/// unregistered file carries no position to point at.
fn focus_index(files: &Files, diagnostic: &Diagnostic) -> Option<usize> {
    let first = |primary_only: bool| {
        diagnostic.labels.iter().position(|l| {
            files.is_registered(l.span.file) && (!primary_only || l.style == LabelStyle::Primary)
        })
    };
    first(true).or_else(|| first(false))
}

/// Excerpt block order: every label whose file is registered renders
/// before every unregistered one, primaries before secondaries within
/// each group, each group in insertion order. The header names the first
/// registered primary (else the first registered label), so leading with
/// the registered labels puts its excerpt directly under the header, and
/// the sourceless `<unknown file>` stubs trail instead of interrupting
/// the excerpts that can draw.
fn excerpt_order<'a>(files: &Files, diagnostic: &'a Diagnostic) -> Vec<&'a LabeledSpan> {
    let group = |registered: bool, style: LabelStyle| {
        diagnostic
            .labels
            .iter()
            .filter(|label| {
                label.style == style && files.is_registered(label.span.file) == registered
            })
            .collect::<Vec<_>>()
    };
    let mut ordered = Vec::new();
    let mut stubs = Vec::new();
    for style in [LabelStyle::Primary, LabelStyle::Secondary] {
        ordered.extend(group(true, style));
        stubs.extend(group(false, style));
    }
    ordered.append(&mut stubs);
    ordered
}

/// Renders `diagnostic` against `files` as plain text.
///
/// The header points at the first primary label (the first label when
/// none is primary; a label in an unregistered file is skipped, naming no
/// position). Excerpt blocks render every label whose file is registered
/// before every unregistered one — primaries before secondaries, each
/// group in insertion order — and the sourceless `<unknown file>` stubs,
/// which have no excerpt to draw, trail last: the first block is the
/// first registered primary (or, when no primary registers, the first
/// registered label), exactly the label the header names, so the excerpt
/// directly under the header is always the location the header names.
/// Each label gets one excerpt block; a label spanning
/// multiple lines gets one caret line per line, with the label text on
/// the first, up to `MAX_EXCERPT_LINES_PER_LABEL` shown lines: a longer
/// span shows its first and last lines around a gutter-aligned ellipsis
/// naming the skipped count. An excerpt in a file other than the one last
/// shown (starting with the header's) is introduced by its own `-->`
/// location line, so cross-file diagnostics stay readable. Notes and
/// suggestion helps follow under `= note:` / `= help:`, each help naming
/// the location its edit applies to.
///
/// A label whose file was never registered is a producer contract
/// violation: its location line names `<unknown file>` and its excerpt is
/// dropped, so one broken label never aborts the whole report.
///
/// Excerpt lines and their caret lines both render through the display
/// cell rule (`display_text`), so a caret sits under the byte it names
/// whatever the source's script or indentation; line and column numbers
/// stay scalar counts.
#[must_use]
pub fn human(diagnostic: &Diagnostic, files: &Files) -> String {
    let mut out = String::new();
    emit!(
        out,
        "{}[{}]: {}\n",
        diagnostic.severity,
        diagnostic.code,
        diagnostic.message
    );

    let focus = focus_index(files, diagnostic).map(|i| &diagnostic.labels[i]);
    let mut shown_file: Option<FileId> = None;
    if let Some(span) = focus.and_then(|label| resolved(files, label.span)) {
        let loc = files.location(span.file, span.start);
        emit!(
            out,
            " --> {}:{}:{}\n",
            files.name(span.file),
            loc.line,
            loc.col
        );
        shown_file = Some(span.file);
    }

    let width = gutter_width(diagnostic, files);
    let ordered = excerpt_order(files, diagnostic);
    for label in ordered {
        emit!(out, "{:>width$} |\n", "");
        let Some(span) = resolved(files, label.span) else {
            // No source to draw. The location line alone names the gap, and
            // the announcement state stays with the file last drawn.
            emit!(out, "{:>width$} --> {UNKNOWN_FILE}\n", "");
            continue;
        };
        if shown_file != Some(span.file) {
            let loc = files.location(span.file, span.start);
            emit!(
                out,
                "{:>width$} --> {}:{}:{}\n",
                "",
                files.name(span.file),
                loc.line,
                loc.col
            );
        }
        shown_file = Some(span.file);
        let first_line = files.location(span.file, span.start).line;
        let last_line = files.location(span.file, last_offset(span)).line;
        let caret = match label.style {
            LabelStyle::Primary => "^",
            LabelStyle::Secondary => "-",
        };
        let emit_line = |out: &mut String, line: u32| {
            let text = line_text(files, span.file, line);
            emit!(out, "{line:>width$} |");
            if !text.is_empty() {
                emit!(out, " {}", display_text(text));
            }
            out.push('\n');
            let range = files.line_span(span.file, line);
            let clip_start = span.start.max(range.start);
            let clip_end = span.end.min(range.end).max(clip_start);
            let source = files.source(span.file);
            let pad = display_width(source, range.start, clip_start);
            // The caret count measures from the line start too: a tab or a
            // wide scalar before the span shifts the span's own extent.
            let carets = display_width(source, range.start, clip_end)
                .saturating_sub(pad)
                .max(1);
            emit!(
                out,
                "{:>width$} | {}{}",
                "",
                " ".repeat(pad),
                caret.repeat(carets)
            );
            if line == first_line && !label.label.is_empty() {
                emit!(out, " {}", label.label);
            }
            out.push('\n');
        };
        let covered = last_line.saturating_sub(first_line).saturating_add(1);
        let keep = MAX_EXCERPT_LINES_PER_LABEL / 2;
        if covered > MAX_EXCERPT_LINES_PER_LABEL {
            for line in first_line..first_line + keep {
                emit_line(&mut out, line);
            }
            let skipped = covered - 2 * keep;
            let noun = if skipped == 1 { "line" } else { "lines" };
            emit!(out, "{:>width$} | ... {skipped} {noun} skipped\n", "");
            for line in last_line - keep + 1..=last_line {
                emit_line(&mut out, line);
            }
        } else {
            for line in first_line..=last_line {
                emit_line(&mut out, line);
            }
        }
    }

    if !diagnostic.notes.is_empty() || !diagnostic.suggestions.is_empty() {
        emit!(out, "{:>width$} |\n", "");
        for note in &diagnostic.notes {
            emit!(out, "{:>width$} = note: {note}\n", "");
        }
        for suggestion in &diagnostic.suggestions {
            emit!(
                out,
                "{:>width$} = help: {}\n",
                "",
                suggestion_help(suggestion, files)
            );
        }
    }
    out
}

/// Decimal width of the largest line number any label shows, minimum 1.
fn gutter_width(diagnostic: &Diagnostic, files: &Files) -> usize {
    let mut max_line = 0;
    for label in &diagnostic.labels {
        let Some(span) = resolved(files, label.span) else {
            continue;
        };
        max_line = max_line
            .max(files.location(span.file, span.start).line)
            .max(files.location(span.file, last_offset(span)).line);
    }
    max_line.to_string().len().max(1)
}

/// Cells one tab advances to: the excerpt's canonical tab stop, 4.
/// The width is the human renderer's own display policy; no setting reads it.
const TAB_CELLS: usize = 4;

/// The excerpt's display form of one source line: a tab expands to the next
/// [`TAB_CELLS`] stop, a control scalar stays out of the terminal as one
/// blank cell (no terminal draws it where its cell sits, and drawing it raw
/// moves the cursor), every other scalar draws itself. The one rule the
/// excerpt line and its caret line share, so a caret cannot drift.
fn display_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut col = 0;
    for c in text.chars() {
        if c == '\t' {
            let cells = TAB_CELLS - col % TAB_CELLS;
            out.extend(std::iter::repeat_n(' ', cells));
            col += cells;
        } else if c.is_control() {
            out.push(' ');
            col += 1;
        } else {
            out.push(c);
            col += c.width().unwrap_or(0);
        }
    }
    out
}

/// Display cells `source[from..to]` occupies; callers pass the start of the
/// line as `from`, so a tab expands against the stop the drawn line expands
/// against. Offsets that do not land on char boundaries fall back to the byte
/// distance, mirroring `char_distance`.
fn display_width(source: &str, from: u32, to: u32) -> usize {
    match source.get(from as usize..to as usize) {
        Some(slice) => display_text(slice).width(),
        None => (to.saturating_sub(from)) as usize,
    }
}

/// Line text without its terminator.
fn line_text(files: &Files, file: FileId, line: u32) -> &str {
    let range = files.line_span(file, line);
    &files.source(file)[range.start as usize..range.end as usize]
}

/// `name:line:col` of the first byte of `span`: the location a suggestion
/// edits, so a cross-file help line still names a place to go to.
fn location_text(files: &Files, span: Span) -> String {
    let Some(span) = resolved(files, span) else {
        return UNKNOWN_FILE.to_owned();
    };
    let loc = files.location(span.file, span.start);
    format!("{}:{}:{}", files.name(span.file), loc.line, loc.col)
}

/// One-line human phrasing of a suggestion, naming the location its edit
/// applies to.
fn suggestion_help(suggestion: &Suggestion, files: &Files) -> String {
    let at = location_text(files, suggestion.span());
    match suggestion {
        Suggestion::Replace { with, .. } => format!("replace with `{with}` at {at}"),
        Suggestion::Insert { text, .. } => format!("insert `{text}` at {at}"),
        Suggestion::Remove { .. } => format!("remove this at {at}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        code::ErrorCode,
        diagnostic::Severity,
        files::{FileId, Span},
    };

    /// The classic two-span linear error: secondary at the move, primary at
    /// the later use.
    #[test]
    fn two_span_linear_error_golden() {
        let mut files = Files::new();
        let file = files.add_source("main.ds", "const rows = read(h)\nlog(h.path)\n");
        let diag = Diagnostic::error(ErrorCode::MovedThenUsed, "value `h` is no longer usable")
            .with_secondary(Span::new(file, 18, 19), "moved here")
            .with_primary(Span::new(file, 25, 26), "used again here after move")
            .with_note("`h` is `~Copyable` and was consumed")
            .with_suggestion(Suggestion::Replace {
                span: Span::new(file, 25, 26),
                with: "h2".to_owned(),
            });
        let expected = "\
error[DS3001]: value `h` is no longer usable
 --> main.ds:2:5
  |
2 | log(h.path)
  |     ^ used again here after move
  |
1 | const rows = read(h)
  |                   - moved here
  |
  = note: `h` is `~Copyable` and was consumed
  = help: replace with `h2` at main.ds:2:5
";
        assert_eq!(human(&diag, &files), expected);
    }

    #[test]
    fn multi_line_span_gets_one_caret_line_per_line() {
        let mut files = Files::new();
        let src = "fn f() {\n  foo(\n    1,\n  )\n}\n";
        let file = files.add_source("t.ds", src);
        let start = u32::try_from(src.find("foo").unwrap()).unwrap();
        let end = u32::try_from(src.rfind(')').unwrap() + 1).unwrap();
        let diag = Diagnostic::error(ErrorCode::UnexpectedToken, "multi-line span rendering")
            .with_primary(Span::new(file, start, end), "multi-line expression");
        let expected = "\
error[DS1001]: multi-line span rendering
 --> t.ds:2:3
  |
2 |   foo(
  |   ^^^^ multi-line expression
3 |     1,
  | ^^^^^^
4 |   )
  | ^^^
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// `count` source lines numbered `line 1` through `line N`.
    fn numbered_lines(count: u32) -> String {
        let mut src = String::new();
        for n in 1..=count {
            writeln!(&mut src, "line {n}").expect("writing into a String cannot fail");
        }
        src
    }

    /// A span covering more lines than the excerpt cap shows its head and
    /// tail lines around a gutter-aligned ellipsis naming the skipped
    /// count: conversion labels span whole constructs, and the cap keeps
    /// one pathological span from turning the message into a file dump.
    #[test]
    fn multi_line_span_past_cap_shows_head_ellipsis_tail() {
        let mut files = Files::new();
        let src = numbered_lines(20);
        let file = files.add_source("big.ds", &src);
        let end = u32::try_from(src.len()).unwrap();
        let diag = Diagnostic::error(ErrorCode::UnexpectedToken, "whole construct")
            .with_primary(Span::new(file, 0, end), "whole");
        let expected = "\
error[DS1001]: whole construct
 --> big.ds:1:1
   |
 1 | line 1
   | ^^^^^^ whole
 2 | line 2
   | ^^^^^^
 3 | line 3
   | ^^^^^^
   | ... 14 lines skipped
18 | line 18
   | ^^^^^^^
19 | line 19
   | ^^^^^^^
20 | line 20
   | ^^^^^^^
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// A span exactly at the cap still renders every covered line: the
    /// cap is the compatibility boundary, nothing under it moves.
    #[test]
    fn multi_line_span_at_cap_renders_every_line() {
        let mut files = Files::new();
        let src = numbered_lines(6);
        let file = files.add_source("cap.ds", &src);
        let end = u32::try_from(src.len()).unwrap();
        let diag = Diagnostic::error(ErrorCode::UnexpectedToken, "at cap")
            .with_primary(Span::new(file, 0, end), "all shown");
        let expected = "\
error[DS1001]: at cap
 --> cap.ds:1:1
  |
1 | line 1
  | ^^^^^^ all shown
2 | line 2
  | ^^^^^^
3 | line 3
  | ^^^^^^
4 | line 4
  | ^^^^^^
5 | line 5
  | ^^^^^^
6 | line 6
  | ^^^^^^
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// Empty file, zero-width span at EOF: line 1 col 1, empty source line.
    #[test]
    fn empty_file_eof_span_golden() {
        let mut files = Files::new();
        let file = files.add_source("empty.ds", "");
        let diag = Diagnostic::error(ErrorCode::UnexpectedEof, "unexpected end of file")
            .with_primary(Span::new(file, 0, 0), "here");
        let expected = "\
error[DS1002]: unexpected end of file
 --> empty.ds:1:1
  |
1 |
  | ^ here
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// Spans held across a `set_source` swap address the file's previous
    /// content; rendering clamps them into the current bounds instead of
    /// panicking in the display layer.
    #[test]
    fn stale_span_renders_clamped_without_panicking() {
        let mut files = Files::new();
        let file = files.add_source("main.ds", "const rows = read(h)\nlog(h.path)\n");
        let diag = Diagnostic::error(ErrorCode::MovedThenUsed, "value `h` is no longer usable")
            .with_secondary(Span::new(file, 18, 19), "moved here")
            .with_primary(Span::new(file, 25, 26), "used again here after move");
        files.set_source(file, "short");
        // Both spans clamp to the end of the new source (offset 5).
        let expected = "\
error[DS3001]: value `h` is no longer usable
 --> main.ds:1:6
  |
1 | short
  |      ^ used again here after move
  |
1 | short
  |      - moved here
";
        assert_eq!(human(&diag, &files), expected);
        #[cfg(feature = "json")]
        assert_eq!(
            to_json(&diag, &files),
            r#"{"code":"DS3001","severity":"error","message":"value `h` is no longer usable","spans":[{"file":"main.ds","start_line":1,"start_col":6,"end_line":1,"end_col":6,"label":"moved here","primary":false,"focus":false},{"file":"main.ds","start_line":1,"start_col":6,"end_line":1,"end_col":6,"label":"used again here after move","primary":true,"focus":true}],"notes":[],"suggestions":[]}"#
        );
    }

    /// A label whose file the registry never held is producer misuse: the
    /// renderer names it `<unknown file>` in place of a location, drops its
    /// excerpt (there is no source to draw), and leaves the rest of the
    /// report intact — the header still points at a span it can locate,
    /// the registered excerpt sits directly under the header, and the
    /// `<unknown file>` stub trails the real excerpt instead of leading it.
    #[test]
    fn unregistered_label_file_degrades_to_unknown_file() {
        let mut files = Files::new();
        let main = files.add_source("main.ds", "log(h.path)\n");
        let ghost = FileId::new(9);
        let diag = Diagnostic::error(ErrorCode::MovedThenUsed, "value `h` is no longer usable")
            .with_primary(Span::new(ghost, 3, 4), "moved here")
            .with_secondary(Span::new(main, 4, 5), "used again here after move")
            .with_note("`h` is `~Copyable` and was consumed")
            .with_suggestion(Suggestion::Replace {
                span: Span::new(ghost, 3, 4),
                with: "h2".to_owned(),
            });
        let expected = "\
error[DS3001]: value `h` is no longer usable
 --> main.ds:1:5
  |
1 | log(h.path)
  |     - used again here after move
  |
  --> <unknown file>
  |
  = note: `h` is `~Copyable` and was consumed
  = help: replace with `h2` at <unknown file>
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// The drift shape generalized: every primary sits in a file the
    /// registry never held while two registered secondaries follow. The
    /// header names the first registered secondary, both registered
    /// excerpts lead in insertion order so the block under the header is
    /// the location the header names, and the `<unknown file>` stubs
    /// trail in insertion order instead of interrupting them.
    #[test]
    fn ghost_primaries_leave_registered_excerpts_leading_and_stubs_trailing() {
        let mut files = Files::new();
        let main = files.add_source("main.ds", "log(h.path)\n");
        let ghost = FileId::new(9);
        let diag = Diagnostic::error(ErrorCode::MovedThenUsed, "value `h` is no longer usable")
            .with_primary(Span::new(ghost, 3, 4), "ghost one")
            .with_secondary(Span::new(main, 4, 5), "used again here after move")
            .with_primary(Span::new(ghost, 5, 6), "ghost two")
            .with_secondary(Span::new(main, 4, 5), "second look");
        let expected = "\
error[DS3001]: value `h` is no longer usable
 --> main.ds:1:5
  |
1 | log(h.path)
  |     - used again here after move
  |
1 | log(h.path)
  |     - second look
  |
  --> <unknown file>
  |
  --> <unknown file>
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// A diagnostic whose labels sit in two files: the header names the
    /// primary's file, and every excerpt in a different file than the one
    /// before it carries its own location line (line numbers restart there,
    /// so the file must be re-announced on every switch).
    #[test]
    fn cross_file_excerpt_names_its_file() {
        let mut files = Files::new();
        let main = files.add_source("main.ds", "log(h.path)\n");
        let handle = files.add_source("handle.ds", "const rows = read(h)\nfn take(x: file)\n");
        let h_at = |file: FileId, off: u32| Span::new(file, off, off + 1);
        let diag = Diagnostic::error(ErrorCode::MovedThenUsed, "value `h` is no longer usable")
            .with_secondary(h_at(handle, 18), "moved here")
            .with_primary(h_at(main, 4), "used again here after move")
            .with_secondary(h_at(handle, 32), "taken here");
        let expected = "\
error[DS3001]: value `h` is no longer usable
 --> main.ds:1:5
  |
1 | log(h.path)
  |     ^ used again here after move
  |
  --> handle.ds:1:19
1 | const rows = read(h)
  |                   - moved here
  |
2 | fn take(x: file)
  |            - taken here
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// CJK text occupies two terminal cells per scalar, so the caret pads
    /// by display width: the caret lands under the `=` a wide-aware
    /// terminal draws, not four scalars in.
    #[test]
    fn caret_padding_counts_display_width_not_scalars() {
        let mut files = Files::new();
        let src = "\u{65e5}\u{672c}\u{8a9e} = 1\n";
        let file = files.add_source("wide.ds", src);
        let at = u32::try_from(src.find('=').unwrap()).unwrap();
        let diag = Diagnostic::error(ErrorCode::UnexpectedToken, "wide text")
            .with_primary(Span::new(file, at, at + 1), "here");
        let out = human(&diag, &files);
        let caret_line = out.lines().nth(4).expect("caret line");
        assert_eq!(caret_line, "  |        ^ here");
    }

    /// Combining marks occupy no cells: one scalar of the two in `e\u{301}`
    /// contributes none, so the caret sits at the drawn position.
    #[test]
    fn combining_marks_occupy_no_caret_cells() {
        let mut files = Files::new();
        let src = "e\u{301} = 1\n";
        let file = files.add_source("mark.ds", src);
        let at = u32::try_from(src.find('=').unwrap()).unwrap();
        let diag = Diagnostic::error(ErrorCode::UnexpectedToken, "marked text")
            .with_primary(Span::new(file, at, at + 1), "here");
        let out = human(&diag, &files);
        let caret_line = out.lines().nth(4).expect("caret line");
        assert_eq!(caret_line, "  |   ^ here");
    }

    /// A tab draws to the next stop and the caret measures the same cells:
    /// the excerpt's drawn line and its caret line read one cell rule, or a
    /// tab-indented source renders every caret left of its byte.
    #[test]
    fn tab_indentation_draws_and_measures_to_the_tab_stop() {
        let mut files = Files::new();
        let src = "\tfoo(x)\n";
        let file = files.add_source("tab.ds", src);
        let at = u32::try_from(src.find('x').unwrap()).unwrap();
        let diag = Diagnostic::error(ErrorCode::UnexpectedToken, "tabbed")
            .with_primary(Span::new(file, at, at + 1), "here");
        let expected = "\
error[DS1001]: tabbed
 --> tab.ds:1:6
  |
1 |     foo(x)
  |         ^ here
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// A span crossing a tab counts the tab's whole cell run in its caret
    /// length, not the one cell a scalar count gives it.
    #[test]
    fn caret_length_spans_the_tab_stop() {
        let mut files = Files::new();
        let src = "\tfoo\n";
        let file = files.add_source("span.ds", src);
        let end = u32::try_from(src.len() - 1).unwrap();
        let diag = Diagnostic::error(ErrorCode::UnexpectedToken, "spanning")
            .with_primary(Span::new(file, 0, end), "whole line");
        let expected = "\
error[DS1001]: spanning
 --> span.ds:1:1
  |
1 |     foo
  | ^^^^^^^ whole line
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// A tab mid-line advances to the next stop, not a fixed run: a tab at
    /// column 2 draws 2 cells, so the caret lands on the col-4 stop. The
    /// col-0 pins beside it fix the stop's width; this one fixes the
    /// stop arithmetic.
    #[test]
    fn a_mid_line_tab_advances_to_the_next_stop() {
        let mut files = Files::new();
        let src = "ab\tz\n";
        let file = files.add_source("next.ds", src);
        let at = u32::try_from(src.find('z').unwrap()).unwrap();
        let diag = Diagnostic::error(ErrorCode::UnexpectedToken, "tabbed")
            .with_primary(Span::new(file, at, at + 1), "here");
        let expected = "\
error[DS1001]: tabbed
 --> next.ds:1:4
  |
1 | ab  z
  |     ^ here
";
        assert_eq!(human(&diag, &files), expected);
    }

    /// No labels: no arrow, no excerpt; minimum-1 gutter for notes.
    #[test]
    fn labelless_diagnostic_golden() {
        let files = Files::new();
        let diag = Diagnostic::warning(ErrorCode::UnterminatedString, "quote me")
            .with_note("no spans attached");
        let expected = "\
warning[DS1004]: quote me
  |
  = note: no spans attached
";
        assert_eq!(human(&diag, &files), expected);
        assert_eq!(diag.severity, Severity::Warning);
    }
}
