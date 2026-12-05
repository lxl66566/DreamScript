//! Mut windows at the call site: the iterated binding's identity, the enclosing for-in lookup, and
//! the `mut` window parameter's refusals.

use super::super::*;

/// One `mut` argument's storage reach: what the callee's mutations can
/// carry back to.
enum MutArg<'a> {
    /// A place: the argument's chain root with its resolution. The
    /// receiver gates key on the root.
    Place(&'a Ident, Res),
    /// A chain rooted at a reference deref: the deref call's span.
    Reference(Span),
    /// A value born at the argument's own spelling — a literal, a
    /// construction, or a minted case. Uniquely owned by construction,
    /// with no caller storage spelled to be misled.
    Fresh,
    /// A name the resolution table has not answered: the argument walk
    /// reports it, so the gates stay out of its way.
    Unresolved,
    /// A computed value rooted in no spelled storage: a plain call's
    /// answer, an operator result, a projection over either, or a
    /// qualified name. A window over one carries the callee's mutations
    /// nowhere.
    Dead,
}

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

    /// A `mut` window parameter's argument must root at a place whose
    /// storage the window can reach: the callee's mutations carry back
    /// to the root's storage, so the gates key on the chain's root the
    /// way the assignment door's do — `w.a` gates on `w`, `xs[0]` on
    /// `xs`. A value born at the argument's own spelling stays legal:
    /// uniquely owned by construction, with no caller storage spelled
    /// to be misled. Any other computed value refuses — its mutations
    /// die with the temporary, the silent drop the spelling cannot
    /// prove alive. A copyable binding still takes only a `var`
    /// receiver: copyable Ref words alias with no checker-visible
    /// trace, so exclusivity is proven by spelling the binder `var`.
    /// `~Copyable` receivers keep their linearity proof, so only a
    /// const binding of a copyable type is rejected. A hidden copy
    /// behind an alias would keep mutation invisible at the call site,
    /// so the spelling is corrected, never coerced.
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
            match self.mut_arg_reach(arg) {
                MutArg::Place(root, res) => {
                    self.mut_window_gates(root, &res);
                },
                MutArg::Reference(at) => {
                    self.refuse_reference_write(at, "`mut` window through a reference");
                },
                MutArg::Fresh | MutArg::Unresolved => {},
                MutArg::Dead => {
                    self.diags.push(
                        Diagnostic::error(
                            ErrorCode::TypeMismatch,
                            "this argument computes a value, so a `mut` window over it reaches no \
                             caller storage: the callee's mutations die with the temporary"
                                .to_owned(),
                        )
                        .with_primary(arg.span(), "mutations die with the temporary"),
                    );
                },
            }
        }
    }

    /// One `mut` argument's reach: a field/index chain descends to its
    /// root, a chain rooted anywhere else reads a computed value, and
    /// the unprojected spellings classify per their own shape.
    fn mut_arg_reach<'a>(&self, arg: &'a Expr) -> MutArg<'a> {
        let mut recv = peel_paren(arg);
        let mut projected = false;
        loop {
            match recv {
                Expr::Field { recv: inner, .. }
                | Expr::FieldKey { recv: inner, .. }
                | Expr::Index { recv: inner, .. } => {
                    projected = true;
                    recv = peel_paren(inner);
                },
                other => {
                    return match (projected, other) {
                        // the chain roots at a binding: the gates key on
                        // the root
                        (_, Expr::Path { path, .. }) if path.segments.len() == 1 => {
                            match self.res.get(path.segments[0].span) {
                                Some(res) => MutArg::Place(&path.segments[0], res.clone()),
                                None => MutArg::Unresolved,
                            }
                        },
                        // a projection rooted at a reference deref writes
                        // through the read-side grant
                        (true, base) => match self.deref_place(base) {
                            Some(at) => MutArg::Reference(at),
                            None => MutArg::Dead,
                        },
                        (false, base) => self.mut_arg_base(base),
                    };
                },
            }
        }
    }

    /// The unprojected base shapes: a qualified path classifies by its
    /// label (a minted case is born), the spelled constructions and
    /// literals are born, every other spelling computes.
    fn mut_arg_base<'a>(&self, base: &'a Expr) -> MutArg<'a> {
        match base {
            Expr::Path { path, .. } => self.born_case_path(path),
            Expr::Literal { .. }
            | Expr::Str { .. }
            | Expr::RawStr { .. }
            | Expr::Struct { .. }
            | Expr::List { .. }
            | Expr::Tuple { .. } => MutArg::Fresh,
            Expr::Call { callee, .. } => self.born_call(callee),
            _ => MutArg::Dead,
        }
    }

    /// A call is a born construction when its callee spells one: the
    /// generic application `list[t]()`, the map application
    /// `map[k, v]()`, or a case label minting its payload. A plain
    /// function's answer computes.
    fn born_call<'a>(&self, callee: &'a Expr) -> MutArg<'a> {
        match peel_paren(callee) {
            Expr::Index { .. } | Expr::MapApply { .. } => MutArg::Fresh,
            Expr::Path { path, .. } => self.born_case_path(path),
            _ => MutArg::Dead,
        }
    }

    /// A path is a born value when its label mints an enum case: the
    /// bare label or its payload-carrying call. Every other qualified
    /// name (a function item, a trait member) computes.
    fn born_case_path<'a>(&self, path: &Path) -> MutArg<'a> {
        let Some(last) = path.segments.last() else {
            return MutArg::Dead;
        };
        match self.res.get(last.span) {
            Some(Res::Def(def)) if self.package.def(*def).kind == DefKind::Case => MutArg::Fresh,
            _ => MutArg::Dead,
        }
    }

    /// The one receiver-gate walk both `mut` window spellings read: the
    /// member call's argument (this module) and the assignment place
    /// store's root (the place gate imports it), so a receiver refuses
    /// identically at either spelling. Keyed on the argument's root: a
    /// `mut` window over a shared cell refuses outright (no window ever
    /// hands out over the shared-handle domain — the single-fiber
    /// domain, not a count, makes each named member call exclusive, and
    /// `set` is the only write), then the enclosing for-in's iterated
    /// binding (DS3007), then a binding outliving the enclosing nursery
    /// block inside a spawned body (DS3008), then the const receiver
    /// itself (DS3006). Returns whether the site refused.
    pub(in crate::type_of) fn mut_window_gates(&mut self, root: &Ident, res: &Res) -> bool {
        let cell_ty = match res {
            Res::Local { bind } => self.locals.get(*bind).map(|b| b.ty),
            Res::Def(def) => Some(self.const_ty(*def, root.span).ty),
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
                         shared-handle domain — the single-fiber domain, not a count, makes each \
                         named member call exclusive, and `set` is the only write",
                        root.name
                    ),
                )
                .with_primary(root.span, "`mut` window over a cell"),
            );
            return true;
        }
        // A `mut` window over an enclosing for-in's iterated binding
        // refuses: the loop's element count froze at entry, so
        // the mid-loop mutation never joins this loop's walk — a
        // diagnostic refinement over the frozen-count semantics,
        // which stay the runtime guarantee. Only a mutable binding
        // records a window, so the const-receiver refusal below
        // never doubles with this one.
        let windowed = match res {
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
                        "`{}` is this loop's iterated binding; its element count froze at loop \
                         entry, so a `mut` window over it inside the body never joins this loop's \
                         walk",
                        root.name
                    ),
                )
                .with_primary(root.span, "mut window over the iterated binding")
                .with_secondary(iter_at, "iterated here"),
            );
            return true;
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
                let outlives = match res {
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
                        "`{}` outlives this nursery block; a spawned body may never hold a `mut` \
                         window over it",
                        root.name
                    ),
                )
                .with_primary(root.span, "mut window over an outlived binding")
                .with_secondary(nursery_at, "the nursery block joins here"),
            );
            return true;
        }
        let (binder, mutable, ty) = match res {
            Res::Local { bind } => {
                let Some(binding) = self.locals.get(*bind) else {
                    return false;
                };
                (*bind, binding.mutable, binding.ty)
            },
            Res::Def(def) => {
                let def_info = self.package.def(*def);
                if def_info.kind != DefKind::Const {
                    return false;
                }
                let Some(ty) = self.def_types.get(def).copied() else {
                    return false;
                };
                (def_info.span, false, ty)
            },
            _ => return false,
        };
        // An empty type is an inference failure the walk already
        // reported; a non-copyable receiver keeps its linearity proof.
        if mutable
            || self.decls.universe.is_empty(ty)
            || !crate::linearity::ty_copyable(self.decls, ty, &self.linear_vars)
        {
            return false;
        }
        self.diags.push(
            Diagnostic::error(
                ErrorCode::MutWindowConstReceiver,
                format!(
                    "`{}` is a `const` binding; a `mut` window needs a `var` receiver",
                    root.name
                ),
            )
            .with_secondary(binder, "bound here")
            .with_primary(root.span, "const receiver"),
        );
        true
    }
}
