//! Item and declaration rendering: imports, bindings, functions, structs,
//! enums, tags, aliases, traits, impls.
//!
//! Canonical-form decisions taken here (see also the crate docs):
//! - named functions render as `fn name(params) -> ret { ... }`: trait/impl members are FnDecls,
//!   and a top-level `fn` converts onto the const-declaration node, whose converted shape (one
//!   immutable name bound to one block-bodied lambda) renders back as the fn spelling.
//! - generic application renders with square brackets (`list[int]`), never the angle form the
//!   parser tolerates.
//! - block-bodied members (struct/enum/trait/impl) render newline-separated without commas when
//!   multiline; match arms drop commas only where the grammar's newline separation allows
//!   (block-bodied followers).
//! - an attached member/field `///` doc run renders immediately above its member at the member's
//!   indent, and an enum case recovers its run from the item's deep trivia by the same rule (a bare
//!   or tuple case carries no parse-layer slot; the run above a case belongs to its case — the case
//!   site prints before the payload's field sites, so a field sharing the case's line drops the
//!   same claim). The run above a one-line member/field list attaches to every entry on the shared
//!   line, so a doc line another site already printed drops: each doc line prints exactly once. A
//!   tag payload field and a fn parameter also carry no parse-layer slot, and their print folds the
//!   field/parameter list onto the declaration's own line: the formatter recovers those runs by the
//!   same adjacency and opens the folded print so each run stays above its own field or parameter.
//!   Hoisting a run above the declaration would hand it to the nearest-run readers as the
//!   declaration's own doc. Every other interior comment keeps the item-trailing migration.

use ds_diag::Span;
use ds_parse::{
    Attribute, EnumCase, EnumDecl, EnumPayload, Expr, FieldDecl, FnDecl, Ident, ImplDecl,
    ImportDecl, Item, ItemKind, LocalDecl, Param, Pattern, PlatformDecl, StructDecl, StructMember,
    TagDecl, TraitDecl, TraitMember, Trivia, TriviaKind, Type, TypeAliasDecl, TypeParam, Vis,
};

use crate::{
    ctx::Ctx,
    expr::{push_indent, write_block, write_expr, write_local},
    ty::{write_generics, write_param, write_params, write_path, write_ty, write_type_ref},
};

/// The `///` run above an item's declaration when its attributes separate
/// the run from the item: the parse files it as deep trivia (the leading run
/// closes above the attributes), so the item's own head prints it, where it
/// stood, as the item's doc. No doc slot owns it — the member and field slots
/// see only runs inside the body, and the folded print has no site for one —
/// so without the recovery it migrates behind the closing brace or vanishes.
/// A run a blank line cut loose is not adjacent and stays deep trivia.
pub(crate) fn head_doc(ctx: &Ctx, item: &Item) -> Vec<Trivia> {
    if item.attrs.is_empty() {
        return Vec::new();
    }
    doc_run_above(ctx, &item.trailing_trivia, decl_start(&item.kind))
}

/// First source byte of the declaration itself, its attributes excluded.
fn decl_start(kind: &ItemKind) -> u32 {
    match kind {
        ItemKind::Import(d) => d.span,
        ItemKind::Local(l) => l.span,
        ItemKind::Fn(f) | ItemKind::ExternFn(f) => f.span,
        ItemKind::Struct(s) => s.span,
        ItemKind::Enum(e) => e.span,
        ItemKind::Tag(t) => t.span,
        ItemKind::TypeAlias(t) => t.span,
        ItemKind::Trait(t) => t.span,
        ItemKind::Impl(i) => i.span,
        ItemKind::Platform(p) => p.span,
    }
    .start
}

