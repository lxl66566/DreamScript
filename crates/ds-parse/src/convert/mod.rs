//! Conversion of the pest pair tree into the spanned AST.
//!
//! Split by area: this module owns the conversion state ([`Ctx`]), the
//! file/block/item/declaration walk, and shared helpers; [`expr`],
//! [`r#type`], and [`lit`] hold expression, type/pattern, and literal
//! conversion.
//!
//! The grammar is total over accepted input, so conversion is total too:
//! shapes the grammar cannot produce record a diagnostic and yield a
//! placeholder instead of panicking. Value-level validation also happens here
//! (raw-string hash counts, the byte literal's escape range, `\u{...}` scalar
//! validity), producing two-span diagnostics where the record names two
//! locations.
// Span offsets are u32 by contract (Files::add_source rejects longer
// sources), so narrowing casts from usize are total.
#![allow(clippy::cast_possible_truncation)]
// pest `Pair` is a cheap shared handle; passing it by value is idiomatic.
#![allow(clippy::needless_pass_by_value)]
#![allow(clippy::unused_self)]

use ds_diag::{Diagnostic, ErrorCode, FileId, Span};
use pest::iterators::{Pair, Pairs};

use crate::{EntryKind, Rule, ast::*};

/// Cap on the terms one unbracketed operator chain may fold. Each folded
/// term adds one nested `Expr` level, and dropping a `Box` chain recurses at
/// roughly 100-250 bytes of stack per level on the caller's thread (not the
/// 32 MiB parse thread) — a ~10^4-term chain aborts there. 128 terms is far
/// past any written chain and keeps worst-case stacked folds (every
/// precedence level at the cap is ~14 × 128 levels) well inside a 1 MiB
/// stack.
pub(crate) const MAX_CHAIN_TERMS: usize = 128;

/// Conversion state: the file every span belongs to, plus diagnostics found
/// while converting (value-level errors the pair tree alone cannot express).
/// Under a script entry kind, top-level statements collect into
/// `script_stmts` for the synthesized entry body.
pub(crate) struct Ctx {
    file: FileId,
    /// Byte offset at which each 1-based line starts; entry 0 is always 0.
    line_starts: Vec<u32>,
    diags: Vec<Diagnostic>,
    entry: EntryKind,
    script_stmts: Vec<Stmt>,
    /// Comments the conversion walk collected for the node it is converting:
    /// [`Ctx::conv_item`] and every statement [`Ctx::block`] converts take it
    /// as that node's deep trivia, and nested blocks swap in a fresh pool.
    deep: Vec<Trivia>,
}

/// Converts the `file` pair into an [`Ast`]; a script kind folds the entry
/// file's top-level statements into one synthesized entry binding (`main`
/// for the script entry, `$test_main` for the test entry), while
/// the package grammar rejects them as diagnostics.
pub(crate) fn convert(
    file: FileId,
    src: &str,
    pairs: Pairs<Rule>,
    entry: EntryKind,
) -> Result<Ast, Vec<Diagnostic>> {
    let mut ctx = Ctx {
        file,
        line_starts: ds_diag::line_starts_of(src),
        diags: Vec::new(),
        entry,
        script_stmts: Vec::new(),
        deep: Vec::new(),
    };
    let Some(file_pair) = pairs.into_iter().next() else {
        return Err(vec![Diagnostic::error(
            ErrorCode::UnexpectedEof,
            "parser produced no tree",
        )]);
    };
    let mut ast = ctx.conv_file(file_pair);
    attach_docs(src, &ctx.line_starts, &mut ast.blocks);
    if ctx.diags.is_empty() { Ok(ast) } else { Err(ctx.diags) }
}

/// Attaches `///` doc runs: every item's [`Item::doc`] becomes the
/// maximal `///` run immediately preceding the item, and the same rule
/// fills the member and field slots inside it (trait/impl member `fn`s,
/// struct fields, enum-case payload fields). A post-pass over the finished
/// blocks, because the file-head splice (comments before the first block
/// lead its first item) lands after the per-block trivia attachment.
fn attach_docs(src: &str, line_starts: &[u32], blocks: &mut [Block]) {
    for block in blocks {
        for item in &mut block.items {
            item.doc = doc_run(src, line_starts, &item.leading_trivia, item.span.start);
            member_docs(src, line_starts, &item.trailing_trivia, &mut item.kind);
        }
    }
}

/// The doc run of one definition: the maximal run of `///` line comments
/// on consecutive source lines, the last sitting immediately above
/// `def_start` (the item's first token, attributes included). The leading
/// channel routes same-line comments to the previous item's trailing slot
/// and a `##` separator claims the rest of its own line, so every doc
/// line in `leading` already starts its own line; the shared query's
/// own-line guard is inert here.
fn doc_run(src: &str, line_starts: &[u32], leading: &[Trivia], def_start: u32) -> Vec<Trivia> {
    crate::doc::run_above(src, line_starts, leading, def_start, 0)
}

/// Fills the member and field doc slots from the item's deep trivia: the
/// same maximal-run rule as [`doc_run`], over the comments inside the
/// declaration. Trait/impl member `fn`s, struct fields, and enum-case
/// payload fields attach; associated types, `deinit` members, and enum
/// case names carry no slot, so their docs stay plain deep trivia.
fn member_docs(src: &str, line_starts: &[u32], deep: &[Trivia], kind: &mut ItemKind) {
    let fill = |fd: &mut FnDecl| {
        fd.doc = member_doc_run(src, line_starts, deep, fd.span.start);
    };
    match kind {
        ItemKind::Trait(t) => {
            for m in &mut t.members {
                if let TraitMember::Fn(fd) = m {
                    fill(fd);
                }
            }
        },
        ItemKind::Impl(i) => {
            for fd in &mut i.fns {
                fill(fd);
            }
        },
        ItemKind::Struct(s) => {
            for m in &mut s.members {
                if let StructMember::Field(f) = m {
                    f.doc = member_doc_run(src, line_starts, deep, f.span.start);
                }
            }
        },
        ItemKind::Enum(e) => {
            for c in &mut e.cases {
                if let EnumPayload::Struct(fields) = &mut c.payload {
                    for f in fields {
                        f.doc = member_doc_run(src, line_starts, deep, f.span.start);
                    }
                }
            }
        },
        _ => {},
    }
}

/// The doc run of one member or field: [`doc_run`]'s rule over the item's
/// deep trivia (the shared query in [`crate::doc`]), over the whole pool:
/// deep trivia has no same-line routing, so a comment sharing its line
/// with other code trails that code and never leads the member below, and
/// comments below the member own nothing below them.
fn member_doc_run(src: &str, line_starts: &[u32], deep: &[Trivia], def_start: u32) -> Vec<Trivia> {
    crate::doc::run_above(src, line_starts, deep, def_start, 0)
}

/// Non-trivia children of a pair.
fn inner<'a>(p: &Pair<'a, Rule>) -> impl Iterator<Item = Pair<'a, Rule>> {
    p.clone().into_inner().filter(|c| !is_trivia(c))
}

fn is_trivia(p: &Pair<'_, Rule>) -> bool {
    matches!(p.as_rule(), Rule::line_comment | Rule::block_comment)
}

fn join(a: Span, b: Span) -> Span {
    Span::new(a.file, a.start.min(b.start), a.end.max(b.end))
}

fn empty_block(span: Span) -> BlockExpr {
    BlockExpr {
        span,
        stmts: Vec::new(),
        trailing_trivia: Vec::new(),
    }
}

