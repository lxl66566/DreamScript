//! Type solving: written types solved against the current type-variable scopes,
//! the generic stacks and fresh variables that scope them, and trait
//! satisfaction with its bound evidence and instance resolutions.

use super::*;

impl Bodies<'_> {
    /// Solves a written type in the current scopes: type variables
    /// innermost-first, then package atoms, aliases, and traits. A
    /// spelling a pass ahead already refused keeps that refusal alone:
    /// the solve answers `None` marked reported, so its consumers never
    /// cascade under the root cause.
    pub(super) fn solve_here(&mut self, ty: &Type) -> Option<Ty> {
        self.solve_reported = false;
        self.solve_span = None;
        if self.reported.covers(ty.span()) {
            self.solve_reported = true;
            self.solve_span = Some(ty.span());
            return None;
        }
        self.solve_with(ty, &FxHashMap::default(), &[])
    }

    /// The qualified `type::label` solved as a type: the head's
    /// own members carrying the label name the member's type. None
    /// reports unknown-member naming the head; several report the
    /// ambiguity naming both declarations; a head that does not solve
    /// keeps the quiet solve refusal.
    pub(super) fn solve_qualified(
        &mut self,
        head: &Ident,
        tail: &Ident,
        subst: &FxHashMap<String, Ty>,
        generics: &[GenericParam],
    ) -> Option<Ty> {
        let head_path = Path {
            span: head.span,
            segments: vec![head.clone()],
        };
        let head_ty = Type::Path {
            span: head.span,
            path: head_path,
            args: Vec::new(),
            delim: Delim::Bracket,
        };
        let solved = self.solve_with(&head_ty, subst, generics)?;
        let labeled = self.members_labeled(solved, &tail.name);
        match labeled.as_slice() {
            [one] => self.decls.universe.atom_ty(*one).ok(),
            [] => {
                self.error(
                    ErrorCode::UnknownTagMember,
                    format!(
                        "the qualified `{}::{}` names no member of `{}`",
                        head.name,
                        tail.name,
                        self.decls.universe.render(solved)
                    ),
                    tail.span,
                    "unknown member",
                );
                self.solve_reported = true;
                self.solve_span = Some(tail.span);
                None
            },
            many => {
                let diag = Diagnostic::error(
                    ErrorCode::AmbiguousTagMember,
                    format!(
                        "the qualified `{}::{}` matches several members of `{}`; name a head that \
                         carries one",
                        head.name,
                        tail.name,
                        self.decls.universe.render(solved)
                    ),
                )
                .with_primary(tail.span, "ambiguous member");
                self.finish_ambiguous_label(diag, many);
                self.solve_reported = true;
                self.solve_span = Some(tail.span);
                None
            },
        }
    }

    pub(super) fn solve_with(
        &mut self,
        ty: &Type,
        subst: &FxHashMap<String, Ty>,
        generics: &[GenericParam],
    ) -> Option<Ty> {
        match ty {
            Type::Path {
                span, path, args, ..
            } => {
                let [only] = path.segments.as_slice() else {
                    // The qualified `type::label`: the head's own
                    // members carrying the label name the member's type;
                    // none reports unknown-member and several the
                    // ambiguity, both keyed to the qualified spelling.
                    if let [head, tail] = path.segments.as_slice() {
                        return self.solve_qualified(head, tail, subst, generics);
                    }
                    self.solve_span = Some(ty.span());
                    return None;
                };
                // The callee's substitution binds first: a called function's
                // own variables must not be captured by the caller's
                // in-scope variables of the same name.
                if let Some(ty) = subst.get(&only.name) {
                    return Some(*ty);
                }
                for scope in self.type_vars.iter().rev() {
                    if let Some(ty) = scope.get(&only.name) {
                        return Some(*ty);
                    }
                }
                if generics.iter().any(|g| g.name == only.name) {
                    // An unbound callee variable: mint a fresh atom so the
                    // solve still produces a Ty; leaks are diagnosed at
                    // the call.
                    let var = self.mint_var(&only.name);
                    return self.decls.universe.atom_ty(var).ok();
                }
                if only.name == "none"
                    && !self.package.declares_serving(Some(only.span.file), "none")
                {
                    return Some(self.none_ty());
                }
                if only.name == "self" && !self.package.declares("self") {
                    // `self` is no type name: resolve reports DS2015, so
                    // suppress the generic fallbacks.
                    self.solve_reported = true;
                    self.solve_span = Some(only.span);
                    return None;
                }
                // a case label keeps its type-side reading (the directed
                // annotations, unions, and `is` tests ride it); only the
                // shared type NAMESPACE exited, so a struct of the same
                // label still wins its own entry here
                let Some(def) = self
                    .type_def_of(&only.name)
                    .or_else(|| self.case_def_of(&only.name))
                    .or_else(|| self.decls.foreign_type(&only.name))
                else {
                    self.solve_span = Some(only.span);
                    return None;
                };
                if !args.is_empty() {
                    if let Err(mismatch) =
                        decls::check_application(self.package, def, args.len(), self.decls)
                    {
                        self.error(
                            ErrorCode::TypeApplicationMismatch,
                            mismatch.message(&only.name),
                            *span,
                            "type application",
                        );
                        self.solve_reported = true;
                        self.solve_span = Some(*span);
                        return None;
                    }
                    let mut arg_tys = Vec::with_capacity(args.len());
                    for arg in args {
                        arg_tys.push(self.solve_with(arg, subst, generics)?);
                    }
                    let ctor = self.decls.atoms.get(&def).copied()?;
                    // the checked reference cannot name an element its
                    // arena cannot store: the borrowed answer would hand a
                    // ~Copyable value out of the arena's own edge, which
                    // owns counts and never claims
                    let is_reference = self
                        .decls
                        .universe
                        .atom_decl(ctor)
                        .is_ok_and(|decl| crate::import::is_reference_word(&decl.name));
                    // a generic spelling (`ref[t]` over a type variable)
                    // is no written surface: no arena can store a
                    // ~Copyable element, so only a concrete application
                    // names one the deref could hand out. Nested spellings
                    // (`ref[list[t]]`) need no skip of their own: the
                    // copyability probe below counts a container over a
                    // linear element non-copyable, so the refusal fires
                    // for them through this same test
                    let generic_arg = args.iter().any(|arg| {
                        matches!(arg, Type::Path { path, args, .. }
                            if args.is_empty()
                                && path.segments.len() == 1
                                && (subst.contains_key(&path.segments[0].name)
                                    || generics.iter().any(|g| g.name == path.segments[0].name)
                                    || self
                                        .type_vars
                                        .iter()
                                        .any(|scope| scope.contains_key(&path.segments[0].name))))
                    });
                    if is_reference
                        && !generic_arg
                        && let Some(&element) = arg_tys.first()
                        && !crate::linearity::ty_copyable(self.decls, element, &self.linear_vars)
                    {
                        self.error(
                            ErrorCode::ReferenceUncarriable,
                            format!(
                                "`ref[t]` cannot name `{}`: the deref answers a `~Copyable` or \
                                 deinit-carrying element borrowed, and the arena's edge owns \
                                 counts, never the element's claim",
                                self.decls.universe.render(element)
                            ),
                            *span,
                            "uncarriable reference element",
                        );
                        self.solve_reported = true;
                        self.solve_span = Some(*span);
                        return None;
                    }
                    let apply = self.decls.universe.apply_atom(ctor, &arg_tys).ok()?;
                    return self.decls.universe.atom_ty(apply).ok();
                }
                match self.package.def(def).kind {
                    DefKind::Tag | DefKind::Struct | DefKind::Case => {
                        let atom = self.decls.atoms.get(&def).copied()?;
                        self.decls.universe.atom_ty(atom).ok()
                    },
                    DefKind::Enum => {
                        // A generic enum keeps its opaque atom; a
                        // non-generic one names the union of its minted
                        // case atoms — a linked enum's case defs
                        // answer through the name index the linked
                        // install filled. A zero-case enum names the
                        // empty set: uninhabited, still its own type, so
                        // impl heads and annotations over it check.
                        if let Some(&atom) = self.decls.atoms.get(&def) {
                            return self.decls.universe.atom_ty(atom).ok();
                        }
                        let shape = self.decls.enums.get(&def)?.clone();
                        if !shape.params.is_empty() {
                            self.solve_span = Some(*span);
                            return None;
                        }
                        // the case labels are the enum's own written
                        // members: they resolve under the enum's
                        // declaring file, never the use site's shadow
                        // map — the guard restores the file on every
                        // exit, so every case reads the declaring
                        // file's map and a refusal inside the loop
                        // never strands it
                        let decl_file = self.package.def(def).span.file;
                        let union = self.with_file(decl_file, |this| {
                            let mut union: Option<Ty> = None;
                            for (name, ..) in &shape.cases {
                                let case_def = this
                                    .case_def_of(name)
                                    .or_else(|| this.decls.foreign_type(name))?;
                                let atom = this.decls.atoms.get(&case_def).copied()?;
                                let ty = this.decls.universe.atom_ty(atom).ok()?;
                                union = Some(match union {
                                    Some(acc) => this.decls.universe.union(acc, ty),
                                    None => ty,
                                });
                            }
                            union
                        });
                        // A zero-case enum names the empty set.
                        Some(union.unwrap_or_else(|| self.empty()))
                    },
                    DefKind::TypeAlias => {
                        let (params, body) = self.decls.aliases.get(&def)?.clone();
                        if params.is_empty() {
                            // the body is the alias declaration's own
                            // text: its tag labels resolve under the
                            // alias's declaring file, never the
                            // use site's shadow map
                            let decl_file = self.package.def(def).span.file;
                            self.with_file(decl_file, |this| {
                                this.solve_with(&body, subst, generics)
                            })
                        } else {
                            // generic aliases resolve through use-site args
                            self.solve_span = Some(*span);
                            None
                        }
                    },
                    DefKind::Trait => {
                        let trait_id = self.decls.traits.get(&def).copied()?;
                        self.decls
                            .universe
                            .solve(&TypeExpr::trait_ref(trait_id))
                            .ok()
                    },
                    DefKind::Fn | DefKind::Const | DefKind::Var => {
                        self.solve_span = Some(*span);
                        None
                    },
                }
            },
            Type::Optional { inner, .. } => {
                let inner = self.solve_with(inner, subst, generics)?;
                Some(self.decls.universe.optional(inner))
            },
            Type::Negation { inner, .. } => {
                let Type::Path { path, .. } = inner.as_ref() else {
                    self.solve_span = Some(inner.span());
                    return None;
                };
                let [only] = path.segments.as_slice() else {
                    self.solve_span = Some(inner.span());
                    return None;
                };
                let Some(def) = self.package.lookup_type(&only.name) else {
                    self.solve_span = Some(only.span);
                    return None;
                };
                let trait_id = self.decls.traits.get(&def).copied()?;
                self.decls.universe.solve(&TypeExpr::not(trait_id)).ok()
            },
            Type::Paren { inner, .. } => self.solve_with(inner, subst, generics),
            Type::Union { left, right, .. } => {
                let (a, b) = (
                    self.solve_with(left, subst, generics)?,
                    self.solve_with(right, subst, generics)?,
                );
                Some(self.decls.universe.union(a, b))
            },
            Type::Intersect { left, right, .. } => {
                let (a, b) = (
                    self.solve_with(left, subst, generics)?,
                    self.solve_with(right, subst, generics)?,
                );
                Some(self.decls.universe.inter(a, b))
            },
            Type::Difference { left, right, .. } => {
                let (a, b) = (
                    self.solve_with(left, subst, generics)?,
                    self.solve_with(right, subst, generics)?,
                );
                Some(self.decls.universe.diff(a, b))
            },
            Type::Tuple { items, .. } => {
                let mut elements = Vec::with_capacity(items.len());
                for item in items {
                    elements.push(self.solve_with(item, subst, generics)?);
                }
                match self.decls.universe.product(&elements) {
                    Ok(ty) => Some(ty),
                    Err(err @ Error::TupleDistributionCap { .. }) => {
                        self.error(
                            ErrorCode::TupleDistributionCap,
                            err.to_string(),
                            ty.span(),
                            "tuple distribution cap",
                        );
                        self.solve_reported = true;
                        self.solve_span = Some(ty.span());
                        None
                    },
                    Err(_) => None,
                }
            },
            Type::Unit(_) => Some(self.unit()),
            Type::Fn { params, ret, .. } => {
                let mut param_tys = Vec::with_capacity(params.len());
                for param in params {
                    // A bare fn-type parameter (`fn(t) -> r`) names the
                    // in-scope variable, per the surface spelling.
                    let written = param
                        .ty
                        .clone()
                        .unwrap_or_else(|| name_type(&param.name.name, param.name.span));
                    param_tys.push(self.solve_with(&written, subst, generics)?);
                }
                let ret_ty = match ret {
                    Some(ret) => self.solve_with(ret, subst, generics)?,
                    None => self.unit(),
                };
                let atom = self.decls.universe.fn_atom(&param_tys, ret_ty).ok()?;
                self.decls.universe.atom_ty(atom).ok()
            },
            // The `type` keyword solves to the builtin comptime type-value
            // atom: the comptime evaluator's staged reflection
            // indices carry it, and nothing constructs its values at
            // runtime.
            Type::TypeKw(_) => self.decls.universe.atom_ty(TypeId::TYPE).ok(),
            Type::Ptr { span, .. } | Type::Foreign { span, .. } => {
                self.solve_span = Some(*span);
                None
            },
        }
    }

    /// Structural parameter-to-argument matching for generic
    /// instantiation: binds callee variables by walking parameter shapes
    /// against the argument's solved type.
    pub(super) fn match_param(
        &mut self,
        param: &Type,
        arg: Ty,
        generics: &[GenericParam],
        subst: &mut FxHashMap<String, Ty>,
    ) {
        match param {
            Type::Paren { inner, .. } => self.match_param(inner, arg, generics, subst),
            Type::Path { path, args, .. } => {
                let [only] = path.segments.as_slice() else {
                    return
                };
                if args.is_empty() {
                    if generics.iter().any(|g| g.name == only.name) {
                        subst.entry(only.name.clone()).or_insert(arg);
                    }
                    return;
                }
                let members = self.decls.universe.members(arg);
                let Some(single) = members.first().filter(|_| members.len() == 1) else {
                    return;
                };
                let Some((ctor, apply_args)) = self.single_apply_of(*single) else {
                    return
                };
                // The parameter's constructor must be the argument's.
                let Some(def) = self.package.lookup_type(&only.name) else {
                    return
                };
                if self.decls.atoms.get(&def) != Some(&ctor) {
                    return;
                }
                for (param_arg, arg_ty) in args.iter().zip(apply_args.iter()) {
                    self.match_param(param_arg, *arg_ty, generics, subst);
                }
            },
            Type::Optional { inner, .. } => {
                let none = self.none_ty();
                let without_none = self.decls.universe.diff(arg, none);
                self.match_param(inner, without_none, generics, subst);
            },
            Type::Tuple { items, .. } => {
                // Tuple elements solve and mint through the universe, so the
                // member set is read by index across the walk.
                let len = self.decls.universe.members(arg).len();
                for index in 0..len {
                    let member = self.decls.universe.members(arg)[index];
                    if let Some(elements) = self.tuple_elements(member) {
                        if elements.len() != items.len() {
                            continue;
                        }
                        for (item, element) in items.iter().zip(elements.iter()) {
                            if let Ok(ty) = self.decls.universe.atom_ty(*element) {
                                self.match_param(item, ty, generics, subst);
                            }
                        }
                    }
                }
            },
            Type::Fn { params, ret, .. } => {
                let members = self.decls.universe.members(arg);
                let Some(single) = members.first().filter(|_| members.len() == 1) else {
                    return
                };
                let Some((param_tys, ret_ty)) = self.decompose_fn_atom(*single) else {
                    return
                };
                for (param, arg_ty) in params.iter().zip(param_tys.iter()) {
                    if let Some(ty) = &param.ty {
                        self.match_param(ty, *arg_ty, generics, subst);
                    }
                }
                if let Some(ret) = ret {
                    self.match_param(ret, ret_ty, generics, subst);
                }
            },
            _ => {},
        }
    }

    pub(super) fn trait_of_type(&self, ty: &Type) -> Option<TraitId> {
        let Type::Path { path, .. } = ty else {
            return None
        };
        let [only] = path.segments.as_slice() else {
            return None
        };
        let def = self.package.lookup_type(&only.name)?;
        self.decls.traits.get(&def).copied()
    }

    /// The def one written bound's trait path resolves to: the same
    /// walk `trait_of_type` answers, keeping the def for the supers
    /// table beside the id.
    fn trait_def_of_type(&self, ty: &Type) -> Option<DefId> {
        let Type::Path { path, .. } = ty else {
            return None;
        };
        let [only] = path.segments.as_slice() else {
            return None;
        };
        self.package.lookup_type(&only.name)
    }

    /// The trait arms one written bound carries: a bare trait path, or
    /// every arm of an intersection — a derive's synthesized bound
    /// intersects the family's trait with whatever the declaration
    /// wrote, and a hand-written intersection spells the same shape.
    pub(super) fn bound_traits(&self, ty: &Type, out: &mut Vec<TraitId>) {
        match ty {
            Type::Intersect { left, right, .. } => {
                self.bound_traits(left, out);
                self.bound_traits(right, out);
            },
            other => {
                if let Some(trait_id) = self.trait_of_type(other) {
                    out.push(trait_id);
                }
            },
        }
    }

    /// The written arms beside their transitive supertraits, supers
    /// deduped against the arms: the demand-side reading of a bound —
    /// the same set the bound activation assumes and the demand walk's
    /// bounds maps mirror, so the one-word gate scans what the frame
    /// really stages.
    pub(super) fn bound_traits_with_supers(&self, ty: &Type, out: &mut Vec<TraitId>) {
        let start = out.len();
        self.bound_traits(ty, out);
        let written = out[start..].to_vec();
        for trait_id in written {
            for super_id in self.trait_supers_of(trait_id) {
                if !out.contains(&super_id) {
                    out.push(super_id);
                }
            }
        }
    }

    /// The transitive supertraits of the trait one bound-record trait id
    /// names: the def-keyed supers walk over the id the runtime-evidence
    /// records carry. Empty for an id outside the trait table.
    pub(super) fn trait_supers_of(&self, trait_id: TraitId) -> Vec<TraitId> {
        match decls::def_of_trait(self.decls, trait_id) {
            Some(def) => decls::super_ids_of(self.package, self.decls, def),
            None => Vec::new(),
        }
    }

    /// Whether a type is exactly one minted type variable (the checker's
    /// `$name` atoms): an inference hole, not a data type.
    pub(super) fn is_var_ty(&self, ty: Ty) -> bool {
        match self.decls.universe.members(ty) {
            [only] => self
                .decls
                .universe
                .atom_decl(*only)
                .is_ok_and(|decl| decl.name.starts_with('$')),
            _ => false,
        }
    }

    /// The runtime evidence one inherent call site must stage for the
    /// impl's declared bounds: the head pattern substitutes against
    /// the receiver, and every bound must hold for the substituted type
    /// exactly as the trait form's instance bounds do — an in-scope
    /// assumption satisfies the checker while the record keeps `None`
    /// (the lowerer refuses that site naming the staging seam). A head
    /// that does not unify (a union receiver solving the variables
    /// differently) records nothing.
    pub(super) fn inherent_evidence(
        &mut self,
        head: Ty,
        conditions: &[Condition<Ty>],
        recv: Ty,
        span: Span,
    ) -> InherentCallBounds {
        let targets = crate::instance_solve::inherent_bound_targets(
            &mut self.decls.universe,
            head,
            conditions,
            recv,
        );
        let mut out = Vec::new();
        for (var, trait_id, target) in targets.iter().copied() {
            if self.decls.universe.is_empty(target) {
                continue; // a cascading argument error's empty type
            }
            let served = if self.trait_satisfied(trait_id, target, span) {
                self.instance_resolution(trait_id, target).answer()
            } else {
                BoundAnswer::Frame
            };
            out.push((var, trait_id, served));
            // The super rows beside the condition: the bound's transitive
            // supertraits over the same substituted target, resolved with
            // the substituted conditions as assumptions — the trait form's
            // evidence_bounds supers derivation, no second diagnosing gate
            // beside the condition's own.
            let supers = self.trait_supers_of(trait_id);
            if supers.is_empty() {
                continue;
            }
            let assumptions: Vec<Assumption> = targets
                .iter()
                .map(|(_, condition_trait, target)| Assumption {
                    trait_id: *condition_trait,
                    ty: *target,
                    args: Vec::new(),
                })
                .collect();
            for super_id in supers {
                let served = crate::instance_solve::resolve(
                    &self.decls.universe,
                    &self.decls.instances,
                    &assumptions,
                    super_id,
                    target,
                    None,
                )
                .answer();
                out.push((var, super_id, served));
            }
        }
        out
    }

    /// Whether a trait holds for a type: an in-scope assumption covers
    /// it, or the environment resolves an instance — a containing head
    /// for concrete receivers, or a generic head that unifies with the
    /// receiver under provable bounds. Diagnoses on failure.
    pub(super) fn trait_satisfied(&mut self, trait_id: TraitId, ty: Ty, span: Span) -> bool {
        let mut open = None;
        self.trait_satisfied_deferring(trait_id, ty, span, &mut open)
    }

    /// The same gate at a member-call dispatch whose arguments can
    /// refine: an ambiguous receiver head (several applied faces over
    /// one head, each row serving it) leaves the serving rows in `open`
    /// instead of diagnosing — the call's own argument types decide
    /// before the ambiguity errors, and a call that decides nothing
    /// reports the ambiguity at its own span. Every other failure
    /// diagnoses here as before.
    pub(super) fn trait_satisfied_deferring(
        &mut self,
        trait_id: TraitId,
        ty: Ty,
        span: Span,
        open: &mut Option<Vec<InstanceId>>,
    ) -> bool {
        if self.assumption_covers(trait_id, ty) {
            return true;
        }
        match self.instance_resolution(trait_id, ty) {
            Resolution::Unique(_) | Resolution::Covered(_) | Resolution::CoveredMembers(_) => true,
            Resolution::Ambiguous(candidates) => {
                *open = Some(candidates);
                true
            },
            Resolution::None => {
                self.error(
                    ErrorCode::UnsatisfiedConstraint,
                    format!(
                        "no instance of `{}` for `{}`",
                        self.trait_name(trait_id),
                        self.decls.universe.render(ty)
                    ),
                    span,
                    "unimplemented trait",
                );
                false
            },
            Resolution::BoundUnsat { bound, target, .. } => {
                self.report_bound_miss(trait_id, bound, &target, span);
                false
            },
        }
    }

    /// The ambiguous serving rows one call's arguments decide among: the
    /// member's written parameters bind the trait's declared generics
    /// from the argument types (the generic call's structural binding,
    /// over already-typed arguments), and every row whose stored
    /// application arguments disagree with a binding drops. A row
    /// carrying no arguments (a bare trait reference) accepts every
    /// application, a row whose own argument names its impl variable
    /// accepts every binding, and a concrete row agrees when the binding
    /// stays within the row's face (the refined site rebinds the generic
    /// to the face itself and rechecks the argument against it). One
    /// survivor refines the dispatch; any other answer keeps the original
    /// ambiguity.
    pub(super) fn refine_ambiguous(
        &mut self,
        trait_def: DefId,
        candidates: &[InstanceId],
        sig: &FnSig,
        arg_vals: &[Option<Val>],
    ) -> Option<InstanceId> {
        let names = self.decls.trait_generics.get(&trait_def)?.clone();
        if names.is_empty() {
            return None;
        }
        let skip = usize::from(sig.params.first().is_some_and(|p| p.name == "self"));
        let params: Vec<GenericParam> = names
            .iter()
            .map(|name| GenericParam {
                name: name.clone(),
                span: sig
                    .params
                    .first()
                    .map_or(Span::new(FileId::new(0), 0, 0), |p| p.span),
                bound: None,
            })
            .collect();
        let mut subst = FxHashMap::default();
        for (param, val) in sig.params.iter().skip(skip).zip(arg_vals.iter()) {
            let (Some(written), Some(val)) = (&param.ty, val) else {
                continue;
            };
            self.match_param(written, val.ty, &params, &mut subst);
        }
        if subst.is_empty() {
            return None;
        }
        let mut kept = Vec::with_capacity(candidates.len());
        for &id in candidates {
            let Ok(row_args) = self.decls.instances.trait_args(id) else {
                continue;
            };
            let agrees = row_args.is_empty()
                || row_args.iter().enumerate().all(|(index, &row_arg)| {
                    let Some(name) = names.get(index) else {
                        return true;
                    };
                    let Some(&bound) = subst.get(name) else {
                        return true;
                    };
                    let universe = &self.decls.universe;
                    let free = matches!(universe.members(row_arg), [only]
                        if crate::instance_solve::is_var(universe, *only));
                    // The refined site rebinds the generic to the row's own
                    // face and rechecks the argument against it, so the
                    // binding must stay within that face; a binding the
                    // row's face sits inside would pass the recheck into a
                    // plain argument mismatch and keep the row out.
                    free || universe.contains(row_arg, bound)
                });
            if agrees {
                kept.push(id);
            }
        }
        match kept.as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    /// The bound-miss diagnostic both call spellings share: the head
    /// matched and the substituted bound is the missing proof, so the
    /// message names the bound's trait over the substituted type.
    pub(super) fn report_bound_miss(
        &mut self,
        trait_id: TraitId,
        bound: TraitId,
        target: &[TypeId],
        span: Span,
    ) {
        let miss = self.render_members(target);
        self.error(
            ErrorCode::UnsatisfiedConstraint,
            format!(
                "no instance of `{}` for {}: the `{}` impl's bound is unsatisfied there",
                self.trait_name(bound),
                miss,
                self.trait_name(trait_id)
            ),
            span,
            "unsatisfied bound",
        );
    }

    /// Stages one written bound as in-scope evidence: every trait the bound
    /// names, assumed over `ty`, carrying the trait application's arguments
    /// solved in the declaring scope. A dispatch over the bound variable
    /// binds the trait's generics through them; an unapplied or unsolvable
    /// application stages none.
    pub(super) fn push_bound_evidence(
        &mut self,
        bound: &Type,
        ty: Ty,
        subst: &FxHashMap<String, Ty>,
    ) {
        match bound {
            Type::Intersect { left, right, .. } => {
                self.push_bound_evidence(left, ty, subst);
                self.push_bound_evidence(right, ty, subst);
            },
            other => {
                let Some(def) = self.trait_def_of_type(other) else {
                    return;
                };
                let Some(&trait_id) = self.decls.traits.get(&def) else {
                    return;
                };
                let args = match other {
                    Type::Path { args, .. } => args
                        .iter()
                        .map(|arg| self.solve_with(arg, subst, &[]))
                        .collect::<Option<Vec<Ty>>>()
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                self.assumptions.push(Assumption { trait_id, ty, args });
                // Each transitive supertrait beside the written one: a
                // bound activation licenses the whole supertrait set over
                // the bound variable, the same push the trait walk scopes
                // over `Self`, so a body's call on a supertrait member
                // solves at the declaration the way a default body's does.
                for super_id in decls::super_ids_of(self.package, self.decls, def) {
                    self.assumptions.push(Assumption {
                        trait_id: super_id,
                        ty,
                        args: Vec::new(),
                    });
                }
            },
        }
    }

    /// Whether an in-scope generic bound (`[t: json]`) assumes the trait
    /// for the type.
    pub(super) fn assumption_covers(&self, trait_id: TraitId, ty: Ty) -> bool {
        self.covering_assumption(trait_id, ty).is_some()
    }

    /// The innermost in-scope bound assuming the trait for the type: a
    /// dispatch the environment resolves no instance for binds the trait's
    /// generics from the evidence's application.
    pub(super) fn covering_assumption(&self, trait_id: TraitId, ty: Ty) -> Option<&Assumption> {
        self.assumptions
            .iter()
            .rev()
            .find(|a| a.trait_id == trait_id && self.decls.universe.contains(a.ty, ty))
    }

    /// The environment's call-site resolution: the instance whose
    /// head contains the receiver, or — for a generic impl's head — the
    /// one whose pattern unifies with it under provable bounds. The
    /// solved instance is the declared instance; a per-substitution
    /// instance is never minted, because the call's own receiver type
    /// (recorded beside it) carries the substitution the dispatch seam
    /// needs.
    pub(super) fn instance_resolution(&self, trait_id: TraitId, ty: Ty) -> Resolution {
        self.instance_in_slot(trait_id, ty, None)
    }

    /// The resolution over one vocabulary slot: `None` scans the unnamed
    /// default rows (every plain call spelling), `Some(name)` the impl
    /// naming itself (a selected call). A named instance never answers an
    /// unselected call, and an unnamed one never answers a selected one.
    pub(super) fn instance_in_slot(
        &self,
        trait_id: TraitId,
        ty: Ty,
        slot: Option<&str>,
    ) -> Resolution {
        crate::instance_solve::resolve(
            &self.decls.universe,
            &self.decls.instances,
            &self.assumptions,
            trait_id,
            ty,
            slot,
        )
    }

    /// Several impls serve one call site: declared heads are
    /// pairwise disjoint, but a generic head is opaque to the set
    /// algebra, so two generic impls of one trait can both serve one
    /// receiver. A compile error, never a priority order.
    pub(super) fn instance_ambiguity(
        &mut self,
        trait_id: TraitId,
        recv: Ty,
        candidates: &[InstanceId],
        span: Span,
    ) {
        let mut diag = Diagnostic::error(
            ErrorCode::AmbiguousInstance,
            format!(
                "{} impls of `{}` accept receiver `{}`; dispatch must pick one",
                candidates.len(),
                self.trait_name(trait_id),
                self.decls.universe.render(recv)
            ),
        )
        .with_primary(span, "ambiguous dispatch");
        for &id in candidates {
            if let (Ok(head), Some(site)) = (
                self.decls.instances.head(id),
                self.decls.instance_impls.get(&id),
            ) {
                diag = diag.with_secondary(
                    *site,
                    format!("instance head `{}`", self.decls.universe.render(head)),
                );
            }
        }
        self.diags.push(diag);
    }

    pub(super) fn trait_name(&self, trait_id: TraitId) -> String {
        self.decls
            .universe
            .trait_decl(trait_id)
            .map_or_else(|_| "<unknown>".to_owned(), |d| d.name.clone())
    }

    pub(super) fn push_generics(&mut self, generics: &[GenericParam]) {
        let mut scope = FxHashMap::default();
        self.assumption_marks.push(self.assumptions.len());
        for param in generics {
            let var = self.mint_var(&param.name);
            if let Ok(ty) = self.decls.universe.atom_ty(var) {
                scope.insert(param.name.clone(), ty);
                if param.bound.as_ref().is_some_and(decls::linear_marker) {
                    self.linear_vars.insert(var, false);
                }
                if let Some(bound) = &param.bound {
                    self.push_bound_evidence(bound, ty, &scope);
                }
            }
        }
        self.type_vars.push(scope);
    }

    /// Stages one call clause's declared bounds before its arguments walk:
    /// each clause name bound to its minted variable, every bound's trait
    /// evidence assumed with the application's solved arguments, and the
    /// `linear` markers recorded. Answers the assumption mark the call
    /// truncates to.
    pub(super) fn stage_clause_evidence(
        &mut self,
        generics: &[GenericParam],
        atoms: &[TypeId],
    ) -> usize {
        let mark = self.assumptions.len();
        let mut scope: FxHashMap<String, Ty> = FxHashMap::default();
        for (param, atom) in generics.iter().zip(atoms.iter()) {
            if let Ok(ty) = self.decls.universe.atom_ty(*atom) {
                scope.insert(param.name.clone(), ty);
            }
        }
        for (index, param) in generics.iter().enumerate() {
            let Ok(ty) = self.decls.universe.atom_ty(atoms[index]) else {
                continue;
            };
            if param.bound.as_ref().is_some_and(decls::linear_marker) {
                self.linear_vars.insert(atoms[index], false);
            }
            if let Some(bound) = &param.bound {
                self.push_bound_evidence(bound, ty, &scope);
            }
        }
        mark
    }

    pub(super) fn pop_generics(&mut self) {
        self.type_vars.pop();
        if let Some(mark) = self.assumption_marks.pop() {
            self.assumptions.truncate(mark);
        }
    }

    pub(super) fn mint_var(&mut self, name: &str) -> TypeId {
        self.decls.var_counter += 1;
        let unique = format!("${name}#{}", self.decls.var_counter);
        // Impossible by construction: surface names cannot contain `$` or
        // `#`, and both minting sites (instance declaration and body
        // checking) draw from the shared var_counter, so the minted name
        // is always fresh — a failure would be a silently wrong type, so
        // it panics instead of falling back to NONE.
        self.decls
            .universe
            .declare_tag(&unique)
            .expect("minted variable names are unique by the shared counter")
    }

    pub(super) fn fresh_var(&mut self, name: &str) -> Ty {
        let var = self.mint_var(name);
        self.decls
            .universe
            .atom_ty(var)
            .unwrap_or_else(|_| self.empty())
    }
}
