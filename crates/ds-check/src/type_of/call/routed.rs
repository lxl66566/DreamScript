//! The routed answers a lambda argument settles once every argument had its binding turn.

use super::super::*;

impl Bodies<'_> {
    /// One lambda argument that took no return expectation, judged once
    /// every argument had its binding turn: the written return unified
    /// against the lambda's answer by first-order pattern match, and the
    /// solved parameter type is the contract. A concrete answer under
    /// a written return still holding an unsolved variable is the match
    /// failing on shape; otherwise a variable the parameter mentions that
    /// stayed unsolved names what no argument fixed. Answers whether this
    /// reported, so the call's result carries the poison and no
    /// instantiation records.
    pub(super) fn settle_routed_return(
        &mut self,
        param: &Type,
        fn_ret: &Type,
        val: Val,
        arg_span: Span,
        generics: &[GenericParam],
        subst: &FxHashMap<String, Ty>,
        span: Span,
    ) -> bool {
        if val.diverges || val.poisoned {
            return false;
        }
        let solved_ret = self.solve_with(fn_ret, subst, generics);
        let answer = self.decompose_fn(val.ty).map(|(_, ret)| ret);
        if let (Some(solved_ret), Some(answer)) = (solved_ret, answer)
            && self.has_hole(solved_ret)
            && !self.has_hole(answer)
            && !self.decls.universe.contains(solved_ret, answer)
        {
            let expected = self.solve_with(param, subst, generics);
            if let Some(expected) = expected
                && !self.decls.universe.is_empty(expected)
                && !self.expect_param_contains(val, param, expected, arg_span)
            {
                return true;
            }
        }
        let unbound: Vec<&str> = generics
            .iter()
            .filter(|generic| {
                type_mentions(param, &generic.name)
                    && subst.get(&generic.name).is_none_or(|ty| self.has_hole(*ty))
            })
            .map(|generic| generic.name.as_str())
            .collect();
        if !unbound.is_empty() {
            self.error(
                ErrorCode::InferenceFailed,
                format!(
                    "cannot infer `{}` from this call's arguments",
                    unbound.join("`, `")
                ),
                span,
                "unbound type variable",
            );
            return true;
        }
        // Every variable the parameter mentions solved: the solved
        // parameter is the contract, exactly as for any other argument.
        self.solve_with(param, subst, generics)
            .is_some_and(|expected| !self.expect_param_contains(val, param, expected, arg_span))
    }
}
