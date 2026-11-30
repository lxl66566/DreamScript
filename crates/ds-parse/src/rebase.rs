//! The replay's span rebasing: one derive-expanded body tree's every
//! span rewritten from its producer's file space onto the consuming
//! compile's own registration of the declaring files. Mechanical: each
//! node's span maps and every nested subnode recurses, so a replayed
//! tree's spans address this compile's registry exactly as a local
//! tree's do — diagnostics render, the span-keyed tables line up, and
//! nothing downstream reads a foreign file id.

use ds_diag::Span;

use crate::ast::{
    BlockExpr, CallArg, Expr, FnDecl, Ident, LocalDecl, MatchArm, Param, ParamMode, Path, Pattern,
    Stmt, StmtKind, StrPart, Type, TypeParam,
};

/// Rewrites every span of one body tree through `map`. The map answers
/// the same span when a file needs no rebasing, so a partial
/// registration keeps the producer's id over files it never saw.
pub fn walk_expr(e: &mut Expr, map: &impl Fn(Span) -> Span) {
    match e {
        Expr::Literal { span, .. }
        | Expr::RawStr { span, .. }
        | Expr::Break(span)
        | Expr::Continue(span)
        | Expr::Invalid(span) => {
            *span = map(*span);
        },
        Expr::Str { span, parts } => {
            *span = map(*span);
            for part in parts {
                walk_str_part(part, map);
            }
        },
        Expr::Lambda {
            span,
            generics,
            params,
            ret,
            body,
            ..
        } => {
            *span = map(*span);
            for param in generics {
                walk_type_param(param, map);
            }
            for param in params {
                walk_param(param, map);
            }
            if let Some(ret) = ret {
                walk_type(ret, map);
            }
            walk_expr(body, map);
        },
        Expr::Path { span, path } => {
            *span = map(*span);
            walk_path(path, map);
        },
        Expr::Struct { span, path, fields } => {
            *span = map(*span);
            walk_path(path, map);
            for (name, field) in fields.iter_mut() {
                name.span = map(name.span);
                if let Some(field) = field {
                    walk_expr(field, map);
                }
            }
        },
        Expr::Tuple { span, items, .. } => {
            *span = map(*span);
            for item in items {
                walk_expr(item, map);
            }
        },
        Expr::Paren { span, inner } => {
            *span = map(*span);
            walk_expr(inner, map);
        },
        Expr::List { span, items } => {
            *span = map(*span);
            for item in items {
                walk_expr(item, map);
            }
        },
        Expr::Call {
            span,
            callee,
            args,
            trailing,
            ..
        } => {
            *span = map(*span);
            walk_expr(callee, map);
            for arg in args {
                walk_call_arg(arg, map);
            }
            if let Some(trailing) = trailing {
                walk_expr(trailing, map);
            }
        },
        Expr::Field { span, recv, name } => {
            *span = map(*span);
            walk_expr(recv, map);
            name.span = map(name.span);
        },
        Expr::Index { span, recv, index } => {
            *span = map(*span);
            walk_expr(recv, map);
            walk_expr(index, map);
        },
        Expr::FieldKey { span, recv, name } => {
            *span = map(*span);
            walk_expr(recv, map);
            walk_expr(name, map);
        },
        Expr::MapApply {
            span,
            head,
            key,
            value,
        } => {
            *span = map(*span);
            head.span = map(head.span);
            walk_expr(key, map);
            walk_expr(value, map);
        },
        Expr::FnType { span, ty } => {
            *span = map(*span);
            walk_type(ty, map);
        },
        Expr::Try { span, expr } | Expr::Unary { span, expr, .. } => {
            *span = map(*span);
            walk_expr(expr, map);
        },
        Expr::Is { span, expr, ty } => {
            *span = map(*span);
            walk_expr(expr, map);
            walk_type(ty, map);
        },
        Expr::Binary {
            span, left, right, ..
        }
        | Expr::Assign {
            span, left, right, ..
        } => {
            *span = map(*span);
            walk_expr(left, map);
            walk_expr(right, map);
        },
        Expr::Range {
            span, start, end, ..
        } => {
            *span = map(*span);
            walk_expr(start, map);
            walk_expr(end, map);
        },
        Expr::If {
            span,
            cond,
            then,
            else_,
        } => {
            *span = map(*span);
            walk_expr(cond, map);
            walk_block(then, map);
            if let Some(else_) = else_ {
                walk_expr(else_, map);
            }
        },
        Expr::Match {
            span,
            scrutinee,
            arms,
        } => {
            *span = map(*span);
            walk_expr(scrutinee, map);
            for arm in arms {
                walk_match_arm(arm, map);
            }
        },
        Expr::While { span, cond, body } => {
            *span = map(*span);
            walk_expr(cond, map);
            walk_block(body, map);
        },
        Expr::For {
            span,
            pat,
            iter,
            body,
            ..
        } => {
            *span = map(*span);
            walk_pattern(pat, map);
            walk_expr(iter, map);
            walk_expr(body, map);
        },
        Expr::Return { span, expr } => {
            *span = map(*span);
            if let Some(inner) = expr {
                walk_expr(inner, map);
            }
        },
        Expr::Nursery { span, body } | Expr::Spawn { span, body } | Expr::Defer { span, body } => {
            *span = map(*span);
            walk_block(body, map);
        },
        Expr::Block(body) => walk_block(body, map),
    }
}

