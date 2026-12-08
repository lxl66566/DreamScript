//! The bare call-form inventory: every single-segment path callee the
//! tree spells in call position — `f(args)` with `f` a bare name, the
//! spelling the checker's call-form door keys on. Dot callees resolve
//! through the method tier and qualified or bracketed heads through
//! their own doors, so none of them reads here. A type-namespace claim
//! over a name the text already call-forms turns every written call
//! form ambiguous while the value namespace carries it, the refusals
//! landing at the readers' sites; the inventory is what the collection
//! gate keys on to refuse the claim instead. Read-only, and exhaustive
//! over the grammar: a node kind the match misses is a compile error
//! here, never a silently missed call form. Type expressions carry no
//! expressions inside, so the walk never descends into [`Type`].

use crate::ast::{
    Ast, BlockExpr, CallArg, Expr, FnDecl, ImplDecl, Item, ItemKind, LocalDecl, MatchArm, Param,
    Pattern, Stmt, StmtKind, StrPart, StructDecl, StructMember, TraitDecl, TraitMember,
};

/// Visits every bare call-form callee spelled anywhere in `ast`, in
/// walk order; a name call-formed twice visits twice and the consumer
/// dedupes into its own set.
pub fn call_forms(ast: &Ast, visit: &mut impl FnMut(&str)) {
    for block in &ast.blocks {
        for item in &block.items {
            walk_item(item, visit);
        }
    }
}

fn walk_item(item: &Item, visit: &mut impl FnMut(&str)) {
    match &item.kind {
        // An import, platform declaration, tag, alias, or enum names no
        // expression: the tag and enum payloads carry types alone.
        ItemKind::Import(_)
        | ItemKind::Platform(_)
        | ItemKind::Tag(_)
        | ItemKind::TypeAlias(_)
        | ItemKind::Enum(_) => {},
        ItemKind::Local(local) => walk_local(local, visit),
        ItemKind::Fn(f) | ItemKind::ExternFn(f) => walk_fn_decl(f, visit),
        ItemKind::Struct(s) => walk_struct_decl(s, visit),
        ItemKind::Trait(t) => walk_trait_decl(t, visit),
        ItemKind::Impl(imp) => walk_impl_decl(imp, visit),
    }
}

fn walk_local(local: &LocalDecl, visit: &mut impl FnMut(&str)) {
    walk_pattern(&local.pat, visit);
    walk_expr(&local.init, visit);
}

fn walk_fn_decl(f: &FnDecl, visit: &mut impl FnMut(&str)) {
    for param in &f.params {
        walk_param_default(param, visit);
    }
    if let Some(body) = &f.body {
        walk_block(body, visit);
    }
}

fn walk_param_default(param: &Param, visit: &mut impl FnMut(&str)) {
    if let Some(default) = &param.default {
        walk_expr(default, visit);
    }
}

fn walk_struct_decl(s: &StructDecl, visit: &mut impl FnMut(&str)) {
    for member in &s.members {
        match member {
            StructMember::Field(_) => {},
            StructMember::Deinit { body, .. } => walk_block(body, visit),
        }
    }
}

fn walk_trait_decl(t: &TraitDecl, visit: &mut impl FnMut(&str)) {
    for member in &t.members {
        match member {
            TraitMember::AssocType { .. } => {},
            TraitMember::Fn(f) => walk_fn_decl(f, visit),
        }
    }
}

fn walk_impl_decl(imp: &ImplDecl, visit: &mut impl FnMut(&str)) {
    for f in &imp.fns {
        walk_fn_decl(f, visit);
    }
}

fn walk_block(block: &BlockExpr, visit: &mut impl FnMut(&str)) {
    for stmt in &block.stmts {
        walk_stmt(stmt, visit);
    }
}

fn walk_stmt(stmt: &Stmt, visit: &mut impl FnMut(&str)) {
    match &stmt.kind {
        StmtKind::Local(local) => walk_local(local, visit),
        StmtKind::Fn(f) => walk_fn_decl(f, visit),
        StmtKind::Expr(e) => walk_expr(e, visit),
    }
}

fn walk_call_arg(value: &CallArg, visit: &mut impl FnMut(&str)) {
    walk_expr(&value.value, visit);
}

fn walk_match_arm(arm: &MatchArm, visit: &mut impl FnMut(&str)) {
    walk_pattern(&arm.pat, visit);
    if let Some(guard) = &arm.guard {
        walk_expr(guard, visit);
    }
    walk_expr(&arm.body, visit);
}