/// Renders one top-level item as one or more lines (no trailing newline);
/// attributes render as their own lines above the declaration, and the
/// [`head_doc`] run prints between the two.
pub(crate) fn write_item(
    ctx: &Ctx,
    out: &mut String,
    base: usize,
    item: &Item,
    case_docs: &[Vec<Trivia>],
    head_doc: &[Trivia],
    deep: &[Trivia],
) {
    for a in &item.attrs {
        push_indent(out, base);
        write_attr(out, a);
        out.push('\n');
    }
    push_doc(ctx, out, base, head_doc);
    push_indent(out, base);
    if let Some(vis) = &item.vis {
        write_vis(out, *vis);
        out.push(' ');
    }
    match &item.kind {
        ItemKind::Import(d) => write_import(ctx, out, base, d),
        ItemKind::Local(l) => {
            let docs = folded_fn(l)
                .map_or_else(Vec::new, |f| param_docs(ctx, deep, f.params, l.span.start));
            write_top_local(ctx, out, base, l, &docs);
        },
        ItemKind::Fn(f) | ItemKind::ExternFn(f) => {
            if matches!(item.kind, ItemKind::ExternFn(_)) {
                out.push_str("extern ");
                // the bind target's literal is re-quoted, the
                // platform declaration's own re-quote discipline
                if let Some(bind) = &f.bind {
                    out.push('"');
                    out.push_str(&bind.name);
                    out.push_str("\" ");
                }
            }
            write_fn(
                ctx,
                out,
                base,
                f,
                &param_docs(ctx, deep, &f.params, f.span.start),
            );
        },
        ItemKind::Struct(s) => write_struct(ctx, out, base, s),
        ItemKind::Enum(e) => write_enum(ctx, out, base, e, case_docs),
        ItemKind::Tag(t) => write_tag(ctx, out, base, t, &tag_field_docs(ctx, t, deep)),
        ItemKind::TypeAlias(t) => write_type_alias(ctx, out, t),
        ItemKind::Trait(t) => write_trait(ctx, out, base, t, deep),
        ItemKind::Impl(i) => write_impl(ctx, out, base, i, deep),
        ItemKind::Platform(d) => write_platform(out, d),
    }
}

/// One platform declaration: the name's literal is re-quoted, the
/// provides list comma-separated inside angle brackets.
fn write_platform(out: &mut String, d: &PlatformDecl) {
    out.push_str("platform \"");
    out.push_str(&d.name.name);
    out.push('"');
    if !d.provides.is_empty() {
        out.push_str(" provides <");
        for (i, cap) in d.provides.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&cap.name);
        }
        out.push('>');
    }
}

fn write_vis(out: &mut String, vis: Vis) {
    out.push_str(match vis {
        Vis::Pub(_) => "pub",
        Vis::PubPkg(_) => "pub(pkg)",
    });
}

/// A top-level binding: the converted `fn` shape — one immutable name,
/// no binding annotation, one block-bodied lambda — renders back as the
/// fn declaration it spells; every other binding keeps its
/// const/var form. The script entry's folded `main` never arrives: the
/// item routing renders its statements at top level (the script shape),
/// since the written `fn main` spelling would change what check and run
/// do.
fn write_top_local(ctx: &Ctx, out: &mut String, base: usize, l: &LocalDecl, docs: &[Vec<Trivia>]) {
    debug_assert!(
        !crate::is_folded_main(l),
        "the folded script entry renders through the script shape, not as a written fn"
    );
    if let Some(f) = folded_fn(l) {
        out.push_str("fn ");
        out.push_str(&f.name.name);
        write_generics(ctx, out, f.generics);
        write_signature_params(ctx, out, base, f.params, docs);
        if let Some(ret) = f.ret {
            out.push_str(" -> ");
            write_ty(ctx, out, ret);
        }
        out.push(' ');
        if let Expr::Block(b) = f.body {
            write_block(ctx, out, base, b);
        } else {
            write_expr(ctx, out, base, f.body);
        }
        return;
    }
    write_local(ctx, out, base, l);
}