fn walk_call_arg(arg: &mut CallArg, map: &impl Fn(Span) -> Span) {
    arg.span = map(arg.span);
    if let Some(name) = &mut arg.name {
        name.span = map(name.span);
    }
    walk_expr(&mut arg.value, map);
}

fn walk_match_arm(arm: &mut MatchArm, map: &impl Fn(Span) -> Span) {
    arm.span = map(arm.span);
    walk_pattern(&mut arm.pat, map);
    if let Some(ann) = &mut arm.ann {
        walk_type(ann, map);
    }
    if let Some(guard) = &mut arm.guard {
        walk_expr(guard, map);
    }
    walk_expr(&mut arm.body, map);
}

fn walk_block(block: &mut BlockExpr, map: &impl Fn(Span) -> Span) {
    block.span = map(block.span);
    for stmt in &mut block.stmts {
        walk_stmt(stmt, map);
    }
}

fn walk_stmt(stmt: &mut Stmt, map: &impl Fn(Span) -> Span) {
    stmt.span = map(stmt.span);
    match &mut stmt.kind {
        StmtKind::Local(local) => walk_local(local, map),
        StmtKind::Fn(decl) => walk_fn_decl(decl, map),
        StmtKind::Expr(e) => walk_expr(e, map),
    }
}

fn walk_local(local: &mut LocalDecl, map: &impl Fn(Span) -> Span) {
    local.span = map(local.span);
    walk_pattern(&mut local.pat, map);
    if let Some(ty) = &mut local.ty {
        walk_type(ty, map);
    }
    walk_expr(&mut local.init, map);
}

fn walk_fn_decl(decl: &mut FnDecl, map: &impl Fn(Span) -> Span) {
    decl.span = map(decl.span);
    decl.name.span = map(decl.name.span);
    for param in &mut decl.generics {
        walk_type_param(param, map);
    }
    for param in &mut decl.params {
        walk_param(param, map);
    }
    if let Some(ret) = &mut decl.ret {
        walk_type(ret, map);
    }
    if let Some(body) = &mut decl.body {
        walk_block(body, map);
    }
}

fn walk_type_param(param: &mut TypeParam, map: &impl Fn(Span) -> Span) {
    param.span = map(param.span);
    param.name.span = map(param.name.span);
    if let Some(bound) = &mut param.bound {
        walk_type(bound, map);
    }
}