fn walk_str_part(part: &StrPart, visit: &mut impl FnMut(&str)) {
    match part {
        StrPart::Text { .. } | StrPart::Ident { .. } => {},
        StrPart::Expr { expr, .. } => walk_expr(expr, visit),
    }
}

fn walk_pattern(pat: &Pattern, visit: &mut impl FnMut(&str)) {
    match pat {
        Pattern::Wildcard(_)
        | Pattern::Binding { .. }
        | Pattern::Literal { .. }
        | Pattern::RawStr { .. }
        | Pattern::Path { .. } => {},
        Pattern::Str { parts, .. } => {
            for part in parts {
                walk_str_part(part, visit);
            }
        },
        Pattern::Call { args, .. } => {
            for arg in args {
                walk_pattern(arg, visit);
            }
        },
        Pattern::Struct { fields, .. } => {
            for (_, field) in fields {
                if let Some(field) = field {
                    walk_pattern(field, visit);
                }
            }
        },
        Pattern::Tuple { pats, .. } | Pattern::Or { pats, .. } => {
            for sub in pats {
                walk_pattern(sub, visit);
            }
        },
    }
}

fn walk_expr(e: &Expr, visit: &mut impl FnMut(&str)) {
    match e {
        Expr::Literal { .. }
        | Expr::RawStr { .. }
        | Expr::Path { .. }
        | Expr::FnType { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::Invalid(_) => {},
        Expr::Str { parts, .. } => {
            for part in parts {
                walk_str_part(part, visit);
            }
        },
        Expr::Lambda { params, body, .. } => {
            for param in params {
                walk_param_default(param, visit);
            }
            walk_expr(body, visit);
        },
        Expr::Struct { fields, .. } => {
            for (_, field) in fields {
                if let Some(field) = field {
                    walk_expr(field, visit);
                }
            }
        },
        Expr::Tuple { items, .. } | Expr::List { items, .. } => {
            for item in items {
                walk_expr(item, visit);
            }
        },
        Expr::Paren { inner, .. } => walk_expr(inner, visit),
        Expr::Call {
            callee,
            args,
            trailing,
            ..
        } => {
            // The bare call form: one path segment in call position —
            // the shape the resolver's call-form door reads.
            if let Expr::Path { path, .. } = callee.as_ref()
                && let [only] = path.segments.as_slice()
            {
                visit(&only.name);
            }
            for arg in args {
                walk_call_arg(arg, visit);
            }
            if let Some(trailing) = trailing {
                walk_expr(trailing, visit);
            }
        },
        Expr::Field { recv, .. } => walk_expr(recv, visit),
        Expr::Index { recv, index, .. } => {
            walk_expr(recv, visit);
            walk_expr(index, visit);
        },
        Expr::FieldKey { recv, name, .. } => {
            walk_expr(recv, visit);
            walk_expr(name, visit);
        },
        Expr::MapApply { key, value, .. } => {
            walk_expr(key, visit);
            walk_expr(value, visit);
        },
        Expr::Try { expr, .. } | Expr::Unary { expr, .. } | Expr::Is { expr, .. } => {
            walk_expr(expr, visit);
        },
        // The two-operand forms walk their sides; Range renames its ends
        // into the shared binding.
        Expr::Binary { left, right, .. }
        | Expr::Range {
            start: left,
            end: right,
            ..
        }
        | Expr::Assign { left, right, .. } => {
            walk_expr(left, visit);
            walk_expr(right, visit);
        },
        Expr::If {
            cond, then, else_, ..
        } => {
            walk_expr(cond, visit);
            walk_block(then, visit);
            if let Some(else_) = else_ {
                walk_expr(else_, visit);
            }
        },
        Expr::Match {
            scrutinee, arms, ..
        } => {
            walk_expr(scrutinee, visit);
            for arm in arms {
                walk_match_arm(arm, visit);
            }
        },
        Expr::While { cond, body, .. } => {
            walk_expr(cond, visit);
            walk_block(body, visit);
        },
        Expr::For {
            pat, iter, body, ..
        } => {
            walk_pattern(pat, visit);
            walk_expr(iter, visit);
            walk_expr(body, visit);
        },
        Expr::Return { expr, .. } => {
            if let Some(expr) = expr {
                walk_expr(expr, visit);
            }
        },
        Expr::Nursery { body, .. } | Expr::Spawn { body, .. } | Expr::Defer { body, .. } => {
            walk_block(body, visit);
        },
        Expr::Block(block) => walk_block(block, visit),
    }
}
