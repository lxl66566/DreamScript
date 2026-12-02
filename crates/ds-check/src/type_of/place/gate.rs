//! The write gates one place root shares with a `mut` member call's receiver: a reference-deref
//! place refuses writes, and a `mut` window over an iterated, nursery-outlived or const root
//! refuses at the chain's root.

use super::super::*;

impl Bodies<'_> {
    /// Refuses one write through a checked reference's place, naming the
    /// routing the write took.
    pub(in crate::type_of) fn refuse_reference_write(&mut self, at: Span, label: &str) {
        self.error(
            ErrorCode::ReferencePlaceWritten,
            "a write through a `ref[t]` place refuses: `ref[t]` is the read-side grant, and \
             mutation runs through the owning arena's `mut` window"
                .to_owned(),
            at,
            label,
        );
    }

    /// One reference deref place: a call to the ambient `ref`'s `deref`
    /// member with no arguments and no trailing block. A write rooted
    /// here would store into the arena's element behind the read-side
    /// grant.
    pub(in crate::type_of) fn deref_place(&self, expr: &Expr) -> Option<Span> {
        let Expr::Call {
            callee,
            args,
            trailing,
            span,
            ..
        } = peel_paren(expr)
        else {
            return None;
        };
        if !args.is_empty() || trailing.is_some() {
            return None;
        }
        let Expr::Field { name, .. } = peel_paren(callee) else {
            return None;
        };
        if name.name != "deref" {
            return None;
        }
        let Some(Res::Dot(DotRes::Methods { candidates })) = self.res.get(name.span) else {
            return None;
        };
        candidates
            .iter()
            .any(|method| {
                matches!(
                    &self.package.method(*method).owner,
                    MethodOwner::Inherent(owner) if crate::import::is_reference_word(owner)
                )
            })
            .then_some(*span)
    }

    /// A write's place chain rooted at a reference deref: the direct
    /// place or a field/subscript chain descending through it.
    pub(super) fn deref_place_root(&self, expr: &Expr) -> Option<Span> {
        let mut recv = peel_paren(expr);
        loop {
            match recv {
                Expr::Field { recv: inner, .. }
                | Expr::FieldKey { recv: inner, .. }
                | Expr::Index { recv: inner, .. } => recv = peel_paren(inner),
                other => return self.deref_place(other),
            }
        }
    }
}

impl Bodies<'_> {
    /// The mut-window receiver gates a place chain's root shares with a
    /// `mut` member call's receiver: the for-in iterated binding (its
    /// element count froze at loop entry, DS3007), the nursery-outlived
    /// binding inside a spawned body, then the const-binding
    /// refusal itself (DS3006) — the place store is a `mut` window
    /// spelled as an assignment. Returns whether the site refused.
    pub(super) fn gate_mut_window_root(&mut self, root: &Ident, res: &Res) -> bool {
        let bind = match res {
            Res::Local { bind } => Some(IterBind::Local(*bind)),
            Res::Def(def) => Some(IterBind::Def(*def)),
            _ => None,
        };
        if let Some(bind) = bind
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
