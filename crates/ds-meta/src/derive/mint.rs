//! The AST-minting vocabulary every derive family shares: the span
//! allocator (`Mint`), the impl/member/parameter skeletons, and the
//! expression and statement builders a synthesized body composes.

use super::*;

/// Allocates the synthesized nodes' spans inside the attributed item's
/// own byte range. The declaration carries no expressions, but its
/// written types record name uses of their own (a field type's
/// `int`, a `list[t]` head), so the mint skips the declaration's
/// written identifier and type spans: a minted span colliding with a
/// written use would key two resolutions into one span. Distinct
/// slices keep the checker's span-keyed tables (name uses, expression
/// types, trait calls, binder facts, member fns' solved returns)
/// collision-free. The item's span and its attributes' spans are
/// skipped too: the synthesized impl carries its attribute's span as
/// its own item span and the `show` family's receiver keeps that same
/// span, while an attribute records no name use of its own. A pass
/// spends one span per byte; a spent pass is followed by one over
/// one-byte-longer spans, so the budget grows with the square of the
/// item's length while every synthesized node — the member fn
/// declarations included — mints only a few spans per part (the
/// `from_json` walk's few dozen against a part's few bytes), leaving
/// the budget better than two spans per span spent on every reachable
/// declaration: the wrap never runs out, its cycle start-over degrading
/// a diagnostic's span only.
pub(super) struct Mint<'a> {
    pub(super) file: ds_diag::FileId,
    pub(super) start: u32,
    pub(super) next: u32,
    pub(super) end: u32,
    pub(super) len: u32,
    /// The file's claim ledger, shared with every sibling mint of the
    /// same tree.
    pub(super) claims: &'a mut Claims,
}

/// One file's claim ledger, shared by every family's mint of the tree:
/// a byte is claimed at most once file-wide, and the minted-span space
/// and the presenting space stay disjoint at containment granularity —
/// a minted span never contains a presenting claim's byte and a
/// presenting claim never sits inside a minted span — so a diagnostic
/// labeling a presented dispatch can never read as speaking about a
/// synthesized node whose minted span covers the byte (the checker's
/// already-reported suppression works at containment granularity, the
/// exact-span tables at equality).
#[derive(Default, Clone)]
pub(super) struct Claims {
    /// The item's span, its attributes' spans, and the declaration's
    /// written identifier and type spans — the anchor and the uses no
    /// mint may repeat — plus every spent minted span and every
    /// presenting claim, this item's and a sibling family's. A
    /// presenting claim may reach outside the minting item's own range
    /// (a union default inlines the annotated enum's payload fields,
    /// whose written extents belong to the enum's item), so byte
    /// uniqueness holds only file-wide.
    forbidden: std::collections::HashSet<Span>,
    /// The presenting claims' bytes: the mint never allocates a span
    /// covering one.
    presented: std::collections::BTreeSet<u32>,
    /// Every spent minted span: a presentation never claims a byte
    /// inside one.
    minted: Vec<Span>,
}

impl Claims {
    fn is_presented_free(&self, span: Span) -> bool {
        self.presented.range(span.start..span.end).next().is_none()
    }

    fn is_minted_free(&self, at: u32, file: ds_diag::FileId) -> bool {
        self.minted
            .iter()
            .all(|s| s.file != file || at < s.start || at >= s.end)
    }
}

impl<'a> Mint<'a> {
    pub(super) fn new(item: &Item, claims: &'a mut Claims) -> Self {
        claims.forbidden.insert(item.span);
        for attr in &item.attrs {
            claims.forbidden.insert(attr.span);
        }
        written_spans(item, &mut claims.forbidden);
        Self {
            file: item.span.file,
            start: item.span.start,
            next: item.span.start,
            end: item.span.end.saturating_sub(1),
            len: 1,
            claims,
        }
    }

    pub(super) fn span(&mut self) -> Span {
        // Every candidate is a subspan of `[start, end)` (one pass per
        // length), so the space holds at most `range*(range+1)/2` spans; a
        // search that exhausts it means `forbidden` covers the whole item
        // (a length-1 declaration, unreachable from real derives). The
        // fallback spends the item's first byte, colliding with a written
        // span -- the degradation the header names -- rather than looping.
        // The set is the file's shared claim set, so a sibling item's
        // presenting claim inside this range skips the same way.
        let span_budget = u64::from(self.end.saturating_sub(self.start));
        let candidates = span_budget * (span_budget + 1) / 2 + 1;
        for _ in 0..candidates {
            let range = self.end.saturating_sub(self.start);
            if self.len > range || self.next + self.len > self.end {
                self.next = self.start;
                self.len = if self.len >= range { 1 } else { self.len + 1 };
            }
            let span = Span::new(self.file, self.next, self.next + self.len);
            self.next += 1;
            if !self.claims.forbidden.contains(&span)
                // A minted span never covers a presenting claim's byte:
                // the checker's already-reported suppression reads a
                // reported label inside a node's span as speaking about
                // that node's spelling, and a presented dispatch's label
                // is about the dispatch, not a synthesized type whose
                // minted bytes merely cover the claim.
                && self.claims.is_presented_free(span)
            {
                self.claims.forbidden.insert(span);
                self.claims.minted.push(span);
                return span;
            }
        }
        Span::new(self.file, self.start, self.start + 1)
    }
}