/// One converted top-level entry: a declaration, or (script mode) a
/// statement of the synthesized `main` body.
enum Entry {
    /// A declaration item of the block.
    Item(Item),
    /// A script-mode statement, collected out of the block.
    Stmt(Stmt),
}

impl Entry {
    /// A comment behind the entry trails it.
    fn push_trailing(&mut self, t: Trivia) {
        match self {
            Self::Item(item) => item.trailing_trivia.push(t),
            Self::Stmt(stmt) => stmt.trailing_trivia.push(t),
        }
    }
}

/// A top-level `const`/`var` binding as a script statement: plain
/// bindings only — visibility or attributes mark a package declaration,
/// and a lambda initializer is the named-function shape a written `fn`
/// converts to. Everything else comes back unchanged.
fn script_stmt_of(item: Item) -> Result<Stmt, Box<Item>> {
    if !item.attrs.is_empty() || item.vis.is_some() {
        return Err(Box::new(item));
    }
    let ItemKind::Local(local) = item.kind else {
        return Err(Box::new(item));
    };
    if matches!(local.init, Expr::Lambda { .. }) {
        return Err(Box::new(Item {
            kind: ItemKind::Local(local),
            ..item
        }));
    }
    Ok(Stmt {
        span: item.span,
        kind: StmtKind::Local(local),
        leading_trivia: item.leading_trivia,
        trailing_trivia: item.trailing_trivia,
    })
}

/// A top-level expression statement: script mode collects it for the
/// synthesized `main`; library mode rejects it (the pure-declaration rule
/// holds everywhere but the entry file).
fn script_stmt_expr(ctx: &mut Ctx, c: Pair<'_, Rule>, pending: &mut Vec<Trivia>) -> Option<Stmt> {
    let span = ctx.span(&c);
    if !ctx.entry.folds_statements() {
        ctx.err(
            span,
            ErrorCode::TopLevelStatement,
            "top-level statement",
            "top-level statements are legal only in a script entry file — no `ds.pkg` beside it; \
             wrap them in a function body (a package entry declares `fn main`), or drop the \
             `ds.pkg` to run the file as a script",
        );
        return None;
    }
    let expr = ctx.expr(c);
    Some(Stmt {
        span,
        kind: StmtKind::Expr(expr),
        leading_trivia: std::mem::take(pending),
        trailing_trivia: Vec::new(),
    })
}

/// Whether an item declares the `main` entry: a `fn main` (either spelling
/// converts to a binding of one lambda) collides with the script-mode
/// synthesis.
fn is_main_decl(item: &Item) -> bool {
    match &item.kind {
        ItemKind::Fn(f) => f.name.name == "main",
        ItemKind::Local(l) => matches!(
            &l.pat,
            Pattern::Binding { name, .. } if name.name == "main"
        ),
        _ => false,
    }
}

impl Ctx {
    fn span(&self, p: &Pair<'_, Rule>) -> Span {
        let s = p.as_span();
        Span::new(self.file, s.start() as u32, s.end() as u32)
    }

    /// Records one comment child in the pool of the node under conversion,
    /// reporting whether `p` was one. The conversion walk reads every pair's
    /// children once and routes the comments here, so no pair subtree is
    /// descended a second time for its trivia.
    fn note(&mut self, p: &Pair<'_, Rule>) -> bool {
        if !is_trivia(p) {
            return false;
        }
        self.deep.push(self.trivia(p));
        true
    }

    /// [`Ctx::note`] over every child of `p`.
    fn note_children(&mut self, p: &Pair<'_, Rule>) {
        for c in p.clone().into_inner() {
            self.note(&c);
        }
    }

