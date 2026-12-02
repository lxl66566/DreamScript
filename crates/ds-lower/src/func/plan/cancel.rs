//! The capture and cancel-operand collection: the lambda capture walk, the stray-exit scan, and the
//! cancel-operand walks the spawn containment proof runs.

use super::*;

/// The enclosing bindings one lambda body captures, in first-use order
/// every single-segment path or interpolation name inside the
/// subtree that resolves to a binder whose bind span starts strictly
/// before the lambda — the resolver binds in flow order, so every binder
/// of the subtree itself (the lambda's params, its body's locals, a
/// nested lambda's) binds inside it, and a nested lambda's outer use is
/// this one's capture transitively. The walk covers every expression
/// variant; a missed shape degrades to the missing-binder refusal at its
/// use, never a miscompile.
pub(in crate::func) fn collect_captures(
    lambda: &Expr,
    res: &Resolutions,
    binder_ty: &dyn Fn(Span) -> Option<Ty>,
) -> Vec<(Span, Ty)> {
    let start = lambda.span().start;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    visit_uses(lambda, &mut |span| {
        capture_use(span, start, res, binder_ty, &mut seen, &mut out);
    });
    out
}

/// The earliest `return` or `?` sitting directly inside a block's
/// statements: never one nested inside a lambda or a spawned block —
/// their bodies are separate frames with their own exits. The nursery
/// emission refuses strays (the block's scope exit must join), and the
/// spawn emission refuses them (a spawned body completes with its own
/// value, never the enclosing function's).
pub(in crate::func) fn stray_exit(block: &BlockExpr) -> Option<Span> {
    block.stmts.iter().find_map(|stmt| match &stmt.kind {
        StmtKind::Local(local) => stray_exit_expr(&local.init),
        // a block-local `fn` body exits its own frame, never this block
        StmtKind::Fn(_) => None,
        StmtKind::Expr(expr) => stray_exit_expr(expr),
    })
}

/// The same-package callee resolver the cancel walks take: one plain
/// path callee's planned body, keyed by its function-table index — the
/// walk's visited set cuts recursion through it.
pub(super) type CalleeBody<'a> = &'a mut dyn FnMut(&Expr) -> Option<(u32, Rc<Expr>)>;

/// Every `cancel` call's operand span inside one block's statements:
/// the payload sites a spawned body hands the boundary, collected for the
/// spawn site's containment proof. The walk follows a plain path callee's
/// planned same-package body — the callee runs on the calling fiber, so
/// its own cancel sites answer the same boundary. Lambdas and nested
/// spawned blocks are separate frames and stay skipped (their own sites
/// answer their own boundaries).
pub(in crate::func) fn cancel_operands(
    block: &BlockExpr,
    out: &mut Vec<Span>,
    callees: CalleeBody<'_>,
    seen: &mut HashSet<u32>,
) {
    cancel_operands_walk(block, out, false, callees, seen);
}

/// The spawn-site containment proof's walk: a spawned block's own cancel
/// sites, recursing through nested nursery blocks (an over-conservative
/// proof is legal — a false site only adds a redundant check) but not
/// through nested spawns (their cancels answer their own boundary).
pub(super) fn cancel_operands_walk(
    block: &BlockExpr,
    out: &mut Vec<Span>,
    through_spawns: bool,
    callees: CalleeBody<'_>,
    seen: &mut HashSet<u32>,
) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Local(local) => {
                cancel_operands_expr(&local.init, out, through_spawns, callees, seen);
            },
            // a block-local `fn` body's cancels answer the fn's own frame
            StmtKind::Fn(_) => {},
            StmtKind::Expr(expr) => cancel_operands_expr(expr, out, through_spawns, callees, seen),
        }
    }
}

/// The boundary join's walk: the cancel sites whose payloads can answer
/// this block's own boundary — recursing through the spawned bodies (a
/// spawned child cancels into this nursery) but not into nested nursery
/// blocks (their cancels answer their own boundary, and their failures
/// re-raise as the child's completion value, never as a payload).
pub(in crate::func) fn spawned_cancel_operands(
    block: &BlockExpr,
    out: &mut Vec<Span>,
    callees: CalleeBody<'_>,
    seen: &mut HashSet<u32>,
) {
    cancel_operands_walk(block, out, true, callees, seen);
}

