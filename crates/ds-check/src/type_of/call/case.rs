//! Case construction by call form: the minted case's positional and named slots, and the generic
//! application's per-case slots.

use super::super::*;

/// One case slot's payload type: the minted case's written type solves
/// at its first matched argument, the generic application's per-case
/// slots arrive already solved with the application.
enum SlotTy<'a> {
    Declared(&'a Type),
    Solved(Ty),
}

impl Bodies<'_> {
    /// The one argument-slot matcher behind both construction shapes:
    /// named arguments fill named-payload fields, positional arguments
    /// fill the slots in written order. Refusals report per argument in
    /// walk order (no such field, extra argument, duplicate write,
    /// unsolvable slot type), every argument body still checks, and the
    /// unwritten slots report missing at the call span unless a no-field
    /// argument broke the shape.
    fn match_args_to_slots(
        &mut self,
        case_name: &str,
        slots: &[(Option<String>, SlotTy<'_>)],
        args: &[ds_parse::CallArg],
        span: Span,
    ) {
        let mut written = vec![false; slots.len()];
        let mut broken = false;
        let mut positional = 0usize;
        for arg in args {
            let slot = if let Some(arg_name) = &arg.name {
                let index = slots
                    .iter()
                    .position(|(field, _)| field.as_deref() == Some(arg_name.name.as_str()));
                let Some(index) = index else {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!("enum case `{case_name}` has no field `{}`", arg_name.name),
                        arg_name.span,
                        "no such field",
                    );
                    self.expr(&arg.value, None);
                    broken = true;
                    continue;
                };
                index
            } else {
                let index = positional;
                positional += 1;
                if slots.get(index).is_none() {
                    self.error(
                        ErrorCode::ArityMismatch,
                        format!("enum case `{case_name}` takes {} argument(s)", slots.len()),
                        arg.span,
                        "extra argument",
                    );
                    self.expr(&arg.value, None);
                    continue;
                }
                index
            };
            if written[slot] {
                self.error(
                    ErrorCode::DuplicateDefinition,
                    format!(
                        "field `{}` of `{case_name}` is written twice",
                        slots[slot].0.clone().unwrap_or_default()
                    ),
                    arg.span,
                    "duplicate field",
                );
            }
            written[slot] = true;
            let field_ty = match slots[slot].1 {
                SlotTy::Declared(written_ty) => {
                    let Some(field_ty) = self.solve_here(written_ty) else {
                        if !self.take_solve_reported() {
                            self.error(
                                ErrorCode::TypeMismatch,
                                format!(
                                    "a field of `{case_name}` does not solve; \
                                     {DECLARED_TYPE_ACTION}"
                                ),
                                self.solve_span.unwrap_or(arg.span),
                                "unsolvable field type",
                            );
                        }
                        self.expr(&arg.value, None);
                        continue;
                    };
                    field_ty
                },
                SlotTy::Solved(ty) => ty,
            };
            let val = self.expr(&arg.value, Some(field_ty));
            self.expect_contains(val, field_ty, arg.value.span(), "case field value");
        }
        if !broken {
            for (index, &is_written) in written.iter().enumerate() {
                if is_written {
                    continue;
                }
                match &slots[index].0 {
                    Some(field) => self.error(
                        ErrorCode::TypeMismatch,
                        format!("enum case `{case_name}` misses field `{field}`"),
                        span,
                        "missing field",
                    ),
                    None => self.error(
                        ErrorCode::ArityMismatch,
                        format!("enum case `{case_name}` takes {} argument(s)", slots.len()),
                        span,
                        "missing argument",
                    ),
                }
            }
        }
    }

    /// Constructs one minted enum case by call form: positional
    /// arguments fill tuple-payload slots and named arguments fill
    /// named-payload fields; the result is the case's own atom set.
    pub(super) fn case_call(
        &mut self,
        def: DefId,
        name: &Ident,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
        expected: Option<Ty>,
    ) -> Val {
        // A user-declared generic enum's case constructs over the
        // expected application: the case's own atom keys no
        // application, so the position's one application of the owner
        // head names the per-application case the construction fills.
        if let Some(enum_def) = self.decls.cases.get(&def).map(|case| case.enum_def)
            && self
                .decls
                .enums
                .get(&enum_def)
                .is_some_and(|shape| !shape.params.is_empty())
        {
            return self.applied_case_call(def, name, args, trailing, span, expected);
        }
        let payload = if let Some(case) = self.decls.cases.get(&def) {
            case.payload.clone()
        } else if let Some(shape) = self.decls.structs.get(&def) {
            // a payloaded tag's slots: its own struct shape
            EnumPayload::Struct(shape.fields.clone())
        } else {
            EnumPayload::None
        };
        if trailing.is_some() {
            self.error(
                ErrorCode::ArityMismatch,
                format!("enum case `{}` takes no trailing block", name.name),
                span,
                "trailing block on a case construction",
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        let case_name = self.package.def(def).name.clone();
        let slots: Vec<(Option<String>, SlotTy<'_>)> = match &payload {
            EnumPayload::Tuple(types) => {
                types.iter().map(|t| (None, SlotTy::Declared(t))).collect()
            },
            EnumPayload::Struct(fields) => fields
                .iter()
                .map(|f| (Some(f.name.name.clone()), SlotTy::Declared(&f.ty)))
                .collect(),
            // A bare case constructs by name like a unit tag; the call
            // site routes here only after the payload check, so this is
            // the belt behind it.
            EnumPayload::None => {
                self.error(
                    ErrorCode::InferenceFailed,
                    format!("`{}` is a bare case; it constructs by name", name.name),
                    name.span,
                    "unit case called as a function",
                );
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                };
            },
        };
        self.match_args_to_slots(&case_name, &slots, args, span);
        // A minted case constructs into its own atom. `none` is the
        // predeclared unit atom, so a payloaded case named `none`
        // claims no atom of its own and the construction refuses at this
        // seam instead of typing the binding empty.
        let Some(ty) = self
            .decls
            .atoms
            .get(&def)
            .and_then(|&a| self.decls.universe.atom_ty(a).ok())
        else {
            self.error(
                ErrorCode::ReservedNoneName,
                "`none` is the predeclared unit atom; a case named `none` cannot carry a payload"
                    .to_owned(),
                name.span,
                "payload on the unit atom",
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        Val {
            ty,
            diverges: false,
            poisoned: false,
        }
    }

    /// Constructs one case of a user-declared generic enum's
    /// application: the application's own per-case slots fill
    /// positionally or by name, the checked answer the application
    /// itself — the value a member arm and a payload read address
    /// through the application's union. The position's one application
    /// of the owner head names the case; no expected application
    /// refuses typed (no inference manufactures one), several refuse
    /// ambiguous, and an application whose derivation refused keeps
    /// the refusal it always carried.
    fn applied_case_call(
        &mut self,
        def: DefId,
        name: &Ident,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
        expected: Option<Ty>,
    ) -> Val {
        let case_name = self.package.def(def).name.clone();
        if trailing.is_some() {
            self.error(
                ErrorCode::ArityMismatch,
                format!("enum case `{case_name}` takes no trailing block"),
                span,
                "trailing block on a case construction",
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        let needs_application = |self_: &mut Self| {
            self_.error(
                ErrorCode::InferenceFailed,
                format!(
                    "a generic enum's case `{case_name}` needs the application in the position's \
                     type; annotate the binding, the parameter, or the return"
                ),
                name.span,
                "no application to construct into",
            );
        };
        let Some(expected) = expected.filter(|ty| !self.decls.universe.is_empty(*ty)) else {
            needs_application(self);
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        };
        let enum_def = self
            .decls
            .cases
            .get(&def)
            .map(|case| case.enum_def)
            .expect("the caller checked the case table");
        let Some(&head_atom) = self.decls.atoms.get(&enum_def) else {
            needs_application(self);
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        };
        let apps = decls::applications_of_head(self.decls, expected, head_atom);
        let app = match apps.as_slice() {
            [one] => *one,
            [] => {
                needs_application(self);
                for arg in args {
                    self.expr(&arg.value, None);
                }
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: true,
                };
            },
            many => {
                let spelled: Vec<String> = many
                    .iter()
                    .map(|&app| {
                        self.decls
                            .universe
                            .atom_decl(app)
                            .map_or_else(|_| "?".to_owned(), |decl| decl.name.clone())
                    })
                    .collect();
                self.error(
                    ErrorCode::AmbiguousTagMember,
                    format!(
                        "the position carries several applications of the head: {}; the case \
                         `{case_name}` names one",
                        spelled.join(", ")
                    ),
                    name.span,
                    "ambiguous application",
                );
                for arg in args {
                    self.expr(&arg.value, None);
                }
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: true,
                };
            },
        };
        let Some(cases) = decls::applied_enum_cases(self.package, self.decls, app) else {
            self.error(
                ErrorCode::InferenceFailed,
                format!(
                    "the case's payload never solved under the application's arguments; \
                     `{case_name}` carries no constructed form here"
                ),
                name.span,
                "unsolved case payload",
            );
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        };
        let Some(case_record) = cases.iter().find(|case| case.def == def) else {
            needs_application(self);
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        };
        let Some(slots) = &case_record.slots else {
            self.error(
                ErrorCode::InferenceFailed,
                format!("`{case_name}` is a bare case; it constructs by name"),
                name.span,
                "unit case called as a function",
            );
            for arg in args {
                self.expr(&arg.value, None);
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        };
        let slots: Vec<(Option<String>, SlotTy<'_>)> = slots
            .iter()
            .map(|slot| (slot.name.clone(), SlotTy::Solved(slot.ty)))
            .collect();
        self.match_args_to_slots(&case_name, &slots, args, span);
        Val {
            ty: self
                .decls
                .universe
                .atom_ty(app)
                .unwrap_or_else(|_| self.empty()),
            diverges: false,
            poisoned: false,
        }
    }

    /// Constructs one case of a user-declared generic enum's application
    /// named by the bracket argument beside the case path
    /// (`slot::filled[int](x)`): the case path carries no type-argument
    /// segment, so the bracket argument is the head's application. The
    /// position's union picks nothing here; the bracket argument does.
    /// `None` leaves the spelling its ordinary index reading, so a case
    /// of no generic enum head and a position naming no application of
    /// the head keep their refusals.
    pub(super) fn applied_case_bracket_call(
        &mut self,
        recv: &Expr,
        index: &Expr,
        args: &[ds_parse::CallArg],
        trailing: Option<&Expr>,
        span: Span,
        expected: Option<Ty>,
    ) -> Option<Val> {
        let Expr::Path { path, .. } = recv else {
            return None;
        };
        let [head, tail] = path.segments.as_slice() else {
            return None;
        };
        let enum_def = self.type_def_of(&head.name)?;
        let shape = self.decls.enums.get(&enum_def)?;
        // one bracket operand spells one type argument
        if shape.params.len() != 1 {
            return None;
        }
        let enum_file = self.package.def(enum_def).span.file;
        let case_name = shape
            .cases
            .iter()
            .find(|(name, ..)| name == &tail.name)
            .map(|(name, ..)| name.clone())?;
        let case_def = self
            .package
            .lookup_case_in(enum_file, &case_name)
            .or_else(|| self.decls.foreign_type(&case_name))?;
        let head_atom = self.decls.atoms.get(&enum_def).copied()?;
        // the case path is only the spelling of a construction here
        // when the position already names the head
        let expected = expected.filter(|ty| !self.decls.universe.is_empty(*ty))?;
        if decls::applications_of_head(self.decls, expected, head_atom).is_empty() {
            return None;
        }
        let walk_args = |this: &mut Self| {
            for arg in args {
                this.expr(&arg.value, None);
            }
            if let Some(tail) = trailing {
                this.expr(tail, None);
            }
        };
        if trailing.is_some() {
            self.error(
                ErrorCode::ArityMismatch,
                format!("enum case `{case_name}` takes no trailing block"),
                span,
                "trailing block on a case construction",
            );
            walk_args(self);
            return Some(self.empty_val());
        }
        let arg_ty = Self::ctor_type_arg(index)?;
        let Some(elem) = self.solve_here(&arg_ty) else {
            if !self.take_solve_reported() {
                self.error(
                    ErrorCode::TypeMismatch,
                    format!(
                        "the type argument `{}` does not solve against the package declarations; \
                         {DECLARED_TYPE_ACTION}",
                        decls::render_type(&arg_ty)
                    ),
                    self.solve_span.unwrap_or_else(|| arg_ty.span()),
                    "unsolvable type argument",
                );
            }
            self.solve_reported = true;
            walk_args(self);
            return Some(self.empty_val());
        };
        let Ok(app) = self.decls.universe.apply_atom(head_atom, &[elem]) else {
            return None;
        };
        let Some(cases) = decls::applied_enum_cases(self.package, self.decls, app) else {
            self.error(
                ErrorCode::InferenceFailed,
                format!(
                    "the case's payload never solved under the application's arguments; \
                     `{case_name}` carries no constructed form here"
                ),
                tail.span,
                "unsolved case payload",
            );
            walk_args(self);
            return Some(self.empty_val());
        };
        let case_record = cases.iter().find(|case| case.def == case_def)?;
        let Some(slots) = &case_record.slots else {
            self.error(
                ErrorCode::InferenceFailed,
                format!("`{case_name}` is a bare case; it constructs by name"),
                tail.span,
                "unit case called as a function",
            );
            walk_args(self);
            return Some(self.empty_val());
        };
        let slots: Vec<(Option<String>, SlotTy<'_>)> = slots
            .iter()
            .map(|slot| (slot.name.clone(), SlotTy::Solved(slot.ty)))
            .collect();
        self.match_args_to_slots(&case_name, &slots, args, span);
        Some(Val {
            ty: self
                .decls
                .universe
                .atom_ty(app)
                .unwrap_or_else(|_| self.empty()),
            diverges: false,
            poisoned: false,
        })
    }
}
