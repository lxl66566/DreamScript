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
    /// plumbed here. Answers whether the refusal fired, so the
    /// containment gate keeps the fiber-confined root cause alone.
    pub(super) fn refuse_nursery_failure_payload(
        &mut self,
        callee: &str,
        val: Val,
        at: Span,
    ) -> bool {
        if self.spawn_depth > 0 && callee == "cancel" {
            return self.refuse_reference_payload(val.ty, at, "the nursery failure payload");
        }
        false
    }

    /// The `cancel` payload's boundary containment at the call's own
    /// span, mirroring the lowering's acceptance exactly. A spawned
    /// body's site (no intervening lambda or block-fn frame — their
    /// cancels answer their own frames) hands the payload to the
    /// nursery join, which re-spans it out through the enclosing
    /// function's return union: the return must spell the union (a
    /// member set under two has no tag word to re-span into) and hold
    /// every payload member. Any other in-fn site is a direct cancel
    /// aborting its own fiber — its payload surfaces as the fiber's
    /// error identity, so the membership alone proves. The `none`
    /// member keeps its runtime refusal: contained in the return union,
    /// it passes here and traps at the boundary's own check. A site
    /// whose payload already refused fiber-confined keeps that root
    /// cause, and a site with no enclosing declared return (top level)
    /// answers the cancel-outside-nursery gate, not this one.
    pub(super) fn gate_cancel_payload(
        &mut self,
        callee: &str,
        val: Val,
        at: Span,
        already_refused: bool,
    ) {
        if callee != "cancel" || already_refused || val.poisoned || self.ret_unresolved {
            return;
        }
        let Some(ret) = self.ret else { return };
        let ret_members = self.decls.universe.members(ret).to_vec();
        let spawned_direct = self
            .spawn_frames
            .last()
            .is_some_and(|&f| f == self.frame_depth);
        if spawned_direct && ret_members.len() < 2 {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "a `cancel` payload unions out through the enclosing function's return union; \
                     `{}` spells no union, so the nursery boundary has no tag word to carry it \
                     out through — spell the return with a success member (`t | none`)",
                    self.decls.universe.render(ret)
                ),
                at,
                "the enclosing return is not a union",
            );
            return;
        }
        if !self.decls.universe.contains(ret, val.ty) {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "a `cancel` payload's `{}` is not contained in the enclosing function's \
                     return union `{}`; the nursery boundary unions child errors out through the \
                     return",
                    self.decls.universe.render(val.ty),
                    self.decls.universe.render(ret)
                ),
                at,
                "payload outside the return union",
            );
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
