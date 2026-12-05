//! The write gates one place root shares with a `mut` member call's receiver: a reference-deref
//! place refuses writes, and the root reads the shared receiver-gate walk the member spelling's
//! argument reads — a `mut` window over a cell-carrying, iterated, nursery-outlived or const root
//! refuses at the chain's root.

use super::super::*;

impl Bodies<'_> {
    /// Refuses one write through a checked reference's place, naming the
    /// routing the write took.
    pub(in crate::type_of) fn refuse_reference_write(&mut self, at: Span, label: &str) {
        self.error(
            ErrorCode::ReferencePlaceWritten,
            "a write through a `ref[t]` place refuses: `ref[t]` is the read-side grant, and \
             mutation runs through the owning container's members, never through the reference"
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
    /// `mut` member call's receiver, read from the window module's one
    /// shared walk: the shared-cell refusal (a cell-carrying receiver
    /// refuses before any step walks), the for-in iterated binding (its
    /// element count froze at loop entry, DS3007), the nursery-outlived
    /// binding inside a spawned body (DS3008), then the const-binding
    /// refusal itself (DS3006) — the place store is a `mut` window
    /// spelled as an assignment, so the root refuses identically at
    /// either spelling. Returns whether the site refused.
    pub(super) fn gate_mut_window_root(&mut self, root: &Ident, res: &Res) -> bool {
        self.mut_window_gates(root, res)
    }
}
