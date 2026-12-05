//! The check-side fact readers: one method per span-keyed table the
//! checker records (solved values, binder facts, trait calls, generic
//! arguments, handler answers, place stores), plus the written-arm
//! variants that read an assignment's target.

use super::*;

impl<'a> FnLower<'a, '_, '_> {
    /// The registry as this lowering reads it: the analyzed package's
    /// own outside every instantiation, the discovery's copy while one
    /// lowered (the substituted types minted there).
    pub(super) fn universe(&self) -> &'a ds_check::Universe {
        self.shapes.universe()
    }

    /// The decoded bundle this frame lowers, when it is a replayed
    /// linked body's: the span-keyed reads route it ahead of the
    /// analyzed tables, since a producer body holds no consumer-checked
    /// row at all.
    pub(super) fn replay(&self) -> Option<&ds_dsi::BodyRecords> {
        self.replay.as_ref().map(|body| &body.records)
    }

    /// Whether the span names a block-local `fn`'s own declaration: the
    /// replay-routed read beside the analyzed table.
    pub(super) fn self_fn_name(&self, span: &Span) -> bool {
        self.replay()
            .is_some_and(|recs| recs.self_fns.contains(span))
            || self.analyzed.checked.self_fns.contains(span)
    }

    /// The checked `Val` recorded at one span, read through the lens:
    /// under an instantiation every type the checker recorded for the
    /// body is the one the plan's discovery substituted it to, so the
    /// walk lowers an instance exactly like a monomorphic body. A type
    /// naming a variable the discovery never resolved refuses here,
    /// re-spanned at the node, instead of lowering a variable's word.
    /// The copy record at one span: inside a `for comptime` copy the
    /// checker's facts for the body live in the per-copy table keyed by
    /// the copy path; outside one, none exists.
    pub(super) fn copy_val(&self, span: Span) -> Option<Val> {
        self.copy_record(span)?.val
    }

    /// The copy record at one span: inside a `for comptime` copy the
    /// checker's facts for the body live in the per-copy tables. A
    /// per-instance expansion's facts sit under the walked fn's
    /// definition and solved arguments; a written loop's under the copy
    /// path alone. A body-wide table cannot hold them; the lowering
    /// reads the active expansion's record first, the once-check's
    /// second. Each table walks the path's prefixes longest-first after
    /// its exact row: a record read inside a nested copy answers the
    /// innermost enclosing copy that declared it (a binder bound in the
    /// enclosing copy reads its fact at the deeper path).
    pub(super) fn copy_record(&self, span: Span) -> Option<&ds_check::type_of::CopyRecords> {
        // Outside a written `for comptime` loop no per-copy table answers,
        // replayed or analyzed: the lookups below read the copy path and
        // its proper prefixes, and an empty path carries neither, so the
        // early-out must sit ahead of them.
        if self.comptime_path.is_empty() {
            return None;
        }
        if let Some(replay) = self.replay()
            && !replay.comptime_records.is_empty()
        {
            // the replayed body's decoded bundle: its per-copy tables
            // answer exactly the spans its tree carries, the same reads
            // an own-package body takes over the analyzed tables
            if let Some(scope) = &self.comptime_instance {
                if let Some(rec) = replay.comptime_instance_records.get(&(
                    scope.0.clone(),
                    Rc::clone(&scope.1),
                    self.comptime_path.clone(),
                    span,
                )) {
                    return Some(rec);
                }
                for depth in (0..self.comptime_path.len() - 1).rev() {
                    if let Some(rec) = replay.comptime_instance_records.get(&(
                        scope.0.clone(),
                        Rc::clone(&scope.1),
                        self.comptime_path[..=depth].to_vec(),
                        span,
                    )) {
                        return Some(rec);
                    }
                }
            }
            if let Some(rec) = replay
                .comptime_records
                .get(&(self.comptime_path.clone(), span))
            {
                return Some(rec);
            }
            for depth in (0..self.comptime_path.len() - 1).rev() {
                if let Some(rec) = replay
                    .comptime_records
                    .get(&(self.comptime_path[..=depth].to_vec(), span))
                {
                    return Some(rec);
                }
            }
        }
        if let Some(scope) = &self.comptime_instance {
            if let Some(rec) = self.analyzed.checked.comptime_instance_records.get(&(
                scope.0.clone(),
                Rc::clone(&scope.1),
                self.comptime_path.clone(),
                span,
            )) {
                return Some(rec);
            }
            for depth in (0..self.comptime_path.len() - 1).rev() {
                if let Some(rec) = self.analyzed.checked.comptime_instance_records.get(&(
                    scope.0.clone(),
                    Rc::clone(&scope.1),
                    self.comptime_path[..=depth].to_vec(),
                    span,
                )) {
                    return Some(rec);
                }
            }
        }
        if let Some(rec) = self
            .analyzed
            .checked
            .comptime_records
            .get(&(self.comptime_path.clone(), span))
        {
            return Some(rec);
        }
        for depth in (0..self.comptime_path.len() - 1).rev() {
            if let Some(rec) = self
                .analyzed
                .checked
                .comptime_records
                .get(&(self.comptime_path[..=depth].to_vec(), span))
            {
                return Some(rec);
            }
        }
        None
    }

    pub(super) fn copy_binder(&self, span: Span) -> Option<BinderFact> {
        self.copy_record(span)?.binder
    }

    pub(super) fn copy_trait_call(&self, span: Span) -> Option<TraitCall> {
        self.copy_record(span)?.trait_call.clone()
    }

    pub(super) fn copy_is_test(&self, span: Span) -> Option<Ty> {
        self.copy_record(span)?.is_test
    }

    pub(super) fn copy_generic_call(&self, span: Span) -> Option<Vec<Ty>> {
        self.copy_record(span)?.generic_call.clone()
    }

    pub(super) fn copy_member_params(&self, span: Span) -> Option<Vec<Ty>> {
        self.copy_record(span)?.member_params.clone()
    }

    pub(super) fn copy_member_param_rows(&self, span: Span) -> Option<Vec<Vec<Ty>>> {
        self.copy_record(span)?.member_param_rows.clone()
    }

    pub(super) fn copy_member_clause(&self, span: Span) -> Option<Vec<Ty>> {
        self.copy_record(span)?.member_clause.clone()
    }

    pub(super) fn copy_handler_handled(&self, span: Span) -> Option<Ty> {
        self.copy_record(span)?.handler_handled
    }

    pub(super) fn copy_place_store(&self, span: Span) -> Option<PlaceStore> {
        self.copy_record(span)?.place_store.clone()
    }

    /// The inherent dispatch one call site carries, the copy-routed
    /// read: a copy-local site's record lives in the per-copy tables.
    pub(super) fn inherent_call(&self, span: Span) -> Option<MethodId> {
        if let Some(method) = self.copy_record(span).and_then(|rec| rec.inherent_call) {
            return Some(method);
        }
        if let Some(method) = self
            .replay()
            .and_then(|recs| recs.inherent_calls.get(&span))
        {
            return Some(*method);
        }
        self.analyzed.checked.inherent_calls.get(&span).copied()
    }

    /// Whether a trait dispatch record answers at one span, the
    /// copy-routed routing test.
    pub(super) fn has_trait_record(&self, span: Span) -> bool {
        self.copy_record(span)
            .is_some_and(|rec| rec.trait_call.is_some())
            || self
                .replay()
                .is_some_and(|recs| recs.trait_calls.contains_key(&span))
            || self.analyzed.checked.trait_calls.contains_key(&span)
    }

    /// Whether an inherent dispatch record answers at one span, the
    /// copy-routed routing test.
    pub(super) fn has_inherent_record(&self, span: Span) -> bool {
        self.copy_record(span)
            .is_some_and(|rec| rec.inherent_call.is_some())
            || self
                .replay()
                .is_some_and(|recs| recs.inherent_calls.contains_key(&span))
            || self.analyzed.checked.inherent_calls.contains_key(&span)
    }

    /// The directed label's atom at one span, the copy-active read: a
    /// generic enum's case record maps to the active instance's own
    /// minted atom under an instantiation.
    pub(super) fn directed_tag(&self, span: Span) -> Option<TypeId> {
        if let Some(atom) = self.copy_record(span).and_then(|rec| rec.directed_tag) {
            return self.shapes.substituted_case_atom(atom).or(Some(atom));
        }
        self.replay()
            .and_then(|recs| recs.directed_tags.get(&span))
            .copied()
            .or_else(|| self.analyzed.checked.directed_tags.get(&span).copied())
            .and_then(|atom| self.shapes.substituted_case_atom(atom).or(Some(atom)))
    }

    /// The hole's solved show dispatch at one span, the copy-active read.
    pub(super) fn hole_show_method(&self, span: Span) -> Option<MethodId> {
        if let Some(method) = self.copy_record(span).and_then(|rec| rec.hole_show) {
            return Some(method);
        }
        self.replay()
            .and_then(|recs| recs.hole_show.get(&span))
            .copied()
            .or_else(|| {
                self.analyzed
                    .checked
                    .hole_show_dispatches
                    .get(&span)
                    .copied()
            })
    }

    /// Whether the checked walk marked the expression at this span
    /// diverging: a call to a `never` fn exits at the call, so the arm
    /// or operand never hands its answer to the join, and the widen
    /// over the answer span would stage dead words over a mismatched
    /// shape.
    pub(super) fn diverges_at(&self, span: Span) -> bool {
        if !self.comptime_path.is_empty() {
            return self.copy_val(span).is_some_and(|val| val.diverges);
        }
        self.replay()
            .and_then(|recs| recs.expr_types.get(&span))
            .map(|val| val.diverges)
            .or_else(|| {
                self.analyzed
                    .checked
                    .expr_types
                    .get(&span)
                    .map(|val| val.diverges)
            })
            .unwrap_or(false)
    }

    pub(super) fn val(&self, span: Span) -> Result<Val, LowerError> {
        let val = if self.comptime_path.is_empty() {
            self.replay()
                .and_then(|recs| recs.expr_types.get(&span))
                .copied()
                .or_else(|| self.analyzed.checked.expr_types.get(&span).copied())
                .ok_or_else(|| {
                    LowerError::unsupported(span, "an expression", "it has no checked type")
                })?
        } else {
            self.copy_val(span).ok_or_else(|| {
                LowerError::unsupported(
                    span,
                    "an expression",
                    "it has no checked type in the active copy",
                )
            })?
        };
        let ty = self
            .shapes
            .subst(val.ty)
            .map_err(|err| err.respanned(span))?;
        Ok(Val { ty, ..val })
    }

    /// The checked `Val` the body's own checking recorded, un-substituted:
    /// the runtime-evidence dispatch's decision read. A generic body is
    /// written over its variables, and its nested bound calls dispatch
    /// through the frame's evidence slots whatever the instantiation
    /// solved, so the decision reads the written type and the lens
    /// stays out of it.
    pub(super) fn written_val(&self, span: Span) -> Result<Val, LowerError> {
        if !self.comptime_path.is_empty() {
            return self.copy_val(span).ok_or_else(|| {
                LowerError::unsupported(
                    span,
                    "an expression",
                    "it has no checked type in the active copy",
                )
            });
        }
        self.replay()
            .and_then(|recs| recs.expr_types.get(&span))
            .copied()
            .or_else(|| self.analyzed.checked.expr_types.get(&span).copied())
            .ok_or_else(|| LowerError::unsupported(span, "an expression", "it has no checked type"))
    }

    /// The checked binder fact at one span, its type read through the
    /// lens. `Ok(None)` keeps the site's own no-record handling; a belt
    /// refusal (`Err`) re-spans at the binder and never lowers a
    /// variable's word for an instance.
    /// One binder's declared type for a capture scan: a copy-local
    /// binder's fact lives in the copy's record, and a `for comptime`
    /// record binder never joins a capture list (it declares no runtime
    /// word).
    pub(super) fn capture_binder_ty(&self, span: Span) -> Option<Ty> {
        if self
            .comptime_stack
            .iter()
            .any(|(_, binder)| *binder == span)
        {
            return None;
        }
        self.copy_binder(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.binders.get(&span))
                    .copied()
            })
            .or_else(|| self.analyzed.checked.binders.get(&span).copied())
            .map(|fact| fact.ty)
    }

    pub(super) fn binder_fact(&self, span: Span) -> Result<Option<BinderFact>, LowerError> {
        let Some(fact) = self
            .copy_binder(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.binders.get(&span))
                    .copied()
            })
            .or_else(|| self.analyzed.checked.binders.get(&span).copied())
        else {
            return Ok(None);
        };
        let ty = self
            .shapes
            .subst(fact.ty)
            .map_err(|err| err.respanned(span))?;
        Ok(Some(BinderFact { ty, ..fact }))
    }

    /// A def's checked type, read through the lens: a monomorphic
    /// callee's signature names no variable of the body being lowered,
    /// so the lens is an identity there and a belt refusal names a
    /// construct to report — re-spanned by the call site's own error
    /// mapping.
    pub(super) fn def_type(&self, def: DefId) -> Result<Option<Ty>, LowerError> {
        let Some(ty) = self.analyzed.checked.def_types.get(&def).copied() else {
            return Ok(None);
        };
        Ok(Some(self.shapes.subst(ty)?))
    }

    /// The checked trait-call record at one span, its receiver type read
    /// through the lens.
    pub(super) fn trait_call(&self, span: Span) -> Result<Option<TraitCall>, LowerError> {
        let Some(call) = self
            .copy_trait_call(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.trait_calls.get(&span))
                    .cloned()
            })
            .or_else(|| self.analyzed.checked.trait_calls.get(&span).cloned())
        else {
            return Ok(None);
        };
        let recv = self
            .shapes
            .subst(call.recv)
            .map_err(|err| err.respanned(span))?;
        Ok(Some(TraitCall { recv, ..call }))
    }

    /// The checked trait-call record at one span, un-substituted: the
    /// runtime-evidence slot path's read, which peels the entering
    /// frame's own written variable.
    pub(super) fn written_trait_call(&self, span: Span) -> Option<TraitCall> {
        self.copy_trait_call(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.trait_calls.get(&span))
                    .cloned()
            })
            .or_else(|| self.analyzed.checked.trait_calls.get(&span).cloned())
    }

    /// The checked `is`-test type at one span, read through the lens.
    pub(super) fn is_test(&self, span: Span) -> Result<Option<Ty>, LowerError> {
        let Some(ty) = self
            .copy_is_test(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.is_tests.get(&span))
                    .copied()
            })
            .or_else(|| self.analyzed.checked.is_tests.get(&span).copied())
        else {
            return Ok(None);
        };
        Ok(Some(
            self.shapes.subst(ty).map_err(|err| err.respanned(span))?,
        ))
    }

    /// The solved generic-argument types one call site's checker record
    /// carries, read through the lens: under an instantiation the
    /// record names this body's variables, and the substitution is what
    /// the plan's discovery keyed the instance by.
    pub(super) fn generic_call(&self, span: Span) -> Result<Option<Vec<Ty>>, LowerError> {
        let Some(solved) = self
            .copy_generic_call(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.generic_calls.get(&span))
                    .cloned()
            })
            .or_else(|| self.analyzed.checked.generic_calls.get(&span).cloned())
        else {
            return Ok(None);
        };
        let solved = solved
            .iter()
            .map(|ty| self.shapes.subst(*ty).map_err(|err| err.respanned(span)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(solved))
    }

    /// The checked bound answers one call entering a generic body
    /// carries, un-substituted: the runtime-evidence staging's read. A
    /// `None` serving answer names the entering body's own written
    /// variable — the frame's evidence slot the entering site staged —
    /// while a solved answer's type reaches the chain start through the
    /// lens at the staging itself.
    pub(super) fn written_generic_call_bounds(&self, span: Span) -> Option<GenericCallBounds> {
        if let Some(bounds) = self
            .copy_record(span)
            .and_then(|rec| rec.generic_bounds.clone())
        {
            return Some(bounds);
        }
        self.replay()
            .and_then(|recs| recs.generic_call_bounds.get(&span))
            .cloned()
            .or_else(|| {
                self.analyzed
                    .checked
                    .generic_call_bounds
                    .get(&span)
                    .cloned()
            })
    }

    /// The checked bound answers one inherent member call carries,
    /// un-substituted: the copy-routed read (a copy-local site's answers
    /// live in the per-copy tables). The ord seams' re-solve reads it.
    pub(super) fn written_inherent_call_bounds(&self, span: Span) -> Option<InherentCallBounds> {
        if let Some(bounds) = self
            .copy_record(span)
            .and_then(|rec| rec.inherent_bounds.clone())
        {
            return Some(bounds);
        }
        self.replay()
            .and_then(|recs| recs.inherent_call_bounds.get(&span))
            .cloned()
            .or_else(|| {
                self.analyzed
                    .checked
                    .inherent_call_bounds
                    .get(&span)
                    .cloned()
            })
    }

    /// The member call's solved parameter types, read through the lens.
    pub(super) fn member_call_params(&self, span: Span) -> Result<Option<Vec<Ty>>, LowerError> {
        let Some(params) = self
            .copy_member_params(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.member_call_params.get(&span))
                    .cloned()
            })
            .or_else(|| self.analyzed.checked.member_call_params.get(&span).cloned())
        else {
            return Ok(None);
        };
        let params = params
            .iter()
            .map(|ty| self.shapes.subst(*ty).map_err(|err| err.respanned(span)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(params))
    }

    /// The covering rows' solved parameter types a member-keyed cover
    /// site stages for, read through the lens, the representative row
    /// first. A decoded bundle carries no member table (a linked body's
    /// cover refuses before any row read), so the copy records and the
    /// analyzed tables are the only sources.
    pub(super) fn member_call_param_rows(
        &self,
        span: Span,
    ) -> Result<Option<Vec<Vec<Ty>>>, LowerError> {
        let Some(rows) = self.copy_member_param_rows(span).or_else(|| {
            self.analyzed
                .checked
                .member_call_param_rows
                .get(&span)
                .cloned()
        }) else {
            return Ok(None);
        };
        let mut substituted = Vec::with_capacity(rows.len());
        for row in rows {
            let row = row
                .iter()
                .map(|ty| self.shapes.subst(*ty).map_err(|err| err.respanned(span)))
                .collect::<Result<Vec<_>, _>>()?;
            substituted.push(row);
        }
        Ok(Some(substituted))
    }

    /// The solved clause types one member call's own generic parameters
    /// took, read through the lens: under an instantiation the types name
    /// this body's variables, and the substitution is what the plan's
    /// discovery appended behind the head arguments at the instance's
    /// site key.
    pub(super) fn member_call_clause(&self, span: Span) -> Result<Option<Vec<Ty>>, LowerError> {
        let Some(solved) = self
            .copy_member_clause(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.member_call_clauses.get(&span))
                    .cloned()
            })
            .or_else(|| {
                self.analyzed
                    .checked
                    .member_call_clauses
                    .get(&span)
                    .cloned()
            })
        else {
            return Ok(None);
        };
        let solved = solved
            .iter()
            .map(|ty| self.shapes.subst(*ty).map_err(|err| err.respanned(span)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(solved))
    }

    /// The `.err`/`.ok` handler site's handled member set, read through
    /// the lens: the checker's difference-rule record is what the tag
    /// dispatch emits, the site's result type being unable to re-derive
    /// it once the handler's answer re-adds a handled member.
    pub(super) fn handler_handled(&self, span: Span) -> Result<Option<Ty>, LowerError> {
        let Some(set) = self
            .copy_handler_handled(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.handler_handled.get(&span))
                    .copied()
            })
            .or_else(|| self.analyzed.checked.handler_handled.get(&span).copied())
        else {
            return Ok(None);
        };
        Ok(Some(
            self.shapes.subst(set).map_err(|err| err.respanned(span))?,
        ))
    }

    /// The checked assignment place chain, read through the lens.
    pub(super) fn place_store(&self, span: Span) -> Result<Option<PlaceStore>, LowerError> {
        let Some(store) = self
            .copy_place_store(span)
            .or_else(|| {
                self.replay()
                    .and_then(|recs| recs.place_stores.get(&span))
                    .cloned()
            })
            .or_else(|| self.analyzed.checked.place_stores.get(&span).cloned())
        else {
            return Ok(None);
        };
        let root_ty = self
            .shapes
            .subst(store.root_ty)
            .map_err(|err| err.respanned(span))?;
        let steps = store
            .steps
            .into_iter()
            .map(|step| {
                Ok(match step {
                    PlaceStep::Field { name, ty } => PlaceStep::Field {
                        name,
                        ty: self.shapes.subst(ty).map_err(|err| err.respanned(span))?,
                    },
                    PlaceStep::Index { native, elem } => PlaceStep::Index {
                        native,
                        elem: self.shapes.subst(elem).map_err(|err| err.respanned(span))?,
                    },
                })
            })
            .collect::<Result<Vec<_>, LowerError>>()?;
        Ok(Some(PlaceStore {
            binder: store.binder,
            root_ty,
            steps,
        }))
    }

    pub(super) fn members(&self, ty: Ty) -> &'a [TypeId] {
        self.universe().members(ty)
    }

    /// The sole case atom a one-case generic enum application names: its
    /// value carries no tag, so a member test over it names that case
    /// alone. `None` for every other type.
    pub(super) fn sole_case_member(&self, ty: Ty) -> Option<TypeId> {
        let [app] = self.members(ty) else {
            return None;
        };
        self.shapes.sole_case_atom(*app)
    }
}

/// Set difference over member lists.
/// The solved signature of a function-typed value: the fn atom's TypeId
/// comes from the handle's member set (one member, by construction).
pub(super) fn fn_sig_of(universe: &ds_check::Universe, fn_ty: Ty) -> Option<(&[Ty], Ty)> {
    universe
        .members(fn_ty)
        .first()
        .and_then(|atom| universe.fn_sig(*atom))
}

pub(super) fn set_diff(a: &[TypeId], b: &[TypeId]) -> Vec<TypeId> {
    a.iter().copied().filter(|m| !b.contains(m)).collect()
}
