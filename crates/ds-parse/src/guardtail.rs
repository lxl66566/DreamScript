//! Guard-tail collision recovery: the grammar reads a bare identifier
//! directly before `=>` as a bare-parameter lambda, so a match guard whose
//! expression ends in one loses the arm arrow to that lambda and the file
//! fails with a generic token error. This module re-diagnoses that failure:
//! it finds candidate `if ... tail =>` shapes, confirms a candidate, and
//! reports the collision with precise spans.
//!
//! The first confirmation re-parses a parenthesized repair — exactly the
//! fix the diagnostic suggests — so the diagnostic fires only when
//! parenthesizing that guard fixes the syntax: a bare lambda in a
//! non-guard position never confirms (the file was not failing through
//! it). Two families have no working parenthesization and confirm through
//! the mis-nested arm list's own fingerprint instead: a one-name guard
//! (`1 if odd => 2`, whose `(odd)` repair is itself a paren-parameter
//! lambda) and the paren-parameter family (`1 if x > (m) => 2`, whose
//! stolen piece is the `(m)` group). A file with another syntax error
//! alongside keeps the generic error: the failure then carries that
//! error's fingerprint, not the mis-nest's. A guard whose tail is reached
//! across a newline continuation or through a comment before the arrow
//! stays on the generic error as well.

// Offsets come from the token walk and are u32 by the Files contract, so
// narrowing casts are total.
#![allow(clippy::cast_possible_truncation)]

use ds_diag::{Diagnostic, ErrorCode, FileId, Span, Suggestion};
use pest::{
    Parser,
    error::{Error, ErrorVariant},
};

use crate::{DsParser, Rule};

/// Cap on repair re-parses per failed parse. A real collision confirms on
/// the first non-decoy candidate; the cap bounds the broken-file path whose
/// many candidates all fail and answer the generic error either way.
const MAX_REPARSES: usize = 16;

/// The guard-tail text whose bare shape directly before `=>` steals the
/// arm arrow.
enum Tail {
    /// A bare identifier: read as the bare-parameter lambda's name. When
    /// the identifier spans the whole guard expression, the guard is the
    /// one-name family and no parenthesization can give the arm its arrow
    /// back (`(odd)` is itself a lambda parameter list).
    Ident { start: usize, end: usize },
    /// A parenthesized group: read as the paren-parameter lambda's
    /// parameter list.
    Paren { start: usize, end: usize },
}

impl Tail {
    /// The stolen tail's own span, primary label of the collision.
    fn span(&self) -> (usize, usize) {
        match self {
            Tail::Ident { start, end } | Tail::Paren { start, end } => (*start, *end),
        }
    }

    fn end(&self) -> usize {
        self.span().1
    }

    fn is_one_name(&self, guard_start: usize) -> bool {
        matches!(self, Tail::Ident { start, .. } if *start == guard_start)
    }
}

/// One `if ... tail =>` shape: where the guard expression starts, which
/// arrow it steals, and what the stolen tail is.
struct Candidate {
    guard_start: usize,
    arrow: usize,
    tail: Tail,
}

