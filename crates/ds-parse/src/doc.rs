//! The `///` doc-run attachment rule: one spelling, shared by the parse
//! layer's attachment pass and the formatter's recovery, so the two can
//! never drift. A run the parse layer claims but the formatter's recovery
//! does not (or the other way around) drops or duplicates doc lines in the
//! formatter's output, and the round-trip gates only catch it if a fixture
//! happens to sit on the changed shape.

use crate::ast::{Trivia, TriviaKind};

/// Whether a trivia is a doc line: `///` followed by the line's end or a
/// non-slash (Rust's convention). `////` and longer are the ordinary-
/// comment separator form, never a doc.
#[must_use]
pub fn is_doc_line(src: &str, t: &Trivia) -> bool {
    t.kind == TriviaKind::Line && {
        let text = &src[t.span.start as usize..];
        text.starts_with("///") && !text[3..].starts_with('/')
    }
}

/// Whether the trivia is the first non-whitespace text of its source line.
#[must_use]
pub fn starts_own_line(src: &str, line_starts: &[u32], t: &Trivia) -> bool {
    let line_start = line_starts[line_starts.partition_point(|&s| s <= t.span.start) - 1];
    src[line_start as usize..t.span.start as usize]
        .trim()
        .is_empty()
}

/// The maximal run of consecutive own-line `///` lines ending directly
/// above `anchor`, drawn from `pool` in source order, restricted to lines
/// below `floor` (0 admits every line): a run on or above the floor's line
/// belongs to whatever precedes the declaration — hoisting it into a
/// member site would duplicate the declaration's own doc. `pool` may hold
/// trivia below `anchor` too; only the prefix ending there can lead it.
/// Every doc line in the run must start its own line: a comment sharing its
/// line with other code trails that code and never leads the member below.
#[must_use]
pub fn run_above(
    src: &str,
    line_starts: &[u32],
    pool: &[Trivia],
    anchor: u32,
    floor: u32,
) -> Vec<Trivia> {
    // Offsets are u32 by the Files contract, so the line count fits u32.
    #[allow(clippy::cast_possible_truncation)]
    let line = |off: u32| line_starts.partition_point(|&s| s <= off) as u32;
    let above = pool.partition_point(|t| t.span.end <= anchor);
    let mut below = line(anchor);
    let mut run: Vec<Trivia> = Vec::new();
    for t in pool[..above].iter().rev() {
        if line(t.span.end) <= floor {
            break;
        }
        if !is_doc_line(src, t)
            || !starts_own_line(src, line_starts, t)
            || line(t.span.end) + 1 != below
        {
            break;
        }
        run.push(*t);
        below = line(t.span.end);
    }
    run.reverse();
    run
}