    /// [`Ctx::note`] over every child of `p`, yielding the remaining children
    /// in source order.
    fn children<'i>(&mut self, p: &Pair<'i, Rule>) -> Vec<Pair<'i, Rule>> {
        let mut out = Vec::new();
        for c in p.clone().into_inner() {
            if !self.note(&c) {
                out.push(c);
            }
        }
        out
    }

    /// The first child [`Ctx::children`] yields.
    fn first_child<'i>(&mut self, p: &Pair<'i, Rule>) -> Option<Pair<'i, Rule>> {
        self.child_matching(p, |_| true)
    }

    /// The first child [`Ctx::children`] yields that satisfies `want`.
    fn child_matching<'i>(
        &mut self,
        p: &Pair<'i, Rule>,
        want: impl Fn(&Pair<'i, Rule>) -> bool,
    ) -> Option<Pair<'i, Rule>> {
        let mut out = None;
        for c in p.clone().into_inner() {
            if !self.note(&c) && out.is_none() && want(&c) {
                out = Some(c);
            }
        }
        out
    }

    /// Records one conversion refusal; `label` names the node kind the
    /// primary span covers, so the caret says what was refused.
    fn err(&mut self, span: Span, code: ErrorCode, label: &'static str, msg: impl Into<String>) {
        self.diags
            .push(Diagnostic::error(code, msg).with_primary(span, label));
    }

    /// The [`Expr::Invalid`] placeholder for a `shape` the pair tree cannot
    /// contain. Every insertion records a diagnostic, so a tree holding
    /// one never leaves a successful parse — a placeholder that slipped
    /// through would corrupt a formatter's output or a later pass's read.
    /// The branches reaching for it sit behind mandatory grammar children
    /// today; the recorded diagnostic keeps that contract true if the
    /// grammar ever relaxes.
    fn invalid(&mut self, span: Span, shape: &'static str) -> Expr {
        self.err(
            span,
            ErrorCode::UnexpectedToken,
            shape,
            format!("malformed {shape}"),
        );
        Expr::Invalid(span)
    }

    /// Records a [`ErrorCode::NestingTooDeep`] diagnostic and returns true
    /// when a flat fold of `terms` operands would exceed
    /// [`MAX_CHAIN_TERMS`]; the caller returns a placeholder without
    /// folding, so no oversized chain is ever built (and later dropped).
    fn chain_guard(&mut self, terms: usize, span: Span) -> bool {
        if terms <= MAX_CHAIN_TERMS {
            return false;
        }
        self.err(
            span,
            ErrorCode::NestingTooDeep,
            "operator chain",
            format!(
                "an operator chain of {terms} terms exceeds the parser limit of {MAX_CHAIN_TERMS}"
            ),
        );
        true
    }

    // ===== file / blocks / items =====

    fn conv_file(&mut self, p: Pair<'_, Rule>) -> Ast {
        let span = self.span(&p);
        let mut blocks: Vec<Block> = Vec::new();
        let mut pending: Vec<Trivia> = Vec::new();
        let mut trailing: Vec<Trivia> = Vec::new();
        // File-level spacing carries the comments behind the last block
        // (the file rules close the structure, so they surface here, at
        // the `file` pair, not inside `file_blocks`).
        let mut seen_blocks = false;
        for c in p.into_inner() {
            match c.as_rule() {
                Rule::line_comment | Rule::block_comment => {
                    let t = self.trivia(&c);
                    if !seen_blocks {
                        pending.push(t);
                        continue;
                    }
                    // A comment on the same line as the last item's end
                    // trails that item; anything else closes the file.
                    let attaches = blocks
                        .iter()
                        .rev()
                        .find_map(|b| b.items.last())
                        .is_some_and(|item| self.line(t.span.start) == self.line(item.span.end));
                    if attaches {
                        blocks
                            .iter_mut()
                            .rev()
                            .find_map(|b| b.items.last_mut())
                            .expect("attaches implies a last item")
                            .trailing_trivia
                            .push(t);
                    } else {
                        trailing.push(t);
                    }
                },
                Rule::file_blocks => {
                    seen_blocks = true;
                    self.conv_file_blocks(c, &mut blocks, &mut pending, &mut trailing);
                },
                _ => {},
            }
        }
        if blocks.is_empty() {
            blocks.push(Block {
                span,
                items: Vec::new(),
                trailing_trivia: std::mem::take(&mut pending),
            });
        } else if !pending.is_empty() {
            // Comments before the first block lead its first item, if any.
            if let Some(first) = blocks.first_mut() {
                if let Some(item) = first.items.first_mut() {
                    let mut lead = std::mem::take(&mut item.leading_trivia);
                    lead.splice(0..0, pending.drain(..));
                    item.leading_trivia = lead;
                } else {
                    first.trailing_trivia.append(&mut pending);
                }
            }
        }
        if let Some(last) = blocks.last_mut() {
            last.trailing_trivia.extend(trailing);
        }
        if self.entry.folds_statements() {
            self.fold_script_main(&mut blocks);
        }
        Ast {
            file: self.file,
            span,
            blocks,
        }
    }

    /// Appends the synthesized `main` binding carrying every collected
    /// top-level statement, in source order, as the file's last item — the
    /// same shape a written `fn main { ... }` converts to, so every later
    /// pass sees one uniform entry function. The entry carries no written
    /// return annotation; the checker gives the synthesized entry its
    /// boundary return (`()` plus the ambient failure taxonomy), the union
    /// a top-level `?` splits against. A written `main` colliding with
    /// the synthesis is a diagnostic; nothing is appended then. The item
    /// and the body block carry the fold's own extent — the first
    /// statement's start through the last statement's end — so the
    /// span-sliced consumers (the tooling scope walk's frames first among
    /// them) contain the folded region. The binder's pattern and the
    /// lambda keep empty spans at the fold's edges: no real node owns an
    /// empty span, so the tables keyed by binder and expression spans
    /// cannot alias a written node, and the empty pair is the fold's own
    /// identity every reader of the synthesized shape tests.
    fn fold_script_main(&mut self, blocks: &mut [Block]) {
        let Some(first) = self.script_stmts.first().map(|s| s.span) else {
            return;
        };
        let last = self.script_stmts.last().expect("nonempty").span;
        if blocks.iter().any(|b| b.items.iter().any(is_main_decl)) {
            // The written `main` refuses the fold in both script kinds: a
            // file mixing folded statements with a written entry is
            // ambiguous authorship, whichever binder the fold mints.
            self.err(
                first,
                ErrorCode::ScriptMainConflict,
                "script entry statement",
                format!(
                    "script statements compile into the synthesized `{}` entry function, but the \
                     file already declares `main`",
                    self.entry.entry_binder()
                ),
            );
            return;
        }
        // The pattern and the lambda keep empty spans: real token spans
        // are never empty, so the tables keyed by binder and expression
        // spans cannot alias a written node, and the empty pair is the
        // fold's detection identity. The item and the body block carry
        // the fold's real extent; a single-statement fold then aliases
        // that statement's span, where the only exact-span table record
        // (the block's expression type) equals the statement tail's own.
        let span = join(first, last);
        let head = Span::new(self.file, first.start, first.start);
        let stmts = std::mem::take(&mut self.script_stmts);
        let main = Item {
            span,
            attrs: Vec::new(),
            vis: None,
            synthesized: false,
            kind: ItemKind::Local(LocalDecl {
                span,
                mutable: false,
                pat: Pattern::Binding {
                    span: head,
                    name: Ident {
                        span: head,
                        name: self.entry.entry_binder().to_owned(),
                    },
                },
                ty: None,
                init: Expr::Lambda {
                    span: head,
                    generics: Vec::new(),
                    params: Vec::new(),
                    ret: None,
                    arrow: false,
                    body: Box::new(Expr::Block(BlockExpr {
                        span,
                        stmts,
                        trailing_trivia: Vec::new(),
                    })),
                },
            }),
            leading_trivia: Vec::new(),
            doc: Vec::new(),
            trailing_trivia: Vec::new(),
        };
        blocks
            .last_mut()
            .expect("conv_file keeps at least one block")
            .items
            .push(main);
    }

    fn conv_file_blocks(
        &mut self,
        p: Pair<'_, Rule>,
        blocks: &mut Vec<Block>,
        pending: &mut Vec<Trivia>,
        trailing: &mut Vec<Trivia>,
    ) {
        for c in p.into_inner() {
            match c.as_rule() {
                Rule::file_block => {
                    let mut block = self.conv_block_unit(c, pending);
                    block.trailing_trivia.append(pending);
                    blocks.push(block);
                },
                Rule::block_sep => {
                    if let Some(last) = blocks.last_mut() {
                        last.trailing_trivia.append(pending);
                    } else {
                        trailing.append(pending);
                    }
                },
                Rule::line_comment | Rule::block_comment => pending.push(self.trivia(&c)),
                _ => {},
            }
        }
    }

    fn conv_block_unit(&mut self, p: Pair<'_, Rule>, pending: &mut Vec<Trivia>) -> Block {
        let span = self.span(&p);
        // Script mode routes statement-shaped top-level entries out of the
        // block (they become the synthesized `main` body), so each converted
        // entry is either a declaration item or such a statement.
        let mut entries: Vec<(u32, Entry)> = Vec::new();
        for c in p.into_inner() {
            match c.as_rule() {
                Rule::item => {
                    let mut item = self.conv_item(c.clone());
                    item.leading_trivia = std::mem::take(pending);
                    let end_line = self.line(item.span.end);
                    let entry = if self.entry.folds_statements() {
                        match script_stmt_of(item) {
                            Ok(stmt) => Entry::Stmt(stmt),
                            Err(item) => Entry::Item(*item),
                        }
                    } else {
                        Entry::Item(item)
                    };
                    entries.push((end_line, entry));
                },
                Rule::expr => {
                    // A top-level statement keeps no deep trivia: its leading and
                    // trailing channels are the block's own.
                    let outer = std::mem::take(&mut self.deep);
                    let stmt = script_stmt_expr(self, c, pending);
                    self.deep = outer;
                    if let Some(stmt) = stmt {
                        let end_line = self.line(stmt.span.end);
                        entries.push((end_line, Entry::Stmt(stmt)));
                    }
                },
                Rule::line_comment | Rule::block_comment => {
                    let t = self.trivia(&c);
                    let start_line = self.line(t.span.start);
                    // A comment on the same line as the previous entry's end
                    // trails that entry; anything else leads the next one.
                    let attaches_behind =
                        start_line == entries.last().map_or(u32::MAX, |(l, _)| *l);
                    if attaches_behind {
                        entries
                            .last_mut()
                            .expect("guarded by map_or")
                            .1
                            .push_trailing(t);
                    } else {
                        pending.push(t);
                    }
                },
                _ => {},
            }
        }
        let mut items = Vec::new();
        for (_, entry) in entries {
            match entry {
                Entry::Item(item) => items.push(item),
                Entry::Stmt(stmt) => self.script_stmts.push(stmt),
            }
        }
        Block {
            span,
            items,
            trailing_trivia: Vec::new(),
        }
    }

    /// 1-based line number of a byte offset.
    fn line(&self, offset: u32) -> u32 {
        // The count of line starts at or below the offset is the 1-based
        // line number.
        self.line_starts.partition_point(|&s| s <= offset) as u32
    }

    fn trivia(&self, p: &Pair<'_, Rule>) -> Trivia {
        Trivia {
            span: self.span(p),
            kind: match p.as_rule() {
                Rule::line_comment => TriviaKind::Line,
                _ => TriviaKind::Block,
            },
        }
    }

    fn conv_item(&mut self, p: Pair<'_, Rule>) -> Item {
        let span = self.span(&p);
        self.deep.clear();
        let mut attrs = Vec::new();
        let mut vis = None;
        let mut kind = None;
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::attr => attrs.push(self.conv_attr(c)),
                Rule::vis => vis = Some(self.conv_vis(c)),
                Rule::import_item => kind = Some(ItemKind::Import(self.conv_import(c))),
                Rule::local => kind = Some(ItemKind::Local(self.top_local(c))),
                Rule::fn_item => kind = Some(self.fn_item(c)),
                Rule::extern_fn_item => kind = Some(ItemKind::ExternFn(self.conv_fn(c, true))),
                Rule::struct_item => kind = Some(ItemKind::Struct(self.conv_struct(c))),
                Rule::enum_item => kind = Some(ItemKind::Enum(self.conv_enum(c))),
                Rule::tag_item => kind = Some(ItemKind::Tag(self.conv_tag(c))),
                Rule::type_item => kind = Some(ItemKind::TypeAlias(self.conv_type_alias(c))),
                Rule::trait_item => kind = Some(ItemKind::Trait(self.conv_trait(c))),
                Rule::impl_item => kind = Some(ItemKind::Impl(self.conv_impl(c))),
                Rule::platform_item => kind = Some(ItemKind::Platform(self.conv_platform(c))),
                _ => {},
            }
        }
        Item {
            span,
            attrs,
            vis,
            synthesized: false,
            kind: kind.unwrap_or(ItemKind::Tag(TagDecl {
                span,
                name: Ident {
                    span,
                    name: String::new(),
                },
                payload: EnumPayload::None,
            })),
            leading_trivia: Vec::new(),
            doc: Vec::new(),
            trailing_trivia: std::mem::take(&mut self.deep),
        }
    }

    fn conv_attr(&mut self, p: Pair<'_, Rule>) -> Attribute {
        let span = self.span(&p);
        let mut name = None;
        let mut args = Vec::new();
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::ident => name = Some(self.ident(c)),
                Rule::attr_args => {
                    for a in c.clone().into_inner() {
                        if self.note(&a) {
                            continue;
                        }
                        if a.as_rule() == Rule::attr_arg {
                            if let Some(path) = inner(&a).next() {
                                args.push(self.conv_path(path));
                            } else if a.as_str() == "==" {
                                // The one non-path derive spelling: a
                                // one-segment path named `==`, so the
                                // derive engine refuses it with the equality
                                // refusal instead of a syntax error.
                                let span = self.span(&a);
                                args.push(Path {
                                    span,
                                    segments: vec![Ident {
                                        span,
                                        name: "==".to_owned(),
                                    }],
                                });
                            }
                        }
                    }
                },
                _ => {},
            }
        }
        Attribute {
            span,
            name: name.unwrap_or(Ident {
                span,
                name: String::new(),
            }),
            args,
        }
    }

    fn conv_vis(&mut self, p: Pair<'_, Rule>) -> Vis {
        let span = self.span(&p);
        self.note_children(&p);
        if p.as_str().contains('(') { Vis::PubPkg(span) } else { Vis::Pub(span) }
    }

    /// One platform declaration: a plain string literal's text names
    /// the platform, and the optional provides list names its world
    /// capabilities. The name carries no escapes or interpolation holes —
    /// an interpolating or escaped literal is a parse error (DS1003).
    fn conv_platform(&mut self, p: Pair<'_, Rule>) -> PlatformDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut provides = Vec::new();
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::string_lit => {
                    let nspan = self.span(&c);
                    let mut text = String::new();
                    let mut plain = true;
                    for chunk in c.clone().into_inner() {
                        match chunk.as_rule() {
                            Rule::str_text => text.push_str(chunk.as_str()),
                            _ => {
                                plain = false;
                            },
                        }
                    }
                    if !plain || text.is_empty() {
                        self.err(
                            nspan,
                            ErrorCode::InvalidLiteral,
                            "platform name",
                            "a platform name is one plain string literal",
                        );
                    }
                    name = Some(PlatformName {
                        span: nspan,
                        name: text,
                    });
                },
                Rule::provides_list => {
                    for cap in c.clone().into_inner() {
                        if self.note(&cap) {
                            continue;
                        }
                        if cap.as_rule() == Rule::provides_cap {
                            let ident = self.first_child(&cap).unwrap_or_else(|| cap.clone());
                            provides.push(self.ident(ident));
                        }
                    }
                },
                _ => {},
            }
        }
        PlatformDecl {
            span,
            name: name.unwrap_or(PlatformName {
                span,
                name: String::new(),
            }),
            provides,
        }
    }

    fn conv_import(&mut self, p: Pair<'_, Rule>) -> ImportDecl {
        let span = self.span(&p);
        let mut path = None;
        let mut select = Vec::new();
        let mut alias = None;
        let mut cond = None;
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::import_path => {
                    let at_sign = c.as_str().starts_with('@');
                    let pspan = self.span(&c);
                    let mut segments = Vec::new();
                    for s in c.clone().into_inner() {
                        if self.note(&s) {
                            continue;
                        }
                        if s.as_rule() == Rule::ident {
                            segments.push(self.ident(s));
                        }
                    }
                    path = Some(ImportPath {
                        span: pspan,
                        at_sign,
                        segments,
                    });
                },
                Rule::import_select => {
                    for s in c.clone().into_inner() {
                        if self.note(&s) {
                            continue;
                        }
                        if s.as_rule() == Rule::sel_item {
                            let sel_span = self.span(&s);
                            let mut name = None;
                            let mut sel_alias = None;
                            for i in s.clone().into_inner() {
                                if self.note(&i) {
                                    continue;
                                }
                                if i.as_rule() == Rule::ident {
                                    let ident = self.ident(i);
                                    if name.is_none() {
                                        name = Some(ident);
                                    } else {
                                        sel_alias = Some(ident);
                                    }
                                }
                            }
                            select.push(ImportSel {
                                span: sel_span,
                                name: name.unwrap_or_else(|| self.bad_ident(sel_span)),
                                alias: sel_alias,
                            });
                        }
                    }
                },
                Rule::import_alias => {
                    if let Some(i) = self.first_child(&c) {
                        alias = Some(self.ident(i));
                    }
                },
                Rule::import_cond => {
                    // The condition expression follows the `kw_if` pair.
                    if let Some(e) = self.child_matching(&c, |c| c.as_rule() == Rule::expr_nos) {
                        cond = Some(self.expr(e));
                    }
                },
                _ => {},
            }
        }
        ImportDecl {
            span,
            path: path.unwrap_or(ImportPath {
                span,
                at_sign: false,
                segments: Vec::new(),
            }),
            select,
            alias,
            cond,
        }
    }

    fn bad_ident(&self, span: Span) -> Ident {
        Ident {
            span,
            name: String::new(),
        }
    }

    fn conv_local(&mut self, p: Pair<'_, Rule>) -> LocalDecl {
        let span = self.span(&p);
        let mut mutable = false;
        let mut pat = Pattern::Wildcard(span);
        let mut ty = None;
        let mut init = None;
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::local_kw => mutable = c.as_str().starts_with("var"),
                Rule::local_pat => {
                    for lp in c.clone().into_inner() {
                        if self.note(&lp) {
                            continue;
                        }
                        match lp.as_rule() {
                            Rule::pattern => pat = self.pattern(lp),
                            Rule::type_expr => ty = Some(self.type_expr(lp)),
                            _ => {},
                        }
                    }
                },
                _ => init = Some(self.expr(c)),
            }
        }
        LocalDecl {
            span,
            mutable,
            pat,
            ty,
            init: init.unwrap_or_else(|| self.invalid(span, "binding initializer")),
        }
    }

    /// A top-level `const`/`var` binding: the const-declaration node
    /// stays the named-function representation downstream, but naming a
    /// lambda at the declaration site is retired — `fn` is the only
    /// named-function spelling, so a lambda initializer records DS1013 and
    /// still converts (the diagnostic fails the parse).
    fn top_local(&mut self, p: Pair<'_, Rule>) -> LocalDecl {
        let local = self.conv_local(p);
        if let Expr::Lambda { .. } = local.init {
            let name = match &local.pat {
                Pattern::Binding { name, .. } => format!("`{}` is a function", name.name),
                _ => "the initializer is a function".to_owned(),
            };
            self.err(
                local.span,
                ErrorCode::NamedConstLambda,
                "top-level binding",
                format!(
                    "a top-level binding cannot name a lambda; {name}, so declare it `fn \
                     name(params) -> ret {{ ... }}`"
                ),
            );
        }
        local
    }

    /// A top-level `fn name(params) -> ret { body }` declaration converts
    /// onto the const-declaration node (a `const` of one lambda) — the
    /// shape the checker, lowerer, and entry staging consume; only the
    /// source spelling is canonicalized. A bodiless `fn` (signature
    /// position only) stays a [`FnDecl`].
    fn fn_item(&mut self, p: Pair<'_, Rule>) -> ItemKind {
        let fd = self.conv_fn(p.clone(), false);
        let Some(body) = fd.body else {
            return ItemKind::Fn(fd);
        };
        ItemKind::Local(LocalDecl {
            span: fd.span,
            mutable: false,
            pat: Pattern::Binding {
                span: fd.name.span,
                name: fd.name.clone(),
            },
            ty: None,
            init: Expr::Lambda {
                span: fd.span,
                generics: fd.generics,
                params: fd.params,
                ret: fd.ret,
                arrow: false,
                body: Box::new(Expr::Block(body)),
            },
        })
    }

    fn conv_fn(&mut self, p: Pair<'_, Rule>, extern_: bool) -> FnDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut generics = Vec::new();
        let mut params = Vec::new();
        let mut ret = None;
        let mut body = None;
        let mut bind = None;
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::ident => name = Some(self.ident(c)),
                Rule::generics => generics = self.generics(c),
                Rule::params => params = self.params(c),
                Rule::ret_ann => {
                    if let Some(t) = self.first_child(&c) {
                        ret = Some(self.type_expr(t));
                    }
                },
                Rule::block_expr => body = Some(self.block(c)),
                // the extern's bind target: one plain string literal,
                // the platform declaration's own discipline — an
                // interpolation hole or an empty literal cannot name an
                // artifact
                Rule::string_lit if extern_ => {
                    let nspan = self.span(&c);
                    let mut text = String::new();
                    let mut plain = true;
                    for chunk in c.clone().into_inner() {
                        match chunk.as_rule() {
                            Rule::str_text => text.push_str(chunk.as_str()),
                            _ => plain = false,
                        }
                    }
                    if !plain || text.is_empty() {
                        self.err(
                            nspan,
                            ErrorCode::InvalidLiteral,
                            "extern bind target",
                            "an extern's bind target is one plain string literal",
                        );
                    }
                    bind = Some(BindName {
                        span: nspan,
                        name: text,
                    });
                },
                _ => {},
            }
        }
        if extern_ {
            body = None;
        }
        FnDecl {
            span,
            name: name.unwrap_or_else(|| self.bad_ident(span)),
            generics,
            params,
            ret,
            body,
            bind,
            doc: Vec::new(),
        }
    }

    fn generics(&mut self, p: Pair<'_, Rule>) -> Vec<TypeParam> {
        let mut out = Vec::new();
        for g in p.clone().into_inner() {
            if self.note(&g) {
                continue;
            }
            if g.as_rule() != Rule::gparam {
                continue;
            }
            let span = self.span(&g);
            let mut name = None;
            let mut bound = None;
            for c in g.clone().into_inner() {
                if self.note(&c) {
                    continue;
                }
                match c.as_rule() {
                    Rule::ident => name = Some(self.ident(c)),
                    Rule::type_expr => bound = Some(self.type_expr(c)),
                    _ => {},
                }
            }
            out.push(TypeParam {
                span,
                name: name.unwrap_or_else(|| self.bad_ident(span)),
                bound,
            });
        }
        out
    }

    /// The fn-type slot list. A slot is a type positionally (`fn(req,
    /// map[string, string]) -> resp`); the binder-flavored vestiges the
    /// shared parameter rule historically allowed stay legal (a mode
    /// prefix, the `name: type` spelling, a literal default), with the
    /// same last-mode-wins reading. A bare single-ident slot keeps the
    /// name-carrying representation — the checker's in-scope-variable
    /// reading reads the name as the written type — while every other
    /// spelling stores the type and an empty name: the slot never binds.
    fn fn_params(&mut self, p: Pair<'_, Rule>) -> Vec<Param> {
        let mut out = Vec::new();
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            if c.as_rule() != Rule::fn_param {
                continue;
            }
            let span = self.span(&c);
            let mut mode = ParamMode::Borrow;
            let mut ann: Option<(Option<Ident>, Option<Type>, Option<Expr>)> = None;
            let mut written: Option<Type> = None;
            for pc in c.clone().into_inner() {
                if self.note(&pc) {
                    continue;
                }
                match pc.as_rule() {
                    Rule::param_mode => {
                        mode = match pc.as_str() {
                            "mut" => ParamMode::Mut(self.span(&pc)),
                            "move" => ParamMode::Consume(self.span(&pc)),
                            "comptime" => ParamMode::Comptime(self.span(&pc)),
                            _ => ParamMode::Borrow,
                        };
                    },
                    Rule::param_ann => {
                        let mut name = None;
                        let mut ty = None;
                        let mut default = None;
                        for ac in pc.clone().into_inner() {
                            if self.note(&ac) {
                                continue;
                            }
                            match ac.as_rule() {
                                Rule::param_mode => {
                                    mode = match ac.as_str() {
                                        "mut" => ParamMode::Mut(self.span(&ac)),
                                        "move" => ParamMode::Consume(self.span(&ac)),
                                        "comptime" => ParamMode::Comptime(self.span(&ac)),
                                        _ => ParamMode::Borrow,
                                    };
                                },
                                Rule::ident => name = Some(self.ident(ac)),
                                Rule::type_expr => ty = Some(self.type_expr(ac)),
                                Rule::param_default => {
                                    if let Some(e) = self.first_child(&ac) {
                                        let dspan = self.span(&ac);
                                        let value = self.expr(e);
                                        default = Some(self.literal_default(value, dspan));
                                    }
                                },
                                _ => {},
                            }
                        }
                        ann = Some((name, ty, default));
                    },
                    Rule::type_expr => written = Some(self.type_expr(pc)),
                    _ => {},
                }
            }
            let param = match (ann, written) {
                // the binder-flavored spelling: the name rides along
                (Some((name, ty, default)), _) => Param {
                    span,
                    mode,
                    name: name.unwrap_or_else(|| self.bad_ident(span)),
                    ty,
                    default,
                },
                // a bare single-ident slot keeps the name-carrying shape
                (
                    None,
                    Some(Type::Path {
                        path, args: ref a, ..
                    }),
                ) if a.is_empty() && path.segments.len() == 1 => Param {
                    span,
                    mode,
                    name: path.segments[0].clone(),
                    ty: None,
                    default: None,
                },
                // every other spelling: the type stands alone
                (None, Some(ty)) => Param {
                    span,
                    mode,
                    name: self.bad_ident(span),
                    ty: Some(ty),
                    default: None,
                },
                (None, None) => Param {
                    span,
                    mode,
                    name: self.bad_ident(span),
                    ty: None,
                    default: None,
                },
            };
            out.push(param);
        }
        out
    }

    fn params(&mut self, p: Pair<'_, Rule>) -> Vec<Param> {
        let mut out = Vec::new();
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            if c.as_rule() != Rule::param {
                continue;
            }
            let span = self.span(&c);
            let mut mode = ParamMode::Borrow;
            let mut name = None;
            let mut ty = None;
            let mut default = None;
            for pc in c.clone().into_inner() {
                if self.note(&pc) {
                    continue;
                }
                match pc.as_rule() {
                    Rule::param_mode => {
                        let mspan = self.span(&pc);
                        mode = match pc.as_str() {
                            "mut" => ParamMode::Mut(mspan),
                            "move" => ParamMode::Consume(mspan),
                            "comptime" => ParamMode::Comptime(mspan),
                            _ => ParamMode::Borrow,
                        };
                    },
                    Rule::ident => name = Some(self.ident(pc)),
                    Rule::type_expr => ty = Some(self.type_expr(pc)),
                    Rule::param_default => {
                        if let Some(e) = self.first_child(&pc) {
                            let dspan = self.span(&pc);
                            let value = self.expr(e);
                            default = Some(self.literal_default(value, dspan));
                        }
                    },
                    _ => {},
                }
            }
            out.push(Param {
                span,
                mode,
                name: name.unwrap_or_else(|| self.bad_ident(span)),
                ty,
                default,
            });
        }
        out
    }

    /// Validates a default argument value as literal-only: any literal
    /// (a plain string must be hole-free), or a `-`/`-%` applied to one
    /// numeric literal (a negative constant). Anything else records a
    /// diagnostic; the value still carries through.
    fn literal_default(&mut self, expr: Expr, span: Span) -> Expr {
        let literal_only = match &expr {
            Expr::Literal { .. } | Expr::RawStr { .. } => true,
            // An interpolating string is literal only without holes.
            Expr::Str { parts, .. } => parts.iter().all(|p| matches!(p, StrPart::Text { .. })),
            Expr::Unary {
                op: UnaryOp::Neg | UnaryOp::WrapNeg,
                expr: inner,
                ..
            } => matches!(inner.as_ref(), Expr::Literal {
                lit: Literal::Int { .. } | Literal::Float { .. },
                ..
            }),
            _ => false,
        };
        if !literal_only {
            self.err(
                span,
                ErrorCode::NonLiteralDefault,
                "default argument",
                "default arguments are literal-only; compute non-literal values in the body",
            );
        }
        expr
    }

    fn conv_struct(&mut self, p: Pair<'_, Rule>) -> StructDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut generics = Vec::new();
        let mut supers = Vec::new();
        let mut members = Vec::new();
        let mut has_body = false;
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::ident => name = Some(self.ident(c)),
                Rule::generics => generics = self.generics(c),
                Rule::super_list => {
                    for t in c.clone().into_inner() {
                        if self.note(&t) {
                            continue;
                        }
                        supers.push(self.type_expr(t));
                    }
                },
                Rule::struct_body => {
                    has_body = true;
                    for m in c.clone().into_inner() {
                        if self.note(&m) {
                            continue;
                        }
                        match m.as_rule() {
                            Rule::field_member => members.push(StructMember::Field(self.field(m))),
                            Rule::deinit_member => {
                                if let Some(b) = self.first_child(&m) {
                                    members.push(StructMember::Deinit {
                                        span: self.span(&m),
                                        body: self.block(b),
                                    });
                                }
                            },
                            _ => {},
                        }
                    }
                },
                _ => {},
            }
        }
        StructDecl {
            span,
            name: name.unwrap_or_else(|| self.bad_ident(span)),
            generics,
            supers,
            members,
            has_body,
        }
    }

    fn field(&mut self, p: Pair<'_, Rule>) -> FieldDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut ty = Type::TypeKw(span);
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                // a declared field name may be a keyword (the reflection
                // record's `type` member); the wrapper's inner pair is
                // the identifier either way
                Rule::field_name => {
                    if let Some(i) = inner(&c).next() {
                        name = Some(self.ident(i));
                    }
                },
                Rule::ident => name = Some(self.ident(c)),
                Rule::type_expr => ty = self.type_expr(c),
                _ => {},
            }
        }
        FieldDecl {
            span,
            name: name.unwrap_or_else(|| self.bad_ident(span)),
            ty,
            doc: Vec::new(),
        }
    }

    fn conv_enum(&mut self, p: Pair<'_, Rule>) -> EnumDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut generics = Vec::new();
        let mut supers = Vec::new();
        let mut cases = Vec::new();
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::ident => name = Some(self.ident(c)),
                Rule::generics => generics = self.generics(c),
                Rule::super_list => {
                    for t in c.clone().into_inner() {
                        if self.note(&t) {
                            continue;
                        }
                        supers.push(self.type_expr(t));
                    }
                },
                Rule::enum_case => {
                    let cspan = self.span(&c);
                    let mut cname = None;
                    let mut payload = EnumPayload::None;
                    let mut default = None;
                    for cc in c.clone().into_inner() {
                        if self.note(&cc) {
                            continue;
                        }
                        match cc.as_rule() {
                            Rule::case_default => default = Some(self.span(&cc)),
                            Rule::ident => cname = Some(self.ident(cc)),
                            Rule::case_tuple => {
                                let mut types = Vec::new();
                                for t in cc.clone().into_inner() {
                                    if self.note(&t) {
                                        continue;
                                    }
                                    types.push(self.type_expr(t));
                                }
                                payload = EnumPayload::Tuple(types);
                            },
                            Rule::case_struct => {
                                let mut fields = Vec::new();
                                for f in cc.clone().into_inner() {
                                    if self.note(&f) {
                                        continue;
                                    }
                                    if f.as_rule() == Rule::field_member {
                                        fields.push(self.field(f));
                                    }
                                }
                                payload = EnumPayload::Struct(fields);
                            },
                            _ => {},
                        }
                    }
                    cases.push(EnumCase {
                        span: cspan,
                        name: cname.unwrap_or_else(|| self.bad_ident(cspan)),
                        payload,
                        default,
                    });
                },
                _ => {},
            }
        }
        EnumDecl {
            span,
            name: name.unwrap_or_else(|| self.bad_ident(span)),
            generics,
            supers,
            cases,
        }
    }

    fn conv_tag(&mut self, p: Pair<'_, Rule>) -> TagDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut payload = EnumPayload::None;
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::ident => name = Some(self.ident(c)),
                Rule::case_tuple => {
                    let mut types = Vec::new();
                    for t in c.clone().into_inner() {
                        if self.note(&t) {
                            continue;
                        }
                        types.push(self.type_expr(t));
                    }
                    payload = EnumPayload::Tuple(types);
                },
                Rule::case_struct => {
                    let mut fields = Vec::new();
                    for f in c.clone().into_inner() {
                        if self.note(&f) {
                            continue;
                        }
                        if f.as_rule() == Rule::field_member {
                            fields.push(self.field(f));
                        }
                    }
                    payload = EnumPayload::Struct(fields);
                },
                _ => {},
            }
        }
        TagDecl {
            span,
            name: name.unwrap_or_else(|| self.bad_ident(span)),
            payload,
        }
    }

    fn conv_type_alias(&mut self, p: Pair<'_, Rule>) -> TypeAliasDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut generics = Vec::new();
        let mut ty = Type::TypeKw(span);
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::ident => name = Some(self.ident(c)),
                Rule::generics => generics = self.generics(c),
                Rule::type_expr => ty = self.type_expr(c),
                _ => {},
            }
        }
        TypeAliasDecl {
            span,
            name: name.unwrap_or_else(|| self.bad_ident(span)),
            generics,
            ty,
        }
    }

    fn conv_trait(&mut self, p: Pair<'_, Rule>) -> TraitDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut generics = Vec::new();
        let mut supers = Vec::new();
        let mut members = Vec::new();
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::ident => name = Some(self.ident(c)),
                Rule::generics => generics = self.generics(c),
                Rule::super_list => {
                    for t in c.clone().into_inner() {
                        if self.note(&t) {
                            continue;
                        }
                        supers.push(self.type_expr(t));
                    }
                },
                Rule::member_list => {
                    for m in c.clone().into_inner() {
                        if self.note(&m) {
                            continue;
                        }
                        match m.as_rule() {
                            Rule::assoc_type => {
                                let mspan = self.span(&m);
                                let aname = self
                                    .child_matching(&m, |a| a.as_rule() == Rule::ident)
                                    .map(|a| self.ident(a));
                                members.push(TraitMember::AssocType {
                                    span: mspan,
                                    name: aname.unwrap_or_else(|| self.bad_ident(mspan)),
                                });
                            },
                            Rule::fn_item => {
                                members.push(TraitMember::Fn(Box::new(self.conv_fn(m, false))));
                            },
                            Rule::member_const => {
                                // Const-arrow members retire with fn-only
                                // declarations: members are `fn`
                                // declarations, bodiless in traits.
                                self.err(
                                    self.span(&m),
                                    ErrorCode::InvalidImplMember,
                                    "trait member",
                                    "trait members are `fn` declarations; spell the signature `fn \
                                     name(params) -> ret`",
                                );
                                members.push(TraitMember::Fn(Box::new(self.member_const_fn(m))));
                            },
                            _ => {},
                        }
                    }
                },
                _ => {},
            }
        }
        TraitDecl {
            span,
            name: name.unwrap_or_else(|| self.bad_ident(span)),
            generics,
            supers,
            members,
        }
    }

    /// Converts a const-arrow trait member into a [`FnDecl`]; reached only
    /// after its DS1010 retirement was recorded, so the tree stays total
    /// while the parse fails.
    fn member_const_fn(&mut self, p: Pair<'_, Rule>) -> FnDecl {
        let span = self.span(&p);
        let mut name = None;
        let mut fd = FnDecl {
            span,
            name: Ident {
                span,
                name: String::new(),
            },
            generics: Vec::new(),
            params: Vec::new(),
            ret: None,
            body: None,
            bind: None,
            doc: Vec::new(),
        };
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::ident => {
                    name = Some(self.ident(c));
                },
                Rule::lambda => {
                    if let Expr::Lambda {
                        generics,
                        params,
                        ret,
                        body,
                        ..
                    } = self.expr(c.clone())
                    {
                        fd.generics = generics;
                        fd.params = params;
                        fd.ret = ret;
                        fd.body = match *body {
                            Expr::Block(b) => Some(b),
                            other => Some(BlockExpr {
                                span: other.span(),
                                stmts: vec![Stmt {
                                    span: other.span(),
                                    kind: StmtKind::Expr(other),
                                    leading_trivia: Vec::new(),
                                    trailing_trivia: Vec::new(),
                                }],
                                trailing_trivia: Vec::new(),
                            }),
                        };
                    }
                },
                Rule::member_sig => {
                    for sc in c.clone().into_inner() {
                        if self.note(&sc) {
                            continue;
                        }
                        match sc.as_rule() {
                            Rule::params => fd.params = self.params(sc),
                            Rule::ret_ann => {
                                if let Some(t) = self.first_child(&sc) {
                                    fd.ret = Some(self.type_expr(t));
                                }
                            },
                            _ => {},
                        }
                    }
                },
                _ => {},
            }
        }
        fd.name = name.unwrap_or_else(|| self.bad_ident(span));
        fd
    }

    /// Converts an impl-body `fn` declaration. A `const`/`var` member
    /// (const-arrow included) retired with fn-only declarations: it
    /// records DS1010 and yields None — nothing is silently dropped.
    fn local_as_fn(&mut self, p: Pair<'_, Rule>) -> Option<FnDecl> {
        let local = self.conv_local(p);
        self.err(
            local.span,
            ErrorCode::InvalidImplMember,
            "impl member",
            "impl members are `fn` declarations; a `const`/`var` member is not a member form",
        );
        None
    }

    fn conv_impl(&mut self, p: Pair<'_, Rule>) -> ImplDecl {
        let span = self.span(&p);
        let mut generics = Vec::new();
        let mut trait_ref = None;
        let mut name = None;
        let mut target = Type::TypeKw(span);
        let mut fns = Vec::new();
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            match c.as_rule() {
                Rule::generics => generics = self.generics(c),
                Rule::impl_trait => {
                    let tspan = self.span(&c);
                    let mut path = None;
                    let mut args = Vec::new();
                    for tc in c.clone().into_inner() {
                        if self.note(&tc) {
                            continue;
                        }
                        match tc.as_rule() {
                            Rule::path => path = Some(self.conv_path(tc)),
                            Rule::type_args_bracket | Rule::type_args_angle => {
                                args = self.type_args(tc);
                            },
                            _ => {},
                        }
                    }
                    if let Some(path) = path {
                        trait_ref = Some(TypeRef {
                            span: tspan,
                            path,
                            args,
                        });
                    }
                },
                Rule::type_expr => target = self.type_expr(c),
                Rule::impl_name => {
                    name = self.first_child(&c).map(|i| self.ident(i));
                },
                Rule::impl_body => {
                    for f in c.clone().into_inner() {
                        if self.note(&f) {
                            continue;
                        }
                        match f.as_rule() {
                            Rule::fn_item => fns.push(self.conv_fn(f, false)),
                            // A `const`/`var` member is DS1010 (fn-only
                            // member declarations), never a silent drop.
                            Rule::local => {
                                if let Some(fd) = self.local_as_fn(f) {
                                    fns.push(fd);
                                }
                            },
                            _ => {},
                        }
                    }
                },
                _ => {},
            }
        }
        ImplDecl {
            span,
            generics,
            trait_ref,
            target,
            name,
            fns,
        }
    }

    // ===== paths, idents, type args =====

    fn ident(&mut self, p: Pair<'_, Rule>) -> Ident {
        Ident {
            span: self.span(&p),
            name: p.as_str().to_owned(),
        }
    }

    fn conv_path(&mut self, p: Pair<'_, Rule>) -> Path {
        // `path_atom` is a thin wrapper around `path` in primary position.
        let inner_pair = inner(&p).next();
        let p = match inner_pair {
            Some(inner_p) if p.as_rule() == Rule::path_atom => inner_p,
            _ => p,
        };
        let span = self.span(&p);
        let mut segments = Vec::new();
        for c in p.clone().into_inner() {
            if self.note(&c) {
                continue;
            }
            if c.as_rule() == Rule::ident {
                segments.push(self.ident(c));
            }
        }
        Path { span, segments }
    }

    fn type_args(&mut self, p: Pair<'_, Rule>) -> Vec<Type> {
        // `type_arg` is a silent wrapper: its children bubble up directly.
        let mut out = Vec::new();
        for t in p.clone().into_inner() {
            if self.note(&t) {
                continue;
            }
            match t.as_rule() {
                Rule::type_expr => out.push(self.type_expr(t)),
                Rule::string_lit | Rule::raw_hashed | Rule::raw_zero => {
                    out.push(self.foreign_name(t));
                },
                _ => {},
            }
        }
        out
    }

    /// A string-literal type argument names an opaque foreign type
    /// (`c["sqlite3"]`); interpolation holes are rejected.
    fn foreign_name(&mut self, lit: Pair<'_, Rule>) -> Type {
        let span = self.span(&lit);
        match lit.as_rule() {
            Rule::raw_hashed | Rule::raw_zero => {
                let Expr::RawStr { text, .. } = self.raw_str(lit) else {
                    return Type::Foreign {
                        span,
                        name: String::new(),
                    };
                };
                Type::Foreign { span, name: text }
            },
            _ => {
                let Expr::Str { parts, .. } = self.string_lit(lit) else {
                    return Type::Foreign {
                        span,
                        name: String::new(),
                    };
                };
                let mut name = String::new();
                for part in parts {
                    match part {
                        StrPart::Text { text, .. } => name.push_str(&text),
                        _ => self.err(
                            span,
                            ErrorCode::InvalidLiteral,
                            "foreign type name",
                            "interpolation is not allowed in a foreign type name",
                        ),
                    }
                }
                Type::Foreign { span, name }
            },
        }
    }
}