/// The parts of the arrow-less lambda a top-level binding renders as a
/// written `fn` declaration: one immutable name, no binding annotation.
struct FoldedFn<'a> {
    name: &'a Ident,
    generics: &'a [TypeParam],
    params: &'a [Param],
    ret: Option<&'a Type>,
    body: &'a Expr,
}

/// The fn spelling a top-level binding carries, when it carries one.
fn folded_fn(l: &LocalDecl) -> Option<FoldedFn<'_>> {
    if let (
        Pattern::Binding { name, .. },
        false,
        None,
        Expr::Lambda {
            generics,
            params,
            ret,
            arrow: false,
            body,
            ..
        },
    ) = (&l.pat, l.mutable, &l.ty, &l.init)
    {
        Some(FoldedFn {
            name,
            generics,
            params,
            ret: ret.as_ref(),
            body,
        })
    } else {
        None
    }
}

fn write_attr(out: &mut String, a: &Attribute) {
    out.push_str("#[");
    out.push_str(&a.name.name);
    if !a.args.is_empty() {
        out.push('(');
        for (i, p) in a.args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_path(out, p);
        }
        out.push(')');
    }
    out.push(']');
}

fn write_import(ctx: &Ctx, out: &mut String, base: usize, d: &ImportDecl) {
    out.push_str("import ");
    if d.path.at_sign {
        out.push('@');
    }
    for (i, seg) in d.path.segments.iter().enumerate() {
        if i > 0 {
            out.push('/');
        }
        out.push_str(&seg.name);
    }
    if !d.select.is_empty() {
        out.push_str(" (");
        for (i, s) in d.select.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&s.name.name);
            if let Some(a) = &s.alias {
                out.push_str(" as ");
                out.push_str(&a.name);
            }
        }
        out.push(')');
    }
    if let Some(a) = &d.alias {
        out.push_str(" as ");
        out.push_str(&a.name);
    }
    if let Some(cond) = &d.cond {
        out.push_str(" if ");
        write_expr(ctx, out, base, cond);
    }
}

pub(crate) fn write_fn(ctx: &Ctx, out: &mut String, base: usize, f: &FnDecl, docs: &[Vec<Trivia>]) {
    out.push_str("fn ");
    out.push_str(&f.name.name);
    write_generics(ctx, out, &f.generics);
    write_signature_params(ctx, out, base, &f.params, docs);
    if let Some(ret) = &f.ret {
        out.push_str(" -> ");
        write_ty(ctx, out, ret);
    }
    if let Some(body) = &f.body {
        out.push(' ');
        write_block(ctx, out, base, body);
    }
}

/// A fn's parameter list: inline when no parameter carries a doc run; opened
/// with each recovered run above its own parameter when one does. The run
/// documents the parameter it stood above, never the declaration above the
/// parentheses.
fn write_signature_params(
    ctx: &Ctx,
    out: &mut String,
    base: usize,
    params: &[Param],
    docs: &[Vec<Trivia>],
) {
    if docs.iter().all(Vec::is_empty) {
        write_params(ctx, out, params);
        return;
    }
    out.push_str("(\n");
    for (i, (p, doc)) in params.iter().zip(docs).enumerate() {
        push_doc(ctx, out, base + 1, doc);
        push_indent(out, base + 1);
        write_param(ctx, out, p);
        if i + 1 < params.len() {
            out.push(',');
        }
        out.push('\n');
    }
    push_indent(out, base);
    out.push(')');
}

fn write_struct(ctx: &Ctx, out: &mut String, base: usize, s: &StructDecl) {
    out.push_str("struct ");
    out.push_str(&s.name.name);
    write_generics(ctx, out, &s.generics);
    write_supers(ctx, out, &s.supers);
    if !s.has_body {
        return;
    }
    if s.members.is_empty() {
        out.push_str(" {}");
        return;
    }
    if ctx.one_line(s.span) {
        out.push_str(" { ");
        for (i, m) in s.members.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_struct_member(ctx, out, base, m);
        }
        out.push_str(" }");
    } else {
        out.push_str(" {\n");
        for m in &s.members {
            if let StructMember::Field(f) = m {
                push_doc(ctx, out, base + 1, &f.doc);
            }
            push_indent(out, base + 1);
            write_struct_member(ctx, out, base + 1, m);
            out.push('\n');
        }
        push_indent(out, base);
        out.push('}');
    }
}

