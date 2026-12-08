//! `ds fmt` as a compiler component: a block-aware, zero-option
//! formatter over the parse query. The public entry formats a whole file;
//! internally every `##` block renders from its own AST plus trivia only
//! (`render_block`), and one item renders standalone ([`format_item`]), so
//! the LSP on-type path formats a single declaration without touching its
//! neighbors — block boundaries are the only thing the file-level assembly
//! reads.
//!
//! # Canonical form (zero options)
//!
//! - 2-space indent; the output ends with a single trailing newline (empty input formats to the
//!   empty string).
//! - Generic application renders with square brackets (`list[int]`); the angle form the parser
//!   tolerates is never emitted. Case-type references (`bad_number(string)`) keep their parentheses
//!   — the AST's `Path` carries the delimiter.
//! - Trailing commas are tolerated everywhere and never emitted; the one exception is the
//!   one-element tuple/pattern `(x,)`, where the comma alone keeps it a tuple.
//! - Trait/impl members always render as `fn name(params) -> ret { ... }`; the AST erases the
//!   const-arrow member spelling, so one form is chosen.
//! - Multiline struct/enum/trait/impl bodies and match arms are newline-separated without commas
//!   `[6.1]`; commas survive only inside a one-line inline container. Named arguments render `name:
//!   value` and literal signature defaults render `= lit`.
//! - `.`-chains keep the author's line breaks (continuations at base indent + 2); everything else
//!   that fits its container's layout renders flat.
//! - Paths render with `::` separators; `a.b` types render `a::b`.
//! - A script entry (top-level statements the parse folds into one synthesized `main`) renders in
//!   its script shape — the statements back at top level — never as a written `fn main`; the
//!   written spelling cannot carry the entry's implicit failure-union return and script statement
//!   rules, so emitting it would change what `ds check` and `ds run` do.
//! - A call whose written argument list is empty renders its trailing block without a parenthesis
//!   pair of its own (`g() { 42 }` becomes `g { 42 }`), except where the pair is load-bearing: the
//!   braces would read as a struct literal (an empty block or one bare path, a punned field), or
//!   the call carries an instance selection, which attaches to the paren call alone. `else if`
//!   chains keep the `if`.
//! - There is NO wrapping: long lines stay long. A braced container renders inline iff its span
//!   lies on one source line; otherwise it opens up — the exceptions are struct literals and a
//!   tag's struct payload, which fold to one line whatever the source spelled (their field lists
//!   are comma-only in the grammar, so folding keeps one canonical spelling). A folded literal's
//!   multi-line field value (an opened parameter list, a block body, a broken chain) indents from
//!   the literal's own line at the enclosing base, never column 0.
//! - Layout line breaks are bare LF; string and raw-string literals, comments, and foreign types
//!   re-emit their source spans byte for byte, line endings included — [`format_source_tracked`]
//!   names those ranges so an EOL fold can leave them alone.
//!
//! # Trivia placement
//!
//! Line comments attach to the following item (or statement); a comment on
//! the same line as the previous item's end trails that item; comments after
//! the last item of a block (including EOF comments) are kept as the block's
//! trailing lines — nothing is dropped. A trailing run that starts on the
//! block's last element line rides that element's tail: the parse files it
//! under the block when the block ends there, and a fresh line would detach it
//! and change the format on a second pass. `///` doc-comments on items are
//! ordinary leading trivia and travel with their item; a member's or field's
//! attached doc run (the parse layer's `doc` slot) prints immediately above
//! its member at the member's indent. A bare or tuple enum case carries no parse-layer slot, so
//! the formatter recovers its `///` run from the item's deep trivia by the same rule and prints
//! it above its case line. A tag's struct-payload field and a fn parameter carry no slot either,
//! and their print folds the field/parameter list onto the declaration line: the recovered runs
//! open that print so each stays above its own field or parameter. A block-local `fn`'s and a
//! lambda's parameter list recovers the same way from the enclosing element's deep trivia. Hoisting
//! a run above the declaration would make the nearest-run readers (`ds doc`, the LSP hover) read it
//! as the declaration's own doc. The run above a
//! one-line member/field list attaches to every entry
//! on the shared line, and a payload field sharing its case's line lets both the case recovery
//! and the field slot claim the run — each doc line prints exactly once, at the first site that
//! claims it. A `///` run between an item's attributes and its declaration belongs to the item:
//! the parse files it as deep trivia (the leading run closes above the attributes) and no member
//! or field slot inside the body owns it, so the item's head prints it between the attributes and
//! the declaration, where it stood — a body printed folded onto its declaration's line has no doc
//! site for it, and the tail migration would otherwise move or drop it. Blank-line runs between
//! elements collapse to at most one blank line, member lists (struct fields,
//! enum cases, trait and impl members, match arms) following the statement
//! rule: a blank the source puts between two members keeps as one, and the
//! list's start and end carry none. `##` separators
//! are recovered verbatim from the source (text and column preserved) and a blank line around a
//! separator is preserved; in a script entry they keep their place too — the
//! entry renders in its script shape with the separators between its statement
//! groups, separator or not: the fold's written-`fn main` spelling is never
//! emitted, because it would change what `ds check` and `ds run` do. Comments interior to a
//! declaration that no member or field doc slot and no recovered case or parameter run owns (deep
//! trivia) ride the declaration's own tail line — a v1 limit: the exact interior position is not
//! preserved, but content never disappears and the declaration keeps its comments. Block comments
//! print first there, then at most one line comment (it ends its line), so a block comment behind
//! a line comment moves ahead of it; the line comments that cannot share the
//! tail print directly above the declaration. Every line the tail run
//! relocates off the line the author wrote prints a `///` spelling demoted to
//! the plain `//` form — no doc slot exists at that grain, and the printed
//! `///` would re-parse as the declaration's doc run, an attachment `ds doc`
//! and the LSP hover render that the formatter must not fabricate; a comment
//! that already shared the element's last line keeps its spelling. A comment
//! the parser sees inside an interpolation hole is already part of the
//! literal's bytes and prints once.
//!
//! ```
//! use ds_diag::{FileId, Files};
//! use ds_fmt::format_source;
//! use ds_parse::parse;
//!
//! let mut files = Files::new();
//! let src = "const one=1\nconst  two   = 2\n";
//! let file = files.add_source("m.ds", src);
//! let ast = parse(&files, file).expect("parses");
//! let formatted = format_source(&files, file, &ast);
//! assert_eq!(formatted, "const one = 1\nconst two = 2\n");
//! ```