/// The assembled impl item:
/// `impl <trait> for <target> { fn <member> ... }`.
pub(super) fn impl_item(
    attr: &Attribute,
    name: &Ident,
    generics: &[TypeParam],
    member: Member,
    body: Vec<Stmt>,
    mint: &mut Mint<'_>,
) -> Item {
    let span = attr.span;
    // A generic declaration derives per instantiation: the impl declares
    // the same parameters with the trait added to whatever bound the
    // declaration wrote, and the target applies them in order. The
    // written bound rides the structure-only minted copy — resolution
    // records name uses by span, and the written declaration already
    // used the original's. An inherent member carries no trait to add,
    // so its parameters pass through plainly — the target still applies
    // them.
    let impl_generics: Vec<TypeParam> = match member.trait_name {
        Some(trait_name) => generics
            .iter()
            .map(|p| {
                let bound = match &p.bound {
                    Some(written) => Some(Type::Intersect {
                        span: p.span,
                        left: Box::new(minted_type(written, mint)),
                        right: Box::new(trait_type(mint, trait_name)),
                    }),
                    None => Some(trait_type(mint, trait_name)),
                };
                TypeParam {
                    span: p.span,
                    name: p.name.clone(),
                    bound,
                }
            })
            .collect(),
        None => generics.to_vec(),
    };
    // The target is a name use, so it mints its own span: two families
    // expanding one item each synthesize an impl, and the declaration's
    // own name span cannot serve both targets' use records. The applied
    // arguments mint their own spans for the same reason — a generic
    // declaration's written parameter span already carries the
    // declaration's own use, so one shared span would key two impls'
    // resolutions into one use record.
    let target_span = mint.span();
    let target = Type::Path {
        span: target_span,
        path: Path {
            span: target_span,
            segments: vec![Ident {
                span: target_span,
                name: name.name.clone(),
            }],
        },
        args: generics
            .iter()
            .map(|p| name_type(mint, &p.name.name))
            .collect(),
        delim: Delim::Bracket,
    };
    // The trait reference is a name use, so it mints its own span; an
    // inherent member's impl carries none.
    let trait_ref = member.trait_name.map(|trait_name| {
        let trait_ident = Ident {
            span: mint.span(),
            name: trait_name.to_owned(),
        };
        TypeRef {
            span: trait_ident.span,
            path: Path {
                span: trait_ident.span,
                segments: vec![trait_ident],
            },
            args: member
                .trait_args
                .iter()
                .map(|arg| name_type(mint, arg))
                .collect(),
        }
    });
    // The member fn declaration mints one span for the declaration, the
    // fn name, and the body: two families expanding one attribute each
    // synthesize a member fn, the trait-member match is by name, and the
    // solved returns ride the span-keyed impl table — the attribute's
    // shared span would keep only the later family's return.
    let fn_span = mint.span();
    let fn_decl = FnDecl {
        span: fn_span,
        name: Ident {
            span: fn_span,
            name: member.fn_name.clone(),
        },
        generics: Vec::new(),
        params: member.params,
        ret: Some(member.ret),
        body: Some(BlockExpr {
            span: fn_span,
            stmts: body,
            trailing_trivia: Vec::new(),
        }),
        bind: None,
        doc: Vec::new(),
    };
    Item {
        span,
        attrs: Vec::new(),
        vis: None,
        // The minted span rides the attributed declaration's bytes, so
        // the synthesized mark keeps position queries out of it.
        synthesized: true,
        kind: ItemKind::Impl(ImplDecl {
            span,
            generics: impl_generics,
            trait_ref,
            target,
            name: None,
            fns: vec![fn_decl],
        }),
        leading_trivia: Vec::new(),
        doc: Vec::new(),
        trailing_trivia: Vec::new(),
    }
}

/// The synthesized impl's member: the trait it implements, the fn's
/// name, its parameters (the receiver first, spelled as its trait
/// member spells it), and its return type.
pub(super) struct Member {
    /// The trait the synthesized impl implements; `None` is the
    /// receiverless inherent member (`default`), whose impl carries no
    /// trait reference.
    pub(super) trait_name: Option<&'static str>,
    /// The trait's applied arguments (the codec face's `encodes[d]`
    /// carries the driver's document type); the bare families carry
    /// none.
    pub(super) trait_args: Vec<String>,
    pub(super) fn_name: String,
    pub(super) params: Vec<Param>,
    pub(super) ret: Type,
}

/// The receiver parameter, a declaration keeping the attribute's span.
pub(super) fn self_param(span: Span) -> Param {
    Param {
        span,
        mode: ParamMode::Borrow,
        name: Ident {
            span,
            name: "self".to_owned(),
        },
        ty: None,
        default: None,
    }
}

/// A one-name written type at fresh minted spans: a name use, so the
/// type, the path, and the identifier each mint their own.
pub(super) fn name_type(mint: &mut Mint<'_>, name: &str) -> Type {
    let span = mint.span();
    let path = Path {
        span: mint.span(),
        segments: vec![Ident {
            span: mint.span(),
            name: name.to_owned(),
        }],
    };
    Type::Path {
        span,
        path,
        args: Vec::new(),
        delim: Delim::Bracket,
    }
}

/// One synthesized statement over an expression, the span shared.
pub(super) fn expr_stmt(expr: Expr) -> Stmt {
    Stmt {
        span: expr.span(),
        kind: StmtKind::Expr(expr),
        leading_trivia: Vec::new(),
        trailing_trivia: Vec::new(),
    }
}

/// A binding statement at minted spans.
pub(super) fn local(mint: &mut Mint<'_>, name: &str, init: Expr, mutable: bool) -> Stmt {
    let span = mint.span();
    Stmt {
        span,
        kind: StmtKind::Local(LocalDecl {
            span,
            mutable,
            pat: Pattern::Binding {
                span,
                name: Ident {
                    span,
                    name: name.to_owned(),
                },
            },
            ty: None,
            init,
        }),
        leading_trivia: Vec::new(),
        trailing_trivia: Vec::new(),
    }
}

/// A typed mutable binding statement at minted spans: the var's slot
/// span is sized by its declared type, so a union-typed var stores
/// whichever member a later assignment widens into it.
pub(super) fn local_typed(mint: &mut Mint<'_>, name: &str, ty: Type, init: Expr) -> Stmt {
    let span = mint.span();
    Stmt {
        span,
        kind: StmtKind::Local(LocalDecl {
            span,
            mutable: true,
            pat: Pattern::Binding {
                span,
                name: Ident {
                    span,
                    name: name.to_owned(),
                },
            },
            ty: Some(ty),
            init,
        }),
        leading_trivia: Vec::new(),
        trailing_trivia: Vec::new(),
    }
}

/// `name = value` at minted spans.
pub(super) fn assign(mint: &mut Mint<'_>, name: &str, value: Expr) -> Stmt {
    expr_stmt(Expr::Assign {
        span: mint.span(),
        op: AssignOp::Plain,
        left: Box::new(path_expr(name, mint.span())),
        right: Box::new(value),
    })
}

/// `name += 1` at minted spans.
pub(super) fn assign_add(mint: &mut Mint<'_>, name: &str) -> Stmt {
    expr_stmt(Expr::Assign {
        span: mint.span(),
        op: AssignOp::Add,
        left: Box::new(path_expr(name, mint.span())),
        right: Box::new(int_answer(mint, "1")),
    })
}

/// A block expression over one value statement.
pub(super) fn block_of(mint: &mut Mint<'_>, value: Expr) -> BlockExpr {
    BlockExpr {
        span: mint.span(),
        stmts: vec![expr_stmt(value)],
        trailing_trivia: Vec::new(),
    }
}

