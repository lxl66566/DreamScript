//! The `?` propagation: the success part survives the enclosing return union, every propagated
//! member is contained in it, and a failure with nowhere to ride refuses.

use super::super::*;

impl Bodies<'_> {
    /// `e?` propagation: the success part survives, every propagated member
    /// must be contained in the written return union.
    pub(in crate::type_of) fn try_expr(
        &mut self,
        operand: &Expr,
        expected: Option<Ty>,
        span: Span,
    ) -> Val {
        let val = self.expr(operand, None);
        let total = val.ty;
        let ret = self.ret;
        let (ok, propagated) = match (expected, ret) {
            (Some(expected), _) => {
                let ok = self.decls.universe.inter(total, expected);
                let propagated = self.decls.universe.diff(total, expected);
                (ok, propagated)
            },
            (None, Some(ret)) => {
                // A unit return is the one destination no failure can
                // ride: the operand's whole union stays in the value and
                // every failure member swallows silently. The refusal
                // names the operand and the explicit spellings out of
                // the swallow.
                let split = self.decls.universe.inter(total, ret);
                let nowhere = !val.poisoned
                    && !self.decls.universe.is_empty(total)
                    && ret == self.unit()
                    && self.decls.universe.is_empty(split);
                if nowhere {
                    self.error(
                        ErrorCode::PropagationNotContained,
                        format!(
                            "`?` on `{}` has nowhere to propagate: the return type `()` carries \
                             no member a failure can ride, so the failure swallows; narrow with \
                             `is`, extract with the unwrap family, or declare a failing return \
                             type",
                            self.decls.universe.render(total)
                        ),
                        span,
                        "the failure swallows",
                    );
                    return Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: true,
                    };
                }
                let ok = self.decls.universe.diff(total, ret);
                let propagated = self.decls.universe.inter(total, ret);
                // The operator propagates a member out through the
                // return union: an operand sharing none of its members
                // rides nothing, and the spelling would run as a
                // silent identity over the whole value. The extraction
                // family refuses the same receiver shape, and a
                // poisoned operand's own report stands alone.
                if !val.poisoned
                    && !self.decls.universe.is_empty(total)
                    && self.decls.universe.is_empty(propagated)
                {
                    self.error(
                        ErrorCode::PropagationNotContained,
                        format!(
                            "`?` on `{}` propagates nothing: the return union `{}` shares none of \
                             its members, so the operator would run as an identity over the whole \
                             value; narrow with `is`, extract with the unwrap family, or declare \
                             the return carrying the failure member",
                            self.decls.universe.render(total),
                            self.decls.universe.render(ret)
                        ),
                        span,
                        "nothing to propagate",
                    );
                    return Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: true,
                    };
                }
                // The split reads R-members as the propagated failures. A
                // known failure member surviving into the value means the
                // return union cannot carry it; reporting here names the
                // `?` and the union, where the body's containment check
                // would surface the leaked type alone.
                let leaks_failure = !val.poisoned
                    && self.decls.universe.members(ok).iter().any(|&m| {
                        self.decls
                            .universe
                            .atom_decl(m)
                            .is_ok_and(|d| FAILURE_TAXONOMY.contains(&d.name.as_str()))
                    });
                if leaks_failure {
                    self.error(
                        ErrorCode::PropagationNotContained,
                        format!(
                            "`?` on `{}` leaves its failure in the value: the return union `{}` \
                             does not contain it",
                            self.decls.universe.render(total),
                            self.decls.universe.render(ret)
                        ),
                        span,
                        "failure stays in the value",
                    );
                    return Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: true,
                    };
                }
                // The operand fully contained in the return union: every
                // member rides out through it and the unannotated binding
                // keeps nothing. The checker can name the success side —
                // the operand minus its failure face — so the note spells
                // the annotated binding that keeps it, beside the tail
                // spelling that runs the whole union through as the
                // return.
                if self.decls.universe.is_empty(ok)
                    && !self.decls.universe.is_empty(total)
                    && !val.poisoned
                {
                    let failures = self.failure_face(total);
                    let success = self.decls.universe.diff(total, failures);
                    if !self.decls.universe.is_empty(success) {
                        let diag = Diagnostic::error(
                            ErrorCode::EmptyRemainder,
                            format!(
                                "`?` leaves nothing: every member of `{}` propagates into the \
                                 enclosing return union",
                                self.decls.universe.render(total)
                            ),
                        )
                        .with_primary(span, "empty success part")
                        .with_note(format!(
                            "keep the success side with an annotated binding (`const t: {} = \
                             ...?`), or leave the `?` in tail position",
                            self.decls.universe.render(success)
                        ));
                        self.diags.push(diag);
                        return Val {
                            ty: ok,
                            diverges: false,
                            poisoned: val.poisoned,
                        };
                    }
                }
                (ok, propagated)
            },
            (None, None) => {
                // No return union to split against: a top-level
                // initializer (no enclosing function), a fn without a
                // declared return, or a lambda whose return is inferred
                // (no annotation, or a bare type-variable expectation
                // from a generic callee) — the split needs a known
                // destination, never a silent whole-union bind.
                self.error(
                    ErrorCode::PropagationNotContained,
                    "`?` needs an enclosing return union to propagate into".to_owned(),
                    span,
                    "stray propagation",
                );
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                };
            },
        };
        if let Some(ret) = ret {
            let escape = self.decls.universe.diff(propagated, ret);
            if !self.decls.universe.is_empty(escape) && !val.poisoned {
                self.error(
                    ErrorCode::PropagationNotContained,
                    format!(
                        "`?` propagates `{}`, which the return union `{}` does not contain",
                        self.decls.universe.render(escape),
                        self.decls.universe.render(ret)
                    ),
                    span,
                    "not contained",
                );
            }
        }
        if self.decls.universe.is_empty(ok) && !self.decls.universe.is_empty(total) && !val.poisoned
        {
            self.error(
                ErrorCode::EmptyRemainder,
                format!(
                    "`?` leaves nothing: every member of `{}` propagates",
                    self.decls.universe.render(total)
                ),
                span,
                "empty success part",
            );
        }
        Val {
            ty: ok,
            diverges: false,
            poisoned: val.poisoned,
        }
    }
}