#![warn(missing_docs)]

mod ctx;
mod decl;
mod expr;
/// The `.dsi` signature spellings: the pub items' re-parsable
/// declaration lines `ds info` prints and the LSP hover answers.
pub mod signature;
mod ty;

use ctx::Ctx;
use ds_diag::{FileId, Files};
use ds_parse::{Ast, Block, Expr, Item, ItemKind, LocalDecl, Pattern, Stmt, Trivia};
use expr::{
    ElemStream, push_comment, push_tail_comment, splice_above, stmt_span_end, stmt_span_start,
    tail_run, write_stmt_elem,
};

/// Formats one parsed file. Zero options: layout follows the canonical form
/// and the source's own line structure (inline vs multiline containers,
/// chain breaks, blank lines) — there is no width parameter and no wrapping.
///
/// The `ast` must be the parse of `file` in `files` (the formatter reads the
/// source for verbatim strings, comments, and separator lines).
#[must_use]
pub fn format_source(files: &Files, file: FileId, ast: &Ast) -> String {
    format_source_tracked(files, file, ast).text
}

/// A whole-file format result: the canonical text plus the output byte
/// ranges that hold source text verbatim (string and raw-string literals,
/// comments, foreign types). Line-ending normalization may fold only the
/// bytes outside the verbatim ranges — a literal's or comment's own line
/// endings are program data and survive byte for byte.
#[must_use]
pub struct FormattedSource {
    /// The formatted text (layout line breaks are bare LF).
    pub text: String,
    /// Output byte ranges of verbatim source text, sorted and
    /// non-overlapping.
    pub verbatim: Vec<(usize, usize)>,
}