/// A minted one-segment path over a declaration name, the path and its
/// identifier sharing one span (resolution records the name use at the
/// identifier's span and lowering looks it up by the path's).
pub(super) fn minted_path(name: &str, mint: &mut Mint<'_>) -> Path {
    let span = mint.span();
    Path {
        span,
        segments: vec![Ident {
            span,
            name: name.to_owned(),
        }],
    }
}

pub(super) fn text(span: Span, s: &str) -> StrPart {
    StrPart::Text {
        span,
        text: s.to_owned(),
    }
}

pub(super) fn str_expr(span: Span, parts: Vec<StrPart>) -> Expr {
    Expr::Str { span, parts }
}

/// `self` as an expression; each occurrence mints one span shared by the
/// expression, the path, and the identifier — resolution records the
/// use at the identifier's span and lowering looks it up by the
/// expression's, which coincide for a one-segment path.
pub(super) fn self_expr(mint: &mut Mint<'_>) -> Expr {
    path_expr("self", mint.span())
}

/// A one-segment path expression over one minted span.
pub(super) fn path_expr(name: &str, span: Span) -> Expr {
    Expr::Path {
        span,
        path: Path {
            span,
            segments: vec![Ident {
                span,
                name: name.to_owned(),
            }],
        },
    }
}

/// The derived trait as a written bound, at one fresh minted span
/// shared by the type, the path, and the identifier.
pub(super) fn trait_type(mint: &mut Mint<'_>, name: &str) -> Type {
    let span = mint.span();
    Type::Path {
        span,
        path: Path {
            span,
            segments: vec![Ident {
                span,
                name: name.to_owned(),
            }],
        },
        args: Vec::new(),
        delim: Delim::Bracket,
    }
}

/// A `parse_err` construction at its zero position and empty path:
/// the decode walks read already-decoded values, so no source position
/// or member exists to name until the walk's member-path sites land.
pub(super) fn parse_err_expr(mint: &mut Mint<'_>) -> Expr {
    Expr::Call {
        span: mint.span(),
        callee: Box::new(path_expr("parse_err", mint.span())),
        args: vec![
            CallArg {
                span: mint.span(),
                name: Some(Ident {
                    span: mint.span(),
                    name: "pos".to_owned(),
                }),
                value: int_answer(mint, "0"),
            },
            CallArg {
                span: mint.span(),
                name: Some(Ident {
                    span: mint.span(),
                    name: "path".to_owned(),
                }),
                value: key_literal(mint, ""),
            },
        ],
        trailing: None,
        selection: None,
    }
}

/// A string literal at a minted span.
pub(super) fn key_literal(mint: &mut Mint<'_>, key: &str) -> Expr {
    str_expr(mint.span(), vec![text(mint.span(), key)])
}

/// A `parse_err` construction at the zero position carrying one composed
/// member path: the decode walk's keyed failure sites (a missing member
/// naming its key, a route naming the member or index it sat under).
pub(super) fn parse_err_at(mint: &mut Mint<'_>, path: &str) -> Expr {
    let span = mint.span();
    let args = vec![
        CallArg {
            span,
            name: Some(Ident {
                span,
                name: "pos".to_owned(),
            }),
            value: int_answer(mint, "0"),
        },
        CallArg {
            span,
            name: Some(Ident {
                span,
                name: "path".to_owned(),
            }),
            value: key_literal(mint, path),
        },
    ];
    parse_err_call(mint, args)
}

/// One `parse_err` construction over prebuilt arguments.
pub(super) fn parse_err_call(mint: &mut Mint<'_>, args: Vec<CallArg>) -> Expr {
    Expr::Call {
        span: mint.span(),
        callee: Box::new(path_expr("parse_err", mint.span())),
        args,
        trailing: None,
        selection: None,
    }
}

/// One field read `<recv>.<field>` off a narrowed failure binder.
pub(super) fn member_read(mint: &mut Mint<'_>, recv: &str, field: &str) -> Expr {
    Expr::Field {
        span: mint.span(),
        recv: Box::new(path_expr(recv, mint.span())),
        name: Ident {
            span: mint.span(),
            name: field.to_owned(),
        },
    }
}

/// `left + right` at minted spans: the walk's runtime path composition
/// (a loop index segment joining the path so far).
pub(super) fn add_expr(mint: &mut Mint<'_>, left: Expr, right: Expr) -> Expr {
    Expr::Binary {
        span: mint.span(),
        op: BinaryOp::Add,
        left: Box::new(left),
        right: Box::new(right),
    }
}

/// The element path inside a list route: `<prefix>[" + str(<index>) + "]"`
/// — the index attaching directly, the grammar the parser's own walk
/// composes.
pub(super) fn index_path(mint: &mut Mint<'_>, prefix: &Expr, index: &str) -> Expr {
    let open_bracket = key_literal(mint, "[");
    let open = add_expr(mint, prefix.clone(), open_bracket);
    let index_read = path_expr(index, mint.span());
    let rendered_call = path_call(mint, "str", vec![index_read]);
    let rendered = add_expr(mint, open, rendered_call);
    let close_bracket = key_literal(mint, "]");
    add_expr(mint, rendered, close_bracket)
}

/// One bare path call `name(args)` — the `str` rendering the list
/// routes compose with.
pub(super) fn path_call(mint: &mut Mint<'_>, name: &str, args: Vec<Expr>) -> Expr {
    Expr::Call {
        span: mint.span(),
        callee: Box::new(path_expr(name, mint.span())),
        args: args
            .into_iter()
            .map(|value| CallArg {
                span: value.span(),
                name: None,
                value,
            })
            .collect(),
        trailing: None,
        selection: None,
    }
}

/// The decode entry's failure-transfer pattern: `parse_err { pos: p,
/// path: h }` over a group answer union — the sound peel the group
/// tuples already ride, binding the failure's words for the entry's
/// var fail to carry.
pub(super) fn err_peel_pattern(mint: &mut Mint<'_>, pos: &str, path: &str) -> Pattern {
    let span = mint.span();
    let field = |tag: &str, tag_span: Span, binder: &str| {
        (
            Ident {
                span: tag_span,
                name: tag.to_owned(),
            },
            Some(Pattern::Binding {
                span: tag_span,
                name: Ident {
                    span: tag_span,
                    name: binder.to_owned(),
                },
            }),
        )
    };
    let pos_span = mint.span();
    let path_span = mint.span();
    let err_path = minted_path("parse_err", mint);
    Pattern::Struct {
        span,
        path: err_path,
        fields: vec![field("pos", pos_span, pos), field("path", path_span, path)],
    }
}