/// If the failure is the guard-tail collision, its diagnostic. `fail_at` is
/// the failed parse's own error bound: the byte offset through which the
/// parse is settled (a point failure consumed nothing past it; a span
/// failure consumed the whole span). `err` carries the mis-nesting
/// fingerprint for the families the paren repair cannot confirm. A repair
/// whose `(` lands past that bound replays the identical prefix and fails
/// the same way, so it can never confirm and is skipped without the
/// whole-file re-parse.
pub(crate) fn detect(
    file: FileId,
    src: &str,
    fail_at: usize,
    err: &Error<Rule>,
) -> Option<Diagnostic> {
    let candidates = candidates(src, fail_at);
    let mut reparses = 0;
    for cand in &candidates {
        // The one-name repair `(odd)` is itself a paren-parameter lambda:
        // it provably never parses, so the re-parse is not spent on it.
        if cand.tail.is_one_name(cand.guard_start) {
            continue;
        }
        let tail_end = cand.tail.end();
        let mut repaired = String::with_capacity(src.len() + 2);
        repaired.push_str(&src[..cand.guard_start]);
        repaired.push('(');
        repaired.push_str(&src[cand.guard_start..tail_end]);
        repaired.push(')');
        repaired.push_str(&src[tail_end..]);
        reparses += 1;
        if DsParser::parse(Rule::file, &repaired).is_ok() {
            return Some(collision(file, src, cand, true));
        }
        if reparses >= MAX_REPARSES {
            return None;
        }
    }
    // The mis-nested arm list is the fingerprint of the families the
    // paren repair cannot confirm: after the guard swallows the arm
    // arrow, the parse that follows expects only trivia or the guard
    // tail's own continuation, so a failure carrying that fingerprint
    // proves the candidate's shape broke the file. No parenthesization is
    // suggested: none was verified to fix it.
    if mis_nested(err) {
        // The guard swallows its arrow, so the failure lands past it; a
        // candidate the parse never reached is not the one that broke the
        // file.
        return candidates
            .iter()
            .find(|cand| cand.arrow < fail_at)
            .map(|cand| collision(file, src, cand, false));
    }
    None
}

/// The pest fingerprint of the mis-nested arm list: the failure's whole
/// expectation set is the comment rules.
fn mis_nested(err: &Error<Rule>) -> bool {
    // Past the stolen arrow the parse sits either inside the mis-nested
    // arm list (only trivia expected) or right where the guard's lambda
    // completed its body (only the expression-continuation vocabulary
    // expected, the arm separator having arrived mid-lambda). Any other
    // expectation belongs to different syntax and keeps the generic
    // error.
    let expected = |rule: &Rule| {
        matches!(
            rule,
            Rule::comment
                | Rule::line_comment
                | Rule::block_comment
                | Rule::kw_in
                | Rule::kw_is
                | Rule::isin_tail
                | Rule::nos_isin_tail
                | Rule::cmp_tail
                | Rule::nos_cmp_tail
                | Rule::cmp_op
                | Rule::range_op
                | Rule::assign_op
                | Rule::add_op
                | Rule::mul_op
                | Rule::shift_op
                | Rule::postfix_op
                | Rule::nos_postfix_op
        )
    };
    match &err.variant {
        ErrorVariant::ParsingError { positives, .. } => {
            !positives.is_empty() && positives.iter().all(expected)
        },
        ErrorVariant::CustomError { .. } => false,
    }
}

/// The collision diagnostic: the stolen tail (primary), the stolen arm
/// arrow (secondary), and — when the paren repair verified it — the
/// parenthesization as two insert suggestions.
fn collision(file: FileId, src: &str, cand: &Candidate, verified: bool) -> Diagnostic {
    let (tail_start, tail_end) = cand.tail.span();
    let name = &src[tail_start..tail_end];
    let (message, primary_label) = match &cand.tail {
        Tail::Ident { .. } => (
            format!(
                "match guard collides with the arm arrow: `{name}` before `=>` is read as a \
                 bare-parameter lambda, so the guard swallows the arm body"
            ),
            format!("`{name}` is read as the lambda's parameter"),
        ),
        Tail::Paren { .. } => (
            format!(
                "match guard collides with the arm arrow: `{name}` before `=>` is read as a \
                 paren-parameter lambda, so the guard swallows the arm body"
            ),
            "this parenthesized tail is read as the lambda's parameter list".to_owned(),
        ),
    };
    let mut diagnostic = Diagnostic::error(ErrorCode::GuardTailLambda, message)
        .with_primary(
            Span::new(file, tail_start as u32, tail_end as u32),
            primary_label,
        )
        .with_secondary(
            Span::new(file, cand.arrow as u32, cand.arrow as u32 + 2),
            "this `=>` becomes the lambda's arrow, leaving the arm without one",
        )
        .with_note(if cand.tail.is_one_name(cand.guard_start) {
            "a bare name cannot be parenthesized (`(odd)` is itself a lambda parameter list); \
             spell the guard with an operator, e.g. `odd == true`, so the arm keeps its arrow"
        } else if matches!(cand.tail, Tail::Paren { .. }) {
            "the grammar reads a parenthesized group directly before `=>` as a lambda parameter \
             list; parenthesize the whole guard expression so the arm keeps its arrow"
        } else {
            "the grammar reads a bare identifier directly before `=>` as a lambda parameter; \
             parenthesize the guard expression so the arm keeps its arrow"
        });
    if verified {
        diagnostic = diagnostic
            .with_suggestion(Suggestion::Insert {
                span: Span::new(file, cand.guard_start as u32, cand.guard_start as u32),
                text: "(".to_owned(),
            })
            .with_suggestion(Suggestion::Insert {
                span: Span::new(file, tail_end as u32, tail_end as u32),
                text: ")".to_owned(),
            });
    }
    diagnostic
}