fn inner_or_invalid(ctx: &mut Ctx, p: &Pair<'_, Rule>) -> Expr {
    if let Some(c) = inner(p).next() {
        ctx.expr(c)
    } else {
        let span = ctx.span(p);
        ctx.invalid(span, "expression")
    }
}

fn is_operand_rule(p: &Pair<'_, Rule>) -> bool {
    !matches!(p.as_rule(), Rule::kw_is)
}

fn is_op_rule(p: &Pair<'_, Rule>) -> bool {
    matches!(
        p.as_rule(),
        Rule::cmp_op | Rule::shift_op | Rule::add_op | Rule::mul_op
    )
}

fn is_type_rule(p: &Pair<'_, Rule>) -> bool {
    matches!(
        p.as_rule(),
        Rule::type_expr
            | Rule::type_union
            | Rule::type_inter
            | Rule::type_diff
            | Rule::type_postfix
            | Rule::type_unary
            | Rule::path_type
            | Rule::tuple_type
            | Rule::fn_type
            | Rule::ptr_type
            | Rule::type_kw
    )
}

/// Splits `0xffu8` / `1000000i64` into digits and suffix, mirroring the
/// grammar's greedy digit matching (suffixes start at the first character
/// that cannot belong to the radix's digit set).
fn split_int_suffix(text: &str) -> (&str, &str) {
    let (radix, prefix_len) =
        if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            (16, text.len() - rest.len())
        } else if let Some(rest) = text.strip_prefix("0o").or_else(|| text.strip_prefix("0O")) {
            (8, text.len() - rest.len())
        } else if let Some(rest) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
            (2, text.len() - rest.len())
        } else {
            (10, 0)
        };
    let is_digit = |c: char| match radix {
        16 => c.is_ascii_hexdigit(),
        8 => ('0'..='7').contains(&c),
        2 => c == '0' || c == '1',
        _ => c.is_ascii_digit(),
    };
    let digits_end = text[prefix_len..]
        .find(|c: char| !is_digit(c))
        .map_or(text.len(), |i| prefix_len + i);
    (&text[..digits_end], &text[digits_end..])
}

