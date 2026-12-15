//! Source access for rendering: verbatim slices and the two layout probes
//! (single-line spans, blank-line gaps) that drive the formatter's
//! source-driven layout decisions.

use std::cell::{Cell, OnceCell, Ref, RefCell};

use ds_diag::Span;
use ds_parse::Trivia;

/// Rendering context over one file's source text.
pub(crate) struct Ctx<'s> {
    src: &'s str,
    /// Output byte ranges of verbatim text pushed since the last
    /// [`Ctx::take_verbatim`], in output order. Interior mutability keeps
    /// the render functions on `&Ctx`.
    verbatim: RefCell<Vec<(usize, usize)>>,
    /// Source spans emitted verbatim so far (string and raw-string literals,
    /// foreign types, conversion placeholders, comments): a deep comment
    /// inside one of them is carried by those bytes already.
    emitted: RefCell<Vec<Span>>,
    /// The furthest source offset emitted so far: a query past it has no
    /// container, which answers every comment after the last literal without
    /// walking the list.
    emitted_end: Cell<u32>,
    /// Doc-run trivia already printed at a member, field, case or
    /// parameter site, kept sorted by source order. The run above a one-line
    /// member/field list attaches to every entry on the shared line, and a
    /// payload field sharing its case's line lets both the case recovery and
    /// the field slot claim the run — the first claiming site prints the
    /// line, later claims drop it, and the element's tail run skips every
    /// line a site claimed.
    doc_printed: RefCell<Vec<Span>>,
    /// Deep trivia of the item or statement being rendered. A lambda's
    /// parameter doc runs recover from it: the expression print has no
    /// other handle on the pool.
    doc_pool: RefCell<Vec<Trivia>>,
    /// The line starts of the source, built on the first [`Ctx::line_of`]
    /// probe: the recovery passes that count lines are the only readers.
    line_starts: OnceCell<Vec<u32>>,
}

impl<'s> Ctx<'s> {
    pub(crate) fn new(src: &'s str) -> Self {
        Self {
            src,
            verbatim: RefCell::new(Vec::new()),
            emitted: RefCell::new(Vec::new()),
            emitted_end: Cell::new(0),
            doc_printed: RefCell::new(Vec::new()),
            doc_pool: RefCell::new(Vec::new()),
            line_starts: OnceCell::new(),
        }
    }

