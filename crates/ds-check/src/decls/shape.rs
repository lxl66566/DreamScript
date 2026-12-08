//! The shape pass: the reserved atoms take their solved shapes — a struct's
//! field signature, an enum's case rows, a trait's supers and bounds — and the
//! universe's field/case tables fill.

use super::*;

pub(super) fn struct_fields_ast(members: &[StructMember]) -> Vec<FieldDecl> {
    members
        .iter()
        .filter_map(|m| match m {
            StructMember::Field(f) => Some(f.clone()),
            StructMember::Deinit { .. } => None,
        })
        .collect()
}

/// `served_item` marks an item of the checked-ambient member itself: its
/// impl items' instance declarations arrived installed with the artifact
/// (rows, spans, memberships, mints), so the impl arm skips.
pub(super) fn shape_item(
    package: &Package,
    item: &Item,
    decls: &mut Decls,
    diags: &mut Vec<Diagnostic>,
    served_item: bool,
) {
    match &item.kind {
        ItemKind::Struct(s) => {
            // The ownership filter the enum and tag arms read: a refused
            // duplicate keeps the first def, and the supers and fields
            // would register onto the first declaration's own atom.
            let Some(def) = package
                .lookup_type(&s.name.name)
                .filter(|&d| package.def(d).span == s.name.span)
            else {
                return
            };
            if is_served(decls, def) {
                return;
            }
            let Some(&atom) = decls.atoms.get(&def) else {
                return
            };
            register_supers(package, &s.supers, atom, decls);
            if s.generics.is_empty() && s.has_body {
                let fields = universe_fields(package, &struct_fields_ast(&s.members), decls, diags);
                let _ = decls.universe.set_struct_fields(atom, fields);
            }
        },
        ItemKind::Enum(e) => {
            let Some(def) = type_def_for_use(package, decls, &e.name.name)
                .filter(|&d| package.def(d).span == e.name.span)
            else {
                return
            };
            if is_served(decls, def) {
                return;
            }
            if e.generics.is_empty() {
                // Minted cases: each case's atom takes its payload as the
                // struct field signature (positional slots for tuple
                // payloads), so a minted payload case IS a struct atom for
                // the set algebra and the lowerer.
                for case in &e.cases {
                    let Some(case_def) = case_def_for_use(package, decls, &case.name.name)
                        .filter(|&d| package.def(d).span == case.name.span)
                    else {
                        continue
                    };
                    let Some(&atom) = decls.atoms.get(&case_def) else {
                        continue
                    };
                    register_supers(package, &e.supers, atom, decls);
                    let fields = match &case.payload {
                        EnumPayload::None => Vec::new(),
                        EnumPayload::Tuple(types) => types
                            .iter()
                            .filter_map(|t| {
                                let subject = format!("case `{}`'s payload slot", case.name.name);
                                field_expr(package, t, t.span(), &subject, decls, diags)
                            })
                            .map(Field::positional)
                            .collect(),
                        EnumPayload::Struct(fields) => {
                            universe_fields(package, fields, decls, diags)
                        },
                    };
                    if !fields.is_empty() {
                        let _ = decls.universe.set_struct_fields(atom, fields);
                    }
                }
            } else {
                // A generic enum keeps the opaque atom with its case
                // signatures until case minting grows substitution.
                let Some(&atom) = decls.atoms.get(&def) else {
                    return
                };
                register_supers(package, &e.supers, atom, decls);
                let mut cases = Vec::new();
                for case in &e.cases {
                    let fields = match &case.payload {
                        EnumPayload::None => Vec::new(),
                        EnumPayload::Tuple(types) => types
                            .iter()
                            .filter_map(|t| {
                                let subject = format!("case `{}`'s payload slot", case.name.name);
                                field_expr(package, t, t.span(), &subject, decls, diags)
                            })
                            .map(Field::positional)
                            .collect(),
                        EnumPayload::Struct(fields) => {
                            universe_fields(package, fields, decls, diags)
                        },
                    };
                    cases.push(Case::new(&case.name.name, fields));
                }
                let _ = decls.universe.set_enum_cases(atom, cases);
            }
        },
        ItemKind::Impl(imp) => {
            if !served_item {
                declare_instance(package, item, imp, decls, diags);
            }
        },
        ItemKind::Tag(t) => {
            let Some(def) = type_def_for_use(package, decls, &t.name.name)
                .filter(|&d| package.def(d).span == t.name.span)
            else {
                return
            };
            if is_served(decls, def) {
                return;
            }
            match &t.payload {
                // the tuple form refused before any mint: a payloaded
                // tag's atom is the struct shape alone
                EnumPayload::Tuple(_) => {
                    diags.push(
                        Diagnostic::error(
                            ErrorCode::TagPayloadTuple,
                            "a tag payload spells named fields".to_owned(),
                        )
                        .with_primary(
                            t.span,
                            "a tuple payload is not a tag form; write `tag name { field: type }`",
                        ),
                    );
                },
                EnumPayload::None => {},
                EnumPayload::Struct(fields) => {
                    let Some(&atom) = decls.atoms.get(&def) else {
                        return
                    };
                    let solved = universe_fields(package, fields, decls, diags);
                    let _ = decls.universe.set_struct_fields(atom, solved);
                },
            }
        },
        ItemKind::TypeAlias(_)
        | ItemKind::Trait(_)
        | ItemKind::Fn(_)
        | ItemKind::ExternFn(_)
        | ItemKind::Local(_)
        | ItemKind::Import(_)
        | ItemKind::Platform(_) => {},
    }
}

