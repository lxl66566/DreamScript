//! The type-keyed surface: the receiver spellings a bare type name arrives
//! through, and the receiverless static member call it dispatches.

use super::super::super::*;

impl Bodies<'_> {
    /// The receiver of a type-keyed dot-call: a bare single-segment path
    /// (parentheses break the spelling, mirroring the resolver's side)
    /// whose recorded use names a type-namespace def, or an instantiated
    /// application — a one-argument bracket, a two-argument bracket, or
    /// a written application type carried by the fn-type node — whose
    /// head use names the type. The resolver made the namespace decision
    /// (locals and value defs shadow the type), so this only reads it
    /// back. The written application rides along when the receiver
    /// spells one, so the static tier solves the applied type the call
    /// dispatches.
    pub(in crate::type_of) fn type_keyed_receiver(
        &self,
        recv: &Expr,
    ) -> Option<(DefId, Span, Option<Type>)> {
        if let Expr::Path { path, .. } = recv {
            let [only] = path.segments.as_slice() else {
                return None;
            };
            return match self.res.get(only.span) {
                Some(Res::Def(def)) if self.package.def(*def).kind.in_type_namespace() => {
                    Some((*def, only.span, None))
                },
                _ => None,
            };
        }
        self.applied_receiver(recv)
    }

    /// The instantiated form of a type-keyed receiver: the head's
    /// recorded def plus the written application it dispatches. The
    /// bracket forms carry expression-position type spellings the
    /// checker rereads as types (the constructor-bracket convention);
    /// the fn-type node carries the written application itself — the
    /// synthesized spelling for shapes the brackets cannot express.
    pub(in crate::type_of) fn applied_receiver(
        &self,
        recv: &Expr,
    ) -> Option<(DefId, Span, Option<Type>)> {
        let (head_span, def, written): (Span, DefId, Option<Type>) = match recv {
            Expr::Index { recv, index, .. } => {
                let Expr::Path { span, path, .. } = recv.as_ref() else {
                    return None;
                };
                let [only] = path.segments.as_slice() else {
                    return None;
                };
                let def = self.recorded_type_def(only.span)?;
                let arg = Self::ctor_type_arg(index)?;
                (
                    only.span,
                    def,
                    Some(Type::Path {
                        span: *span,
                        path: path.clone(),
                        args: vec![arg],
                        delim: Delim::Bracket,
                    }),
                )
            },
            Expr::MapApply {
                span,
                head,
                key,
                value,
                ..
            } => {
                let def = self.recorded_type_def(head.span)?;
                let key = Self::ctor_type_arg(key)?;
                let value = Self::ctor_type_arg(value)?;
                (
                    head.span,
                    def,
                    Some(Type::Path {
                        span: *span,
                        path: Path {
                            span: head.span,
                            segments: vec![head.clone()],
                        },
                        args: vec![key, value],
                        delim: Delim::Bracket,
                    }),
                )
            },
            Expr::FnType { ty, .. } => {
                let Type::Path { path, args, .. } = ty.as_ref() else {
                    return None;
                };
                let [only] = path.segments.as_slice() else {
                    return None;
                };
                if args.is_empty() {
                    return None;
                }
                (
                    only.span,
                    self.recorded_type_def(only.span)?,
                    Some((**ty).clone()),
                )
            },
            _ => return None,
        };
        Some((def, head_span, written))
    }

    /// The type-namespace def a resolver-recorded use names, `None` when
    /// the span carries no type-namespace def.
    pub(in crate::type_of) fn recorded_type_def(&self, span: Span) -> Option<DefId> {
        match self.res.get(span) {
            Some(Res::Def(def)) if self.package.def(*def).kind.in_type_namespace() => Some(*def),
            _ => None,
        }
    }

    /// Refusal epilogue shared by `static_member_call`'s dead ends: the
    /// argument words are still walked so their own checks run, then the
    /// empty-typed value returns. `poisoned` is that value's cascade flag;
    /// `reported` raises `solve_reported` before the walk, as the drained
    /// words may observe it.
    pub(in crate::type_of) fn refuse_static_member_call(
        &mut self,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        poisoned: bool,
        reported: bool,
    ) -> Val {
        if reported {
            self.solve_reported = true;
        }
        for arg in args {
            self.expr(&arg.value, None);
        }
        if let Some(tail) = trailing {
            self.expr(tail, None);
        }
        Val {
            ty: self.empty(),
            diverges: false,
            poisoned,
        }
    }

    /// The type-keyed static member call: the
    /// receiver names a type, the member lives in that type's own impl,
    /// and the call carries no instance — resolution is a check-time
    /// fact keyed by the type alone. The resolver registered the
    /// type's members with that name as the candidates, so at most one
    /// exists (registration dedups by name and owner); the member must
    /// be receiverless, its owner's `Self` binds the call, and a
    /// generic impl's member refuses behind the bare type name alone —
    /// an instantiated receiver carries the type arguments, so it
    /// proceeds and stages the body's evidence exactly like a solved
    /// inherent dot-call.
    pub(in crate::type_of) fn static_member_call(
        &mut self,
        def: DefId,
        recv_span: Span,
        written: Option<&Type>,
        name: &Ident,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
    ) -> Val {
        let type_name = self.package.def(def).name.clone();
        // A missing record means the resolver reported the missing member at
        // the method position; the empty result must not cascade.
        let Some(Res::Dot(DotRes::Static { candidates })) = self.res.get(name.span) else {
            return self.refuse_static_member_call(args, trailing, true, true);
        };
        let Some(&method) = candidates.first() else {
            return self.refuse_static_member_call(args, trailing, true, true);
        };
        let Some(sig) = self.member_sig(method) else {
            self.error(
                ErrorCode::UnresolvedName,
                format!("member `{}` has no registered signature", name.name),
                span,
                "no signature",
            );
            return self.refuse_static_member_call(args, trailing, false, false);
        };
        // A receiver-taking member is not reachable through the type name
        // — the type-keyed surface serves receiverless members only.
        if sig.params.first().is_some_and(|p| p.name == "self") {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "member `{}` of `{}` takes a receiver; call it on a value of `{}`",
                    name.name, type_name, type_name
                ),
                span,
                "receiverless call of a receiver member",
            );
            return self.refuse_static_member_call(args, trailing, false, false);
        }
        // A generic impl's member cannot be spelled through the bare type
        // name: the call would need the impl's type arguments, and the
        // bare receiver position carries none. An instantiated receiver
        // carries them, so the refusal names the applied spelling.
        if written.is_none()
            && let Some(&impl_site) = self.decls.inherent_impls.get(&method)
            && self.decls.inherent_impl_bounds.contains_key(&impl_site)
        {
            self.error(
                ErrorCode::InferenceFailed,
                format!(
                    "member `{}` of `{}` lives in a generic impl; the type-keyed call needs the \
                     applied receiver `{}[...]`, which the bare type name cannot spell [H3]",
                    name.name, type_name, type_name
                ),
                span,
                "generic impl member",
            );
            return self.refuse_static_member_call(args, trailing, false, false);
        }
        // The owner's own type binds `Self` at the call: solved through
        // the normal name solver over the receiver's own spelling, so an
        // enum is the union of its cases and an alias its body — and an
        // instantiated receiver solves the applied type, whose
        // substitution the member's signature reads below.
        let owner_written = written.cloned().unwrap_or_else(|| Type::Path {
            span: recv_span,
            path: Path {
                span: recv_span,
                segments: vec![Ident {
                    span: recv_span,
                    name: type_name.clone(),
                }],
            },
            args: Vec::new(),
            delim: Delim::Bracket,
        });
        let Some(owner_ty) = self.solve_here(&owner_written) else {
            if let Some(applied) = &written {
                if !self.take_solve_reported() {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "the type-keyed receiver `{}` does not solve against the package \
                             declarations; {DECLARED_TYPE_ACTION}",
                            decls::render_type(applied)
                        ),
                        self.solve_span.unwrap_or(span),
                        "unsolvable application",
                    );
                }
                self.solve_reported = true;
            } else {
                self.error(
                    ErrorCode::UnresolvedName,
                    format!("`{type_name}` names no value-bearing type"),
                    span,
                    "no owner type",
                );
            }
            return self.refuse_static_member_call(args, trailing, false, false);
        };
        // The static dispatch record: the method id at the call's own
        // span, the same table a solved inherent dot-call records into —
        // the lowerer resolves the member's body through it and stages no
        // receiver word. A generic impl's body dispatches on runtime
        // evidence: the instantiated receiver records the serving
        // instance per declared bound under the application's
        // substitution, the value-receiver record's own mirror.
        self.record_inherent_call(span, method);
        self.method_selections.insert(name.span, method);
        if let Some(&impl_site) = self.decls.inherent_impls.get(&method)
            && let Some(record) = self.decls.inherent_impl_bounds.get(&impl_site).cloned()
        {
            let bounds = self.inherent_evidence(record.head, &record.conditions, owner_ty, span);
            if !bounds.is_empty() {
                self.record_inherent_bounds(span, bounds);
            }
        }
        self.member_call(
            method, &sig, owner_ty, None, args, trailing, span, None, None,
        )
    }
}