/// One attached member/field doc run, printed where it stood: each line
/// verbatim at the member's own indent, immediately above the member.
/// The run above a one-line member/field list attaches to every entry on
/// the shared line, so a line another site already printed drops here —
/// each doc line prints exactly once.
fn push_doc(ctx: &Ctx, out: &mut String, indent: usize, doc: &[Trivia]) {
    for t in doc {
        if !ctx.claim_doc(t.span) {
            continue;
        }
        push_indent(out, indent);
        ctx.push_verbatim(out, t.span);
        out.push('\n');
    }
}

/// Whether `span` is a trivia of an attached member/field doc run in the
/// item: the trivia the item's trailing migration must skip, because the
/// member sites above print them at their members instead.
pub(crate) fn is_member_doc(kind: &ItemKind, span: Span) -> bool {
    let hit = |doc: &[Trivia]| doc.iter().any(|t| t.span == span);
    match kind {
        ItemKind::Trait(t) => t.members.iter().any(|m| match m {
            TraitMember::Fn(f) => hit(&f.doc),
            TraitMember::AssocType { .. } => false,
        }),
        ItemKind::Impl(i) => i.fns.iter().any(|f| hit(&f.doc)),
        ItemKind::Struct(s) => s.members.iter().any(|m| match m {
            StructMember::Field(f) => hit(&f.doc),
            StructMember::Deinit { .. } => false,
        }),
        ItemKind::Enum(e) => e.cases.iter().any(|c| match &c.payload {
            EnumPayload::Struct(fields) => fields.iter().any(|f| hit(&f.doc)),
            _ => false,
        }),
        _ => false,
    }
}

/// The recovered `///` doc runs for an enum's cases: the run that prints
/// immediately above its case, recovered from the item's deep trivia by
/// the parse layer's own member rule — the contiguous own-line `///` lines
/// ending directly above the case. A bare or tuple case carries no
/// parse-layer doc slot, so the recovery is its only home; a struct
/// payload's field slots claim only runs above the fields' own lines, so
/// the run above the case is the case's in every payload shape — when a
/// field shares the case's line, its slot claims the same run anyway, but
/// the case site prints first and the duplicate drops. A `#[default]`
/// attribute on a line of its own leaves the case name below it, so the run
/// above the attribute and the run between the attribute and the name are
/// both the case's, in source order. One entry per case, in case order; the
/// tail migration skips exactly these trivia.
pub(crate) fn enum_case_docs(ctx: &Ctx, e: &EnumDecl, deep: &[Trivia]) -> Vec<Vec<Trivia>> {
    let mut docs = Vec::with_capacity(e.cases.len());
    for c in &e.cases {
        let mut run = Vec::new();
        // The attribute's own line is a window of its own; a `#[default]`
        // sharing the name's line has no room for a run between the two.
        if c.default
            .is_some_and(|d| ctx.newline_between(d.end, c.name.span.start))
        {
            run = doc_run_above(ctx, deep, c.span.start);
        }
        run.extend(doc_run_above(ctx, deep, c.name.span.start));
        docs.push(run);
    }
    docs
}

/// The contiguous own-line `///` lines ending directly above `anchor`. The
/// pool holds only the trivia ending before the anchor; comments below it
/// own nothing below them.
fn doc_run_above(ctx: &Ctx, deep: &[Trivia], anchor: u32) -> Vec<Trivia> {
    doc_run_after(ctx, deep, anchor, 0)
}