/// [`format_source`] plus the verbatim ranges of its output, for callers
/// that re-spell line endings: folding must skip the verbatim ranges.
pub fn format_source_tracked(files: &Files, file: FileId, ast: &Ast) -> FormattedSource {
    let ctx = Ctx::new(files.source(file));
    let parts = match synthesized_main(&ast.blocks) {
        // A script entry keeps its script shape whatever the separators
        // do: the written `fn main` spelling carries neither the entry's
        // implicit failure-union return nor the script statement rules,
        // so folding is never meaning-preserving and never emitted. The
        // `##` separators between statement groups are recovered at
        // assembly; an unseparated entry renders plain top-level
        // statements.
        Some((_, stmts)) => script_parts(&ctx, &ast.blocks, stmts),
        None => block_parts(&ctx, &ast.blocks),
    };
    let (text, verbatim) = assemble(&ctx, &parts);
    FormattedSource { text, verbatim }
}

/// One part per block: the rendered text, the content bounds its separator
/// gap windows live between, and the text-local verbatim ranges.
fn block_parts(ctx: &Ctx, blocks: &[Block]) -> Vec<Part> {
    blocks
        .iter()
        .map(|b| Part {
            text: render_block(ctx, b),
            start: content_start(b),
            end: content_end(b),
            verbatim: ctx.take_verbatim(),
        })
        .collect()
}

/// The script entry's synthesized `main` (the parse-side fold): an
/// immutable `main` binding of one lambda whose pattern and lambda spans
/// are empty — no real node owns an empty span — carrying the folded
/// top-level statements in its block body.
fn synthesized_main(blocks: &[Block]) -> Option<(&Item, &[Stmt])> {
    let item = blocks
        .iter()
        .flat_map(|b| b.items.iter())
        .find(|i| is_folded_main_item(i))?;
    let ItemKind::Local(l) = &item.kind else {
        return None;
    };
    let Expr::Lambda { body, .. } = &l.init else {
        return None;
    };
    let Expr::Block(b) = &**body else {
        return None;
    };
    Some((item, &b.stmts))
}

/// Whether the item is the script entry's synthesized `main`.
fn is_folded_main_item(item: &Item) -> bool {
    matches!(&item.kind, ItemKind::Local(l) if is_folded_main(l))
}

/// The synthesized-`main` shape: a `main` binding whose pattern and
/// lambda spans are empty. Real `fn main` spellings carry real token
/// spans, so the empty spans identify the fold beyond the name.
pub(crate) fn is_folded_main(l: &LocalDecl) -> bool {
    let Pattern::Binding { span, name, .. } = &l.pat else {
        return false;
    };
    name.name == "main"
        && span.is_empty()
        && matches!(&l.init, Expr::Lambda { span, .. } if span.is_empty())
}

/// The script entry's parts: each block renders its own items plus the
/// statements the fold pulled out of it, so every separator stays
/// between the statement groups it separates. No shape decision rides
/// the separators: the entry renders in its script shape whether or not
/// a `##` shares the file, because the one-`fn main` spelling the fold
/// would emit cannot carry the entry's meaning.
fn script_parts(ctx: &Ctx, blocks: &[Block], stmts: &[Stmt]) -> Vec<Part> {
    let groups = script_groups(blocks, stmts);
    let bounds: Vec<(u32, u32)> = blocks
        .iter()
        .zip(&groups)
        .map(|(b, g)| script_bounds(b, g))
        .collect();
    blocks
        .iter()
        .zip(&groups)
        .zip(bounds)
        .map(|((b, g), (start, end))| Part {
            text: render_script_block(ctx, b, g),
            start,
            end,
            verbatim: ctx.take_verbatim(),
        })
        .collect()
}