/// Every `if ... tail =>` shape in `src`, in scan order: an `if` keyword
/// and the arrow after it at the same bracket depth with no arm separator
/// between (this is what keeps a later arm's own `_ =>` from becoming the
/// guard's tail), with the token directly before the arrow classified as
/// the stolen tail. Comments and literals are skipped; interpolation-hole
/// interiors are skipped with their string (a collision there keeps the
/// generic error). Candidates past `fail_at` are skipped: a repair there
/// replays the identical prefix and fails the same way.
fn candidates(src: &str, fail_at: usize) -> Vec<Candidate> {
    let (ifs, arrows) = tokens(src);
    let b = src.as_bytes();
    let mut out = Vec::new();
    for &(if_end, if_depth) in &ifs {
        for &(arrow, arrow_depth, barrier) in arrows.iter().filter(|a| a.0 > if_end) {
            if arrow_depth != if_depth || barrier >= if_end {
                continue;
            }
            let mut end = arrow;
            while end > 0 && matches!(b[end - 1], b' ' | b'\t') {
                end -= 1;
            }
            let tail = if end > 0 && (b[end - 1].is_ascii_alphanumeric() || b[end - 1] == b'_') {
                let mut start = end;
                while start > 0 && (b[start - 1].is_ascii_alphanumeric() || b[start - 1] == b'_') {
                    start -= 1;
                }
                let first = b[start];
                if !(first.is_ascii_alphabetic() || first == b'_') || start <= if_end {
                    continue;
                }
                Tail::Ident { start, end }
            } else if end > 0 && b[end - 1] == b')' {
                let Some(open) = paren_open(b, end - 1) else {
                    continue;
                };
                Tail::Paren { start: open, end }
            } else {
                continue;
            };
            let guard_start = guard_expr_start(b, if_end);
            if guard_start > fail_at {
                continue;
            }
            out.push(Candidate {
                guard_start,
                arrow,
                tail,
            });
        }
    }
    out
}

/// An `if` keyword token: (end offset, bracket depth).
type IfTok = (usize, usize);
/// An `=>` token: (start offset, bracket depth, position of the last arm
/// separator at that depth before it, 0 meaning none).
type ArrowTok = (usize, usize, usize);

