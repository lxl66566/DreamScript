//! Field reads: the bare `x.f` value walk over a solved receiver, the quiet field table walk the
//! dot-call's field tier shares, and the missing-field refusal.

use super::super::*;

/// The quiet answer of a field lookup on a solved receiver type.
pub(in crate::type_of) enum FieldLookup {
    /// The receiver's solved set is not one struct atom.
    NotAStruct,
    /// One struct atom, but it names no such field.
    Missing,
    /// The field's written type solves to nothing.
    Unsolved,
    /// The field's solved type.
    Found(Ty),
}

impl Bodies<'_> {
    /// Bare field access `x.f`: struct-owned, type-directed; on a
    /// generic application through the constructor's shape and the
    /// application's argument substitution.
    pub(in crate::type_of) fn field_access(&mut self, recv: &Expr, name: &Ident) -> Val {
        // A module alias's qualified member in value position: the
        // resolver bound a linked const's def at the member's span —
        // the same res its selection spelling carries at its own use —
        // so the use types as the bound name's value and the receiver
        // is no value of its own. A member that refused at the seam
        // reports nothing here: the resolver named the boundary, and
        // the receiver's module-alias word would only cascade over
        // it.
        if let Some(head) = single_path_ident(recv)
            && let Some(Res::Module(module)) = self.res.get(head.span)
            && self.package.module_ref(*module).linked()
        {
            match self.res.get(name.span) {
                Some(Res::Def(def)) if self.decls.foreign_consts.contains_key(def) => {
                    let def = *def;
                    return self.def_value(def, name.span, None);
                },
                _ => {
                    self.solve_reported = true;
                    return Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    };
                },
            }
        }
        // The comptime record binder projects its `name` member (the
        // copy's field name) and its `tag` member (the field type's
        // nominal name) as string constants. Its `type` member is a
        // pure check-time fact: the nested `fields(f.type)` loop
        // projects it, and no runtime word carries a type value. The
        // receiver is no value, so the walk never stages it.
        if self.comptime_record_recv(recv).is_some() {
            if name.name == "name" || name.name == "tag" {
                let string_ty = self
                    .named_atom_ty(name.span, "string", "the record's member")
                    .unwrap_or_else(|| self.empty());
                let poisoned = !self.is_string_ty(string_ty);
                return Val {
                    ty: string_ty,
                    diverges: false,
                    poisoned,
                };
            }
            self.error(
                ErrorCode::InferenceFailed,
                "the comptime record projects its `name` and `tag` members as string constants in \
                 runtime code; its `type` member only spells the nested `fields(f.type)` loop's \
                 iterable"
                    .to_owned(),
                name.span,
                "not a record string member",
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        }
        let recv_val = self.expr(recv, None);
        // A poisoned receiver already reported; a field-access complaint
        // over its (empty or wrapper) type would be a cascade.
        if recv_val.poisoned {
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        }
        // The field lookup is the one table walk the value access and
        // the dot-call's field tier read.
        match self.lookup_field(recv_val.ty, name) {
            FieldLookup::NotAStruct => {
                self.error(
                    ErrorCode::TypeMismatch,
                    format!(
                        "field access needs one struct, `{}` given; narrow with `is` first",
                        self.decls.universe.render(recv_val.ty)
                    ),
                    name.span,
                    "not a single struct",
                );
                Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                }
            },
            FieldLookup::Missing => {
                self.no_field(recv_val.ty, name);
                Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                }
            },
            FieldLookup::Unsolved => {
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
                Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: false,
                }
            },
            FieldLookup::Found(ty) => Val {
                ty,
                diverges: false,
                poisoned: false,
            },
        }
    }

    /// The single-struct receiver's field lookup, quiet: the field-access
    /// value walk and the dot-call's field tier read one table walk.
    /// [`FieldLookup::NotAStruct`] when the receiver's solved set is not
    /// one struct atom, [`FieldLookup::Missing`] when that atom names no
    /// such field, [`FieldLookup::Unsolved`] when the written field type
    /// solves to nothing, [`FieldLookup::Found`] with the solved type
    /// otherwise.
    pub(in crate::type_of) fn lookup_field(&mut self, recv_ty: Ty, name: &Ident) -> FieldLookup {
        let members = self.decls.universe.members(recv_ty);
        let Some(single) = members.first().filter(|_| members.len() == 1).copied() else {
            return FieldLookup::NotAStruct;
        };
        let kind = self.decls.universe.atom_decl(single).ok().map(|d| &d.kind);
        let (def, subst): (DefId, FxHashMap<String, Ty>) = match kind {
            Some(AtomKind::Apply(ctor, args)) => {
                let Some(def) = self.decls.defs_of_atoms.get(ctor).copied() else {
                    return FieldLookup::Missing;
                };
                let mut subst = FxHashMap::default();
                if let Some(shape) = self.decls.structs.get(&def) {
                    for (param, arg) in shape.params.iter().zip(args.iter()) {
                        subst.insert(param.name.clone(), *arg);
                    }
                }
                (def, subst)
            },
            _ => match self.decls.defs_of_atoms.get(&single).copied() {
                Some(def) if self.decls.structs.contains_key(&def) => (def, FxHashMap::default()),
                _ => return FieldLookup::Missing,
            },
        };
        let Some(field_ty) = self.decls.structs.get(&def).and_then(|shape| {
            shape
                .fields
                .iter()
                .find(|field| field.name.name == name.name)
                .map(|field| field.ty.clone())
        }) else {
            return FieldLookup::Missing;
        };
        self.type_vars.push(subst);
        let solved = self.solve_here(&field_ty);
        self.type_vars.pop();
        match solved {
            Some(ty) => FieldLookup::Found(ty),
            None => FieldLookup::Unsolved,
        }
    }

    pub(super) fn no_field(&mut self, recv_ty: Ty, name: &Ident) {
        self.error(
            ErrorCode::TypeMismatch,
            format!(
                "`{}` has no field `{}`",
                self.decls.universe.render(recv_ty),
                name.name
            ),
            name.span,
            "no such field",
        );
    }
}