    /// Source text of a span (verbatim, for comments and string literals).
    pub(crate) fn text(&self, span: Span) -> &'s str {
        &self.src[span.start as usize..span.end as usize]
    }

    /// Appends one span's source text verbatim, recording the output
    /// range: line-ending normalization must leave these bytes alone (a
    /// literal's or comment's own line endings are program data).
    pub(crate) fn push_verbatim(&self, out: &mut String, span: Span) {
        let text = self.text(span);
        let start = out.len();
        self.verbatim.borrow_mut().push((start, start + text.len()));
        self.emitted.borrow_mut().push(span);
        self.emitted_end.set(self.emitted_end.get().max(span.end));
        out.push_str(text);
    }

    /// Appends one comment span's text, trimming the trailing carriage
    /// returns a line-comment span can carry: the grammar's newline rule
    /// reads `\r\n` as one pair and the comment rule swallows every `\r`
    /// that pair does not claim, so a comment followed by `\r\r\n` (or
    /// ending in lone `\r`s at EOF) stores trailing `\r`s. The formatter
    /// writes its own newline after the comment, and on the next parse the
    /// last stored `\r` pairs with that newline — every successive
    /// format shrinks the span one `\r` and the output never reaches a
    /// fixed point. Trimming
    /// makes the stored comment name exactly what the output carries; the
    /// trimmed bytes are formatter-authored, so no verbatim range records
    /// them — a tracked range must name source text present in the output
    /// (the demoted-doc spelling in [`crate::expr::push_tail_comment`] is
    /// the same contract). A block comment's span ends at its `*/` and
    /// never carries a trailing `\r`, so the trim is a no-op there and the
    /// span records verbatim.
    pub(crate) fn push_comment_text(&self, out: &mut String, span: Span) {
        let text = self.text(span);
        let kept = text.trim_end_matches('\r');
        if kept.len() == text.len() {
            self.push_verbatim(out, span);
            return;
        }
        out.push_str(kept);
    }

    /// Whether `span` lies inside source text already emitted verbatim. A
    /// comment the parse attached inside a literal's span (an interpolation
    /// hole's) answers true: the literal's bytes carry it, so printing the
    /// trivia would duplicate it.
    pub(crate) fn carried_verbatim(&self, span: Span) -> bool {
        // Nothing emitted reaches this far, so nothing can contain it.
        if span.end > self.emitted_end.get() {
            return false;
        }
        // Newest first: the container is the most recent span reaching past
        // the query, and a hole's comment is answered by its own literal.
        self.emitted
            .borrow()
            .iter()
            .rev()
            .any(|s| s.start <= span.start && span.end <= s.end)
    }

    /// The verbatim output ranges recorded so far, in output order; the
    /// whole-file assembly shifts each block's ranges by the block's
    /// offset in the assembled text.
    pub(crate) fn take_verbatim(&self) -> Vec<(usize, usize)> {
        std::mem::take(&mut *self.verbatim.borrow_mut())
    }

    /// The number of verbatim ranges recorded so far, as a mark for a
    /// side-buffer render whose ranges must rebase onto the output.
    pub(crate) fn verbatim_mark(&self) -> usize {
        self.verbatim.borrow().len()
    }

    /// Rebases the recorded ranges around a splice: the ranges recorded
    /// after `mark` belong to a side-rendered buffer landing at `at`
    /// (shift by `at`); every earlier range at or after `at` was
    /// recorded in the spliced-into string (shift by `by`). Ranges
    /// before the splice site stay put. The buffer's ranges land before
    /// the element's, so a final sort restores the output order the
    /// tracked contract promises.
    pub(crate) fn splice_verbatim(&self, mark: usize, at: usize, by: usize) {
        let mut verbatim = self.verbatim.borrow_mut();
        for (index, (start, end)) in verbatim.iter_mut().enumerate() {
            if index >= mark {
                *start += at;
                *end += at;
            } else if *start >= at {
                *start += by;
                *end += by;
            }
        }
        verbatim.sort_unstable();
    }

    /// The whole source, for separator recovery over gap windows.
    pub(crate) fn src(&self) -> &'s str {
        self.src
    }

    /// Claims one doc trivia for its print site: `false` when another site
    /// already printed the line, so the caller drops the duplicate. Each doc
    /// line prints exactly once across the whole render. The claimed spans
    /// are unique by `(start, end)` within the one file this context
    /// renders, so the sorted vector answers the duplicate probe by
    /// binary search.
    pub(crate) fn claim_doc(&self, span: Span) -> bool {
        let mut printed = self.doc_printed.borrow_mut();
        let key = (span.start, span.end);
        let at = printed.partition_point(|s| (s.start, s.end) < key);
        if printed.get(at) == Some(&span) {
            return false;
        }
        printed.insert(at, span);
        true
    }

    /// Whether a doc line was already printed at its own site: a tail run
    /// skips every line a member, field, case, or parameter claimed, so a
    /// recovered run never prints twice.
    pub(crate) fn doc_claimed(&self, span: Span) -> bool {
        self.doc_printed
            .borrow()
            .binary_search_by_key(&(span.start, span.end), |s| (s.start, s.end))
            .is_ok()
    }

    /// Replaces the rendering's deep-trivia pool with one element's and
    /// answers the previous pool, so a nested element restores its enclosing
    /// context when it returns.
    pub(crate) fn swap_doc_pool(&self, pool: &[Trivia]) -> Vec<Trivia> {
        std::mem::replace(&mut *self.doc_pool.borrow_mut(), pool.to_vec())
    }

    /// Restores the pool a [`Ctx::swap_doc_pool`] displaced.
    pub(crate) fn restore_doc_pool(&self, pool: Vec<Trivia>) {
        *self.doc_pool.borrow_mut() = pool;
    }

    /// The deep trivia a lambda's parameter recovery reads.
    pub(crate) fn doc_pool(&self) -> Ref<'_, Vec<Trivia>> {
        self.doc_pool.borrow()
    }

    /// Whether a span lies entirely on one source line. Drives the
    /// inline-vs-multiline decision for every braced container; a multiline
    /// string inside a one-statement block simply keeps the block multiline,
    /// which is stable across re-formats.
    pub(crate) fn one_line(&self, span: Span) -> bool {
        !self.src[span.start as usize..span.end as usize].contains('\n')
    }

    /// Whether a blank line separates the end of one element (offset `prev_end`)
    /// from the start of the next (`next_start`). Runs of blanks collapse to
    /// one; same-line and adjacent-line elements get no blank.
    pub(crate) fn blank_between(&self, prev_end: u32, next_start: u32) -> bool {
        if prev_end >= next_start {
            return false;
        }
        // A line index is a newline count, so the gap holds two line breaks
        // exactly when it holds two newlines. Scanning the gap itself costs
        // less than two line-table probes per element boundary.
        let gap = &self.src.as_bytes()[prev_end as usize..next_start as usize];
        memchr::memchr(b'\n', gap).is_some_and(|i| memchr::memchr(b'\n', &gap[i + 1..]).is_some())
    }

    /// Whether the source between two offsets contains a newline — used to
    /// detect author-broken `.`-chains, the only continuation the grammar
    /// allows across lines.
    pub(crate) fn newline_between(&self, prev_end: u32, next_start: u32) -> bool {
        self.src[prev_end as usize..next_start as usize].contains('\n')
    }

    /// The 1-based source line an offset sits on: the enum's recovered case
    /// doc runs count line adjacency the way the parse layer's line-start
    /// table does.
    pub(crate) fn line_of(&self, off: u32) -> u32 {
        u32::try_from(self.line_starts().partition_point(|&start| start <= off))
            .expect("line count overflows u32")
    }

    /// The line starts of the source, shared with the doc-run recovery
    /// queries in the parse layer.
    pub(crate) fn line_starts(&self) -> &[u32] {
        self.line_starts
            .get_or_init(|| ds_diag::line_starts_of(self.src))
    }
}