/// Whether a written type is the `~Copyable` marker: the negation of
/// the fixed `Copyable` trait name. The marker subtracts the default
/// copyability constraint, so a declaration carrying it is linear.
pub(crate) fn linear_marker(ty: &Type) -> bool {
    let Type::Negation { inner, .. } = ty else {
        return false;
    };
    let Type::Path { path, .. } = inner.as_ref() else {
        return false;
    };
    path.segments.len() == 1 && path.segments[0].name == "Copyable"
}

/// `struct dog: animal` nominal subtyping: every non-negated supertrait
/// path registers the atom as a trait member.
pub(super) fn register_supers(package: &Package, supers: &[Type], atom: TypeId, decls: &mut Decls) {
    for super_ty in supers {
        if let Some(trait_id) = trait_of_type(package, super_ty, decls) {
            let _ = decls.universe.impl_trait(trait_id, atom);
        }
    }
}

pub(super) fn trait_of_type(package: &Package, ty: &Type, decls: &Decls) -> Option<TraitId> {
    let Type::Path { path, .. } = ty else {
        return None;
    };
    let [only] = path.segments.as_slice() else {
        return None;
    };
    let def = package.lookup_type(&only.name)?;
    decls.traits.get(&def).copied()
}

/// The traits one written bound names: a path its trait, an
/// intersection every arm's traits — an intersect bound's every arm
/// reads as trait evidence, the same rule the admission's check runs,
/// so a synthesized impl's bound keeps its condition and the member's
/// dispatch stages its evidence word.
pub(super) fn bound_traits(package: &Package, ty: &Type, decls: &Decls) -> Vec<TraitId> {
    match ty {
        Type::Intersect { left, right, .. } => {
            let mut out = bound_traits(package, left, decls);
            out.extend(bound_traits(package, right, decls));
            out
        },
        _ => trait_of_type(package, ty, decls).into_iter().collect(),
    }
}

/// Converts annotated struct/enum fields into solved universe fields; a
/// field whose type does not live in the [`TypeExpr`] world (function
/// types, foreign types) contributes nothing — the checker works from the
/// AST shape regardless, only witnesses degrade.
pub(super) fn universe_fields(
    package: &Package,
    fields: &[FieldDecl],
    decls: &mut Decls,
    diags: &mut Vec<Diagnostic>,
) -> Vec<Field> {
    let mut out = Vec::with_capacity(fields.len());
    for field in fields {
        let subject = format!("field `{}`", field.name.name);
        if let Some(expr) = field_expr(package, &field.ty, field.span, &subject, decls, diags) {
            out.push(Field::named(&field.name.name, expr));
        }
    }
    out
}

/// One field type's conversion behind the none door: a written type
/// whose solution is the `none` atom alone refuses at its own span —
/// `none` is the optional's absent member, never a field's whole
/// type, and a field that enters no atom would surface later as a
/// lowering refusal over the wrong vocabulary.
pub(super) fn field_expr(
    package: &Package,
    ty: &Type,
    span: Span,
    subject: &str,
    decls: &mut Decls,
    diags: &mut Vec<Diagnostic>,
) -> Option<TypeExpr> {
    let expr = conv_expr(package, ty, decls, diags)?;
    let solved = decls.universe.solve(&expr).ok();
    let none_alone = solved.is_some_and(|solved| decls.universe.members(solved) == [TypeId::NONE]);
    if none_alone {
        diags.push(
            Diagnostic::error(
                ErrorCode::NoneTypedField,
                format!(
                    "{subject} cannot be typed `none`: `none` is the optional's absent member, a \
                     member of `t?` and `t | none` spellings, never a standalone field type"
                ),
            )
            .with_primary(span, "none-typed field"),
        );
        return None;
    }
    let uncarriable =
        solved.is_some_and(|solved| crate::linearity::uncarriable_reference(decls, solved));
    if uncarriable {
        diags.push(
            Diagnostic::error(
                ErrorCode::ReferenceUncarriable,
                format!(
                    "{subject} spells `ref[t]` over a `~Copyable` or deinit-carrying element: the \
                     deref's borrowed answer would hand that value out of the arena's own edge, \
                     which owns counts and never claims"
                ),
            )
            .with_primary(span, "uncarriable reference element"),
        );
        return None;
    }
    let uninhabited = solved.is_some_and(|solved| decls.universe.is_empty(solved));
    if uninhabited {
        diags.push(
            Diagnostic::error(
                ErrorCode::NeverTypedPosition,
                format!(
                    "{subject} is typed `never`: no value inhabits the type, so the field holds \
                     nothing"
                ),
            )
            .with_primary(span, "field typed never"),
        );
        return None;
    }
    Some(expr)
}