fn walk_param(param: &mut Param, map: &impl Fn(Span) -> Span) {
    param.span = map(param.span);
    if let ParamMode::Mut(span) | ParamMode::Consume(span) | ParamMode::Comptime(span) =
        &mut param.mode
    {
        *span = map(*span);
    }
    param.name.span = map(param.name.span);
    if let Some(ty) = &mut param.ty {
        walk_type(ty, map);
    }
    if let Some(default) = &mut param.default {
        walk_expr(default, map);
    }
}

fn walk_path(path: &mut Path, map: &impl Fn(Span) -> Span) {
    path.span = map(path.span);
    for segment in &mut path.segments {
        segment.span = map(segment.span);
    }
}

fn walk_pattern(pat: &mut Pattern, map: &impl Fn(Span) -> Span) {
    match pat {
        Pattern::Wildcard(span) | Pattern::Literal { span, .. } => {
            *span = map(*span);
        },
        Pattern::Binding { span, name } => {
            *span = map(*span);
            name.span = map(name.span);
        },
        Pattern::Str { span, parts } => {
            *span = map(*span);
            for part in parts {
                walk_str_part(part, map);
            }
        },
        Pattern::RawStr { span, .. } => {
            *span = map(*span);
        },
        Pattern::Path { span, path } => {
            *span = map(*span);
            walk_path(path, map);
        },
        Pattern::Call { span, path, args } => {
            *span = map(*span);
            walk_path(path, map);
            for arg in args {
                walk_pattern(arg, map);
            }
        },
        Pattern::Struct { span, path, fields } => {
            *span = map(*span);
            walk_path(path, map);
            for (name, field) in fields.iter_mut() {
                name.span = map(name.span);
                if let Some(field) = field {
                    walk_pattern(field, map);
                }
            }
        },
        Pattern::Tuple { span, pats, .. } | Pattern::Or { span, pats } => {
            *span = map(*span);
            for pat in pats {
                walk_pattern(pat, map);
            }
        },
    }
}

fn walk_str_part(part: &mut StrPart, map: &impl Fn(Span) -> Span) {
    match part {
        StrPart::Text { span, .. } => {
            *span = map(*span);
        },
        StrPart::Expr { span, expr } => {
            *span = map(*span);
            walk_expr(expr, map);
        },
        StrPart::Ident { span, name } => {
            *span = map(*span);
            name.span = map(name.span);
        },
    }
}

fn walk_type(ty: &mut Type, map: &impl Fn(Span) -> Span) {
    match ty {
        Type::Path {
            span, path, args, ..
        } => {
            *span = map(*span);
            walk_path(path, map);
            for arg in args {
                walk_type(arg, map);
            }
        },
        Type::Optional { span, inner }
        | Type::Negation { span, inner }
        | Type::Paren { span, inner }
        | Type::Ptr { span, inner, .. } => {
            *span = map(*span);
            walk_type(inner, map);
        },
        Type::Union { span, left, right }
        | Type::Intersect { span, left, right }
        | Type::Difference { span, left, right } => {
            *span = map(*span);
            walk_type(left, map);
            walk_type(right, map);
        },
        Type::Tuple { span, items } => {
            *span = map(*span);
            for item in items {
                walk_type(item, map);
            }
        },
        Type::Unit(span) | Type::TypeKw(span) => {
            *span = map(*span);
        },
        Type::Fn { span, params, ret } => {
            *span = map(*span);
            for param in params {
                walk_param(param, map);
            }
            if let Some(ret) = ret {
                walk_type(ret, map);
            }
        },
        Type::Foreign { span, .. } => {
            *span = map(*span);
        },
    }
}

/// Unused today; kept beside the walker so the next node family (an
/// `Ident` standing alone) starts from the same shape.
#[allow(dead_code)]
fn walk_ident(name: &mut Ident, map: &impl Fn(Span) -> Span) {
    name.span = map(name.span);
}
