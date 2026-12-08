//! The `.err`/`.ok` handler arms: the handled set a difference-typed handler
//! resolves, and the one-lambda body walk it runs.

use super::super::super::*;

impl Bodies<'_> {
    /// Whether the receiver's checked type spells the tag word a handler
    /// dispatch tests: a union over several members, a declared enum, an
    /// enum application (a sole bare case lays out as its own Tag word, a
    /// sole payloaded case as the case's own field span), or a lone unit
    /// tag. The primitive scalars and `bytes` spell their own word, the
    /// containers, structs, tuples, and fn values carry no tag, and a type
    /// variable's word kind is the caller's runtime fact — a handler over
    /// any of them only ever trapped at lowering's tag read, so the
    /// caller gate refuses it here and the run never reaches the dispatch.
    pub(in crate::type_of) fn dispatches_a_tag(&self, total: Ty) -> bool {
        let members = self.decls.universe.members(total).to_vec();
        if members.len() >= 2 {
            return true;
        }
        let [atom] = members.as_slice() else {
            return false;
        };
        let Ok(decl) = self.decls.universe.atom_decl(*atom) else {
            return false;
        };
        match &decl.kind {
            AtomKind::Enum(_) => true,
            AtomKind::Unit => {
                !decl.name.starts_with('$')
                    && !matches!(
                        crate::import::primitive_word(&decl.name),
                        Some(
                            crate::import::PrimitiveWord::Scalar(_)
                                | crate::import::PrimitiveWord::Bytes
                        )
                    )
            },
            AtomKind::Apply(ctor, _) => {
                let enum_head = self
                    .decls
                    .defs_of_atoms
                    .get(ctor)
                    .is_some_and(|def| self.decls.enums.contains_key(def));
                if !enum_head {
                    return false;
                }
                match self.decls.apply_enums.get(atom) {
                    Some(cases) if cases.len() == 1 => cases[0].slots.is_none(),
                    _ => true,
                }
            },
            _ => false,
        }
    }

    /// `.err(h)`/`.ok(h)`: difference-typed handlers. The handled set
    /// is the handler's annotated parameter, or — unannotated — everything
    /// except what the handler's own result keeps of the operand; that set
    /// is the parameter's expected type.
    pub(in crate::type_of) fn err_ok(
        &mut self,
        recv: &Expr,
        name: &str,
        args: &[ds_parse::CallArg],
        span: Span,
    ) -> Val {
        let recv_val = self.expr(recv, None);
        let total = recv_val.ty;
        if args.len() != 1 {
            self.diags.push(
                Diagnostic::error(
                    ErrorCode::ArityMismatch,
                    format!("`.{name}` takes the handler lambda as its one argument"),
                )
                .with_primary(span, "wrong arity"),
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        let Expr::Lambda {
            params: handler_params,
            body,
            ..
        } = peel_paren(&args[0].value)
        else {
            self.error(
                ErrorCode::TypeMismatch,
                format!("`.{name}` handles through a lambda `(e) => ...`"),
                args[0].span,
                "not a handler lambda",
            );
            self.expr(&args[0].value, None);
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        let annotated = handler_params
            .first()
            .and_then(|p| p.ty.as_ref())
            .and_then(|t| self.solve_here(t));
        // The handler dispatches the receiver's tag word: a receiver whose
        // checked type carries none only ever trapped at lowering's tag
        // read, so the gate refuses here at the call's own span and the
        // run never reaches the dispatch. The body still walks, its own
        // diagnostics surfacing beside the gate.
        if !recv_val.poisoned && !self.dispatches_a_tag(total) {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "`.err`/`.ok` dispatch a union receiver; `{}` carries no tag word",
                    self.decls.universe.render(total)
                ),
                span,
                "receiver is not a union",
            );
            self.handler_body(handler_params, body, annotated.unwrap_or(total));
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        let diags_mark = self.diags.len();
        let value_pos = self.value_pos;
        let mut body_val = self.handler_body(handler_params, body, annotated.unwrap_or(total));
        let handled_set = if let Some(written) = annotated {
            written
        } else {
            let kept = self.decls.universe.inter(total, body_val.ty);
            let mut handled = self.decls.universe.diff(total, kept);
            // `.ok` on a `t | none` receiver whose body walk derives no
            // set defaults the handled side to the receiver minus
            // `none`: the handler reads as the present-value arm, the
            // `none` member flowing the remainder. `.err` keeps the
            // difference rule's own answer.
            if name == "ok"
                && self.decls.universe.is_empty(body_val.ty)
                && !self.decls.universe.is_empty(total)
                && !recv_val.poisoned
                && self.decls.universe.members(total).contains(&TypeId::NONE)
            {
                let present = self.none_ty();
                handled = self.decls.universe.diff(total, present);
            }
            // The handled members thread back as the parameter's expected
            // type: a handler covering a proper part of the operand checks
            // again with its parameter at that set, so a use of the
            // parameter at the handled type stands. The first walk's
            // diagnostics all sit inside the body it typed and the second
            // walk's replace them; one reported from elsewhere (a lazily
            // typed top-level binding's initializer) keeps the first walk.
            let remainder = self.decls.universe.diff(total, handled);
            if !self.decls.universe.is_empty(handled)
                && !self.decls.universe.is_empty(remainder)
                && self.diags[diags_mark..]
                    .iter()
                    .all(|diag| reported_in(diag, body.span()))
            {
                self.diags.truncate(diags_mark);
                self.value_pos = value_pos;
                body_val = self.handler_body(handler_params, body, handled);
            }
            handled
        };
        self.record_handler_handled(span, handled_set);
        let body_ty = body_val.ty;
        // An annotated handler disjoint from the operand refuses; an
        // unannotated one whose result keeps every member covers nothing
        // and leaves the operand whole.
        let overlap = self.decls.universe.inter(total, handled_set);
        if annotated.is_some()
            && self.decls.universe.is_empty(overlap)
            && !self.decls.universe.is_empty(total)
            && !recv_val.poisoned
        {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "the handler's `{}` handles `{}`, which `{}` does not carry",
                    name,
                    self.decls.universe.render(handled_set),
                    self.decls.universe.render(total)
                ),
                span,
                "disjoint handler",
            );
        }
        let remainder = self.decls.universe.diff(total, handled_set);
        // the result carries the handler's own answer beside the kept
        // side (the MapErr contract `fn(e) -> e2` answers `t | e2`): a
        // handler mapping the error onto a member the receiver never
        // carried must widen the answer in, or the recorded type omits
        // the only member the err arm ever writes. An answer that never
        // solves at the site (the `die` idiom: a generic extern whose
        // return variable no expectation feeds) names no knowable
        // member — a minted variable's atom name is the only `$` a
        // solved set can carry, surface names cannot spell it — and
        // contributes nothing.
        let answered = self.decls.universe.members(body_ty).iter().any(|m| {
            self.decls
                .universe
                .atom_decl(*m)
                .is_ok_and(|d| d.name.contains('$'))
        });
        let result =
            if answered { remainder } else { self.decls.universe.union(remainder, body_ty) };
        if self.decls.universe.is_empty(result)
            && !self.decls.universe.is_empty(total)
            && !recv_val.poisoned
        {
            self.error(
                ErrorCode::InferenceFailed,
                format!(
                    "`.{name}` leaves nothing: the handler consumed all of `{}`",
                    self.decls.universe.render(total)
                ),
                span,
                "empty remainder",
            );
        }
        Val {
            ty: result,
            diverges: false,
            poisoned: false,
        }
    }

    /// One handler lambda's body under its parameter's type: the first
    /// parameter binds immutably at `param_ty`, the body carries no
    /// expectation (its own answer is the result's own member), and the
    /// walk leaves no binding behind.
    pub(in crate::type_of) fn handler_body(
        &mut self,
        params: &[Param],
        body: &Expr,
        param_ty: Ty,
    ) -> Val {
        let saved = self.snapshot();
        if let Some(first) = params.first() {
            self.bind_local(first.name.span, Binding {
                ty: param_ty,
                mutable: false,
            });
        }
        let val = self.expr(body, None);
        self.restore(saved);
        val
    }
}