pub(super) fn cancel_operands_expr(
    e: &Expr,
    out: &mut Vec<Span>,
    through_spawns: bool,
    callees: CalleeBody<'_>,
    seen: &mut HashSet<u32>,
) {
    if let Expr::Call { callee, args, .. } = e
        && let Expr::Path { path, .. } = &**callee
        && path.segments.len() == 1
        && path.segments[0].name.as_str() == "cancel"
        && let Some(arg) = args.first()
    {
        // the ambient spelling is generic with exactly one parameter, and
        // a same-named user function plans (so the def check in the
        // emission refuses it); the collection is name-keyed on purpose —
        // a false site only adds a redundant containment proof
        out.push(arg.value.span());
    }
    match e {
        Expr::Paren { inner, .. }
        | Expr::Unary { expr: inner, .. }
        | Expr::Is { expr: inner, .. }
        | Expr::Try { expr: inner, .. } => {
            cancel_operands_expr(inner, out, through_spawns, callees, seen);
        },
        Expr::Binary { left, right, .. }
        | Expr::Range {
            start: left,
            end: right,
            ..
        }
        | Expr::Assign { left, right, .. } => {
            cancel_operands_expr(left, out, through_spawns, callees, seen);
            cancel_operands_expr(right, out, through_spawns, callees, seen);
        },
        Expr::Str { parts, .. } => {
            for part in parts {
                if let StrPart::Expr { expr, .. } = part {
                    cancel_operands_expr(expr, out, through_spawns, callees, seen);
                }
            }
        },
        Expr::Call { callee, args, .. } => {
            cancel_operands_expr(callee, out, through_spawns, callees, seen);
            for arg in args {
                cancel_operands_expr(&arg.value, out, through_spawns, callees, seen);
            }
            // the callee's planned body runs on this frame's fiber: its
            // own cancel sites answer the same boundary, so the walk
            // follows it once per collection (the visited set cuts
            // recursion). The resolver keeps generic, instance, and
            // replayed bodies out — their payload facts read under a
            // lens the calling frame cannot substitute.
            if let Some((index, body)) = callees(callee)
                && seen.insert(index)
            {
                match &*body {
                    // a planned fn's body is its lambda's block
                    Expr::Lambda { body: inner, .. } => {
                        cancel_operands_expr(inner, out, through_spawns, callees, seen);
                    },
                    other => cancel_operands_expr(other, out, through_spawns, callees, seen),
                }
            }
        },
        Expr::Field { recv, .. } | Expr::FieldKey { recv, .. } | Expr::Index { recv, .. } => {
            cancel_operands_expr(recv, out, through_spawns, callees, seen);
        },
        Expr::MapApply { key, value, .. } => {
            cancel_operands_expr(key, out, through_spawns, callees, seen);
            cancel_operands_expr(value, out, through_spawns, callees, seen);
        },
        Expr::Struct { fields, .. } => {
            for (_, value) in fields {
                if let Some(value) = value {
                    cancel_operands_expr(value, out, through_spawns, callees, seen);
                }
            }
        },
        Expr::Tuple { items, .. } | Expr::List { items, .. } => {
            for item in items {
                cancel_operands_expr(item, out, through_spawns, callees, seen);
            }
        },
        Expr::If {
            cond, then, else_, ..
        } => {
            cancel_operands_expr(cond, out, through_spawns, callees, seen);
            cancel_operands_walk(then, out, through_spawns, callees, seen);
            if let Some(else_) = else_ {
                cancel_operands_expr(else_, out, through_spawns, callees, seen);
            }
        },
        Expr::Match {
            scrutinee, arms, ..
        } => {
            cancel_operands_expr(scrutinee, out, through_spawns, callees, seen);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    cancel_operands_expr(guard, out, through_spawns, callees, seen);
                }
                cancel_operands_expr(&arm.body, out, through_spawns, callees, seen);
            }
        },
        Expr::While { cond, body, .. } => {
            cancel_operands_expr(cond, out, through_spawns, callees, seen);
            cancel_operands_walk(body, out, through_spawns, callees, seen);
        },
        Expr::For { iter, body, .. } => {
            cancel_operands_expr(iter, out, through_spawns, callees, seen);
            cancel_operands_expr(body, out, through_spawns, callees, seen);
        },
        // the two traversal modes split exactly here: the proof walk
        // skips nested spawns and recurses into nurseries, the boundary
        // walk recurses into spawns and skips nurseries
        Expr::Nursery { body, .. } => {
            if !through_spawns {
                cancel_operands_walk(body, out, through_spawns, callees, seen);
            }
        },
        Expr::Spawn { body, .. } => {
            if through_spawns {
                cancel_operands_walk(body, out, through_spawns, callees, seen);
            }
        },
        Expr::Block(block) => cancel_operands_walk(block, out, through_spawns, callees, seen),
        Expr::Literal { .. }
        | Expr::RawStr { .. }
        | Expr::Path { .. }
        | Expr::FnType { .. }
        | Expr::Return { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::Lambda { .. }
        | Expr::Defer { .. }
        // a conversion placeholder cancels no operand
        | Expr::Invalid(_) => {},
    }
}