/// The folded statements grouped by their source block: each one
/// converted inside exactly one file_block pair, so the unique block
/// whose span contains it is its own.
fn script_groups<'a>(blocks: &[Block], stmts: &'a [Stmt]) -> Vec<Vec<&'a Stmt>> {
    let mut groups = vec![Vec::new(); blocks.len()];
    for s in stmts {
        let bi = blocks
            .iter()
            .position(|b| b.span.start <= s.span.start && s.span.end <= b.span.end)
            .expect("every folded statement lies inside its block");
        groups[bi].push(s);
    }
    groups
}

/// Honest content bounds of one unfolded script block: the declaration
/// items (minus the synthesized `main`) plus the folded statements that
/// render back into it. Every element really lives in the block, so the
/// separator gap windows need no clamps (the fold's lying span never
/// enters here).
fn script_bounds(block: &Block, stmts: &[&Stmt]) -> (u32, u32) {
    let mut start = u32::MAX;
    let mut end = 0;
    for item in &block.items {
        if is_folded_main_item(item) {
            continue;
        }
        start = start.min(item_start(item));
        end = end.max(item.span.end);
        if let Some(t) = item.trailing_trivia.last() {
            end = end.max(t.span.end);
        }
    }
    for stmt in stmts {
        start = start.min(stmt_span_start(stmt));
        end = end.max(stmt_span_end(stmt));
    }
    if let Some(t) = block.trailing_trivia.first() {
        start = start.min(t.span.start);
    }
    if let Some(t) = block.trailing_trivia.last() {
        end = end.max(t.span.end);
    }
    if start == u32::MAX {
        start = block.span.start;
    }
    if end == 0 {
        end = block.span.end;
    }
    (start, end)
}

/// Renders one unfolded script block: its declaration items and the folded
/// statements that came from it, merged back in source order, each at
/// indent 0 — the file's own script shape, which keeps every `##`
/// separator between the statement groups it separates.
fn render_script_block(ctx: &Ctx, block: &Block, stmts: &[&Stmt]) -> String {
    let mut out = String::new();
    let mut stream = ElemStream::new(false);
    let (tail, rest) = split_block_tail(ctx, block, stmts);
    let owner = block
        .items
        .iter()
        .filter(|i| !is_folded_main_item(i))
        .map(item_start)
        .chain(stmts.iter().map(|s| stmt_span_start(s)))
        .max();
    let mut items = block
        .items
        .iter()
        .filter(|i| !is_folded_main_item(i))
        .peekable();
    let mut stmts = stmts.iter().peekable();
    loop {
        match (items.peek().copied(), stmts.peek().copied()) {
            (None, None) => break,
            (Some(item), None) => {
                let extra = extra_tail(&tail, owner, item_start(item));
                items.next();
                render_item(ctx, &mut out, &mut stream, item, extra);
            },
            (None, Some(stmt)) => {
                let extra = extra_tail(&tail, owner, stmt_span_start(stmt));
                stmts.next();
                write_stmt_elem(ctx, &mut out, &mut stream, 0, stmt, extra);
            },
            (Some(item), Some(stmt)) => {
                if item_start(item) <= stmt_span_start(stmt) {
                    let extra = extra_tail(&tail, owner, item_start(item));
                    items.next();
                    render_item(ctx, &mut out, &mut stream, item, extra);
                } else {
                    let extra = extra_tail(&tail, owner, stmt_span_start(stmt));
                    stmts.next();
                    write_stmt_elem(ctx, &mut out, &mut stream, 0, stmt, extra);
                }
            },
        }
    }
    for t in &rest {
        push_comment(ctx, &mut out, &mut stream, 0, t);
    }
    out
}

/// The block's trailing comments split by placement: the run that starts on
/// the line of the block's last element (first, in source order) and the
/// rest. The parse files a same-line run under the block whenever the block
/// ends there, so printing it on a fresh line would detach it from the
/// element it trails and make the file's format a second-pass change — it
/// rides that element's tail run instead. The rest print on their own lines.
fn split_block_tail<'a>(
    ctx: &Ctx,
    block: &'a Block,
    stmts: &[&'a Stmt],
) -> (Vec<&'a Trivia>, Vec<&'a Trivia>) {
    let mut tail = Vec::new();
    let mut rest = Vec::new();
    // The block's last element: the one ending furthest, folded statements
    // included.
    let mut prev = block
        .items
        .iter()
        .filter(|i| !is_folded_main_item(i))
        .map(|i| item_region(i).1)
        .chain(stmts.last().map(|s| stmt_span_end(s)))
        .max();
    for t in &block.trailing_trivia {
        if rest.is_empty()
            && let Some(end) = prev
            && !ctx.newline_between(end, t.span.start)
        {
            tail.push(t);
        } else {
            rest.push(t);
        }
        prev = Some(t.span.end);
    }
    (tail, rest)
}

