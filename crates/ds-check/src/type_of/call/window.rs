//! Mut windows at the call site: the iterated binding's identity, the enclosing for-in lookup, and
//! the `mut` window parameter's refusals.

use super::super::*;

impl Bodies<'_> {
    /// The iterated iterable's binding identity when it is a bare name:
    /// only a mutable binding (a local `var` or a top-level `var`)
    /// can open a `mut` window over it later, so a const or computed
    /// iterable records nothing and every body read stays free.
    pub(in crate::type_of) fn iter_window(&self, iter: &Expr) -> Option<IterWindow> {
        let Expr::Path { path, .. } = iter else {
            return None;
        };
        let [only] = path.segments.as_slice() else {
            return None;
        };
        let bind = match self.res.get(only.span) {
            Some(Res::Local { bind }) => self
                .locals
                .get(*bind)
                .is_some_and(|binding| binding.mutable)
                .then_some(IterBind::Local(*bind)),
            Some(Res::Def(def)) => {
                (self.package.def(*def).kind == DefKind::Var).then_some(IterBind::Def(*def))
            },
            _ => None,
        }?;
        Some(IterWindow {
            bind,
            iter_at: only.span,
        })
    }

    /// The innermost enclosing for-in iterating `bind`, by its loop
    /// head's iterable use.
    pub(in crate::type_of) fn iterated_at(&self, bind: IterBind) -> Option<Span> {
        self.for_iters
            .iter()
            .rev()
            .find(|window| window.bind == bind)
            .map(|window| window.iter_at)
    }

    /// A `mut` window parameter over a copyable binding takes only a
    /// `var` receiver: copyable Ref words alias with no
    /// checker-visible trace, so exclusivity is proven by spelling the
    /// binder `var`. `~Copyable` receivers keep their linearity proof and
    /// fresh rvalues are uniquely owned by construction, so only a const
    /// binding of a copyable type is rejected. A hidden copy behind an
    /// alias would keep mutation invisible at the call site, so the
    /// spelling is corrected, never coerced.
    pub(super) fn check_mut_window_args(&mut self, slots: &[Option<&Expr>], params: &[ParamSig]) {
        for (slot, param) in slots.iter().zip(params.iter()) {
            if !matches!(param.mode, ds_parse::ParamMode::Mut(_)) {
                continue;
            }
            let Some(arg) = slot else { continue };
            if self.deref_place(arg).is_some() {
                self.refuse_reference_write(arg.span(), "`mut` window through a reference");
                continue;
            }
            let Expr::Path { path, .. } = peel_paren(arg) else {
                continue;
            };
            let [only] = path.segments.as_slice() else {
                continue
            };
            let Some(res) = self.res.get(only.span).cloned() else {
                continue;
            };
            // A `mut` window over a shared cell refuses outright: no
            // window ever hands out over the shared-handle domain — the
            // single-fiber domain, not a count, makes each named member
            // call exclusive, and `set` is the only write.
            let cell_ty = match &res {
                Res::Local { bind } => self.locals.get(*bind).map(|b| b.ty),
                Res::Def(def) => Some(self.const_ty(*def, only.span).ty),
                _ => None,
            };
            if let Some(ty) = cell_ty
                && crate::linearity::ty_mentions_cell(self.decls, ty)
            {
                self.diags.push(
                    Diagnostic::error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "`{}` carries a shared cell; a `mut` window never hands out over the \
                             shared-handle domain — the single-fiber domain, not a count, makes \
                             each named member call exclusive, and `set` is the only write",
                            only.name
                        ),
                    )
                    .with_primary(only.span, "`mut` window over a cell"),
                );
                continue;
            }
            // A `mut` window over an enclosing for-in's iterated binding
            // refuses: the loop's element count froze at entry, so
            // the mid-loop mutation never joins this loop's walk — a
            // diagnostic refinement over the frozen-count semantics,
            // which stay the runtime guarantee. Only a mutable binding
            // records a window, so the const-receiver refusal below
            // never doubles with this one.
            let windowed = match &res {
                Res::Local { bind } => Some(IterBind::Local(*bind)),
                Res::Def(def) => Some(IterBind::Def(*def)),
                _ => None,
            };
            if let Some(bind) = windowed
                && let Some(iter_at) = self.iterated_at(bind)
            {
                self.diags.push(
                    Diagnostic::error(
                        ErrorCode::ForIterMutWindow,
                        format!(
                            "`{}` is this loop's iterated binding; its element count froze at \
                             loop entry, so a `mut` window over it inside the body never joins \
                             this loop's walk",
                            only.name
                        ),
                    )
                    .with_primary(only.span, "mut window over the iterated binding")
                    .with_secondary(iter_at, "iterated here"),
                );
                continue;
            }
            // A `mut` window over a binding outliving the enclosing
            // nursery block refuses inside a spawned body: once a child
            // can park on a world op the drive interleaves siblings, so a
            // mutation of a binding that survives the join has no sequenced
            // observer — the refusal permanent and drive-independent.
            // Bindings the block itself introduced die with it after
            // the join, so a window over one of those stays legal, and
            // the parent's own statements in the block sequence with
            // its spawns by construction, so only the spawned body is
            // refused. A top-level `var` always outlives the block.
            if self.spawn_depth > 0
                && let Some((outlives, nursery_at)) = self.nursery_scopes.last().map(|scope| {
                    let outlives = match &res {
                        Res::Local { bind } => scope.outlived.contains(bind),
                        Res::Def(def) => self.package.def(*def).kind == DefKind::Var,
                        _ => false,
                    };
                    (outlives, scope.at)
                })
                && outlives
            {
                self.diags.push(
                    Diagnostic::error(
                        ErrorCode::SpawnOutlivedMutWindow,
                        format!(
                            "`{}` outlives this nursery block; a spawned body may never hold a \
                             `mut` window over it",
                            only.name
                        ),
                    )
                    .with_primary(only.span, "mut window over an outlived binding")
                    .with_secondary(nursery_at, "the nursery block joins here"),
                );
                continue;
            }
            let (binder, mutable, ty) = match res {
                Res::Local { bind } => {
                    let Some(binding) = self.locals.get(bind) else {
                        continue
                    };
                    (bind, binding.mutable, binding.ty)
                },
                Res::Def(def) => {
                    let def_info = self.package.def(def);
                    if def_info.kind != DefKind::Const {
                        continue;
                    }
                    let Some(ty) = self.def_types.get(&def).copied() else {
                        continue;
                    };
                    (def_info.span, false, ty)
                },
                _ => continue,
            };
            // An empty type is an inference failure the walk already
            // reported; a non-copyable receiver keeps its linearity proof.
            if mutable
                || self.decls.universe.is_empty(ty)
                || !crate::linearity::ty_copyable(self.decls, ty, &self.linear_vars)
            {
                continue;
            }
            self.diags.push(
                Diagnostic::error(
                    ErrorCode::MutWindowConstReceiver,
                    format!(
                        "`{}` is a `const` binding; a `mut` window needs a `var` receiver",
                        only.name
                    ),
                )
                .with_secondary(binder, "bound here")
                .with_primary(only.span, "const receiver"),
            );
        }
    }
}
