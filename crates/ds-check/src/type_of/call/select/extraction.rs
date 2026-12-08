//! The extraction family behind result types: the family member a call
//! addresses, its failure-taxonomy face, and the call's local typing.

use super::super::super::*;

impl Bodies<'_> {
    /// The family member a call addresses, when the callee's shape could
    /// be the ambient's: a generic function of the family name and
    /// two-parameter arity. Without the ambient, a same-named generic
    /// function rides the family rules (the natives' name-routing
    /// hazard, unchanged).
    pub(in crate::type_of) fn extraction_kind(
        &self,
        def: DefId,
        sig: &FnSig,
    ) -> Option<Extraction> {
        let kind = Extraction::of_name(&self.package.def(def).name)?;
        (!sig.generics.is_empty() && sig.params.len() == 2).then_some(kind)
    }

    /// The receiver's failure-taxonomy face: the members the ambient
    /// failure taxonomy (the shared `FAILURE_TAXONOMY` row) declares,
    /// their case members included, and the empty set when the
    /// receiver carries none. The unannotated `map_err` handler maps this
    /// face: it is the one error side the checker can name without a
    /// written annotation. The taxonomy's own spelling decides, a user
    /// type shadowing a taxonomy name reading exactly as a written
    /// annotation would.
    pub(in crate::type_of) fn failure_face(&mut self, total: Ty) -> Ty {
        let taxonomy: Vec<DefId> = FAILURE_TAXONOMY
            .into_iter()
            .filter_map(|name| self.package.lookup_type(name))
            .collect();
        if taxonomy.is_empty() {
            return self.empty();
        }
        let members = self.decls.universe.members(total).to_vec();
        let mut face = self.empty();
        for member in members {
            let owned = self
                .decls
                .defs_of_atoms
                .get(&member)
                .copied()
                .is_some_and(|def| {
                    taxonomy.contains(&def)
                        || self
                            .decls
                            .cases
                            .get(&def)
                            .is_some_and(|case| taxonomy.contains(&case.enum_def))
                });
            if owned && let Some(member_ty) = self.decls.universe.atom_ty(member).ok() {
                face = self.decls.universe.union(face, member_ty);
            }
        }
        face
    }

    /// One extraction-family call: the receiver and one argument,
    /// typed locally against the checked receiver's members. The eager
    /// `unwrap_or` binds its fallback to the extracted type, the lazy
    /// `unwrap_or_else` checks a zero-parameter lambda against it, `ok_or`
    /// unions the new member in, and `map_err` handles the written
    /// parameter or, without one, the receiver's failure-taxonomy face,
    /// the ok side surviving beside the handler's own result.
    pub(in crate::type_of) fn extraction_call(
        &mut self,
        kind: Extraction,
        fed: Option<&Expr>,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
    ) -> Val {
        if trailing.is_some() {
            self.error(
                ErrorCode::ArityMismatch,
                format!(
                    "`{}` takes no trailing block argument; write the lambda inline",
                    kind.name()
                ),
                span,
                "extra argument",
            );
            return self.empty_val();
        }
        let (recv, arg): (&Expr, &Expr) = match (fed, args) {
            (Some(recv), [only]) => (recv, &only.value),
            (None, [recv, arg]) => (&recv.value, &arg.value),
            _ => {
                self.error(
                    ErrorCode::ArityMismatch,
                    format!("`{}` takes the receiver and one argument", kind.name()),
                    span,
                    "wrong arity",
                );
                return self.empty_val();
            },
        };
        if args.iter().any(|arg| arg.name.is_some()) {
            self.error(
                ErrorCode::ArityMismatch,
                format!("`{}` takes positional arguments only", kind.name()),
                span,
                "named argument",
            );
            return self.empty_val();
        }
        match kind {
            Extraction::UnwrapOr | Extraction::UnwrapOrElse | Extraction::OkOr => {
                let recv_val = self.expr(recv, None);
                let total = recv_val.ty;
                let name = kind.name();
                let none = self.none_ty();
                if !self.decls.universe.contains(total, none) {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "`{name}` extracts a `t | none` receiver; `{}` carries no `none` \
                             member",
                            self.decls.universe.render(total)
                        ),
                        span,
                        "receiver is not optional",
                    );
                    self.expr(arg, None);
                    return self.empty_val();
                }
                let extracted = self.decls.universe.diff(total, none);
                if self.decls.universe.is_empty(extracted) {
                    self.error(
                        ErrorCode::InferenceFailed,
                        format!("`{name}` over `none` leaves nothing to extract"),
                        span,
                        "empty extraction",
                    );
                    self.expr(arg, None);
                    return self.empty_val();
                }
                match kind {
                    Extraction::UnwrapOr => {
                        let arg_val = self.expr(arg, None);
                        if !self.decls.universe.contains(extracted, arg_val.ty) {
                            self.error(
                                ErrorCode::TypeMismatch,
                                format!(
                                    "the fallback `{}` does not meet the extracted type `{}`",
                                    self.decls.universe.render(arg_val.ty),
                                    self.decls.universe.render(extracted)
                                ),
                                span,
                                "fallback mismatch",
                            );
                            return self.empty_val();
                        }
                        Val {
                            ty: extracted,
                            diverges: false,
                            poisoned: false,
                        }
                    },
                    Extraction::UnwrapOrElse => {
                        let Expr::Lambda { params, body, .. } = peel_paren(arg) else {
                            self.error(
                                ErrorCode::TypeMismatch,
                                format!(
                                    "`{name}` takes a `fn() -> t` lambda that inlines at the call \
                                     site"
                                ),
                                arg.span(),
                                "not a fallback lambda",
                            );
                            self.expr(arg, None);
                            return self.empty_val();
                        };
                        if !params.is_empty() {
                            self.error(
                                ErrorCode::ArityMismatch,
                                "the fallback lambda takes no parameters".to_owned(),
                                arg.span(),
                                "wrong lambda arity",
                            );
                            return self.empty_val();
                        }
                        let saved = self.snapshot();
                        let body_val = self.expr(body, Some(extracted));
                        self.restore(saved);
                        if !self.decls.universe.contains(extracted, body_val.ty) {
                            self.error(
                                ErrorCode::TypeMismatch,
                                format!(
                                    "the fallback lambda's `{}` does not meet the extracted type \
                                     `{}`",
                                    self.decls.universe.render(body_val.ty),
                                    self.decls.universe.render(extracted)
                                ),
                                span,
                                "fallback mismatch",
                            );
                            return self.empty_val();
                        }
                        Val {
                            ty: extracted,
                            diverges: false,
                            poisoned: false,
                        }
                    },
                    Extraction::OkOr => {
                        let arg_val = self.expr(arg, None);
                        Val {
                            ty: self.decls.universe.union(extracted, arg_val.ty),
                            diverges: false,
                            poisoned: false,
                        }
                    },
                    Extraction::MapErr => unreachable!("the optional arm owns three of four"),
                }
            },
            Extraction::MapErr => {
                let Expr::Lambda {
                    params: handler_params,
                    body,
                    ..
                } = peel_paren(arg)
                else {
                    self.error(
                        ErrorCode::TypeMismatch,
                        "`map_err` takes a one-parameter lambda `(e) => ...`".to_owned(),
                        arg.span(),
                        "not a handler lambda",
                    );
                    self.expr(arg, None);
                    return self.empty_val();
                };
                let [param] = handler_params.as_slice() else {
                    self.error(
                        ErrorCode::ArityMismatch,
                        "`map_err` takes a one-parameter lambda".to_owned(),
                        arg.span(),
                        "wrong lambda arity",
                    );
                    return self.empty_val();
                };
                let recv_val = self.expr(recv, None);
                let total = recv_val.ty;
                let annotated = param.ty.as_ref().and_then(|t| self.solve_here(t));
                // The same receiver gate the `.err`/`.ok` handlers carry:
                // the handler inlines over the receiver's tag word, and a
                // receiver whose checked type carries none only ever
                // trapped at lowering's tag read, so the gate refuses here
                // at the call's own span. The body still walks, its own
                // diagnostics surfacing beside the gate.
                if !recv_val.poisoned && !self.dispatches_a_tag(total) {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "`map_err` dispatches a union receiver; `{}` carries no tag word",
                            self.decls.universe.render(total)
                        ),
                        span,
                        "receiver is not a union",
                    );
                    self.handler_body(handler_params, body, annotated.unwrap_or(total));
                    return self.empty_val();
                }
                let diags_mark = self.diags.len();
                let value_pos = self.value_pos;
                let mut body_val =
                    self.handler_body(handler_params, body, annotated.unwrap_or(total));
                let handled_set = if let Some(written) = annotated {
                    written
                } else {
                    // The unannotated handler maps the receiver's
                    // failure-family face: the ambient taxonomy is the one
                    // error side the checker can name without a written
                    // annotation, and the signature (`fn(e) -> e2`) replaces
                    // exactly that face, the value members surviving into
                    // the answer beside the handler's own result. Reading
                    // the handler's answer against the receiver (the kept
                    // rule the `.err`/`.ok` handlers use) declares the
                    // whole receiver handled whenever the mapped face is
                    // fresh, and the value members drop out of the answer.
                    let mapped = self.failure_face(total);
                    let remainder = self.decls.universe.diff(total, mapped);
                    if !self.decls.universe.is_empty(mapped)
                        && !self.decls.universe.is_empty(remainder)
                        && self.diags[diags_mark..]
                            .iter()
                            .all(|diag| reported_in(diag, body.span()))
                    {
                        // The body re-walks with its parameter at the
                        // mapped face, a lambda reading `e` seeing the
                        // error side alone; the first walk's body-local
                        // diagnostics replace.
                        self.diags.truncate(diags_mark);
                        self.value_pos = value_pos;
                        body_val = self.handler_body(handler_params, body, mapped);
                    }
                    mapped
                };
                // The derived handled set reaches lowering as the per-site
                // record, the same channel the `.err`/`.ok` handlers use:
                // without it the dispatch falls back to the site-local
                // kept rule, which routes the whole receiver to a fresh
                // mapped answer and drops the value members the checked
                // answer keeps.
                self.record_handler_handled(span, handled_set);
                let overlap = self.decls.universe.inter(total, handled_set);
                if self.decls.universe.is_empty(overlap) && !self.decls.universe.is_empty(total) {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "`map_err` handles `{}`, which `{}` does not carry",
                            self.decls.universe.render(handled_set),
                            self.decls.universe.render(total)
                        ),
                        span,
                        "disjoint handler",
                    );
                    return self.empty_val();
                }
                let remainder = self.decls.universe.diff(total, handled_set);
                let result = self.decls.universe.union(remainder, body_val.ty);
                if self.decls.universe.is_empty(result) && !self.decls.universe.is_empty(total) {
                    self.error(
                        ErrorCode::InferenceFailed,
                        format!(
                            "`map_err` leaves nothing: the handler consumed all of `{}`",
                            self.decls.universe.render(total)
                        ),
                        span,
                        "empty remainder",
                    );
                    return self.empty_val();
                }
                Val {
                    ty: result,
                    diverges: false,
                    poisoned: false,
                }
            },
        }
    }
}