/// The tail run one element owns: the block's same-line run trails the block's
/// last element alone.
fn extra_tail<'a>(tail: &'a [&'a Trivia], owner: Option<u32>, start: u32) -> &'a [&'a Trivia] {
    if owner == Some(start) { tail } else { &[] }
}

/// First content offset of one item: its leading comments or its own
/// span, whichever starts first — the merge key against the folded
/// statements' own starts.
fn item_start(item: &Item) -> u32 {
    item.leading_trivia
        .first()
        .map_or(item.span.start, |t| t.span.start.min(item.span.start))
}

/// Renders one block from its own items and trivia only. This is the
/// block-grain unit; it never reads another block's nodes.
pub(crate) fn render_block(ctx: &Ctx, block: &Block) -> String {
    let mut out = String::new();
    let mut stream = ElemStream::new(false);
    let (tail, rest) = split_block_tail(ctx, block, &[]);
    let owner = block.items.last().map(item_start);
    for item in &block.items {
        render_item(
            ctx,
            &mut out,
            &mut stream,
            item,
            extra_tail(&tail, owner, item_start(item)),
        );
    }
    for t in &rest {
        push_comment(ctx, &mut out, &mut stream, 0, t);
    }
    out
}

/// Writes one item's full standalone rendering — its leading comments,
/// the item at indent 0, and the same-line trailing comments — appended
/// through the caller's element stream. A single item rendered over a
/// fresh stream is exactly its slice of the block render, which is what
/// [`format_item`] serves the on-type path.
fn render_item(
    ctx: &Ctx,
    out: &mut String,
    stream: &mut ElemStream,
    item: &Item,
    extra: &[&Trivia],
) {
    for t in &item.leading_trivia {
        push_comment(ctx, out, stream, 0, t);
    }
    // An attached member/field doc run prints at its member inside the
    // rendered body, an enum case recovers its doc run from the deep trivia at
    // its case line, and a folded parameter list recovers its own: the tail
    // run skips every line a site claimed, so the content never prints twice.
    // What is left is the item's deep trivia and any same-line tail comment:
    // both ride the item's last line, so the declaration keeps its comments.
    let case_docs = match &item.kind {
        ItemKind::Enum(e) => decl::enum_case_docs(ctx, e, &item.trailing_trivia),
        _ => Vec::new(),
    };
    let head_doc = decl::head_doc(ctx, item);
    let pool = ctx.swap_doc_pool(&item.trailing_trivia);
    stream.begin(ctx, out, item.span.start);
    let at = out.len();
    decl::write_item(
        ctx,
        out,
        0,
        item,
        &case_docs,
        &head_doc,
        &item.trailing_trivia,
    );
    let tail = tail_run(
        ctx,
        item.trailing_trivia
            .iter()
            .filter(|t| !ctx.doc_claimed(t.span))
            .chain(extra.iter().copied()),
    );
    // A comment that starts on the item's own last line rides where it
    // stood; a deep line relocated onto the tail demotes its doc spelling.
    let tail_line = ctx.line_of(item.span.end);
    for t in &tail.inline {
        out.push(' ');
        push_tail_comment(ctx, out, t, ctx.line_of(t.span.start) != tail_line);
    }
    if !tail.above.is_empty() {
        splice_above(ctx, out, at, 0, &tail.above);
    }
    ctx.restore_doc_pool(pool);
    let (.., end) = item_region(item);
    stream.end(extra.iter().fold(end, |end, t| end.max(t.span.end)));
}

/// The source bounds (byte offsets) of one block item's format region:
/// the item's span widened left over its leading comments and right over
/// the trailing comments the rendering appends inline (member docs stay
/// inside the item's own span). The on-type path probes containment
/// against exactly these bounds, so what it formats is what it replaces.
#[must_use]
pub fn item_region(item: &Item) -> (u32, u32) {
    let start = item
        .leading_trivia
        .first()
        .map_or(item.span.start, |t| t.span.start.min(item.span.start));
    let mut end = item.span.end;
    for t in &item.trailing_trivia {
        if !decl::is_member_doc(&item.kind, t.span) {
            end = end.max(t.span.end);
        }
    }
    (start, end)
}

/// One block item's canonical rendering together with the source region
/// it replaces in isolation: the tightest unit on-type formatting
/// reformats. Neighboring items, separators, and the whitespace between
/// elements stay untouched — those belong to the whole-file assembly.
#[must_use]
pub struct ItemFormat {
    /// First byte of the region.
    pub start: u32,
    /// One past the region's last byte.
    pub end: u32,
    /// The region's canonical text (no trailing newline).
    pub text: String,
}

/// Renders one block item standalone: the canonical text of
/// [`item_region`]'s range, the item's own slice of the whole-file
/// format. The `item` must belong to the parse of `file` in `files`.
/// The script entry's folded `main` is the one exception: its region
/// spans the file's first..last folded statement and real declarations
/// interleave inside it, so no isolated rendering is both complete and
/// meaning-preserving (a written `fn main` carries neither the entry's
/// implicit failure-union return nor the script statement rules), and
/// the region answers verbatim — a no-op. The whole-file format owns
/// the script shape.
pub fn format_item(files: &Files, file: FileId, item: &Item) -> ItemFormat {
    let ctx = Ctx::new(files.source(file));
    let (start, end) = item_region(item);
    if is_folded_main_item(item) {
        let text = ctx.src()[start as usize..end as usize].to_owned();
        return ItemFormat { start, end, text };
    }
    let mut text = String::new();
    let mut stream = ElemStream::new(false);
    render_item(&ctx, &mut text, &mut stream, item, &[]);
    ItemFormat { start, end, text }
}

/// First content offset of a block (leading comments, first item, or block
/// trailing comments) for separator-gap windows. The block's own span can
/// start earlier (the `file_block` pair covers surrounding whitespace), so
/// only real content counts.
fn content_start(block: &Block) -> u32 {
    let mut start = u32::MAX;
    if let Some(item) = block.items.first() {
        start = item.span.start;
        if let Some(t) = item.leading_trivia.first() {
            start = start.min(t.span.start);
        }
    }
    if let Some(t) = block.trailing_trivia.first() {
        start = start.min(t.span.start);
    }
    if start == u32::MAX {
        start = block.span.start;
    }
    // Real content never starts before its block: the pair's span covers
    // surrounding whitespace, so the clamp keeps the gap windows honest.
    start.max(block.span.start)
}

/// Last content offset of a block (items, their comments, trailing
/// comments). Not the block span: a trailing comment behind the last item
/// sits outside the pair (the separator's spacing rule consumes it), so
/// blank-line detection around the separator needs real content offsets.
fn content_end(block: &Block) -> u32 {
    let mut end = 0;
    for item in &block.items {
        // A trailing separator leaves an empty block whose pair spans past
        // the real content; such an empty stretch contributes nothing, so
        // an end before the block's own span is skipped.
        if item.span.end >= block.span.start {
            end = end.max(item.span.end);
        }
        if let Some(t) = item.trailing_trivia.last() {
            end = end.max(t.span.end);
        }
    }
    if let Some(t) = block.trailing_trivia.last() {
        end = end.max(t.span.end);
    }
    if end == 0 {
        // Empty block: for the empty pairs between consecutive separators
        // start and end coincide.
        end = block.span.end;
    }
    end
}

/// One block's contribution to the assembled file: its rendered text, the
/// source content bounds the separator gap windows live between, and the
/// text-local verbatim output ranges the EOL fold must skip.
struct Part {
    /// The block's canonical rendering (empty when it holds no content).
    text: String,
    /// First real content offset (see [`content_start`]).
    start: u32,
    /// Last real content offset (see [`content_end`]).
    end: u32,
    /// Verbatim ranges local to `text`.
    verbatim: Vec<(usize, usize)>,
}

/// A recovered `##` separator line, verbatim from the source (the marker
/// is line-initial, so the line starts at it; its text is preserved).
struct Separator {
    /// Offset of the separator line's first byte.
    line_start: u32,
    /// Offset just past the separator line's text, its padding trimmed.
    text_end: u32,
    /// Offset of the newline (or EOF) ending the separator line.
    line_end: u32,
}

/// Finds the `##` separator inside a gap window. All comments in the gap
/// are attached as trivia (rendered inside block content), so the window
/// holds only whitespace around the separator token and its line text. An
/// inverted window (start past end) holds nothing — slicing it would
/// panic, so it answers none.
// Offsets are u32 by the Files contract.
#[allow(clippy::cast_possible_truncation)]
fn find_separator(ctx: &Ctx, from: u32, to: u32) -> Option<Separator> {
    if from >= to {
        return None;
    }
    let src = ctx.src();
    let bytes = src.as_bytes();
    let tok = from as usize + memchr::memmem::find(&bytes[from as usize..to as usize], b"##")?;
    // The reverse scan stays inside the window: a newline before it would
    // clamp to the window start.
    let line_start = memchr::memrchr(b'\n', &bytes[from as usize..tok])
        .map_or(from as usize, |i| from as usize + i + 1);
    let line_end = memchr::memchr(b'\n', &bytes[tok..]).map_or(src.len(), |i| tok + i);
    let text_end = line_start + src[line_start..line_end].trim_end().len();
    // Pin the invariant the first-match search rides on: outside the
    // separator's own line the window holds whitespace only, so the
    // first `##` is the separator and nothing before it can be one.
    debug_assert!(
        tok == line_start
            && bytes[from as usize..tok]
                .iter()
                .chain(&bytes[line_end.min(to as usize)..to as usize])
                .all(u8::is_ascii_whitespace),
        "the gap window holds content besides the separator line"
    );
    Some(Separator {
        line_start: line_start as u32,
        text_end: text_end as u32,
        line_end: line_end as u32,
    })
}

/// Concatenates the rendered blocks with their separators. A blank line
/// before a separator (or after one) is preserved as a single blank line;
/// empty blocks (from consecutive separators) contribute nothing. Answers
/// the assembled text plus its whole-file verbatim ranges (each part's
/// text-local ranges shifted by where the part landed).
fn assemble(ctx: &Ctx, parts: &[Part]) -> (String, Vec<(usize, usize)>) {
    // Offsets are u32 by the Files contract.
    #[allow(clippy::cast_possible_truncation)]
    let src_len = ctx.src().len() as u32;
    let src = ctx.src();
    let mut out = String::new();
    let mut verbatim = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        let end = part.end;
        let next_start = if last { src_len } else { parts[i + 1].start };
        let sep = find_separator(ctx, end, next_start);
        if !part.text.is_empty() {
            // push_part prepends the newline when out already holds text.
            let base = out.len() + usize::from(!out.is_empty());
            push_part(&mut out, &part.text);
            for &(s, e) in &part.verbatim {
                verbatim.push((base + s, base + e));
            }
        }
        let Some(sep) = sep else {
            continue;
        };
        if !part.text.is_empty() && ctx.blank_between(end, sep.line_start) {
            push_part(&mut out, "");
        }
        push_part(
            &mut out,
            &src[sep.line_start as usize..sep.text_end as usize],
        );
        if !last && !parts[i + 1].text.is_empty() && ctx.blank_between(sep.line_end, next_start) {
            push_part(&mut out, "");
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    (out, verbatim)
}

/// Appends one output part on its own line.
fn push_part(out: &mut String, part: &str) {
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(part);
}

#[cfg(test)]
mod tests {
    use ds_parse::parse;

    use super::*;

    fn fmt_src(src: &str) -> String {
        let mut files = Files::new();
        let file = files.add_source("t.ds", src);
        let ast = parse(&files, file).expect("parses");
        format_source(&files, file, &ast)
    }

    /// Block independence: rendering each block in isolation and assembling
    /// with the recovered separators reproduces the whole-file result, and a
    /// block rendered alone equals its slice of the file output.
    #[test]
    fn blocks_format_independently() {
        let src = "tag a\n// about b\nconst b = 1\n\n## section two\n\nfn c() { x\n}\n\n##\n\ntag \
                   d\n// eof\n";
        let mut files = Files::new();
        let file = files.add_source("t.ds", src);
        let ast = parse(&files, file).expect("parses");
        assert!(ast.blocks.len() >= 3, "three blocks expected");
        let whole = format_source(&files, file, &ast);
        let ctx = Ctx::new(files.source(file));
        let parts = block_parts(&ctx, &ast.blocks);
        let (reassembled, verbatim) = assemble(&ctx, &parts);
        assert_eq!(reassembled, whole);
        // Each verbatim range names source text present in the output.
        for &(s, e) in &verbatim {
            assert!(src.contains(&whole[s..e]), "verbatim range not in output");
        }
        // Each isolated block text appears verbatim in the whole-file output.
        for part in &parts {
            if !part.text.is_empty() {
                assert!(
                    whole.contains(&part.text),
                    "missing block:\n{}\nin:\n{whole}",
                    part.text
                );
            }
        }
    }

    #[test]
    fn separators_and_blanks_survive() {
        assert_eq!(fmt_src("tag a\n##\ntag b\n"), "tag a\n##\ntag b\n");
        assert_eq!(
            fmt_src("tag a\n\n## s\n\ntag b\n"),
            "tag a\n\n## s\n\ntag b\n"
        );
        assert_eq!(fmt_src("##\n##\ntag a\n"), "##\n##\ntag a\n");
        assert_eq!(fmt_src("tag a\n##\n"), "tag a\n##\n");
    }

    /// A single item rendered standalone is its slice of the whole-file
    /// output, and the region bounds cover exactly the bytes the text
    /// replaces: leading comments included, the trailing newline and any
    /// neighbor excluded.
    #[test]
    fn items_render_standalone() {
        let src = "const one=1\n// about f\nfn  f() -> int { x\n}\nconst two=2\n";
        let mut files = Files::new();
        let file = files.add_source("t.ds", src);
        let ast = parse(&files, file).expect("parses");
        let items: Vec<&Item> = ast.blocks.iter().flat_map(|b| b.items.iter()).collect();
        assert_eq!(items.len(), 3, "three top-level items");
        let whole = format_source(&files, file, &ast);
        // The middle item's region starts at its leading comment and ends
        // at its own last byte; the rendered text carries the comment.
        let (start, end) = item_region(items[1]);
        assert_eq!(
            &src[start as usize..end as usize],
            "// about f\nfn  f() -> int { x\n}"
        );
        let standalone = format_item(&files, file, items[1]);
        assert_eq!(standalone.start, start);
        assert_eq!(standalone.end, end);
        assert_eq!(standalone.text, "// about f\nfn f() -> int {\n  x\n}");
        assert!(
            whole.contains(&standalone.text),
            "the standalone render is the item's slice of the file: {whole}"
        );
        // A trailing same-line comment widens the region past the item.
        let src = "const a = 1 // tail\n";
        let file = files.add_source("u.ds", src);
        let ast = parse(&files, file).expect("parses");
        let item = &ast.blocks[0].items[0];
        let (start, end) = item_region(item);
        assert_eq!(&src[start as usize..end as usize], "const a = 1 // tail");
        assert_eq!(format_item(&files, file, item).text, "const a = 1 // tail");
    }

    #[test]
    fn empty_and_blank_only_files() {
        assert_eq!(fmt_src(""), "");
        assert_eq!(fmt_src("  \n\n\t\n"), "");
    }
}