/// The written spans of one attributed declaration that the resolver
/// records name uses at: the declaration's identifiers and its types'
/// own nodes. No mint allocates a span equal to one of these — they
/// join the allocator's skip list beside the item's own span and its
/// attributes' — so a resolution record inside the declaration's range
/// is written source exactly when it carries one of these spans. The
/// editor position answers read this contract to tell a written
/// occurrence from a minted one.
#[must_use]
pub fn written_use_spans(item: &Item) -> std::collections::HashSet<Span> {
    let mut out = std::collections::HashSet::new();
    written_spans(item, &mut out);
    out
}

/// The written spans of one attributed declaration: every identifier it
/// names and every type node it spells, the spans the resolver records
/// uses at (a field type's head and arguments, a supers bound, a
/// payload's types).
pub(super) fn written_spans(item: &Item, out: &mut std::collections::HashSet<Span>) {
    match &item.kind {
        ItemKind::Struct(decl) => {
            out.insert(decl.name.span);
            for param in &decl.generics {
                out.insert(param.name.span);
                if let Some(bound) = &param.bound {
                    type_spans(bound, out);
                }
            }
            for ty in &decl.supers {
                type_spans(ty, out);
            }
            for member in &decl.members {
                if let StructMember::Field(field) = member {
                    out.insert(field.name.span);
                    type_spans(&field.ty, out);
                }
            }
        },
        ItemKind::Enum(decl) => {
            out.insert(decl.name.span);
            for param in &decl.generics {
                out.insert(param.name.span);
                if let Some(bound) = &param.bound {
                    type_spans(bound, out);
                }
            }
            for ty in &decl.supers {
                type_spans(ty, out);
            }
            for case in &decl.cases {
                out.insert(case.name.span);
                match &case.payload {
                    EnumPayload::None => {},
                    EnumPayload::Tuple(items) => {
                        for ty in items {
                            type_spans(ty, out);
                        }
                    },
                    EnumPayload::Struct(fields) => {
                        for field in fields {
                            out.insert(field.name.span);
                            type_spans(&field.ty, out);
                        }
                    },
                }
            }
        },
        ItemKind::Tag(decl) => {
            out.insert(decl.name.span);
        },
        _ => {},
    }
}

/// One written type's spans: its own node plus every identifier inside.
pub(super) fn type_spans(ty: &Type, out: &mut std::collections::HashSet<Span>) {
    out.insert(ty.span());
    match ty {
        Type::Path { path, args, .. } => {
            out.insert(path.span);
            for seg in &path.segments {
                out.insert(seg.span);
            }
            for arg in args {
                type_spans(arg, out);
            }
        },
        Type::Tuple { items, .. } => {
            for item in items {
                type_spans(item, out);
            }
        },
        Type::Optional { inner, .. } | Type::Paren { inner, .. } => {
            type_spans(inner, out);
        },
        Type::Fn { params, ret, .. } => {
            for param in params {
                if let Some(ty) = &param.ty {
                    type_spans(ty, out);
                }
            }
            if let Some(ret) = ret {
                type_spans(ret, out);
            }
        },
        Type::Negation { inner, .. } | Type::Ptr { inner, .. } => type_spans(inner, out),
        Type::Union { left, right, .. }
        | Type::Intersect { left, right, .. }
        | Type::Difference { left, right, .. } => {
            type_spans(left, out);
            type_spans(right, out);
        },
        Type::Unit(_) | Type::TypeKw(_) | Type::Foreign { .. } => {},
    }
}

/// One enum payload's element types with their names and spans. A tuple
/// element is named by its case; a struct payload names its fields.
pub(super) fn payload_parts<'a>(
    payload: &'a EnumPayload,
    case: &str,
) -> Vec<(String, &'a Type, Span)> {
    match payload {
        EnumPayload::None => Vec::new(),
        EnumPayload::Tuple(items) => items
            .iter()
            .map(|t| (case.to_owned(), t, t.span()))
            .collect(),
        EnumPayload::Struct(fields) => fields
            .iter()
            .map(|f| (f.name.name.clone(), &f.ty, f.span))
            .collect(),
    }
}

/// The part carve-outs: a function-typed part never shows, a written
/// negation (`~Copyable`) is the linear layer, and a part headed by a
/// linear-declared nominal is a resource.
/// Every other part flows through the ordinary checker: a part without
/// `show` fails at the synthesized call with the standard missing-impl
/// diagnostic over the part's own span.
pub(super) fn check_part(
    ty: &Type,
    span: Span,
    family: &str,
    part: &str,
    what: &str,
    linear: &[String],
    diags: &mut Vec<Diagnostic>,
) -> Option<()> {
    match ty {
        Type::Fn { .. } => {
            diags.push(part_refused(
                span,
                family,
                what,
                part,
                "a function-typed part compares and shows as no structural value",
            ));
            None
        },
        Type::Negation { .. } => {
            diags.push(part_refused(
                span,
                family,
                what,
                part,
                "a `~`-typed part is a linear resource",
            ));
            None
        },
        Type::Path { path, .. } => {
            if let [only] = path.segments.as_slice()
                && linear.iter().any(|head| head == &only.name)
            {
                diags.push(part_refused(
                    span,
                    family,
                    what,
                    part,
                    &format!("`{}` declares the `~Copyable` linear layer", only.name),
                ));
                return None;
            }
            Some(())
        },
        Type::Tuple { items, .. } => {
            for item in items {
                check_part(item, span, family, part, what, linear, diags)?;
            }
            Some(())
        },
        Type::Optional { inner, .. } => check_part(inner, span, family, part, what, linear, diags),
        _ => Some(()),
    }
}

/// Whether a part's type mentions one of the declaration's own type
/// parameters: every json read or write over such a part stages the
/// variable's own type-keyed member, and the json members are never
/// bound, so the json families refuse the part at the attribute — the
/// trait families dispatch through the added bound instead.
pub(super) fn mentions_param(ty: &Type, params: &[String]) -> bool {
    match ty {
        Type::Path { path, args, .. } => {
            let named = match path.segments.as_slice() {
                [only] => params.contains(&only.name),
                _ => false,
            };
            named || args.iter().any(|arg| mentions_param(arg, params))
        },
        Type::Optional { inner, .. } | Type::Paren { inner, .. } => mentions_param(inner, params),
        Type::Tuple { items, .. } => items.iter().any(|item| mentions_param(item, params)),
        _ => false,
    }
}