/// One expression subtree's earliest direct exit, walking every container
/// kind; lambdas and spawned blocks are separate frames and stay skipped.
pub(super) fn stray_exit_expr(e: &Expr) -> Option<Span> {
    match e {
        Expr::Return { span, .. } | Expr::Try { span, .. } => Some(*span),
        Expr::Paren { inner, .. }
        | Expr::Unary { expr: inner, .. }
        | Expr::Is { expr: inner, .. } => stray_exit_expr(inner),
        Expr::Binary { left, right, .. } => {
            stray_exit_expr(left).or_else(|| stray_exit_expr(right))
        },
        Expr::Range { start, end, .. } => stray_exit_expr(start).or_else(|| stray_exit_expr(end)),
        Expr::Assign { left, right, .. } => {
            stray_exit_expr(left).or_else(|| stray_exit_expr(right))
        },
        Expr::Str { parts, .. } => parts.iter().find_map(|part| match part {
            StrPart::Expr { expr, .. } => stray_exit_expr(expr),
            StrPart::Text { .. } | StrPart::Ident { .. } => None,
        }),
        Expr::Call { callee, args, .. } => stray_exit_expr(callee)
            .or_else(|| args.iter().find_map(|arg| stray_exit_expr(&arg.value))),
        Expr::Field { recv, .. } | Expr::FieldKey { recv, .. } | Expr::Index { recv, .. } => {
            stray_exit_expr(recv)
        },
        Expr::MapApply { key, value, .. } => {
            stray_exit_expr(key).or_else(|| stray_exit_expr(value))
        },
        Expr::Struct { fields, .. } => fields
            .iter()
            .find_map(|(_, value)| value.as_ref().and_then(stray_exit_expr)),
        Expr::Tuple { items, .. } | Expr::List { items, .. } => {
            items.iter().find_map(stray_exit_expr)
        },
        Expr::If {
            cond, then, else_, ..
        } => stray_exit_expr(cond)
            .or_else(|| stray_exit(then))
            .or_else(|| else_.as_deref().and_then(stray_exit_expr)),
        Expr::Match {
            scrutinee, arms, ..
        } => stray_exit_expr(scrutinee).or_else(|| {
            arms.iter().find_map(|arm| {
                arm.guard
                    .as_ref()
                    .and_then(stray_exit_expr)
                    .or_else(|| stray_exit_expr(&arm.body))
            })
        }),
        Expr::While { cond, body, .. } => stray_exit_expr(cond).or_else(|| stray_exit(body)),
        Expr::For { iter, body, .. } => stray_exit_expr(iter).or_else(|| stray_exit_expr(body)),
        Expr::Nursery { body, .. } => stray_exit(body),
        Expr::Block(block) => stray_exit(block),
        Expr::Literal { .. }
        | Expr::RawStr { .. }
        | Expr::Path { .. }
        | Expr::FnType { .. }
        | Expr::Lambda { .. }
        | Expr::Spawn { .. }
        | Expr::Defer { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        // a conversion placeholder is no exit
        | Expr::Invalid(_) => None,
    }
}

/// One visited use span: an enclosing local's bind becomes one capture
/// entry, once, with its checked type.
pub(super) fn capture_use(
    span: Span,
    start: u32,
    res: &Resolutions,
    binder_ty: &dyn Fn(Span) -> Option<Ty>,
    seen: &mut HashSet<Span>,
    out: &mut Vec<(Span, Ty)>,
) {
    let Some(Res::Local { bind }) = res.get(span) else {
        return;
    };
    if bind.start >= start || !seen.insert(*bind) {
        return;
    }
    if let Some(ty) = binder_ty(*bind) {
        out.push((*bind, ty));
    }
}

/// Visits every local-name use span inside one expression subtree: path
/// segments, interpolation idents, and punned struct-field names are the
/// use sites; every other variant recurses into its subexpressions.
pub(super) fn visit_uses(e: &Expr, visit: &mut dyn FnMut(Span)) {
    let block = |block: &BlockExpr, visit: &mut dyn FnMut(Span)| {
        for stmt in &block.stmts {
            match &stmt.kind {
                StmtKind::Local(local) => visit_uses(&local.init, visit),
                // a block-local `fn` body's uses are its own mint's
                // captures; the enclosing walk collects none of them
                StmtKind::Fn(_) => {},
                StmtKind::Expr(expr) => visit_uses(expr, visit),
            }
        }
    };
    match e {
        // a fn type in the constructor brackets is a type spelling; it
        // names no value, and a conversion placeholder names none either
        Expr::Literal { .. }
        | Expr::RawStr { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::FnType { .. }
        | Expr::Invalid(_) => {},
        Expr::Str { parts, .. } => {
            for part in parts {
                match part {
                    StrPart::Text { .. } => {},
                    StrPart::Expr { expr, .. } => visit_uses(expr, visit),
                    // `$x` is a name use like a path segment
                    StrPart::Ident { name, .. } => visit(name.span),
                }
            }
        },
        Expr::Path { path, .. } => {
            if let [only] = path.segments.as_slice() {
                visit(only.span);
            }
        },
        // a nested lambda's body is walked here: its own outer uses are
        // captures of this lambda when they bind before it
        Expr::Lambda { body, .. } => visit_uses(body, visit),
        Expr::Paren { inner, .. }
        | Expr::Try { expr: inner, .. }
        | Expr::Unary { expr: inner, .. } => visit_uses(inner, visit),
        Expr::Struct { fields, .. } => {
            for (name, value) in fields {
                // a punned field names its local; an explicit value is
                // walked below either way
                visit(name.span);
                if let Some(value) = value {
                    visit_uses(value, visit);
                }
            }
        },
        Expr::Tuple { items, .. } | Expr::List { items, .. } => {
            for item in items {
                visit_uses(item, visit);
            }
        },
        Expr::Call {
            callee,
            args,
            trailing,
            ..
        } => {
            visit_uses(callee, visit);
            for arg in args {
                visit_uses(&arg.value, visit);
            }
            if let Some(block_arg) = trailing {
                visit_uses(block_arg, visit);
            }
        },
        Expr::Field { recv, name, .. } => {
            visit_uses(recv, visit);
            visit(name.span);
        },
        Expr::FieldKey { recv, name, .. } => {
            visit_uses(recv, visit);
            visit_uses(name, visit);
        },
        Expr::Index { recv, index, .. } => {
            visit_uses(recv, visit);
            visit_uses(index, visit);
        },
        Expr::MapApply { key, value, .. } => {
            visit_uses(key, visit);
            visit_uses(value, visit);
        },
        Expr::Is { expr, .. } => visit_uses(expr, visit),
        Expr::Binary { left, right, .. } | Expr::Assign { left, right, .. } => {
            visit_uses(left, visit);
            visit_uses(right, visit);
        },
        Expr::Range { start, end, .. } => {
            visit_uses(start, visit);
            visit_uses(end, visit);
        },
        Expr::If {
            cond, then, else_, ..
        } => {
            visit_uses(cond, visit);
            block(then, visit);
            if let Some(else_expr) = else_ {
                visit_uses(else_expr, visit);
            }
        },
        Expr::Match {
            scrutinee, arms, ..
        } => {
            visit_uses(scrutinee, visit);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    visit_uses(guard, visit);
                }
                visit_uses(&arm.body, visit);
            }
        },
        Expr::While { cond, body, .. } => {
            visit_uses(cond, visit);
            block(body, visit);
        },
        Expr::For { iter, body, .. } => {
            visit_uses(iter, visit);
            visit_uses(body, visit);
        },
        Expr::Return { expr, .. } => {
            if let Some(expr) = expr {
                visit_uses(expr, visit);
            }
        },
        Expr::Nursery { body, .. } | Expr::Defer { body, .. } | Expr::Spawn { body, .. } => {
            block(body, visit);
        },
        Expr::Block(inner) => block(inner, visit),
    }
}
