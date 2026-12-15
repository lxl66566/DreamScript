//! The loop-head re-widening scan: which narrow facts survive a loop's
//! back edge into the body.

use ds_parse::StmtKind;

use super::*;

impl Bodies<'_> {
    /// Drops from the refined overlay the binders a loop head must
    /// re-widen: the ones the cond+body subtree assigns (the back edge
    /// hands the next iteration the assigned value's face), plus the
    /// ones a nested loop, nursery, spawn, defer, lambda, or block-local
    /// `fn` subtree references (those entries carry or re-derive the
    /// overlay themselves, so the head keeps its own reading honest).
    /// Every other narrow established before the loop stays live in the
    /// body.
    ///
    /// The whole-binding store roots' sticky faces demote to the
    /// declared face for the body walk's duration: a stored face is a
    /// runtime fact about the walk's own straight-line path, and the
    /// back edge invalidates it — iteration k's reads may not claim
    /// iteration k-1's last store. Binders the subtree only references
    /// keep their sticky faces: no store under the loop changes them,
    /// on any iteration. The sticky map is whole again once the walk
    /// restores the entry snapshot after the body.
    pub(super) fn rewiden_loop_head(&mut self, exprs: &[&Expr], blocks: &[&BlockExpr]) {
        let (spans, stores) = self.collect_rewiden_splits(exprs, blocks);
        for span in spans {
            self.refined.remove(span);
        }
        for span in stores {
            self.stale_narrows.insert(span, None);
        }
    }

    /// The rewiden set beside its whole-binding store roots: the roots
    /// are the binders whose face the subtree's own stores replace, the
    /// subset a loop head (or the comptime copies' sequence) demotes in
    /// the sticky map.
    pub(super) fn collect_rewiden_splits(
        &self,
        exprs: &[&Expr],
        blocks: &[&BlockExpr],
    ) -> (Vec<Span>, Vec<Span>) {
        let mut spans = FxHashSet::default();
        let mut stores = FxHashSet::default();
        for expr in exprs {
            self.scan_rewiden(expr, false, &mut spans, &mut stores);
        }
        for block in blocks {
            self.scan_rewiden_block(block, false, &mut spans, &mut stores);
        }
        (spans.into_iter().collect(), stores.into_iter().collect())
    }

    /// One statement list. A block-local `fn` captures by the lambda
    /// rules, so its body counts as a nested lambda subtree.
    fn scan_rewiden_block(
        &self,
        block: &BlockExpr,
        refs: bool,
        out: &mut FxHashSet<Span>,
        stores: &mut FxHashSet<Span>,
    ) {
        for stmt in &block.stmts {
            match &stmt.kind {
                StmtKind::Local(local) => self.scan_rewiden(&local.init, refs, out, stores),
                StmtKind::Fn(f) => {
                    if let Some(body) = &f.body {
                        self.scan_rewiden_block(body, true, out, stores);
                    }
                },
                StmtKind::Expr(expr) => self.scan_rewiden(expr, refs, out, stores),
            }
        }
    }

    /// One expression subtree. `refs` marks a nested-construct subtree:
    /// every binder reference it holds re-widens at the loop head. An
    /// ordinary subtree records only its assignment place roots.
    fn scan_rewiden(
        &self,
        expr: &Expr,
        refs: bool,
        out: &mut FxHashSet<Span>,
        stores: &mut FxHashSet<Span>,
    ) {
        match expr {
            Expr::Literal { .. } | Expr::RawStr { .. } | Expr::Path { .. } => {
                if refs && let Expr::Path { path, .. } = expr {
                    self.record_local(path, out);
                }
            },
            Expr::Str { parts, .. } => {
                for part in parts {
                    if let StrPart::Expr { expr, .. } = part {
                        self.scan_rewiden(expr, refs, out, stores);
                    }
                }
            },
            Expr::Struct { fields, .. } => {
                for (name, value) in fields {
                    match value {
                        Some(value) => self.scan_rewiden(value, refs, out, stores),
                        // Punning names the binder it reads.
                        None => {
                            if refs && let Some(Res::Local { bind }) = self.res.get(name.span) {
                                out.insert(*bind);
                            }
                        },
                    }
                }
            },
            Expr::Tuple { items, .. } | Expr::List { items, .. } => {
                for item in items {
                    self.scan_rewiden(item, refs, out, stores);
                }
            },
            Expr::Paren { inner, .. }
            | Expr::Try { expr: inner, .. }
            | Expr::Unary { expr: inner, .. }
            | Expr::Is { expr: inner, .. } => self.scan_rewiden(inner, refs, out, stores),
            Expr::Call {
                callee,
                args,
                trailing,
                ..
            } => {
                self.scan_rewiden(callee, refs, out, stores);
                for arg in args {
                    self.scan_rewiden(&arg.value, refs, out, stores);
                }
                // The block argument is a lambda, however spelled.
                if let Some(tail) = trailing {
                    self.scan_rewiden(tail, true, out, stores);
                }
            },
            Expr::Field { recv, .. } | Expr::FieldKey { recv, .. } => {
                self.scan_rewiden(recv, refs, out, stores);
            },
            Expr::Index { recv, index, .. } => {
                self.scan_rewiden(recv, refs, out, stores);
                self.scan_rewiden(index, refs, out, stores);
            },
            Expr::MapApply { key, value, .. } => {
                self.scan_rewiden(key, refs, out, stores);
                self.scan_rewiden(value, refs, out, stores);
            },
            Expr::FnType { .. } | Expr::Break(_) | Expr::Continue(_) | Expr::Invalid(_) => {},
            Expr::Binary { left, right, .. } => {
                self.scan_rewiden(left, refs, out, stores);
                self.scan_rewiden(right, refs, out, stores);
            },
            Expr::Assign { left, right, .. } => {
                self.record_place_root(left, out);
                // The whole-binding store replaces the binder's face;
                // the field and subscript chains write into the held
                // value and change no face.
                if let Expr::Path { path, .. } = peel_paren(left)
                    && path.segments.len() == 1
                {
                    self.record_local(path, stores);
                }
                if refs {
                    self.scan_rewiden(left, true, out, stores);
                }
                self.scan_rewiden(right, refs, out, stores);
            },
            Expr::Range { start, end, .. } => {
                self.scan_rewiden(start, refs, out, stores);
                self.scan_rewiden(end, refs, out, stores);
            },
            Expr::If {
                cond, then, else_, ..
            } => {
                self.scan_rewiden(cond, refs, out, stores);
                self.scan_rewiden_block(then, refs, out, stores);
                if let Some(else_) = else_ {
                    self.scan_rewiden(else_, refs, out, stores);
                }
            },
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.scan_rewiden(scrutinee, refs, out, stores);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.scan_rewiden(guard, refs, out, stores);
                    }
                    self.scan_rewiden(&arm.body, refs, out, stores);
                }
            },
            Expr::While { cond, body, .. } => {
                self.scan_rewiden(cond, true, out, stores);
                self.scan_rewiden_block(body, true, out, stores);
            },
            Expr::For { iter, body, .. } => {
                self.scan_rewiden(iter, true, out, stores);
                self.scan_rewiden(body, true, out, stores);
            },
            Expr::Return { expr, .. } => {
                if let Some(expr) = expr {
                    self.scan_rewiden(expr, refs, out, stores);
                }
            },
            Expr::Nursery { body, .. } | Expr::Spawn { body, .. } | Expr::Defer { body, .. } => {
                self.scan_rewiden_block(body, true, out, stores);
            },
            Expr::Lambda { body, .. } => self.scan_rewiden(body, true, out, stores),
            Expr::Block(block) => self.scan_rewiden_block(block, refs, out, stores),
        }
    }

    /// A single-segment path's local binder, when the name use resolved
    /// to one.
    fn record_local(&self, path: &Path, out: &mut FxHashSet<Span>) {
        let [only] = path.segments.as_slice() else {
            return;
        };
        if let Some(Res::Local { bind }) = self.res.get(only.span) {
            out.insert(*bind);
        }
    }

    /// The assignment place's root binder: the single-segment local path
    /// at the bottom of the field/index chain.
    fn record_place_root(&self, place: &Expr, out: &mut FxHashSet<Span>) {
        let mut root = peel_paren(place);
        loop {
            match root {
                Expr::Field { recv, .. }
                | Expr::Index { recv, .. }
                | Expr::FieldKey { recv, .. } => root = peel_paren(recv),
                Expr::Paren { inner, .. } => root = peel_paren(inner),
                Expr::Path { path, .. } => return self.record_local(path, out),
                _ => return,
            }
        }
    }
}