fn split_float_suffix(text: &str) -> (&str, &str) {
    if let Some(digits) = text
        .strip_suffix("f32")
        .or_else(|| text.strip_suffix("f64"))
    {
        return (digits, &text[text.len() - 3..]);
    }
    (text, "")
}

enum Cooked {
    Char(char),
    /// A `\u{..}` escape whose hex names no Unicode scalar value.
    Invalid,
    Empty,
}

/// Cooks one escape or single-character token text into a `char`.
fn cook_escape(s: &str) -> Cooked {
    let simple = match s {
        "\\n" => Some('\n'),
        "\\t" => Some('\t'),
        "\\r" => Some('\r'),
        "\\0" => Some('\0'),
        "\\\\" => Some('\\'),
        "\\\"" => Some('"'),
        "\\$" => Some('$'),
        "\\'" => Some('\''),
        _ => None,
    };
    if let Some(c) = simple {
        return Cooked::Char(c);
    }
    if let Some(rest) = s.strip_prefix("\\u{").and_then(|r| r.strip_suffix('}')) {
        return match u32::from_str_radix(rest, 16).ok().and_then(char::from_u32) {
            Some(c) => Cooked::Char(c),
            None => Cooked::Invalid,
        };
    }
    if s.chars().count() == 1 {
        return Cooked::Char(s.chars().next().unwrap_or('\0'));
    }
    Cooked::Empty
}