/// End offsets (with bracket depth) of `if` keyword tokens, and start
/// offsets of `=>` tokens in code, each with its bracket depth and the
/// position of the last arm separator (a depth-matching `,` or newline)
/// before it. Comments and literals are skipped; interpolation-hole
/// interiors are skipped with their string (a collision there keeps the
/// generic error).
fn tokens(src: &str) -> (Vec<IfTok>, Vec<ArrowTok>) {
    #[derive(Clone, Copy)]
    enum St {
        Code,
        Line,
        Block,
        Str,
        Char,
        Raw(usize),
    }
    let b = src.as_bytes();
    let mut st = St::Code;
    let mut i = 0;
    let mut depth = 0usize;
    // Last separator position seen at each depth; 0 means none.
    let mut last_sep = vec![0usize];
    let mut ifs = Vec::new();
    let mut arrows = Vec::new();
    let ident_ish = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    while i < b.len() {
        let prev = i.checked_sub(1).is_some_and(|p| ident_ish(b[p]));
        match st {
            St::Code => match b[i] {
                b'/' if b.get(i + 1) == Some(&b'/') => {
                    st = St::Line;
                    i += 2;
                },
                b'/' if b.get(i + 1) == Some(&b'*') => {
                    st = St::Block;
                    i += 2;
                },
                b'"' => {
                    st = St::Str;
                    i += 1;
                },
                b'\'' => {
                    st = St::Char;
                    i += 1;
                },
                b'r' if !prev && matches!(b.get(i + 1), Some(b'"' | b'#')) => {
                    let mut k = 0;
                    while b.get(i + 1 + k) == Some(&b'#') {
                        k += 1;
                    }
                    st = St::Raw(k);
                    // Skip `r`, the hashes, and the opening quote.
                    i += 1 + k + 1;
                },
                b'b' if !prev && b.get(i + 1) == Some(&b'\'') => {
                    st = St::Char;
                    i += 2;
                },
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    while last_sep.len() <= depth {
                        last_sep.push(0);
                    }
                    i += 1;
                },
                // The lexical pre-scan already rejected unbalanced brackets,
                // so this cannot underflow on real input.
                b')' | b']' | b'}' => {
                    depth = depth.saturating_sub(1);
                    i += 1;
                },
                b',' | b'\n' => {
                    last_sep[depth] = i;
                    i += 1;
                },
                b'i' if !prev
                    && b.get(i + 1) == Some(&b'f')
                    && !b.get(i + 2).copied().is_some_and(ident_ish) =>
                {
                    ifs.push((i + 2, depth));
                    i += 2;
                },
                b'=' if b.get(i + 1) == Some(&b'>') => {
                    arrows.push((i, depth, last_sep[depth]));
                    i += 2;
                },
                _ => i += 1,
            },
            St::Line => {
                if b[i] == b'\n' {
                    st = St::Code;
                }
                i += 1;
            },
            St::Block => {
                if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                    st = St::Code;
                    i += 2;
                } else {
                    i += 1;
                }
            },
            St::Str => match b[i] {
                b'\\' => i += 2,
                // A newline inside is a defensive bail, not a real case: the
                // lexical pre-scan already rejected unterminated strings.
                b'"' | b'\n' => {
                    st = St::Code;
                    i += 1;
                },
                _ => i += 1,
            },
            St::Char => match b[i] {
                b'\\' => i += 2,
                b'\'' | b'\n' => {
                    st = St::Code;
                    i += 1;
                },
                _ => i += 1,
            },
            St::Raw(hashes) => {
                if b[i] == b'"' {
                    let mut k = 0;
                    while b.get(i + 1 + k) == Some(&b'#') {
                        k += 1;
                    }
                    if k == hashes {
                        st = St::Code;
                    }
                    i += 1 + k;
                } else {
                    i += 1;
                }
            },
        }
    }
    (ifs, arrows)
}

/// The offset of the `(` matching the `)` at `close`, or None when the walk
/// runs off the head of the source: the lexical pre-scan guarantees balance,
/// so real input never reaches the None.
fn paren_open(b: &[u8], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = close;
    while i > 0 {
        i -= 1;
        match b[i] {
            b')' => depth += 1,
            b'(' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            },
            _ => {},
        }
    }
    None
}

/// First byte at or after the `if` that is not horizontal spacing: where the
/// guard expression starts and the suggested `(` goes.
fn guard_expr_start(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\t') {
        i += 1;
    }
    i
}