/// [`doc_run_above`] restricted to lines below `floor`: a recovered run must
/// sit inside the declaration's own body. A run on the declaration's line or
/// above it belongs to whatever precedes the declaration — hoisting it into a
/// member site would duplicate the declaration's own doc.
fn doc_run_after(ctx: &Ctx, deep: &[Trivia], anchor: u32, floor: u32) -> Vec<Trivia> {
    let above = deep.partition_point(|t| t.span.end <= anchor);
    let mut below = ctx.line_of(anchor);
    let mut run = Vec::new();
    for t in deep[..above].iter().rev() {
        if ctx.line_of(t.span.end) <= floor {
            break;
        }
        if !is_doc_line(ctx, t) || !starts_own_line(ctx, t) || ctx.line_of(t.span.end) + 1 != below
        {
            break;
        }
        run.push(*t);
        below = ctx.line_of(t.span.end);
    }
    run.reverse();
    run
}

/// Whether a trivia is a doc line: `///` followed by the line's end or a
/// non-slash, the parse layer's spelling, so the recovery claims exactly
/// the runs the parse layer's slots would.
fn is_doc_line(ctx: &Ctx, t: &Trivia) -> bool {
    t.kind == TriviaKind::Line && {
        let text = &ctx.src()[t.span.start as usize..];
        text.starts_with("///") && !text[3..].starts_with('/')
    }
}

/// Whether a trivia is the first non-whitespace text of its source line.
fn starts_own_line(ctx: &Ctx, t: &Trivia) -> bool {
    let src = ctx.src();
    let line_start = src[..t.span.start as usize]
        .rfind('\n')
        .map_or(0, |i| i + 1);
    src[line_start..t.span.start as usize].trim().is_empty()
}

/// The recovered `///` runs for a tag's struct-payload fields, one per field
/// in field order. A doc-carrying payload opens so each run prints above its
/// own field; a docless payload folds onto the tag line. A tuple payload
/// carries no field doc.
fn tag_field_docs(ctx: &Ctx, t: &TagDecl, deep: &[Trivia]) -> Vec<Vec<Trivia>> {
    let floor = ctx.line_of(t.span.start);
    match &t.payload {
        EnumPayload::Struct(fields) => fields
            .iter()
            .map(|f| doc_run_after(ctx, deep, f.span.start, floor))
            .collect(),
        EnumPayload::None | EnumPayload::Tuple(_) => Vec::new(),
    }
}

/// The recovered `///` runs for a fn's parameters, one per parameter in
/// parameter order. A doc-carrying parameter list opens so each run prints
/// above its own parameter; a docless list stays folded. The run must sit
/// below the declaration's own line, or it is the declaration's doc.
fn param_docs(ctx: &Ctx, deep: &[Trivia], params: &[Param], decl_start: u32) -> Vec<Vec<Trivia>> {
    let floor = ctx.line_of(decl_start);
    params
        .iter()
        .map(|p| doc_run_after(ctx, deep, p.span.start, floor))
        .collect()
}

/// The parameter list a declaration spells with a folded print: a written
/// `fn` (the converted top-level binding, an extern, or a trait/impl
/// member).
fn folded_params(kind: &ItemKind) -> Option<&[Param]> {
    match kind {
        ItemKind::Local(l) => folded_fn(l).map(|f| f.params),
        ItemKind::Fn(f) | ItemKind::ExternFn(f) => Some(&f.params),
        _ => None,
    }
}

/// Every recovered run's span: these runs print above their own field or
/// parameter when the print opens, so the item's deep-trivia migration skips
/// them.
pub(crate) fn recovered_doc_spans(ctx: &Ctx, item: &Item, deep: &[Trivia]) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut add = |runs: Vec<Vec<Trivia>>| {
        for run in runs {
            spans.extend(run.iter().map(|t| t.span));
        }
    };
    match &item.kind {
        ItemKind::Tag(t) => add(tag_field_docs(ctx, t, deep)),
        ItemKind::Trait(t) => {
            for m in &t.members {
                if let TraitMember::Fn(f) = m {
                    add(param_docs(ctx, deep, &f.params, f.span.start));
                }
            }
        },
        ItemKind::Impl(i) => {
            for f in &i.fns {
                add(param_docs(ctx, deep, &f.params, f.span.start));
            }
        },
        _ => {
            if let Some(params) = folded_params(&item.kind) {
                add(param_docs(ctx, deep, params, decl_start(&item.kind)));
            }
        },
    }
    spans
}