/// One cooked byte-literal token.
enum CookedByte {
    /// The byte the token names: an escape reaches the full 0-255 range
    /// (`\u{..}` included), one raw char the ASCII bytes alone.
    Byte(u8),
    /// One raw non-ASCII char: the escape is the spelling for high bytes,
    /// so the raw form keeps refusing.
    NotAscii(char),
    /// A `\u{..}` escape naming a code point past 255.
    PastRange(u32),
    /// A `\u{..}` escape whose hex does not name a Unicode scalar value.
    Invalid,
    Empty,
}

/// Cooks one byte-literal token: the escapes reach every byte value
/// 0-255 (a `\u{..}` hex number up to 0xff), while one raw character
/// names an ASCII byte alone — the escape is the spelling for high
/// bytes, so a raw multi-byte char and a code point past 255 refuse.
fn cook_byte(s: &str) -> CookedByte {
    let simple = match s {
        "\\n" => Some(b'\n'),
        "\\t" => Some(b'\t'),
        "\\r" => Some(b'\r'),
        "\\0" => Some(0),
        "\\\\" => Some(b'\\'),
        "\\\"" => Some(b'"'),
        "\\$" => Some(b'$'),
        "\\'" => Some(b'\''),
        _ => None,
    };
    if let Some(b) = simple {
        return CookedByte::Byte(b);
    }
    if let Some(rest) = s.strip_prefix("\\u{").and_then(|r| r.strip_suffix('}')) {
        return match u32::from_str_radix(rest, 16) {
            Ok(value) if value <= 0xff => CookedByte::Byte(value as u8),
            Ok(value) => CookedByte::PastRange(value),
            // the grammar bounds the hex at six digits, so this arm is
            // totality alone
            Err(_) => CookedByte::Invalid,
        };
    }
    if s.chars().count() == 1 {
        return match s.chars().next() {
            Some(ch) if ch.is_ascii() => CookedByte::Byte(ch as u8),
            Some(ch) => CookedByte::NotAscii(ch),
            None => CookedByte::Empty,
        };
    }
    CookedByte::Empty
}

mod expr;
mod lit;
mod r#type;