/// One case's pattern with its payload bound to `prefix`-numbered
/// binders: a tuple element binds by position, a struct field through a
/// renamed binder (so the outer and the inner match never collide on a
/// name), a part-less case carries none.
pub(super) fn case_pattern(
    case: &EnumCase,
    prefix: &str,
    mint: &mut Mint<'_>,
) -> (Pattern, Vec<Ident>) {
    // The case path is a name use, so each pattern occurrence mints
    // its own span (one compare names every case path several times:
    // once in the outer match, once per inner arm).
    let span = mint.span();
    let path = Path {
        span,
        segments: vec![Ident {
            span,
            name: case.name.name.clone(),
        }],
    };
    match &case.payload {
        EnumPayload::None => (Pattern::Path { span, path }, Vec::new()),
        EnumPayload::Tuple(items) => {
            let mut binders = Vec::with_capacity(items.len());
            let mut args = Vec::with_capacity(items.len());
            for index in 0..items.len() {
                let binder = mint_binder(mint, prefix, index);
                args.push(Pattern::Binding {
                    span: binder.span,
                    name: binder.clone(),
                });
                binders.push(binder);
            }
            (
                Pattern::Call {
                    span: case.span,
                    path,
                    args,
                },
                binders,
            )
        },
        EnumPayload::Struct(fields) => {
            let mut binders = Vec::with_capacity(fields.len());
            let mut pat_fields = Vec::with_capacity(fields.len());
            for (index, field) in fields.iter().enumerate() {
                let binder = mint_binder(mint, prefix, index);
                pat_fields.push((
                    field.name.clone(),
                    Some(Pattern::Binding {
                        span: binder.span,
                        name: binder.clone(),
                    }),
                ));
                binders.push(binder);
            }
            (
                Pattern::Struct {
                    span: case.span,
                    path,
                    fields: pat_fields,
                },
                binders,
            )
        },
    }
}

fn mint_binder(mint: &mut Mint<'_>, prefix: &str, index: usize) -> Ident {
    Ident {
        span: mint.span(),
        name: format!("{prefix}{index}"),
    }
}

/// One inherent-member call over a receiver expression:
/// `recv.name(args)` — the collection face's member spellings. The
/// whole-shape callers keep the minted span; a per-part row presents
/// through [`member_call_at`].
pub(super) fn member_call(recv: Expr, name: &str, args: Vec<Expr>, mint: &mut Mint<'_>) -> Expr {
    let span = mint.span();
    member_call_at(recv, name, span, args, mint)
}

/// One inherent-member call presenting at `present` (a byte inside the
/// part's own written extent, claimed through the file's claim set by
/// the caller for exactly this one node — two presented calls never
/// share a span, the checker's span-keyed expression types holding one
/// row per node): the value-tier member refusal labels the call's
/// span, so a missing face member over a part names the part's written
/// source instead of a minted slice of the attribute.
pub(super) fn member_call_at(
    recv: Expr,
    name: &str,
    present: Span,
    args: Vec<Expr>,
    mint: &mut Mint<'_>,
) -> Expr {
    Expr::Call {
        span: present,
        callee: Box::new(Expr::Field {
            span: mint.span(),
            recv: Box::new(recv),
            name: Ident {
                span: mint.span(),
                name: name.to_owned(),
            },
        }),
        args: args
            .into_iter()
            .map(|value| CallArg {
                span: value.span(),
                name: None,
                value,
            })
            .collect(),
        trailing: None,
        selection: None,
    }
}

/// A field read of the receiver or the other operand: `base.name`.
pub(super) fn field_read(base: &str, field: &Ident, mint: &mut Mint<'_>) -> Expr {
    let recv = path_expr(base, mint.span());
    Expr::Field {
        span: mint.span(),
        recv: Box::new(recv),
        name: Ident {
            span: mint.span(),
            name: field.name.clone(),
        },
    }
}

/// One use of a payload binder or a fold const.
pub(super) fn binder_use(binder: &Ident, mint: &mut Mint<'_>) -> Expr {
    path_expr(&binder.name, mint.span())
}

/// An integer-literal answer.
pub(super) fn int_answer(mint: &mut Mint<'_>, text: &str) -> Expr {
    Expr::Literal {
        span: mint.span(),
        lit: Literal::Int {
            suffix: String::new(),
            text: text.to_owned(),
        },
    }
}

/// The presenting span of one derived part: a one-byte slice inside the
/// part's own written extent (a field node, a case payload's type), so
/// a missing-impl diagnostic over the synthesized dispatch names the
/// part's written source instead of a minted slice of the attribute.
/// The scan takes the first byte of the extent no forbidden span
/// already claims (a one-character name's own span is forbidden, so a
/// two-byte field keeps its name's first byte while a one-byte one
/// presents at its separator), falls back to the wider extent, and
/// finally to a plain minted span. Every claim is spent on exactly one
/// presented node — the checker's span-keyed tables hold one row per
/// node — and joins the file's shared claim set, so no later
/// allocation hands the same slice out again: not this family's mint,
/// not a sibling item's, not a presentation reaching into another
/// declaration's extent (a union default inlines the annotated enum's
/// payload fields, and two families over one tree claim its bytes
/// through their own mints). The scan also skips every byte a spent
/// minted span covers, keeping the presenting space out of the minted
/// space at containment granularity.
pub(super) fn presenting_span(extent: Span, fallback: Span, mint: &mut Mint<'_>) -> Span {
    for at in [extent, fallback] {
        for offset in at.start..at.end {
            let span = Span::new(at.file, offset, offset + 1);
            if !mint.claims.forbidden.contains(&span) && mint.claims.is_minted_free(offset, at.file)
            {
                mint.claims.forbidden.insert(span);
                mint.claims.presented.insert(offset);
                return span;
            }
        }
    }
    mint.span()
}

/// One part's trait-member dispatch: `part.<member>()`, the uniform call
/// every part takes, presenting at `present` (a byte inside the part's
/// own written extent), so a missing impl names the part's own span.
pub(super) fn trait_call(part: Expr, member: &str, present: Span, mint: &mut Mint<'_>) -> Expr {
    let callee = Expr::Field {
        span: mint.span(),
        recv: Box::new(part),
        name: Ident {
            span: mint.span(),
            name: member.to_owned(),
        },
    };
    Expr::Call {
        span: present,
        callee: Box::new(callee),
        args: Vec::new(),
        trailing: None,
        selection: None,
    }
}

