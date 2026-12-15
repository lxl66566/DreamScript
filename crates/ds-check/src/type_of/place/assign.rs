//! The assignment sugar: a place chain's shape over its root, the projection steps' type
//! resolution, and the chain and whole-binding forms the walk checks.

use super::super::*;

impl Bodies<'_> {
    pub(in crate::type_of) fn assign(
        &mut self,
        op: ds_parse::AssignOp,
        left: &Expr,
        right: &Expr,
        span: Span,
    ) -> Val {
        let unit = self.unit();
        let chain = place_chain(left);
        match chain {
            // The whole-binding place.
            PlaceShape::Binding => self.assign_binding(op, left, right, span),
            PlaceShape::Chain(chain) => self.assign_place(&chain, op, right, left.span(), span),
            PlaceShape::Unsupported => {
                if let Some(at) = self.deref_place_root(left) {
                    let label = if self.deref_place(left).is_some() {
                        "assignment through a reference"
                    } else {
                        "consuming store through a reference"
                    };
                    self.refuse_reference_write(at, label);
                } else {
                    self.error(
                        ErrorCode::InferenceFailed,
                        "assignment places are bindings or field/subscript paths rooted at a \
                         `var` binding"
                            .to_owned(),
                        left.span(),
                        "unsupported place",
                    );
                }
                self.expr(right, None);
                Val {
                    ty: unit,
                    diverges: false,
                    poisoned: false,
                }
            },
        }
    }

    /// One assignment whose place is a field/subscript chain (the
    /// assignment sugar): the root binding must be an
    /// owned `var` — the root reads the same receiver-gate walk a
    /// `mut` member call's argument does, so a cell-carrying, iterated,
    /// nursery-outlived or const receiver refuses identically at either
    /// spelling — every field step descends one single-member struct, and
    /// every index step resolves the ambient collection's element type
    /// while checking the probe expression against its parameter type.
    /// A plain store's value checks against the leaf type; a compound
    /// form reads the leaf's current value (its declared type: no
    /// refinement tracks a place) through the same operator table the
    /// binding form reads, the result landing back in the leaf. The
    /// walked chain records at the assignment's own span for the
    /// lowering to synthesize the store — exclusivity rides the existing
    /// affine gates, no new mutation channel.
    pub(super) fn assign_place(
        &mut self,
        chain: &PlaceChain<'_>,
        op: ds_parse::AssignOp,
        right: &Expr,
        left_span: Span,
        span: Span,
    ) -> Val {
        let unit = self.unit();
        let root = chain.root;
        let Some(res) = self.res.get(root.span).cloned() else {
            self.error(
                ErrorCode::UnresolvedName,
                format!("the name `{}` does not resolve", root.name),
                root.span,
                "unresolved place root",
            );
            self.expr(right, None);
            return Val {
                ty: unit,
                diverges: false,
                poisoned: false,
            };
        };
        // The root is a local binding alone: a place chain rooted at a
        // top-level binding keeps the plain assignment's own lowering
        // door.
        let Res::Local { bind } = res else {
            self.error(
                ErrorCode::InferenceFailed,
                "a place path's root stays a local binding; module-level storage arrives with \
                 cross-module state"
                    .to_owned(),
                root.span,
                "module-level root",
            );
            self.expr(right, None);
            return Val {
                ty: unit,
                diverges: false,
                poisoned: false,
            };
        };
        if self.gate_mut_window_root(root, &res) {
            self.expr(right, None);
            return Val {
                ty: unit,
                diverges: false,
                poisoned: false,
            };
        }
        let Some(binding) = self.locals.get(bind) else {
            self.expr(right, None);
            return Val {
                ty: unit,
                diverges: false,
                poisoned: false,
            };
        };
        let root_ty = self.refined.get(bind).copied().unwrap_or(binding.ty);
        if !crate::linearity::ty_copyable(self.decls, root_ty, &self.linear_vars) {
            self.error(
                ErrorCode::PlaceRootNotCopyable,
                "a place path needs a copyable root; a `~Copyable` value's field mutation \
                 composes with its deinit claim's own seam"
                    .to_owned(),
                root.span,
                "linear root",
            );
            self.expr(right, None);
            return Val {
                ty: unit,
                diverges: false,
                poisoned: false,
            };
        }
        // Walk the steps: every field descends one struct member, every
        // index resolves the collection's element type and checks the
        // probe expression against it.
        let mut ty = root_ty;
        let mut steps: Vec<PlaceStep> = Vec::with_capacity(chain.steps.len());
        for step in &chain.steps {
            match step {
                ChainStep::Field { name } => {
                    let Some(step_ty) = self.field_step_ty(ty, name) else {
                        self.expr(right, None);
                        return Val {
                            ty: unit,
                            diverges: false,
                            poisoned: false,
                        };
                    };
                    steps.push(PlaceStep::Field {
                        name: name.name.clone(),
                        ty: step_ty,
                    });
                    ty = step_ty;
                },
                ChainStep::Keyed { name } => {
                    // The comptime constant resolves to the active
                    // copy's field; the step records as that written
                    // field, so the lowering synthesizes the store
                    // unchanged.
                    let Some((_, field_name)) = self.comptime_name_key(name) else {
                        self.error(
                            ErrorCode::InferenceFailed,
                            "the keyed access names a `for comptime` record's `name` member \
                             (`x.[f.name]`); this key spells no such constant"
                                .to_owned(),
                            name.span(),
                            "not a comptime field name",
                        );
                        self.expr(right, None);
                        return Val {
                            ty: unit,
                            diverges: false,
                            poisoned: true,
                        };
                    };
                    let resolved = Ident {
                        span: name.span(),
                        name: field_name,
                    };
                    let Some(step_ty) = self.field_step_ty(ty, &resolved) else {
                        self.expr(right, None);
                        return Val {
                            ty: unit,
                            diverges: false,
                            poisoned: false,
                        };
                    };
                    steps.push(PlaceStep::Field {
                        name: resolved.name.clone(),
                        ty: step_ty,
                    });
                    ty = step_ty;
                },
                ChainStep::Index { index } => {
                    let Some((native, elem)) = self.index_step_ty(ty) else {
                        self.error(
                            ErrorCode::TypeMismatch,
                            format!(
                                "subscript assignment rides the ambient collections' `set` \
                                 member; `{}` is not one",
                                self.decls.universe.render(ty)
                            ),
                            index.span(),
                            "not a collection",
                        );
                        self.expr(right, None);
                        return Val {
                            ty: unit,
                            diverges: false,
                            poisoned: false,
                        };
                    };
                    // The probe expression checks against the collection's
                    // own parameter type: the list's int index, the map's
                    // key.
                    let probe_ty = match native {
                        StoreIndex::List => {
                            self.named_atom_ty(index.span(), "int", "the list's index type")
                        },
                        StoreIndex::Map => self.index_key_ty(ty),
                    };
                    let probe_val = self.expr(index, probe_ty);
                    if let Some(probe_ty) = probe_ty {
                        self.expect_contains(probe_val, probe_ty, index.span(), "subscript probe");
                    }
                    steps.push(PlaceStep::Index { native, elem });
                    ty = elem;
                },
            }
        }
        let leaf = ty;
        if op == ds_parse::AssignOp::Plain {
            let val = self.expr(right, Some(leaf));
            self.expect_contains(val, leaf, right.span(), "assignment");
        } else {
            let right_val = self.expr(right, Some(leaf));
            let result = self.binary_val(
                compound_op(op),
                leaf,
                right_val.ty,
                left_span,
                right.span(),
                span,
                right_val.poisoned,
            );
            self.expect_contains(result, leaf, span, "compound assignment");
        }
        self.record_place_store(span, PlaceStore {
            binder: bind,
            root_ty,
            steps,
        });
        Val {
            ty: unit,
            diverges: false,
            poisoned: false,
        }
    }

    /// The whole-binding assignment, the pre-sugar surface: the place
    /// is a single-segment path to a binding, the compound forms read
    /// the current value, and a plain store resets the refinement.
    pub(super) fn assign_binding(
        &mut self,
        op: ds_parse::AssignOp,
        left: &Expr,
        right: &Expr,
        span: Span,
    ) -> Val {
        let unit = self.unit();
        let place = match peel_paren(left) {
            Expr::Path { path, .. } if path.segments.len() == 1 => {
                self.res.get(path.segments[0].span).cloned()
            },
            _ => None,
        };
        let Some(res) = place else {
            self.error(
                ErrorCode::InferenceFailed,
                "assignment places are bindings or field/subscript paths rooted at a `var` binding"
                    .to_owned(),
                left.span(),
                "unsupported place",
            );
            self.expr(right, None);
            return Val {
                ty: unit,
                diverges: false,
                poisoned: false,
            };
        };
        let (declared, bind_span, mutable) = match &res {
            Res::Local { bind } => match self.locals.get(*bind) {
                Some(binding) => (binding.ty, Some(*bind), binding.mutable),
                None => (self.empty(), None, false),
            },
            Res::Def(def) => {
                let mutable = self.package.def(*def).kind == DefKind::Var;
                let val = self.const_ty(*def, left.span());
                (val.ty, None, mutable)
            },
            _ => (self.empty(), None, false),
        };
        if !mutable {
            self.error(
                ErrorCode::TypeMismatch,
                "assignment needs a `var` binding; `const` bindings are immutable".to_owned(),
                left.span(),
                "immutable place",
            );
        }
        // A cell binding never assigns: the handle copies and `set`
        // replaces the held value in place — an assignment would rebind
        // the name while every alias keeps the old object.
        if crate::linearity::ty_mentions_cell(self.decls, declared) {
            self.error(
                ErrorCode::TypeMismatch,
                "a cell binding never assigns: the handle copies and `set` replaces the held \
                 value in place"
                    .to_owned(),
                left.span(),
                "assignment to a cell binding",
            );
        }
        let stored = if op == ds_parse::AssignOp::Plain {
            let val = self.expr(right, Some(declared));
            // The same reach extension the `var` binding refuses: the
            // box's copied-out answer over a claimed held value is a
            // borrow, and the store re-anchors the claim into the var
            // slot's own span.
            if mutable && self.borrowed_box_gets.contains(&peel_paren(right).span()) {
                self.error(
                    ErrorCode::BorrowEscapes,
                    "the box's copied-out answer is a borrow; the held value's deinit claim \
                     belongs to the container's hook fact, and a `var` store re-anchors it past \
                     the enclosing statement — read it through a call, or move the held value out \
                     with `unbox`"
                        .to_owned(),
                    right.span(),
                    "deinit-carrying copy-out of a borrow",
                );
            }
            let (val_ty, val_poisoned, val_diverges) = (val.ty, val.poisoned, val.diverges);
            let fits = self.expect_contains(val, declared, right.span(), "assignment");
            (!val_poisoned && !val_diverges && fits).then_some(val_ty)
        } else {
            let current = bind_span
                .and_then(|span| self.refined.get(span).copied())
                .unwrap_or(declared);
            let right_val = self.expr(right, Some(current));
            let result = self.binary_val(
                compound_op(op),
                current,
                right_val.ty,
                left.span(),
                right.span(),
                span,
                right_val.poisoned,
            );
            let (result_ty, result_poisoned, result_diverges) =
                (result.ty, result.poisoned, result.diverges);
            let fits = self.expect_contains(result, declared, span, "compound assignment");
            (!result_poisoned && !result_diverges && fits).then_some(result_ty)
        };
        // Refinement tracks the store: the store is a runtime fact, and
        // the store's face lands in the frame's sticky map, so every
        // enclosing bracket's restore re-drops the overlay the replay
        // would revive. The face is the stored value's own — the value
        // the store put there is what later reads see — folded back to
        // the declared face when the store carries the annotation whole.
        if let Some(bind_span) = bind_span {
            self.store_face(bind_span, stored);
        }
        Val {
            ty: unit,
            diverges: false,
            poisoned: false,
        }
    }

    /// One field step's solved type: the receiver must be one
    /// single-member struct and the field must exist, its declared type
    /// solved under the application's substitution.
    pub(super) fn field_step_ty(&mut self, recv_ty: Ty, name: &Ident) -> Option<Ty> {
        // A tuple's positional member writes nothing: the elements ride
        // no named member a place step could descend, so the write
        // refuses with its own spelling instead of the missing-field
        // walk's.
        if let Some(index) = name.tuple_member_index() {
            let members = self.decls.universe.members(recv_ty);
            if let [only] = members
                && matches!(
                    self.decls
                        .universe
                        .atom_decl(*only)
                        .ok()
                        .map(|decl| &decl.kind),
                    Some(AtomKind::Tuple(_))
                )
            {
                let rendered = self.decls.universe.render(recv_ty);
                self.error(
                    ErrorCode::TypeMismatch,
                    format!(
                        "`{rendered}` has no writable member `{index}`; destructure a `var` \
                         binding or rebind the tuple whole"
                    ),
                    name.span,
                    "a tuple member writes no place",
                );
                return None;
            }
        }
        let members = self.decls.universe.members(recv_ty);
        let single = members.first().filter(|_| members.len() == 1).copied();
        let Some(single) = single else {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "field access needs one struct, `{}` given; narrow with `is` first",
                    self.decls.universe.render(recv_ty)
                ),
                name.span,
                "not a single struct",
            );
            return None;
        };
        let kind = self.decls.universe.atom_decl(single).ok().map(|d| &d.kind);
        let (def, subst): (DefId, FxHashMap<String, Ty>) = match kind {
            Some(AtomKind::Apply(ctor, args)) => {
                if let Some(def) = self.decls.defs_of_atoms.get(ctor).copied() {
                    let mut subst = FxHashMap::default();
                    if let Some(shape) = self.decls.structs.get(&def) {
                        for (param, arg) in shape.params.iter().zip(args.iter()) {
                            subst.insert(param.name.clone(), *arg);
                        }
                    }
                    (def, subst)
                } else {
                    self.no_field(recv_ty, name);
                    return None;
                }
            },
            _ => match self.decls.defs_of_atoms.get(&single).copied() {
                Some(def) if self.decls.structs.contains_key(&def) => (def, FxHashMap::default()),
                _ => {
                    self.no_field(recv_ty, name);
                    return None;
                },
            },
        };
        let field_ty = self
            .decls
            .structs
            .get(&def)
            .and_then(|shape| {
                shape
                    .fields
                    .iter()
                    .find(|field| field.name.name == name.name)
            })
            .map(|field| field.ty.clone());
        let Some(field_ty) = field_ty else {
            self.no_field(recv_ty, name);
            return None;
        };
        self.type_vars.push(subst);
        let field_ty = self.solve_here(&field_ty);
        self.type_vars.pop();
        if let Some(ty) = field_ty {
            return Some(ty);
        }
        if !self.take_solve_reported() {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "field `{}` does not solve; {DECLARED_TYPE_ACTION}",
                    name.name
                ),
                self.solve_span.unwrap_or(name.span),
                "unsolvable field type",
            );
        }
        None
    }
}

