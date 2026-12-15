//! The refinement overlay's branch join: per binder, the union of the
//! arms' exit faces over the branch's entry state — the same shape the
//! affine pass's Delta join runs over entry states.

use ds_parse::StmtKind;

use super::super::*;

impl Bodies<'_> {
    /// The sticky face map's snapshot, taken at each arm's exit. Sticky
    /// keys only grow within a frame, so an arm's exit map carries every
    /// binder the arm (or anything before it) stored.
    pub(in crate::type_of) fn sticky_faces(&self) -> StickyFaces {
        self.stale_narrows.clone()
    }

    /// The branch entry's face snapshot: every live overlay binder's
    /// face, the sticky map's face authoritative where it holds. The
    /// arms' walks run over their own snapshots and restores, so only
    /// this clone keeps the entry faces readable at the join — a binder
    /// narrowed before the branch but stored only inside one arm must
    /// still contribute its entry narrow to the union.
    pub(in crate::type_of) fn entry_faces(&self) -> StickyFaces {
        let mut faces: StickyFaces = self.stale_narrows.clone();
        for bind in self.refined.live_keys() {
            if faces.contains_key(&bind) {
                continue;
            }
            if let Some(face) = self.refined.get(bind).copied() {
                faces.insert(bind, self.fold_face(bind, face));
            }
        }
        faces
    }

    /// One stored face folded against the binder's declared face: a face
    /// equal to the declared face is the overlay's top and records as
    /// absence, so a store of the declared union keeps the plain
    /// overlay-removal reading.
    pub(in crate::type_of) fn fold_face(&self, bind: Span, ty: Ty) -> Option<Ty> {
        let declared = self.locals.get(bind).map(|b| b.ty);
        match declared {
            Some(declared)
                if self.decls.universe.members(ty) == self.decls.universe.members(declared) =>
            {
                None
            },
            _ => Some(ty),
        }
    }

    fn union_face(&mut self, declared: Ty, acc: Option<Ty>, face: Option<Ty>) -> Option<Ty> {
        match (acc, face) {
            (None, _) | (_, None) => None,
            (Some(acc), Some(face)) => {
                let union = self.decls.universe.union(acc, face);
                if self.decls.universe.members(union) == self.decls.universe.members(declared) {
                    None
                } else {
                    Some(union)
                }
            },
        }
    }

    /// The whole-binding store's overlay write: the store leaves the
    /// binding at the stored value's own face (the value the store put
    /// there is the runtime fact), folded against the declared face so a
    /// store of the full annotation records as absence — the plain
    /// overlay-removal reading. Poisoned, diverging, and non-contained
    /// answers pass no value and reset to the declared face instead.
    /// The face lands in the sticky map, so every enclosing bracket's
    /// restore re-drops it after its replay; a later re-test narrows
    /// the sticky face through `apply_narrow`'s hook.
    pub(in crate::type_of) fn store_face(&mut self, bind: Span, value: Option<Ty>) {
        let face = value.and_then(|ty| self.fold_face(bind, ty));
        self.stale_narrows.insert(bind, face);
        match face {
            Some(face) => self.refined.insert_untracked(bind, face),
            None => self.refined.remove(bind),
        }
    }

    /// Writes one merged face into the continuation: the sticky map and
    /// the live overlay entry, untracked — the sticky map re-establishes
    /// the face at every later restore, so no log entry may replay over
    /// it.
    fn write_face(&mut self, bind: Span, face: Option<Ty>) {
        self.stale_narrows.insert(bind, face);
        match face {
            Some(face) => self.refined.insert_untracked(bind, face),
            None => self.refined.remove_untracked(bind),
        }
    }

    /// The branch join: per binder stored anywhere under the branch, the
    /// continuation face is the union of the non-diverging arms' exit
    /// faces — an arm that never touched the binder contributes the
    /// entry face, and a diverging arm contributes nothing (its path
    /// never reaches the join). `fallback_entry` adds the entry face as
    /// one more side: the fall-through paths of a match (guards,
    /// value-tested or non-exhaustive arms) read it. Disjoint tags keep
    /// the multi-member union face, where a read needing one member
    /// refuses and a later `is` test re-narrows; overlapping shapes fold
    /// only when the union equals the declared face.
    pub(in crate::type_of) fn join_branch(
        &mut self,
        entry: &StickyFaces,
        exits: &[BranchExit],
        fallback_entry: bool,
    ) {
        let binders: Vec<Span> = exits
            .iter()
            .flat_map(|exit| exit.faces.keys().copied())
            .collect();
        for bind in binders {
            let Some(declared) = self.locals.get(bind).map(|b| b.ty) else {
                continue;
            };
            let mut merged: Option<Option<Ty>> = None;
            for exit in exits {
                if exit.diverges {
                    continue;
                }
                let face = match exit.faces.get(&bind) {
                    Some(face) => *face,
                    None => entry.get(&bind).copied().unwrap_or(None),
                };
                merged = Some(match merged {
                    None => face,
                    Some(acc) => self.union_face(declared, acc, face),
                });
            }
            if fallback_entry {
                let face = entry.get(&bind).copied().unwrap_or(None);
                merged = Some(match merged {
                    None => face,
                    Some(acc) => self.union_face(declared, acc, face),
                });
            }
            let merged = merged.unwrap_or_else(|| entry.get(&bind).copied().unwrap_or(None));
            self.write_face(bind, merged);
        }
    }

    /// The loop exit join: the zero-iteration path always reads the
    /// entry face, so the body's exit faces union it. A body that can
    /// jump carries untracked mid-body faces on its jump paths (a
    /// `continue` before the tail's last store, a `break` after an
    /// earlier one), so its stored binders widen to the declared face.
    pub(in crate::type_of) fn join_loop_exit(
        &mut self,
        entry: &StickyFaces,
        exit: &StickyFaces,
        jumped: bool,
    ) {
        for (bind, exit_face) in exit {
            let Some(declared) = self.locals.get(*bind).map(|b| b.ty) else {
                continue;
            };
            let merged = if jumped {
                None
            } else {
                let entry_face = entry.get(bind).copied().unwrap_or(None);
                self.union_face(declared, *exit_face, entry_face)
            };
            self.write_face(*bind, merged);
        }
    }

    /// Whether the loop body can jump out of or over its tail with a
    /// `break`/`continue` bound to this loop: nested loops own their
    /// jumps, and lambda, spawned, and nursery bodies are their own
    /// frames where a loop exit is a stray; a block-local `fn` is a
    /// lambda frame. A `defer` body walks in the frame, so its jump
    /// counts.
    pub(in crate::type_of) fn block_can_jump(&self, block: &BlockExpr) -> bool {
        block.stmts.iter().any(|stmt| match &stmt.kind {
            StmtKind::Local(local) => self.expr_can_jump(&local.init),
            StmtKind::Fn(_) => false,
            StmtKind::Expr(expr) => self.expr_can_jump(expr),
        })
    }

    pub(in crate::type_of) fn expr_can_jump(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Break(_) | Expr::Continue(_) => true,
            // Nested loops own their jumps; lambda, spawned, and nursery
            // bodies are their own frames.
            Expr::Literal { .. }
            | Expr::RawStr { .. }
            | Expr::Path { .. }
            | Expr::FnType { .. }
            | Expr::Invalid(_)
            | Expr::While { .. }
            | Expr::For { .. }
            | Expr::Lambda { .. }
            | Expr::Nursery { .. }
            | Expr::Spawn { .. } => false,
            Expr::Str { parts, .. } => parts.iter().any(|part| match part {
                StrPart::Expr { expr, .. } => self.expr_can_jump(expr),
                _ => false,
            }),
            Expr::Struct { fields, .. } => fields.iter().any(|(_, value)| match value {
                Some(value) => self.expr_can_jump(value),
                None => false,
            }),
            Expr::Tuple { items, .. } | Expr::List { items, .. } => {
                items.iter().any(|item| self.expr_can_jump(item))
            },
            Expr::Paren { inner, .. }
            | Expr::Try { expr: inner, .. }
            | Expr::Unary { expr: inner, .. }
            | Expr::Is { expr: inner, .. } => self.expr_can_jump(inner),
            Expr::Call { callee, args, .. } => {
                self.expr_can_jump(callee) || args.iter().any(|arg| self.expr_can_jump(&arg.value))
            },
            Expr::Field { recv, .. } | Expr::FieldKey { recv, .. } => self.expr_can_jump(recv),
            Expr::Index { recv, index, .. } => {
                self.expr_can_jump(recv) || self.expr_can_jump(index)
            },
            Expr::MapApply { key, value, .. } => {
                self.expr_can_jump(key) || self.expr_can_jump(value)
            },
            Expr::Binary { left, right, .. }
            | Expr::Assign { left, right, .. }
            | Expr::Range {
                start: left,
                end: right,
                ..
            } => self.expr_can_jump(left) || self.expr_can_jump(right),
            Expr::If {
                cond, then, else_, ..
            } => {
                let else_jumps = match else_ {
                    Some(else_) => self.expr_can_jump(else_),
                    None => false,
                };
                self.expr_can_jump(cond) || self.block_can_jump(then) || else_jumps
            },
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.expr_can_jump(scrutinee)
                    || arms.iter().any(|arm| {
                        arm.guard
                            .as_ref()
                            .is_some_and(|guard| self.expr_can_jump(guard))
                            || self.expr_can_jump(&arm.body)
                    })
            },
            Expr::Return { expr, .. } => expr.as_ref().is_some_and(|expr| self.expr_can_jump(expr)),
            Expr::Defer { body, .. } => self.block_can_jump(body),
            Expr::Block(block) => self.block_can_jump(block),
        }
    }
}