/// Why a written field type spells no default construction: the
/// type-expression key refuses the shape at the attribute, never at the
/// synthesized call.
pub(super) enum NoDefault {
    /// `a | b` naming no annotated member: no member is canonical, so
    /// the family refuses naming the ambiguity rather than inventing
    /// one — the `#[default]` member annotation names the choice.
    Union,
    /// A shape the key spells no construction for: a multi-segment
    /// path, an intersection, a difference, a pointer, a foreign atom,
    /// or the `type` keyword.
    Unkeyed,
    /// A type argument the constructor brackets spell no key for (a
    /// union inside the brackets; an optional rides the fn-type
    /// carrier).
    Arg,
    /// A bare type variable of the declaration being derived: no
    /// default value of a variable exists (the type-keyed surface
    /// dispatches no bound), so the key refuses naming the part.
    Variable,
    /// The annotated member's construction nests back into the union it
    /// declares: the construction has no finite value, so the key
    /// refuses rather than recursing forever.
    Cycle,
    /// A duplicate member annotation the collection already refused:
    /// the reading site refuses over it with no second diagnostic.
    AlreadyRefused,
}

impl NoDefault {
    /// The refusal's because-clause, `None` when the collection
    /// already reported the duplicate this reading site refuses over.
    pub(super) fn refusal(self) -> Option<String> {
        match self {
            Self::AlreadyRefused => None,
            _ => Some(self.because()),
        }
    }

    /// The refusal's because-clause.
    pub(super) fn because(self) -> String {
        match self {
            Self::Union => "no union member is canonical; annotate one member with `#[default]` \
                            or write the impl"
                .to_owned(),
            Self::Unkeyed => {
                "the type-expression key spells no default construction for this shape".to_owned()
            },
            Self::Arg => "the constructor brackets spell no key for this type argument".to_owned(),
            Self::Variable => "a type variable carries no default value".to_owned(),
            Self::Cycle => "the annotated member's construction nests back into its own union, so \
                            it has no finite value"
                .to_owned(),
            // The collection reported the duplicate; the because-clause
            // never renders.
            Self::AlreadyRefused => "a duplicate `#[default]` member annotation".to_owned(),
        }
    }
}

/// One constructor-bracket type argument (the `t` of `list[t]`), the
/// expression-position type spellings the brackets admit: a bare name,
/// a nested one-argument application, the `map[k, v]` application, a
/// parenthesized or tuple type, or a fn type — the checker's
/// `ctor_type_arg` acceptance mirrored, so an empty construction the
/// language cannot spell refuses here naming the argument.
pub(super) fn bracket_arg(ty: &Type, mint: &mut Mint<'_>) -> Result<Expr, NoDefault> {
    match ty {
        Type::Path { path, args, .. } => {
            let [only] = path.segments.as_slice() else {
                return Err(NoDefault::Arg);
            };
            match args.as_slice() {
                [] => Ok(path_expr(&only.name, mint.span())),
                [arg] => {
                    let index = bracket_arg(arg, mint)?;
                    let recv_span = mint.span();
                    let recv = path_expr(&only.name, recv_span);
                    Ok(Expr::Index {
                        span: mint.span(),
                        recv: Box::new(recv),
                        index: Box::new(index),
                    })
                },
                [key, value] if only.name == "map" => {
                    let key = bracket_arg(key, mint)?;
                    let value = bracket_arg(value, mint)?;
                    let span = mint.span();
                    let head = Ident {
                        span: mint.span(),
                        name: only.name.clone(),
                    };
                    Ok(Expr::MapApply {
                        span,
                        head,
                        key: Box::new(key),
                        value: Box::new(value),
                    })
                },
                _ => Err(NoDefault::Arg),
            }
        },
        Type::Paren { inner, .. } => Ok(Expr::Paren {
            span: mint.span(),
            inner: Box::new(bracket_arg(inner, mint)?),
        }),
        Type::Tuple { items, .. } => {
            let span = mint.span();
            let elements = items
                .iter()
                .map(|item| bracket_arg(item, mint))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Expr::Tuple {
                span,
                items: elements,
                trailing_comma: false,
            })
        },
        // A fn type or an optional rides the fn-type node — the one
        // expression form that holds a written type the bracket
        // spellings cannot express; the checker's bracket read unwraps
        // either way. The carried type takes the minted copy (the
        // written declaration already used the original's spans). The
        // empty construction never builds an element, so an optional
        // element's own default never runs; a union keeps the argument
        // refusal (no clause lifts it).
        Type::Fn { .. } | Type::Optional { .. } => Ok(Expr::FnType {
            span: mint.span(),
            ty: Box::new(minted_type(ty, mint)),
        }),
        _ => Err(NoDefault::Arg),
    }
}

/// A structure-only copy of one written type with every span freshly
/// minted: a synthesized expression's type uses must key by spans the
/// written declaration never used (resolution records one name use per
/// span). A fn type's parameter defaults drop on the copy — a type
/// spelling's parameter carries none.
pub(super) fn minted_type(ty: &Type, mint: &mut Mint<'_>) -> Type {
    let span = mint.span();
    match ty {
        Type::Path {
            path, args, delim, ..
        } => Type::Path {
            span,
            path: Path {
                span,
                segments: path
                    .segments
                    .iter()
                    .map(|seg| Ident {
                        span: mint.span(),
                        name: seg.name.clone(),
                    })
                    .collect(),
            },
            args: args.iter().map(|arg| minted_type(arg, mint)).collect(),
            delim: *delim,
        },
        Type::Optional { inner, .. } => Type::Optional {
            span,
            inner: Box::new(minted_type(inner, mint)),
        },
        Type::Paren { inner, .. } => Type::Paren {
            span,
            inner: Box::new(minted_type(inner, mint)),
        },
        Type::Tuple { items, .. } => Type::Tuple {
            span,
            items: items.iter().map(|item| minted_type(item, mint)).collect(),
        },
        Type::Union { left, right, .. } => Type::Union {
            span,
            left: Box::new(minted_type(left, mint)),
            right: Box::new(minted_type(right, mint)),
        },
        Type::Fn { params, ret, .. } => Type::Fn {
            span,
            params: params
                .iter()
                .map(|param| Param {
                    span: mint.span(),
                    mode: param.mode,
                    name: Ident {
                        span: mint.span(),
                        name: param.name.name.clone(),
                    },
                    ty: param.ty.as_ref().map(|t| minted_type(t, mint)),
                    default: None,
                })
                .collect(),
            ret: ret.as_ref().map(|r| Box::new(minted_type(r, mint))),
        },
        Type::Unit(_) => Type::Unit(span),
        other => other.clone(),
    }
}