/// One projection step of an assignment place chain (the assignment
/// sugar): a field of the receiver or an index over it.
#[derive(Clone, Copy)]
pub(super) enum ChainStep<'a> {
    /// A field projection.
    Field {
        /// The field's name occurrence.
        name: &'a Ident,
    },
    /// A comptime-keyed projection (`x.[f.name]`): the constant
    /// resolves to the active copy's field at the assignment check.
    Keyed {
        /// The comptime constant name expression.
        name: &'a Expr,
    },
    /// A subscript projection.
    Index {
        /// The probe expression (a list's index, a map's key).
        index: &'a Expr,
    },
}

/// One assignment place chain: the root path segment plus its
/// projection steps in source order.
pub(super) struct PlaceChain<'a> {
    root: &'a Ident,
    steps: Vec<ChainStep<'a>>,
}

/// The place shape of an assignment's left side (the assignment sugar):
/// the shape names no place at all (the caller's unsupported-place
/// refusal), a plain binding path, or a projection chain over a
/// single-segment root.
pub(super) enum PlaceShape<'a> {
    Unsupported,
    Binding,
    Chain(PlaceChain<'a>),
}

fn place_chain(left: &Expr) -> PlaceShape<'_> {
    let mut steps: Vec<ChainStep<'_>> = Vec::new();
    let mut recv = peel_paren(left);
    loop {
        match recv {
            Expr::Field {
                recv: inner, name, ..
            } => {
                steps.push(ChainStep::Field { name });
                recv = peel_paren(inner);
            },
            Expr::FieldKey {
                recv: inner, name, ..
            } => {
                steps.push(ChainStep::Keyed { name });
                recv = peel_paren(inner);
            },
            Expr::Index {
                recv: inner, index, ..
            } => {
                steps.push(ChainStep::Index { index });
                recv = peel_paren(inner);
            },
            Expr::Path { path, .. } if path.segments.len() == 1 => {
                if steps.is_empty() {
                    return PlaceShape::Binding;
                }
                steps.reverse();
                return PlaceShape::Chain(PlaceChain {
                    root: &path.segments[0],
                    steps,
                });
            },
            _ => return PlaceShape::Unsupported,
        }
    }
}
