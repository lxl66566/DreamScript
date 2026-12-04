//! Folding ranges over the parse tree: the braced bodies, the braced
//! member lists, and the `##` separator sections an editor folds.

use ds_check::Package;
use ds_diag::{Files, Span};
use ds_parse::{
    Ast, BlockExpr, EnumCase, EnumDecl, EnumPayload, ImplDecl, Item, StructDecl, StructMember,
    TagDecl, TraitDecl, TraitMember,
};
use tower_lsp::lsp_types as lsp;

use crate::{
    convert::{self, Encoding},
    walk::{Visit, Walk},
};

/// The document's folding ranges, sorted by start line: a range answers
/// only where its start and end sit on different lines. The `##`
/// separator sections carry [`lsp::FoldingRangeKind::Region`]; every
/// other range folds a body or a member list.
pub(crate) fn ranges(
    files: &Files,
    ast: &Ast,
    package: &Package,
    enc: Encoding,
) -> Vec<lsp::FoldingRange> {
    let mut out = Vec::new();
    // The first block opens the file itself; each later block is the
    // section one `##` separator opens.
    for block in ast.blocks.iter().skip(1) {
        push(
            files,
            enc,
            block.span,
            Some(lsp::FoldingRangeKind::Region),
            &mut out,
        );
    }
    let mut folding = Folding {
        files,
        package,
        enc,
        out,
    };
    Walk::new(&mut folding).root(ast);
    let mut out = folding.out;
    out.sort_by_key(|range| (range.start_line, range.end_line));
    out.dedup_by_key(|range| (range.start_line, range.end_line));
    out
}

/// One foldable range, when it spans more than one line.
fn push(
    files: &Files,
    enc: Encoding,
    span: Span,
    kind: Option<lsp::FoldingRangeKind>,
    out: &mut Vec<lsp::FoldingRange>,
) {
    let range = convert::range(files, span, enc);
    if range.start.line >= range.end.line {
        return;
    }
    out.push(lsp::FoldingRange {
        start_line: range.start.line,
        end_line: range.end.line,
        start_character: None,
        end_character: None,
        kind,
        collapsed_text: None,
    });
}

/// The span one struct member covers.
fn struct_member_span(member: &StructMember) -> Span {
    match member {
        StructMember::Field(field) => field.span,
        StructMember::Deinit { span, .. } => *span,
    }
}

/// The span one trait member covers.
fn trait_member_span(member: &TraitMember) -> Span {
    match member {
        TraitMember::AssocType { span, .. } => *span,
        TraitMember::Fn(f) => f.span,
    }
}

/// The folding walk: a member list answers from the declaration's own
/// start line through its last member, so the header stays visible, and
/// every block body answers from its opening brace through its closing
/// brace.
struct Folding<'a> {
    files: &'a Files,
    package: &'a Package,
    enc: Encoding,
    out: Vec<lsp::FoldingRange>,
}

impl Folding<'_> {
    /// One declaration's braced member list, from the declaration's
    /// start line through the last member's end line.
    fn members(&mut self, head: Span, last: Option<Span>) {
        if let Some(last) = last {
            push(
                self.files,
                self.enc,
                Span::new(head.file, head.start, last.end),
                None,
                &mut self.out,
            );
        }
    }

    /// One braced body.
    fn body(&mut self, span: Span) {
        push(self.files, self.enc, span, None, &mut self.out);
    }
}

impl Visit for Folding<'_> {
    fn package(&self) -> &Package {
        self.package
    }

    fn enter_item(&mut self, item: &Item) -> bool {
        // A derive-synthesized item's spans lie inside the declaration it
        // was minted from, so its bodies would fold the same lines twice.
        !item.synthesized
    }

    fn at_block(&mut self, block: &BlockExpr) {
        self.body(block.span);
    }

    fn at_struct(&mut self, decl: &StructDecl) {
        if decl.has_body {
            self.members(decl.span, decl.members.last().map(struct_member_span));
        }
    }

    fn at_trait(&mut self, decl: &TraitDecl) {
        self.members(decl.span, decl.members.last().map(trait_member_span));
    }

    fn at_impl(&mut self, decl: &ImplDecl) {
        self.members(decl.span, decl.fns.last().map(|f| f.span));
    }

    fn at_enum(&mut self, decl: &EnumDecl) {
        self.members(decl.span, decl.cases.last().map(|case| case.span));
    }

    fn at_case(&mut self, case: &EnumCase) {
        if let EnumPayload::Struct(fields) = &case.payload {
            self.members(case.name.span, fields.last().map(|field| field.span));
        }
    }

    fn at_tag(&mut self, decl: &TagDecl) {
        if let EnumPayload::Struct(fields) = &decl.payload {
            self.members(decl.name.span, fields.last().map(|field| field.span));
        }
    }
}