/// Refuses a declaration whose value layout is cyclic: a struct field, a
/// tag payload, or an enum case payload whose field graph nests back
/// into its own declaration with no container word between has no
/// finite frame layout, so the check refuses it at the declaration
/// itself. Recursion spelled through a container word (`list[t]`,
/// `map[k, v]`, `box[t]`, `chan[t]`, `arena[t]`, `ref[t]`) stays legal —
/// the one-word container replaces the nested span — and a generic
/// application keeps the lowering's depth budget as its belt, since the
/// solved fields of an application exist only past this pass.
///
/// The walk starts at every field-carrying atom and descends the field
/// graph inline: struct fields, enum case payloads, and tuple elements
/// recurse, while a revisit of the start atom is the cycle. Atoms
/// already explored by one walk prune its re-entry: any path back to
/// the start is found at an atom's first exploration, so the pruning
/// hides no cycle while keeping the walk linear per start.
pub(super) fn refuse_cyclic_fields(package: &Package, decls: &Decls, diags: &mut Vec<Diagnostic>) {
    for index in 0..decls.universe.atom_count() {
        let atom = TypeId::from_raw(index);
        let Ok(decl) = decls.universe.atom_decl(atom) else {
            continue;
        };
        match &decl.kind {
            AtomKind::Struct(fields) => {
                let mut visited = Vec::new();
                if fields
                    .iter()
                    .any(|field| type_nests(decls, &field.ty, atom, &mut visited))
                {
                    push_cyclic_diag(package, decls, atom, &decl.name, diags);
                }
            },
            AtomKind::Enum(cases) => {
                let mut visited = Vec::new();
                if cases.iter().any(|case| {
                    case.fields
                        .iter()
                        .any(|field| type_nests(decls, &field.ty, atom, &mut visited))
                }) {
                    push_cyclic_diag(package, decls, atom, &decl.name, diags);
                }
            },
            _ => {},
        }
    }
}

/// One cyclic declaration's diagnostic, at the declaration's own span.
fn push_cyclic_diag(
    package: &Package,
    decls: &Decls,
    atom: TypeId,
    name: &str,
    diags: &mut Vec<Diagnostic>,
) {
    let Some(def) = decls.defs_of_atoms.get(&atom) else {
        return;
    };
    diags.push(
        Diagnostic::error(
            ErrorCode::CyclicFieldType,
            format!(
                "`{name}` has no finite value layout: its field graph nests back into the \
                 declaration with no container word between; spell the recursion through a \
                 container (`box[t]`, `list[t]`, `map[k, v]`) instead"
            ),
        )
        .with_primary(package.def(*def).span, "the cyclic declaration"),
    );
}

/// Whether one written field type's inline graph reaches `start` again.
fn type_nests(decls: &Decls, expr: &TypeExpr, start: TypeId, visited: &mut Vec<TypeId>) -> bool {
    match expr {
        TypeExpr::Atom(id) => atom_nests(decls, *id, start, visited),
        TypeExpr::Union(left, right)
        | TypeExpr::Inter(left, right)
        | TypeExpr::Diff(left, right) => {
            type_nests(decls, left, start, visited) || type_nests(decls, right, start, visited)
        },
        TypeExpr::Tuple(elements) => elements
            .iter()
            .any(|element| type_nests(decls, element, start, visited)),
        TypeExpr::Trait(_) | TypeExpr::Not(_) | TypeExpr::Empty => false,
    }
}

/// Whether one atom's inline shape reaches `start`: the atom itself, one
/// of its fields' or payloads' graphs, or one of its tuple elements'. A
/// container application is the legal indirection (its one word
/// replaces the nested span), and every other application stays opaque
/// here — its solved fields exist only past this pass, so the lowering's
/// depth budget owns its cycles.
fn atom_nests(decls: &Decls, id: TypeId, start: TypeId, visited: &mut Vec<TypeId>) -> bool {
    if id == start {
        return true;
    }
    if visited.contains(&id) {
        return false;
    }
    let Ok(decl) = decls.universe.atom_decl(id) else {
        return false;
    };
    match &decl.kind {
        AtomKind::Struct(fields) => {
            visited.push(id);
            let nests = fields
                .iter()
                .any(|field| type_nests(decls, &field.ty, start, visited));
            visited.pop();
            nests
        },
        AtomKind::Enum(cases) => {
            visited.push(id);
            let nests = cases.iter().any(|case| {
                case.fields
                    .iter()
                    .any(|field| type_nests(decls, &field.ty, start, visited))
            });
            visited.pop();
            nests
        },
        AtomKind::Tuple(elements) => {
            visited.push(id);
            let nests = elements
                .iter()
                .any(|element| atom_nests(decls, *element, start, visited));
            visited.pop();
            nests
        },
        AtomKind::Apply(..) | AtomKind::Unit | AtomKind::Reserved | AtomKind::FnSig(..) => false,
    }
}