/// The optional narrow: `match <name> { none => { } <inner> => { <rows>
/// } }` — the catchall binder binds the inner type as its own word (a
/// narrowed read of the optional's own word has no lowering), the
/// empty none arm contributing nothing, so absence leaves the member
/// out.
pub(super) fn presence_narrow(
    mint: &mut Mint<'_>,
    name: &str,
    inner: &str,
    rows: Vec<Stmt>,
) -> Stmt {
    // The pattern, its path, and its identifier share one span (the
    // use records key by the identifier's); the arm's own span mints
    // separately, since the arm's facts key by theirs.
    let none_span = mint.span();
    let binder_span = mint.span();
    let arms = vec![
        MatchArm {
            span: mint.span(),
            // The bare `none` arm is a binding pattern the checker's
            // arm tag reads as the builtin none member, never a path
            // pattern (an item reference).
            pat: Pattern::Binding {
                span: none_span,
                name: Ident {
                    span: none_span,
                    name: "none".to_owned(),
                },
            },
            ann: None,
            guard: None,
            body: Expr::Block(BlockExpr {
                span: mint.span(),
                stmts: Vec::new(),
                trailing_trivia: Vec::new(),
            }),
        },
        MatchArm {
            span: mint.span(),
            pat: Pattern::Binding {
                span: binder_span,
                name: Ident {
                    span: binder_span,
                    name: inner.to_owned(),
                },
            },
            ann: None,
            guard: None,
            body: Expr::Block(BlockExpr {
                span: mint.span(),
                stmts: rows,
                trailing_trivia: Vec::new(),
            }),
        },
    ];
    let scrutinee = path_expr(name, mint.span());
    expr_stmt(Expr::Match {
        span: mint.span(),
        scrutinee: Box::new(scrutinee),
        arms,
    })
}

/// The written type beneath any paren wrappers.
pub(super) fn paren_free(ty: &Type) -> &Type {
    match ty {
        Type::Paren { inner, .. } => paren_free(inner),
        other => other,
    }
}

/// A fresh binder name under one body-wide counter.
pub(super) fn fresh_binder(fresh: &mut usize, prefix: &str) -> String {
    let name = format!("{prefix}{fresh}");
    *fresh += 1;
    name
}

/// The named driver's empty document, the seed every encode construction
/// consumes as its receiver: the driver's document type answering
/// `default()` through the type-keyed static tier (the driver face's
/// convention — a driver's document type answers `default()` with its
/// empty document; the obligation discharges at the check through the
/// driver's own declaration).
pub(super) fn doc_seed(mint: &mut Mint<'_>, driver: &str) -> Expr {
    static_call(mint, driver, "default", Vec::new())
}

/// One type-keyed static call over a declaration name:
/// `<owner>.<member>(args)` — the driver seed and the codec
/// delegations' spellings.
pub(super) fn static_call(mint: &mut Mint<'_>, owner: &str, member: &str, args: Vec<Expr>) -> Expr {
    let field_span = mint.span();
    let recv = path_expr(owner, mint.span());
    let callee = Expr::Field {
        span: field_span,
        recv: Box::new(recv),
        name: Ident {
            span: mint.span(),
            name: member.to_owned(),
        },
    };
    Expr::Call {
        span: mint.span(),
        callee: Box::new(callee),
        args: args
            .into_iter()
            .map(|value| CallArg {
                span: value.span(),
                name: None,
                value,
            })
            .collect(),
        trailing: None,
        selection: None,
    }
}

/// The encode walk's seed binding at the member's top: one
/// `const d0 = json.default()` every construction site borrows.
pub(super) const SEED: &str = "d0";

pub(super) fn doc_seed_local(mint: &mut Mint<'_>, driver: &str) -> Stmt {
    let init = doc_seed(mint, driver);
    local(mint, SEED, init, false)
}

/// One synthesized helper member: the split walk's sub-walk the entry
/// body calls, minted as an ordinary member fn declaration beside the
/// family's own member.
pub(super) struct HelperMember {
    pub(super) fn_name: String,
    pub(super) params: Vec<Param>,
    pub(super) ret: Type,
    pub(super) body: Vec<Stmt>,
}

/// Builds the helper's fn declaration at fresh minted spans (the
/// declaration, its name, and its body block sharing one span each, the
/// synthesized member fn's own discipline).
pub(super) fn helper_fn(mint: &mut Mint<'_>, helper: HelperMember) -> FnDecl {
    let fn_span = mint.span();
    FnDecl {
        span: fn_span,
        name: Ident {
            span: fn_span,
            name: helper.fn_name,
        },
        generics: Vec::new(),
        params: helper.params,
        ret: Some(helper.ret),
        body: Some(BlockExpr {
            span: fn_span,
            stmts: helper.body,
            trailing_trivia: Vec::new(),
        }),
        bind: None,
        doc: Vec::new(),
    }
}

/// Appends the split walk's helper members beside the impl's walk
/// member: the helpers are ordinary members of the same impl, the
/// checker and the lowering reading them exactly as the family's own
/// (a generic declaration's impl carries them over its parameters too,
/// the helper bodies naming no part of a variable the codec families
/// refuse at the attribute).
pub(super) fn append_helpers(item: &mut Item, helpers: Vec<FnDecl>) {
    if helpers.is_empty() {
        return;
    }
    if let ItemKind::Impl(decl) = &mut item.kind {
        decl.fns.extend(helpers);
    }
}

/// One typed parameter at minted spans: the split helpers' map window,
/// document, and per-field value bindings.
pub(super) fn typed_param(mint: &mut Mint<'_>, mode: ParamMode, name: &str, ty: Type) -> Param {
    Param {
        span: mint.span(),
        mode,
        name: Ident {
            span: mint.span(),
            name: name.to_owned(),
        },
        ty: Some(ty),
        default: None,
    }
}

