//! Method-candidate selection by receiver type, and the receiver-acceptance
//! predicates a dot-call's free tier decides with.

use super::super::super::*;
use crate::atom::AtomKind;

impl Bodies<'_> {
    /// Method-candidate selection: candidates narrow by receiver
    /// type — trait members through the instance environment (or an
    /// in-scope assumption), inherent members by owner type; survivors
    /// beyond one are true ambiguity, never a priority order.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::type_of) fn method_select(
        &mut self,
        callee: &Expr,
        recv: &Expr,
        name: &Ident,
        candidates: &[MethodId],
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
        selection: Option<&Ident>,
    ) -> Val {
        let recv_val = self.expr(recv, None);
        self.method_select_typed(
            callee, recv, recv_val, name, candidates, args, trailing, span, selection,
        )
    }

    /// The candidate selection over a receiver already typed once (the
    /// free-tier fallback's entry): identical to [`Self::method_select`]
    /// apart from the pre-typed receiver, whose second typing would
    /// double every diagnostic an erroneous receiver already reported.
    /// A selection narrows every trait candidate's resolution to one
    /// vocabulary slot and bypasses the assumption shortcut: a named
    /// instance answers a selected call alone, and an in-scope bound
    /// covers the default vocabulary only.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::type_of) fn method_select_typed(
        &mut self,
        callee: &Expr,
        recv: &Expr,
        recv_val: Val,
        name: &Ident,
        candidates: &[MethodId],
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
        selection: Option<&Ident>,
    ) -> Val {
        let slot = selection.map(|s| s.name.as_str());
        // Each survivor carries the resolution its trait branch solved:
        // the selected survivor hands its resolution to the dispatch
        // record and the member call, so the pair solves once.
        let mut survivors: Vec<(MethodId, Arc<FnSig>, Option<Resolution>)> = Vec::new();
        let mut miss = None;
        let mut selected_miss = None;
        let mut head_miss: Option<(MethodId, Ty)> = None;
        for &candidate in candidates {
            let Some(sig) = self.member_sig(candidate) else {
                continue;
            };
            match &self.package.method(candidate).owner {
                MethodOwner::Trait(def) => {
                    let Some(trait_id) = self.decls.traits.get(def).copied() else {
                        continue;
                    };
                    if slot.is_none() && self.assumption_covers(trait_id, recv_val.ty) {
                        survivors.push((candidate, sig, None));
                        continue;
                    }
                    match self.instance_in_slot(trait_id, recv_val.ty, slot) {
                        resolution @ (Resolution::Unique(_)
                        | Resolution::Covered(_)
                        | Resolution::CoveredMembers(_)
                        | Resolution::Ambiguous(_)) => {
                            survivors.push((candidate, sig, Some(resolution)));
                        },
                        // A head that matched while its bound failed is
                        // the nearest miss: the diagnostic below names the
                        // unsatisfied bound instead of the receiver alone.
                        Resolution::BoundUnsat { bound, target, .. } => {
                            if miss.is_none() {
                                miss = Some((trait_id, bound, target));
                            }
                        },
                        Resolution::None => {
                            if slot.is_some() && selected_miss.is_none() {
                                selected_miss = Some(trait_id);
                            }
                        },
                    }
                },
                MethodOwner::Inherent(target) => {
                    // A receiverless member answers through the type-keyed
                    // surface alone; a value receiver never selects it.
                    if sig.params.first().is_none_or(|p| p.name != "self") {
                        continue;
                    }
                    if !self.inherent_accepts(target, recv_val.ty) {
                        continue;
                    }
                    // The owner rule matched; the written head's own
                    // application still decides (`impl list[string]`
                    // answers `list[string]` alone, never every list
                    // application). A head the receiver misses is the
                    // near-miss the empty-survivor report names.
                    match self.inherent_impl_head(candidate) {
                        None => survivors.push((candidate, sig, None)),
                        Some(head) if self.decls.universe.contains(head, recv_val.ty) => {
                            survivors.push((candidate, sig, None));
                        },
                        Some(head) => {
                            if head_miss.is_none() {
                                head_miss = Some((candidate, head));
                            }
                        },
                    }
                },
            }
        }
        if survivors.is_empty() {
            // A poisoned receiver already reported; "no method accepts
            // `<empty>`" on top of it would be a cascade. The arguments
            // still walk so their own errors surface.
            if recv_val.poisoned {
                for arg in args {
                    self.expr(&arg.value, None);
                }
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: true,
                };
            }
            if let Some((trait_id, bound, target)) = miss {
                self.report_bound_miss(trait_id, bound, &target, span);
                for arg in args {
                    self.expr(&arg.value, None);
                }
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                };
            }
            if let (Some(selection), Some(trait_id)) = (selection, selected_miss) {
                self.unknown_selection(trait_id, recv_val.ty, selection, span);
                for arg in args {
                    self.expr(&arg.value, None);
                }
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                };
            }
            // The owner rule matched but the impl head's written
            // application refused the receiver: the member exists over
            // another application, so the refusal names both types — a
            // sharper reading than the bare no-method message — and it
            // precedes the field tier, a member-tier miss never handing
            // the call to a field.
            if let Some((candidate, head)) = head_miss {
                let member = self.package.method(candidate).name.clone();
                self.diags.push(
                    Diagnostic::error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "member `{member}` takes a `{}` receiver, `{}` given",
                            self.decls.universe.render(head),
                            self.decls.universe.render(recv_val.ty),
                        ),
                    )
                    .with_primary(span, "receiver type mismatch"),
                );
                for arg in args {
                    self.expr(&arg.value, None);
                }
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                };
            }
            // The member tier lost to no bound and no selection: the
            // receiver's fn-typed field takes the name before the refusal
            // does (fields come after members, never before).
            if let Some(val) = self.field_call_site(callee, recv_val.ty, name, args, trailing, span)
            {
                return val;
            }
            let trait_names: Vec<String> = candidates
                .iter()
                .filter_map(|c| match &self.package.method(*c).owner {
                    MethodOwner::Trait(def) => Some(self.package.def(*def).name.clone()),
                    MethodOwner::Inherent(_) => None,
                })
                .collect();
            let mut diag = Diagnostic::error(
                ErrorCode::UnsatisfiedConstraint,
                if trait_names.is_empty() {
                    format!(
                        "no method `{}` accepts receiver `{}`",
                        name.name,
                        self.decls.universe.render(recv_val.ty)
                    )
                } else {
                    format!(
                        "no instance of {} for `{}`",
                        trait_names
                            .iter()
                            .map(|t| format!("`{t}`"))
                            .collect::<Vec<_>>()
                            .join(" or "),
                        self.decls.universe.render(recv_val.ty)
                    )
                },
            )
            .with_primary(
                span,
                if trait_names.is_empty() { "no accepting owner" } else { "unimplemented trait" },
            );
            if !trait_names.is_empty()
                && let Some(trait_id) = self
                    .package
                    .lookup_type(&trait_names[0])
                    .and_then(|def| self.decls.traits.get(&def).copied())
                && let Some(note) = self.named_selection_note(trait_id, recv_val.ty)
            {
                diag = diag.with_note(note);
            }
            if let Some(chain) = self.reexport_chain_note(&trait_names, recv_val.ty) {
                diag = diag.with_note(chain);
            }
            self.diags.push(diag);
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        if survivors.len() > 1 {
            let names: Vec<String> = candidates
                .iter()
                .filter(|c| self.member_sig(**c).is_some())
                .map(|c| match &self.package.method(*c).owner {
                    MethodOwner::Trait(def) => format!("`{}`", self.package.def(*def).name),
                    MethodOwner::Inherent(target) => format!("inherent `{target}`"),
                })
                .collect();
            self.error(
                ErrorCode::AmbiguousCall,
                format!(
                    "dot-call `{}` is truly ambiguous between {}; qualify with `Trait::{}`",
                    name.name,
                    names.join(" and "),
                    name.name
                ),
                span,
                "ambiguous method",
            );
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        let (method, sig, resolution) = survivors.remove(0);
        if selection.is_some()
            && matches!(self.package.method(method).owner, MethodOwner::Inherent(_))
        {
            self.selection_without_dispatch(
                selection.unwrap_or(name),
                span,
                "the member is inherent, not a trait dispatch",
            );
        }
        self.method_selections.insert(name.span, method);
        // Several applied faces over one receiver head: the survivor
        // carries the serving rows and the member call decides among
        // them by the call's own arguments, recording and seeding over
        // the refined face (a member with its own generic clause keeps
        // the unresolved refusal — its solving reads the written clause,
        // not the trait's substitution).
        if let Some(Resolution::Ambiguous(candidates)) = resolution.as_ref()
            && sig.generics.is_empty()
        {
            return self.member_call(
                method,
                &sig,
                recv_val.ty,
                Some(recv),
                args,
                trailing,
                span,
                resolution.as_ref(),
                Some(candidates),
            );
        }
        if self.wide_dispatch_gate(method, recv_val.ty, resolution.as_ref(), span) {
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        self.record_solved_dispatch(method, recv_val.ty, resolution.as_ref(), span);
        let val = self.member_call(
            method,
            &sig,
            recv_val.ty,
            Some(recv),
            args,
            trailing,
            span,
            resolution.as_ref(),
            None,
        );
        self.seed_member_instance(method, recv_val.ty, span, &sig, resolution.as_ref());
        val
    }

    /// Whether a dot-call's free tier can take the receiver: the free fn
    /// keeps the preference when its
    /// first parameter's solved type contains the receiver's type. A
    /// missing signature or parameter, an unsolvable parameter type, or
    /// an already-failed receiver keeps the free reading — the fallback
    /// never widens an existing refusal.
    pub(in crate::type_of) fn free_fn_takes_receiver(&mut self, func: DefId, recv: Ty) -> bool {
        let Some(sig) = self.decls.fns.get(&func).cloned() else {
            return true;
        };
        let Some(param) = sig.params.first() else {
            return true;
        };
        let Some(written) = param.ty.as_ref() else {
            return true;
        };
        let Some(expected) = self.solve_here(written) else {
            // A written head the solve cannot finish still decides by
            // its own shape: a nominal head whose atom covers no
            // receiver member can never contain the receiver whatever
            // its unsolved arguments solve to, so the same-named member
            // candidates serve the call (the designed coexistence over
            // disjoint receivers).
            return self.written_head_covers(written, recv);
        };
        if self.decls.universe.is_empty(recv) {
            return true;
        }
        self.decls.universe.contains(expected, recv)
    }

    /// Whether a written parameter type with an unsolved solve could
    /// ever contain the receiver: the head must resolve to a declared
    /// atom that covers some receiver member (the atom itself, or an
    /// application of it), a nominal head over disjoint atoms never
    /// containing the receiver whatever its arguments solve to. A head
    /// that resolves to nothing (a type variable, an unknown name) or a
    /// non-path spelling keeps the free reading — the conservative
    /// branch.
    fn written_head_covers(&self, written: &Type, recv: Ty) -> bool {
        let Type::Path { path, .. } = written else {
            return true;
        };
        let [head] = path.segments.as_slice() else {
            return true;
        };
        let Some(def) = self
            .package
            .lookup_type(&head.name)
            .or_else(|| self.decls.foreign_type(&head.name))
        else {
            return true;
        };
        let Some(&owner) = self.decls.atoms.get(&def) else {
            return true;
        };
        let universe = &self.decls.universe;
        if universe.is_empty(recv) {
            return true;
        }
        universe.members(recv).iter().any(|&member| {
            member == owner
                || matches!(
                    universe.atom_decl(member),
                    Ok(decl) if matches!(decl.kind, AtomKind::Apply(ctor, _) if ctor == owner)
                )
        })
    }

    /// The written head a monomorphic inherent impl spells as an applied
    /// receiver (`impl list[string]`): the solved head the receiver must
    /// sit in beside the owner rule. `None` keeps the owner rule alone —
    /// a generic impl's variable head covers every application of its
    /// constructor, a bare head spells no arguments to disagree with,
    /// and an unsolvable head or a declaring item the tree walk cannot
    /// find reports at the impl's own checking, not here.
    pub(in crate::type_of) fn inherent_impl_head(&mut self, method: MethodId) -> Option<Ty> {
        let impl_site = *self.decls.inherent_impls.get(&method)?;
        let member = self.package.method(method).name.clone();
        let (_, MemberDecl::Impl { imp, .. }) = self.member_decl_at(impl_site, &member)? else {
            return None;
        };
        if !imp.generics.is_empty() {
            return None;
        }
        let written = match &imp.target {
            Type::Paren { inner, .. } => inner.as_ref(),
            other => other,
        };
        let Type::Path { args, .. } = written else {
            return None;
        };
        if args.is_empty() {
            return None;
        }
        self.solve_here(&imp.target)
    }

    /// Whether an inherent impl's owner accepts the receiver: the
    /// receiver's solved set must be the one the written impl head names.
    /// A struct or tag owner names its own atom, a generic owner every
    /// application of its constructor, and a non-generic enum the whole
    /// union of its case atoms — the type its own `Self` rides, so a
    /// narrowed case stays refused (a case value stages its payload
    /// alone, while the body's receiver region carries the enum's own
    /// tags, and a crossed member row carries no callee type to widen
    /// from). A union receiver carrying anything beside the owner
    /// reports at the dot. An owner naming no declared atom (an alias, a
    /// union target) accepts nothing.
    pub(in crate::type_of) fn inherent_accepts(&self, target: &str, recv: Ty) -> bool {
        let Some(def) = self
            .package
            .lookup_type(target)
            .or_else(|| self.decls.foreign_type(target))
        else {
            return false;
        };
        let universe = &self.decls.universe;
        if let Some(mut cases) = self.decls.enum_case_atoms(self.package, def) {
            cases.sort_unstable();
            return universe.members(recv) == cases.as_slice();
        }
        let Some(&owner) = self.decls.atoms.get(&def) else {
            return false;
        };
        universe.members(recv).iter().all(|&member| {
            member == owner
                || matches!(
                    universe.atom_decl(member),
                    Ok(decl) if matches!(decl.kind, AtomKind::Apply(ctor, _) if ctor == owner)
                )
        })
    }
}