fn write_struct_member(ctx: &Ctx, out: &mut String, base: usize, m: &StructMember) {
    match m {
        StructMember::Field(f) => write_field(ctx, out, f),
        StructMember::Deinit { body, .. } => {
            out.push_str("deinit ");
            write_block(ctx, out, base, body);
        },
    }
}

fn write_field(ctx: &Ctx, out: &mut String, f: &FieldDecl) {
    out.push_str(&f.name.name);
    out.push_str(": ");
    write_ty(ctx, out, &f.ty);
}

fn write_supers(ctx: &Ctx, out: &mut String, supers: &[Type]) {
    if supers.is_empty() {
        return;
    }
    out.push_str(": ");
    for (i, t) in supers.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write_ty(ctx, out, t);
    }
}

fn write_enum(ctx: &Ctx, out: &mut String, base: usize, e: &EnumDecl, case_docs: &[Vec<Trivia>]) {
    out.push_str("enum ");
    out.push_str(&e.name.name);
    write_generics(ctx, out, &e.generics);
    write_supers(ctx, out, &e.supers);
    if e.cases.is_empty() {
        out.push_str(" {}");
        return;
    }
    if ctx.one_line(e.span) {
        out.push_str(" { ");
        for (i, c) in e.cases.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_enum_case(ctx, out, base, c);
        }
        out.push_str(" }");
    } else {
        out.push_str(" {\n");
        for (c, doc) in e.cases.iter().zip(case_docs) {
            push_doc(ctx, out, base + 1, doc);
            push_indent(out, base + 1);
            write_enum_case(ctx, out, base + 1, c);
            out.push('\n');
        }
        push_indent(out, base);
        out.push('}');
    }
}

fn write_enum_case(ctx: &Ctx, out: &mut String, base: usize, c: &EnumCase) {
    if let Some(span) = c.default {
        out.push_str("#[default]");
        if ctx.one_line(span) {
            out.push(' ');
        } else {
            out.push('\n');
            push_indent(out, base);
        }
    }
    out.push_str(&c.name.name);
    match &c.payload {
        EnumPayload::None => {},
        EnumPayload::Tuple(types) => {
            out.push('(');
            for (i, t) in types.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_ty(ctx, out, t);
            }
            out.push(')');
        },
        // Struct payloads are comma-only in the grammar (no decl_sep), so a
        // multiline payload keeps its commas.
        EnumPayload::Struct(fields) => {
            if ctx.one_line(c.span) {
                out.push_str(" { ");
                for (i, f) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_field(ctx, out, f);
                }
                out.push_str(" }");
            } else {
                out.push_str(" {\n");
                for (i, f) in fields.iter().enumerate() {
                    push_doc(ctx, out, base + 1, &f.doc);
                    push_indent(out, base + 1);
                    write_field(ctx, out, f);
                    if i + 1 < fields.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, base);
                out.push('}');
            }
        },
    }
}