/// Runs `count` over a throwaway mint cloned from this one's ledger:
/// the walk-split probe replays the exact row builder and answers what
/// it would mint without spending the real ledger's spans, so the
/// split decision reads the walk's true width and every minted span —
/// the single body's as much as the split form's — stays whatever the
/// decision alone picks.
pub(super) fn probe<F, T>(mint: &Mint<'_>, count: F) -> T
where
    F: FnOnce(&mut Mint<'_>) -> T,
{
    let mut claims = mint.claims.clone();
    let mut probe = Mint {
        file: mint.file,
        start: mint.start,
        next: mint.start,
        end: mint.end,
        len: 1,
        claims: &mut claims,
    };
    count(&mut probe)
}

#[cfg(test)]
mod tests {
    use ds_diag::{FileId, Files};
    use ds_parse::parse;

    use super::{Claims, Mint, Span, presenting_span};

    /// A length-1 item span is fully forbidden (the whole-span row
    /// `Mint::new` inserts), so the candidate space holds nothing: the
    /// search must degrade to the item's first byte rather than cycle
    /// its one rejected candidate forever. Real derives never mint over
    /// a declaration shorter than the derive's own spelling, so only
    /// this hand-built mint reaches the bound.
    #[test]
    fn a_fully_covered_item_span_degrades_instead_of_looping() {
        let mut claimed = Claims::default();
        claimed.forbidden.insert(Span::new(FileId::new(0), 7, 8));
        let mut mint = Mint {
            file: FileId::new(0),
            start: 7,
            next: 7,
            end: 7,
            len: 1,
            claims: &mut claimed,
        };
        assert_eq!(mint.span(), Span::new(FileId::new(0), 7, 8));
        // a follow-up mint answers the same fallback, never a later byte
        assert_eq!(mint.span(), Span::new(FileId::new(0), 7, 8));
    }

    /// The skip list holds every written span of the item, its
    /// attributes included: the synthesized impl carries its attribute's
    /// span as its own item span and the `show` receiver keeps that same
    /// span, so a mint landing there would repeat a node the expansion
    /// already placed.
    #[test]
    fn the_skip_list_covers_the_items_attributes() {
        let mut files = Files::new();
        let id = files.add_source("m.ds", "#[derive(show)] #[inline] struct p { x: int }\n");
        let ast = parse(&files, id).unwrap_or_else(|diags| panic!("parses: {diags:?}"));
        let item = &ast.blocks[0].items[0];
        assert_eq!(item.attrs.len(), 2, "the source's attributes parse");
        let mut claimed = Claims::default();
        let mint = Mint::new(item, &mut claimed);
        assert!(mint.claims.forbidden.contains(&item.span));
        for attr in &item.attrs {
            assert!(
                mint.claims.forbidden.contains(&attr.span),
                "the skip list covers the attribute at {:?}",
                attr.span
            );
        }
    }

    /// A minted span joins the skip list: a presentation scans the part's
    /// own extent for the first byte the set leaves free, so an unrecorded
    /// mint would let a later family's dispatch present over it and two
    /// nodes would key one checker table row.
    #[test]
    fn a_minted_span_is_reserved_for_a_presentation() {
        let file = FileId::new(0);
        let extent = Span::new(file, 3, 6);
        let mut claimed = Claims::default();
        let mut mint = Mint {
            file,
            start: 3,
            next: 3,
            end: 9,
            len: 1,
            claims: &mut claimed,
        };
        let minted = mint.span();
        assert_eq!(minted, Span::new(file, 3, 4));
        assert!(
            mint.claims.forbidden.contains(&minted),
            "the mint reserves the span it spends"
        );
        let presented = presenting_span(extent, extent, &mut mint);
        assert_ne!(presented, minted, "the presentation skips the minted byte");
    }

    /// A presenting claim reaches outside the minting item's own range
    /// (a union default inlines the annotated enum's payload fields),
    /// and the sibling enum's mint must not mint or present over the
    /// claimed byte: the ledger is the file's, so a byte is spent at
    /// most once across every family and every item, and the minted
    /// space never covers a presenting claim's byte.
    #[test]
    fn a_presentation_claims_the_byte_file_wide() {
        let file = FileId::new(0);
        let extent = Span::new(file, 3, 8);
        let mut claimed = Claims::default();
        let presented;
        {
            let mut first = Mint {
                file,
                start: 20,
                next: 20,
                end: 30,
                len: 1,
                claims: &mut claimed,
            };
            presented = presenting_span(extent, extent, &mut first);
        }
        let again;
        let sibling_minted;
        {
            let mut second = Mint {
                file,
                start: 40,
                next: 40,
                end: 50,
                len: 1,
                claims: &mut claimed,
            };
            again = presenting_span(extent, extent, &mut second);
            sibling_minted = second.span();
        }
        assert_ne!(presented, again, "two mints never present over one byte");
        assert_eq!(
            sibling_minted,
            Span::new(file, 40, 41),
            "the sibling mint walks its own free range"
        );
        // a mint whose range covers the presented byte skips the covered
        // candidates: a synthesized node's span never contains another
        // family's presenting claim
        let mut covering = Mint {
            file,
            start: presented.start,
            next: presented.start,
            end: presented.end + 2,
            len: 2,
            claims: &mut claimed,
        };
        let minted = covering.span();
        assert!(
            minted.start > presented.start || minted.end <= presented.start,
            "the mint never covers the presented byte"
        );
        // and the presentation never claims a byte inside a spent minted
        // span, the mirror direction of the same discipline
        let inside = presenting_span(minted, minted, &mut covering);
        assert!(
            inside.end <= minted.start || inside.start >= minted.end,
            "the presentation never sits inside the minted span"
        );
    }

    /// The ordinary mint walks the item's bytes in order, skipping the
    /// forbidden rows: the first free subspan answers and the next call
    /// continues from where the last one spent.
    #[test]
    fn the_mint_spends_free_spans_in_order() {
        let file = FileId::new(0);
        let forbidden = [Span::new(file, 5, 6), Span::new(file, 7, 8)]
            .into_iter()
            .collect();
        let mut claimed = Claims {
            forbidden,
            ..Claims::default()
        };
        let mut mint = Mint {
            file,
            start: 3,
            next: 3,
            end: 9,
            len: 1,
            claims: &mut claimed,
        };
        assert_eq!(mint.span(), Span::new(file, 3, 4));
        assert_eq!(mint.span(), Span::new(file, 4, 5));
        assert_eq!(mint.span(), Span::new(file, 6, 7));
        assert_eq!(mint.span(), Span::new(file, 8, 9));
    }
}
