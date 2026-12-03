//! The spawn and fiber seams: the `cancel` refinement inside spawned bodies and the payload
//! refusals across a fiber boundary.

use super::super::*;

impl Bodies<'_> {
    /// The spawn-scoped `cancel` refinement: inside a spawned body
    /// a `cancel` call is the child's deliberate failure — the fiber
    /// dies at the call, so it never answers, and the staging
    /// signature's unit drops out of the body's own unions (a match's
    /// `cancel` arm contributes nothing to the answer the join
    /// collects). Outside spawned bodies the declared signature stands
    /// unchanged. The spelling is recognized like the ambient's other
    /// compiler-required names (`none`): by its name — the ambient's
    /// `cancel` is the only declaration honest code reaches inside a
    /// spawned body.
    pub(super) fn spawn_cancel_refines(&mut self, def: DefId, mut val: Val) -> Val {
        if self.spawn_depth > 0 && self.package.def(def).name == "cancel" {
            val.diverges = true;
        }
        val
    }

    /// The nursery failure payload crosses the fiber boundary too: a
    /// spawned body's `cancel` argument would name a foreign store's
    /// arena object on the nursery scope's side. The site keeps the
    /// established name-based convention of the spawn refinements —
    /// the seam's other `cancel` recognition documents why: the
    /// ambient's `cancel` is the only declaration honest code reaches
    /// inside a spawned body — so no structural identity check is
    /// plumbed here.
    pub(super) fn refuse_nursery_failure_payload(&mut self, callee: &str, val: Val, at: Span) {
        if self.spawn_depth > 0 && callee == "cancel" {
            self.refuse_reference_payload(val.ty, at, "the nursery failure payload");
        }
    }

    /// Refuses one payload whose type transitively carries a
    /// fiber-confined word at a fiber seam: the words would name a
    /// foreign store's object on the far side. The reference and the
    /// shared cell share the discipline — each names an object on one
    /// fiber's own store — and keep their own vocabulary here.
    pub(super) fn refuse_reference_payload(&mut self, ty: Ty, at: Span, seam: &str) -> bool {
        let Some(word) = crate::linearity::ty_fiber_confined(self.decls, ty) else {
            return false;
        };
        let (message, label) = match word {
            crate::linearity::ConfinedWord::Reference => (
                format!(
                    "{seam} carries a checked reference across a fiber boundary; a reference's \
                     domain is the arena's owning fiber"
                ),
                "reference across a fiber boundary",
            ),
            crate::linearity::ConfinedWord::Cell => (
                format!(
                    "{seam} carries a shared cell across a fiber boundary; a cell's domain is its \
                     owning fiber"
                ),
                "cell across a fiber boundary",
            ),
        };
        self.error(ErrorCode::ReferenceAcrossFiber, message, at, label);
        true
    }
}