fn write_tag(ctx: &Ctx, out: &mut String, base: usize, t: &TagDecl, field_docs: &[Vec<Trivia>]) {
    out.push_str("tag ");
    out.push_str(&t.name.name);
    match &t.payload {
        EnumPayload::None => {},
        EnumPayload::Tuple(types) => {
            out.push('(');
            for (i, ty) in types.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_ty(ctx, out, ty);
            }
            out.push(')');
        },
        // The payload folds onto the tag line unless a field carries a doc
        // run: a folded print has no field site, and hoisting the run above
        // the tag line would make it the tag's own doc. The opened form keeps
        // each run above its field, the shape structs print. Payload fields
        // are comma-only in the grammar, so the opened form keeps commas.
        EnumPayload::Struct(fields) => {
            if field_docs.iter().any(|run| !run.is_empty()) {
                out.push_str(" {\n");
                for (i, (f, doc)) in fields.iter().zip(field_docs).enumerate() {
                    push_doc(ctx, out, base + 1, doc);
                    push_indent(out, base + 1);
                    write_field(ctx, out, f);
                    if i + 1 < fields.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, base);
                out.push('}');
            } else {
                out.push_str(" { ");
                for (i, f) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_field(ctx, out, f);
                }
                out.push_str(" }");
            }
        },
    }
}

fn write_type_alias(ctx: &Ctx, out: &mut String, t: &TypeAliasDecl) {
    out.push_str("type ");
    out.push_str(&t.name.name);
    write_generics(ctx, out, &t.generics);
    out.push_str(" = ");
    write_ty(ctx, out, &t.ty);
}

fn write_trait(ctx: &Ctx, out: &mut String, base: usize, t: &TraitDecl, deep: &[Trivia]) {
    out.push_str("trait ");
    out.push_str(&t.name.name);
    write_generics(ctx, out, &t.generics);
    write_supers(ctx, out, &t.supers);
    if t.members.is_empty() {
        out.push_str(" {}");
        return;
    }
    // member_list is newline-separated; more than one member can never be
    // inline, so only the single-member case could match one_line.
    if ctx.one_line(t.span) && t.members.len() == 1 {
        out.push_str(" { ");
        write_trait_member(ctx, out, base + 1, &t.members[0], &[]);
        out.push_str(" }");
    } else {
        out.push_str(" {\n");
        for m in &t.members {
            let docs = match m {
                TraitMember::Fn(f) => {
                    push_doc(ctx, out, base + 1, &f.doc);
                    param_docs(ctx, deep, &f.params, f.span.start)
                },
                TraitMember::AssocType { .. } => Vec::new(),
            };
            push_indent(out, base + 1);
            write_trait_member(ctx, out, base + 1, m, &docs);
            out.push('\n');
        }
        push_indent(out, base);
        out.push('}');
    }
}

fn write_trait_member(
    ctx: &Ctx,
    out: &mut String,
    base: usize,
    m: &TraitMember,
    docs: &[Vec<Trivia>],
) {
    match m {
        TraitMember::AssocType { name, .. } => {
            out.push_str("type ");
            out.push_str(&name.name);
        },
        TraitMember::Fn(f) => write_fn(ctx, out, base, f, docs),
    }
}

fn write_impl(ctx: &Ctx, out: &mut String, base: usize, i: &ImplDecl, deep: &[Trivia]) {
    out.push_str("impl");
    write_generics(ctx, out, &i.generics);
    out.push(' ');
    if let Some(tr) = &i.trait_ref {
        write_type_ref(ctx, out, tr);
        out.push_str(" for ");
    }
    write_ty(ctx, out, &i.target);
    if let Some(name) = &i.name {
        out.push_str(" as ");
        out.push_str(&name.name);
    }
    if i.fns.is_empty() {
        out.push_str(" {}");
        return;
    }
    if ctx.one_line(i.span) && i.fns.len() == 1 {
        out.push_str(" { ");
        write_fn(ctx, out, base + 1, &i.fns[0], &[]);
        out.push_str(" }");
    } else {
        out.push_str(" {\n");
        for f in &i.fns {
            push_doc(ctx, out, base + 1, &f.doc);
            push_indent(out, base + 1);
            write_fn(
                ctx,
                out,
                base + 1,
                f,
                &param_docs(ctx, deep, &f.params, f.span.start),
            );
            out.push('\n');
        }
        push_indent(out, base);
        out.push('}');
    }
}
