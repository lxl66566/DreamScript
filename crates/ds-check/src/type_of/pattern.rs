//! Pattern typing: coverage as atom sets for exhaustive matching and
//! arm remainder typing, binder collection through the same walk, and the
//! case/enum pattern tables.

use ds_diag::Suggestion;

use super::*;

/// The outcome of one case pattern's arm annotation naming the head's
/// application: the annotated spelling is the pattern side's application
/// escape, the case path carrying no bracket-argument segment.
enum AnnotatedCase {
    /// The annotation named the one application the case resolves over.
    Resolved(TypeId),
    /// The annotation named a position the scrutinee does not carry; the
    /// diagnostic answers and the caller stays silent.
    Refused,
    /// The annotation does not speak for this pattern (no annotation, no
    /// generic enum case, one application, or no application named); the
    /// unannotated resolution answers.
    Undirected,
}

impl Bodies<'_> {
    /// One match-arm pattern against a scrutinee type: the atoms it
    /// covers, its binder tuples `(name, span, ty)` from the same
    /// walk, and whether the arm can fail at run — a payload
    /// sub-pattern covering its field type only partially slides the
    /// value to the next arm like a literal test.
    pub(crate) fn pattern_cover(
        &mut self,
        pat: &Pattern,
        scrut: Ty,
        ann: Option<&Type>,
    ) -> (Vec<TypeId>, Vec<(String, Span, Ty)>, bool) {
        let mut covered = Vec::new();
        let mut binders = Vec::new();
        let mut failing = false;
        self.pattern_walk(
            pat,
            scrut,
            ann,
            &mut covered,
            &mut binders,
            &mut failing,
            0,
            true,
        );
        (covered, binders, failing)
    }

    /// Binds one declaration pattern's binders into the current scope.
    pub(crate) fn bind_pattern(&mut self, pat: &Pattern, scrut: Ty, mutable: bool) {
        let mut binders = Vec::new();
        self.pattern_walk(
            pat,
            scrut,
            None,
            &mut Vec::new(),
            &mut binders,
            &mut false,
            0,
            false,
        );
        for (_, span, ty) in binders {
            self.bind_local(span, Binding { ty, mutable });
        }
    }

    /// The (name, def, ty) triples a top-level binding pattern declares.
    pub(crate) fn pattern_defs(
        &mut self,
        pat: &Pattern,
        scrut: Ty,
    ) -> Vec<(String, Option<DefId>, Ty)> {
        let mut binders = Vec::new();
        self.pattern_walk(
            pat,
            scrut,
            None,
            &mut Vec::new(),
            &mut binders,
            &mut false,
            0,
            false,
        );
        binders
            .into_iter()
            .map(|(name, _, ty)| {
                let def = self.package.lookup_value(&name);
                (name, def, ty)
            })
            .collect()
    }

    /// One pattern walk: coverage accumulates into `covered`, binder
    /// tuples `(name, span, ty)` into `binders`. `failing` reports a
    /// run-failing sub-position test — a payload sub-pattern covering
    /// its field type only partially. `depth` guards against
    /// pathological or-pattern nesting. `arm` marks a test position
    /// (match arms); declarations keep every identifier a binding.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_lines)]
    pub(crate) fn pattern_walk(
        &mut self,
        pat: &Pattern,
        scrut: Ty,
        ann: Option<&Type>,
        covered: &mut Vec<TypeId>,
        binders: &mut Vec<(String, Span, Ty)>,
        failing: &mut bool,
        depth: usize,
        arm: bool,
    ) {
        if depth > 64 {
            return;
        }
        let members = self.decls.universe.members(scrut).to_vec();
        match pat {
            Pattern::Wildcard(_) => covered.extend(members),
            Pattern::Binding { name, .. } => {
                self.pattern_binding(name, scrut, ann, &members, covered, binders, arm);
            },
            Pattern::Literal { span, lit } => {
                let name = match lit {
                    Literal::Int { suffix, .. } | Literal::Float { suffix, .. }
                        if !suffix.is_empty() =>
                    {
                        suffix.clone()
                    },
                    Literal::Int { .. } => "int".to_owned(),
                    Literal::Float { .. } => "float".to_owned(),
                    Literal::Bool(_) => "bool".to_owned(),
                    Literal::Char(_) => "char".to_owned(),
                    Literal::Byte(_) => "byte".to_owned(),
                };
                self.literal_pattern(*span, &name, &members, scrut);
            },
            Pattern::Str { span, .. } | Pattern::RawStr { span, .. } => {
                self.literal_pattern(*span, "string", &members, scrut);
            },
            Pattern::Path { span, path } => match self.pattern_path_atom(path, scrut, ann) {
                Some(atom) => self.case_cover(*span, atom, &members, scrut, covered),
                None if self.take_pattern_label_reported() => {},
                None => self.error(
                    ErrorCode::UnresolvedName,
                    format!("pattern `{}` names no declared atom", path.text()),
                    *span,
                    "unknown pattern",
                ),
            },
            Pattern::Call { span, path, args } => {
                let Some(atom) = self.pattern_path_atom(path, scrut, ann) else {
                    if !self.take_pattern_label_reported() {
                        self.error(
                            ErrorCode::UnresolvedName,
                            format!("pattern `{}` names no declared atom", path.text()),
                            *span,
                            "unknown pattern",
                        );
                    }
                    return;
                };
                let payload = self.payload_tys(path, atom);
                match payload {
                    Some(fields) => {
                        if fields.len() != args.len() {
                            self.diags.push(
                                Diagnostic::error(
                                    ErrorCode::ArityMismatch,
                                    format!(
                                        "pattern `{}` takes {} payload(s), {} given",
                                        path.text(),
                                        fields.len(),
                                        args.len()
                                    ),
                                )
                                .with_primary(*span, "wrong arity"),
                            );
                        }
                        // The payload sub-pattern's atoms are
                        // members of the payload's own type, never the
                        // scrutinee's: walking them into the arm's
                        // covered set would subtract a payload member
                        // from the match's remainder, so later arms
                        // diagnose against a corrupted remainder. The
                        // arm's cover is its own case decision, taken
                        // below; binder tuples still thread.
                        for (sub, field_ty) in args.iter().zip(fields.iter()) {
                            let mut sub_covered = Vec::new();
                            self.pattern_walk(
                                sub,
                                *field_ty,
                                None,
                                &mut sub_covered,
                                binders,
                                failing,
                                depth + 1,
                                arm,
                            );
                            // A sub-pattern covering its field type's
                            // every member atom matches every payload
                            // value; a partial cover is a tag test that
                            // can fail at run, sliding the value to the
                            // next arm like a literal test.
                            if !self
                                .decls
                                .universe
                                .members(*field_ty)
                                .iter()
                                .all(|member| sub_covered.contains(member))
                            {
                                *failing = true;
                            }
                        }
                        self.case_cover(*span, atom, &members, scrut, covered);
                    },
                    None => self.error(
                        ErrorCode::TypeMismatch,
                        format!("`{}` carries no payload", path.text()),
                        *span,
                        "payload on a bare case",
                    ),
                }
            },
            Pattern::Struct { span, path, fields } => {
                let Some(atom) = self.pattern_path_atom(path, scrut, ann) else {
                    if !self.take_pattern_label_reported() {
                        self.error(
                            ErrorCode::UnresolvedName,
                            format!("pattern `{}` names no declared atom", path.text()),
                            *span,
                            "unknown pattern",
                        );
                    }
                    return;
                };
                // The destructured signature: a def-keyed struct
                // reads its declared shape below; a minted application
                // case atom carries no def row, its own signature
                // already holding the application's solved slots — the
                // same atom the call form and the member arms resolve.
                // A positional payload keeps the not-a-struct refusal
                // the nominal spelling answers with.
                let declared = self.struct_shape_of(atom).cloned();
                let minted = if declared.is_none() {
                    let written = match self.decls.universe.atom_decl(atom) {
                        Ok(decl) => match &decl.kind {
                            AtomKind::Struct(fields) if fields.iter().all(|f| f.name.is_some()) => {
                                Some(fields.clone())
                            },
                            _ => None,
                        },
                        Err(_) => None,
                    };
                    written.map(|fields| {
                        fields
                            .iter()
                            .map(|f| {
                                let ty = match self.decls.universe.solve(&f.ty) {
                                    Ok(ty) => ty,
                                    Err(_) => self.empty(),
                                };
                                (f.name.clone().expect("a named slot"), ty)
                            })
                            .collect::<Vec<_>>()
                    })
                } else {
                    None
                };
                if declared.is_none() && minted.is_none() {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!("pattern `{}` does not destructure a struct", path.text()),
                        *span,
                        "not a struct pattern",
                    );
                    return;
                }
                // Substitute the constructor's parameters from the
                // scrutinee application, like field access: the member
                // the head names — its own application when the head is
                // the member itself, else the applied member the head's
                // constructor application matches.
                let mut subst = FxHashMap::default();
                if let Some(shape) = &declared {
                    let applied = self
                        .applied_struct_member(atom, scrut, *span)
                        .and_then(|member| self.single_apply_of(member).map(|(_, args)| args))
                        .or_else(|| {
                            members
                                .first()
                                .and_then(|m| self.single_apply_of(*m))
                                .and_then(|(ctor, args)| (ctor == atom).then_some(args))
                        });
                    if let Some(args) = applied {
                        for (param, arg) in shape.params.iter().zip(args.iter()) {
                            subst.insert(param.name.clone(), *arg);
                        }
                    }
                }
                self.type_vars.push(subst);
                for (name, sub) in fields {
                    let field_ty = match (&declared, &minted) {
                        (Some(shape), _) => {
                            let Some(field) =
                                shape.fields.iter().find(|f| f.name.name == name.name)
                            else {
                                self.error(
                                    ErrorCode::TypeMismatch,
                                    format!("`{}` has no field `{}`", path.text(), name.name),
                                    name.span,
                                    "no such field",
                                );
                                continue;
                            };
                            self.solve_here(&field.ty)
                        },
                        (_, Some(sigs)) => {
                            let Some((_, ty)) =
                                sigs.iter().find(|(field, _)| field == name.name.as_str())
                            else {
                                self.error(
                                    ErrorCode::TypeMismatch,
                                    format!("`{}` has no field `{}`", path.text(), name.name),
                                    name.span,
                                    "no such field",
                                );
                                continue;
                            };
                            Some(*ty)
                        },
                        // Both faces carry a signature above; the arm
                        // refused the atom when neither does.
                        (None, None) => unreachable!("the arm refused the atom above"),
                    };
                    match sub {
                        Some(sub) => {
                            let scrut_field = field_ty.unwrap_or_else(|| self.empty());
                            // the field's own sub-pattern proves nothing
                            // about the scrutinee's members: its types are
                            // the field's, and one sharing an atom with a
                            // sibling member would cover the member the
                            // arm never named. The member's cover is this
                            // arm's own case decision, taken below.
                            let mut field_covered = Vec::new();
                            self.pattern_walk(
                                sub,
                                scrut_field,
                                None,
                                &mut field_covered,
                                binders,
                                failing,
                                depth + 1,
                                arm,
                            );
                            // The same run-failing rule as a case
                            // payload: a field sub-pattern covering its
                            // field type only partially can fail at run.
                            if !self
                                .decls
                                .universe
                                .members(scrut_field)
                                .iter()
                                .all(|member| field_covered.contains(member))
                            {
                                *failing = true;
                            }
                        },
                        None => binders.push((
                            name.name.clone(),
                            name.span,
                            field_ty.unwrap_or_else(|| self.empty()),
                        )),
                    }
                }
                self.type_vars.pop();
                self.case_cover(*span, atom, &members, scrut, covered);
            },
            Pattern::Tuple {
                span,
                pats,
                trailing_comma,
            } => {
                if pats.len() == 1 && !trailing_comma {
                    self.pattern_walk(
                        &pats[0],
                        scrut,
                        ann,
                        covered,
                        binders,
                        failing,
                        depth + 1,
                        arm,
                    );
                    return;
                }
                if !arm && members.len() != 1 {
                    // Declaration patterns bind without a coverage
                    // proof: picking the one tuple member out of a union
                    // would bind unproven types, so the scrutinee must
                    // be exactly one tuple. Match arms split unions
                    // instead, with the checker proving coverage.
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "a destructuring declaration over `{}` needs one tuple of {} \
                             element(s); narrow the union with a match first",
                            self.decls.universe.render(scrut),
                            pats.len()
                        ),
                        *span,
                        "not one tuple type",
                    );
                    return;
                }
                // The members this arity names: a union scrutinee solves
                // the tuple product as one member per element combination,
                // so one position's candidates are those members' element
                // atoms, never each member's single atom alone.
                let mut matching: Vec<(TypeId, Vec<TypeId>)> = Vec::new();
                for member in &members {
                    if let Some(elements) = self.tuple_elements(*member)
                        && elements.len() == pats.len()
                    {
                        matching.push((*member, elements));
                    }
                }
                if matching.is_empty() {
                    if !members.is_empty() {
                        self.error(
                            ErrorCode::TypeMismatch,
                            format!(
                                "tuple pattern of {} element(s) matches no member of `{}`",
                                pats.len(),
                                self.decls.universe.render(scrut)
                            ),
                            *span,
                            "arity mismatch",
                        );
                    }
                    return;
                }
                // Each element sub-pattern walks once against the union
                // of its position's candidates: the case labels it tests
                // are that element type's own members, and its binders
                // carry the union rather than one member's atom.
                let mut position_covered: Vec<Vec<TypeId>> = Vec::with_capacity(pats.len());
                for (position, sub) in pats.iter().enumerate() {
                    let candidates: Vec<TypeId> = matching
                        .iter()
                        .map(|(_, elements)| elements[position])
                        .collect();
                    let element_ty = self.decls.universe.set_ty(&candidates);
                    let mut sub_covered = Vec::new();
                    self.pattern_walk(
                        sub,
                        element_ty,
                        None,
                        &mut sub_covered,
                        binders,
                        failing,
                        depth + 1,
                        arm,
                    );
                    position_covered.push(sub_covered);
                }
                // A member belongs to this arm when every position's own
                // element atom is covered by that position's sub-pattern;
                // a tested position leaves the other members to the later
                // arms instead of refusing per member.
                for (member, elements) in matching {
                    if elements
                        .iter()
                        .zip(position_covered.iter())
                        .all(|(element, covered)| covered.contains(element))
                    {
                        covered.push(member);
                    }
                }
            },
            Pattern::Or { span, pats } => {
                let mut alternative: Option<Vec<String>> = None;
                for sub in pats {
                    let mut sub_covered = Vec::new();
                    let mut sub_binders: Vec<(String, Span, Ty)> = Vec::new();
                    self.pattern_walk(
                        sub,
                        scrut,
                        None,
                        &mut sub_covered,
                        &mut sub_binders,
                        failing,
                        depth + 1,
                        arm,
                    );
                    let names: Vec<String> = sub_binders.iter().map(|(n, ..)| n.clone()).collect();
                    match &alternative {
                        None => alternative = Some(names),
                        Some(expected) if expected != &names => {
                            self.error(
                                ErrorCode::TypeMismatch,
                                "or-pattern alternatives bind different names".to_owned(),
                                *span,
                                "inconsistent alternatives",
                            );
                        },
                        _ => {},
                    }
                    binders.extend(sub_binders);
                    covered.extend(sub_covered);
                }
            },
        }
    }

    /// The bare-identifier arm of pattern_walk: a member test by name in
    /// an arm position, a whole-scrutinee binder otherwise.
    fn pattern_binding(
        &mut self,
        name: &Ident,
        scrut: Ty,
        ann: Option<&Type>,
        members: &[TypeId],
        covered: &mut Vec<TypeId>,
        binders: &mut Vec<(String, Span, Ty)>,
        arm: bool,
    ) {
        // A bare identifier in a test position names a member test
        // when the type namespace carries it: bare tags are
        // constructor values, so the type entry wins over any
        // same-named local and nothing binds.
        //
        // The remaining scrutinee directs the label first: one
        // expected member carrying the label is the atom, an expected
        // union without it refuses unknown-member when the label is a
        // declaration of this compile, and several refuse ambiguous.
        if arm
            && let Some(()) =
                self.directed_pattern_label(&name.name, name.span, members, scrut, covered)
        {
            return;
        }
        if arm && let Some(atom) = self.unit_pattern_atom(&name.name) {
            // the applied-head escape keeps the member reading: a
            // unit case over an applied generic enum head tests over
            // every application, though the head is opaque to the label
            // probe
            let is_member = self
                .decls
                .universe
                .atom_ty(atom)
                .is_ok_and(|ty| self.decls.universe.contains(scrut, ty))
                || self.case_of_applied_head(atom, scrut);
            if !is_member {
                self.error(
                    ErrorCode::UnknownTagMember,
                    format!(
                        "a bare `{}` names no member of `{}`",
                        name.name,
                        self.decls.universe.render(scrut)
                    ),
                    name.span,
                    "unknown member",
                );
                return;
            }
            self.case_cover(name.span, atom, members, scrut, covered);
            return;
        }
        // A bare non-generic enum head names its whole case set: the
        // head mints no atom of its own (its type is the union of its
        // cases), so the arm covers the scrutinee members its cases
        // overlap — the same intersection an `is` test narrows by —
        // leaving the later catchall binder the remainder. No overlap
        // keeps the unknown-member refusal, never a silent binding.
        if arm && let Some(cases) = self.enum_head_case_atoms(&name.name) {
            let hits: Vec<TypeId> = cases
                .into_iter()
                .filter(|atom| members.contains(atom))
                .collect();
            if hits.is_empty() {
                self.error(
                    ErrorCode::UnknownTagMember,
                    format!(
                        "a bare `{}` names no member of `{}`",
                        name.name,
                        self.decls.universe.render(scrut)
                    ),
                    name.span,
                    "unknown member",
                );
                return;
            }
            covered.extend(hits);
            return;
        }
        let ty = match ann {
            Some(ann) => match self.solve_here(ann) {
                Some(solved) => {
                    let refined = self.decls.universe.inter(scrut, solved);
                    if self.decls.universe.is_empty(refined) {
                        self.error(
                            ErrorCode::TypeMismatch,
                            format!(
                                "binding annotation `{}` intersects `{}` emptily",
                                decls::render_type(ann),
                                self.decls.universe.render(scrut)
                            ),
                            name.span,
                            "empty intersection",
                        );
                    }
                    // An annotated binding is a narrowing filter:
                    // it covers only its intersection, the way a `.err`
                    // handler arm splits the union.
                    covered.extend_from_slice(self.decls.universe.members(refined));
                    refined
                },
                None => scrut,
            },
            None => scrut,
        };
        binders.push((name.name.clone(), name.span, ty));
        if ann.is_none() {
            covered.extend(members);
        }
    }

    /// Whether any recorded name use inside `window` resolves to the
    /// local binder introduced at `bind`: the resolution table's uses
    /// sort by span, so the scan starts at the binder's own position and
    /// stops when it passes the window's end.
    pub(super) fn local_used_within(&self, bind: Span, window: Span) -> bool {
        let uses = self.res.uses();
        let begin = uses.partition_point(|(span, _)| span_key(*span) < span_key(bind));
        uses[begin..]
            .iter()
            .take_while(|(span, _)| span.file == window.file && span.start < window.end)
            .any(|(_, res)| matches!(res, Res::Local { bind: found } if *found == bind))
    }

    /// The unused bare-binder arm's misspelling hint (DS2066, a warning):
    /// a label that spells no case still reads as a member test gone
    /// wrong when it nears a case label of the scrutinee in spelling, or
    /// when this arm alone swallows one untested payload-less case a
    /// direct spelling would test. A binder the arm's body or guard
    /// uses never reaches here, so a deliberate catch-all that names its
    /// value stays silent; `_`, an annotation, or a use keeps the
    /// warning off. The checker's accept/reject behavior is unchanged.
    pub(super) fn near_miss_case_label(&mut self, name: &Ident, scrut: Ty, remaining: &[TypeId]) {
        // The near-miss probe first: it names the case the writer most
        // plausibly meant, one an earlier arm may already test, so the
        // candidates range the whole scrutinee, not the remainder.
        let mut labels: Vec<String> = Vec::new();
        for atom in self.decls.universe.members(scrut) {
            if let Some(label) = self.bare_case_label(*atom) {
                labels.push(label);
            }
        }
        if let Some(near) = nearest(&name.name, labels) {
            let diag = Diagnostic::warning(
                ErrorCode::NearMissCaseLabel,
                format!("a bare `{}` binds a catch-all, not a case test", name.name),
            )
            .with_primary(name.span, "binds every value")
            .with_note(format!(
                "did you mean the case `{near}` of `{}`? write `{near} =>` to test it",
                self.decls.universe.render(scrut),
            ))
            .with_suggestion(Suggestion::Replace {
                span: name.span,
                with: near,
            });
            self.diags.push(diag);
            return;
        }
        // The solo swallow: the binder catches exactly one member, that
        // member is a payload-less case of this compile, and the tested
        // type is a pure unit enum — with a payloaded case in play the
        // binder is the only spelling that catches the rest, so it reads
        // as a deliberate catch-all. `none` stays out: the optional's
        // swallow arm is idiomatic.
        let [only] = remaining else {
            return;
        };
        if *only == TypeId::NONE {
            return;
        }
        if !self.declares_bare_case(*only) || !self.pure_unit_scrutinee(scrut) {
            return;
        }
        let Ok(decl) = self.decls.universe.atom_decl(*only) else {
            return;
        };
        let label = decl.name.clone();
        let diag = Diagnostic::warning(
            ErrorCode::NearMissCaseLabel,
            format!(
                "the arm binds `{}` and swallows the case `{}` of `{}` alone",
                name.name,
                label,
                self.decls.universe.render(scrut),
            ),
        )
        .with_primary(name.span, "binds the case instead of testing it")
        .with_note(format!(
            "write `{label} =>` to test the case, or `_ =>` to keep the catch-all silent",
        ));
        self.diags.push(diag);
    }

    /// Whether the atom is a visible payload-less case of a non-generic
    /// enum (never the predeclared `none`).
    fn declares_bare_case(&self, atom: TypeId) -> bool {
        if atom == TypeId::NONE {
            return false;
        }
        let Some(def) = self.decls.defs_of_atoms.get(&atom).copied() else {
            return false;
        };
        let Some(case) = self.decls.cases.get(&def) else {
            return false;
        };
        case.payload == EnumPayload::None && self.package.vis_serves(def, self.file)
    }

    /// Whether every member of the tested type is a payload-less case:
    /// the pure unit enum whose remaining case a binder can only
    /// swallow, never destructure.
    fn pure_unit_scrutinee(&self, scrut: Ty) -> bool {
        self.decls
            .universe
            .members(scrut)
            .iter()
            .all(|atom| self.declares_bare_case(*atom))
    }

    /// The label a scrutinee member answers as a bare case arm: a
    /// visible payload-less case of a non-generic enum, or the
    /// predeclared `none`. `None` for every other member (payload cases,
    /// structs, scalar atoms, applications), which no bare identifier
    /// can test by label.
    fn bare_case_label(&self, atom: TypeId) -> Option<String> {
        if atom == TypeId::NONE {
            return Some("none".to_owned());
        }
        if !self.declares_bare_case(atom) {
            return None;
        }
        let decl = self.decls.universe.atom_decl(atom).ok()?;
        Some(decl.name.clone())
    }

    /// Literal patterns narrow nothing and prove no coverage (value-level);
    /// they must still name a declared member atom of the scrutinee.
    fn literal_pattern(&mut self, span: Span, name: &str, members: &[TypeId], scrut: Ty) {
        let atom_ty = self
            .decls
            .universe
            .atom_by_name(name)
            .and_then(|a| self.decls.universe.atom_ty(a).ok());
        match atom_ty {
            Some(atom_ty) => {
                if !members.is_empty() && !self.decls.universe.contains(scrut, atom_ty) {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "a `{name}` literal cannot match `{}`",
                            self.decls.universe.render(scrut)
                        ),
                        span,
                        "not a member",
                    );
                }
            },
            None => self.error(
                ErrorCode::InferenceFailed,
                format!("literal patterns need a declared `{name}` type"),
                span,
                "no such type",
            ),
        }
    }

    /// One case-pattern's coverage: the named atom must be a scrutinee
    /// member; enum cases cover their whole enum atom (case-level
    /// exhaustiveness is value-level, out of the set core's reach). A
    /// unit case over an applied enum head is a member too — the head is
    /// opaque to the set algebra, so the membership reads the head's
    /// minted case atoms — and a user-declared generic struct's ctor
    /// head names the applied member of the scrutinee it matches, the
    /// coverage reading the member the head spells.
    fn case_cover(
        &mut self,
        span: Span,
        head: TypeId,
        members: &[TypeId],
        scrut: Ty,
        covered: &mut Vec<TypeId>,
    ) {
        // The errored scrutinee's bottom type holds no value, so the
        // arm cannot run; the atom covers silently and the bindings
        // keep the shape's own field types, keeping the one diagnostic
        // the boundary named instead of cascading over `never`.
        if self.decls.universe.is_empty(scrut) {
            covered.push(head);
            return;
        }
        let atom = self
            .applied_struct_member(head, scrut, span)
            .unwrap_or(head);
        let is_member = self
            .decls
            .universe
            .atom_ty(atom)
            .is_ok_and(|ty| self.decls.universe.contains(scrut, ty))
            || self.case_of_applied_head(atom, scrut);
        if is_member {
            covered.push(atom);
        } else {
            let _ = members;
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "pattern `{}` is not a member of `{}`",
                    self.atom_name(atom),
                    self.decls.universe.render(scrut)
                ),
                span,
                "not a member",
            );
        }
    }

    /// The applied member a user-declared generic struct's ctor head
    /// names in a scrutinee: the head's own atom keys no application,
    /// so the membership reads the member whose atom is an application
    /// of it. One application answers the member, several report the
    /// ambiguity (the head names two members), and none answers `None`
    /// for the caller's own membership error.
    fn applied_struct_member(&mut self, head: TypeId, scrut: Ty, span: Span) -> Option<TypeId> {
        let def = self.decls.defs_of_atoms.get(&head).copied()?;
        let shape = self.decls.structs.get(&def)?;
        if shape.params.is_empty() {
            return None;
        }
        let matches: Vec<TypeId> = self
            .decls
            .universe
            .members(scrut)
            .iter()
            .copied()
            .filter(|&member| {
                matches!(
                    self.decls.universe.atom_decl(member).ok().map(|d| &d.kind),
                    Some(AtomKind::Apply(ctor, _)) if *ctor == head
                )
            })
            .collect();
        match matches.as_slice() {
            [one] => Some(*one),
            [] => None,
            many => {
                let spelled: Vec<String> = many.iter().map(|&m| self.atom_name(m)).collect();
                self.error(
                    ErrorCode::AmbiguousTagMember,
                    format!(
                        "the head `{}` matches several members of `{}`: {}; name the head's \
                         application",
                        self.atom_name(head),
                        self.decls.universe.render(scrut),
                        spelled.join(", ")
                    ),
                    span,
                    "ambiguous member",
                );
                None
            },
        }
    }

    /// Whether the case atom belongs to the scrutinee's applied enum
    /// head: a unit case's atom carries no substitution, so it tests over
    /// every application of its enum. Applied heads stay opaque to the
    /// set algebra, so the membership reads the head's case atoms, and a
    /// union scrutinee holding an application beside other members is no
    /// different from one that is the application alone.
    fn case_of_applied_head(&mut self, atom: TypeId, scrut: Ty) -> bool {
        self.applied_enum_case_sets(scrut)
            .into_iter()
            .any(|(_, cases)| cases.is_some_and(|cases| cases.contains(&atom)))
    }

    /// The per-application case atom one enum case def names over a
    /// scrutinee: the head's own applications in the scrutinee pick
    /// the one the case's values carry — a bare case keeps its shared
    /// unit atom, a payloaded case the application's minted atom —
    /// answering `(application, case atom)`. One application answers,
    /// several refuse ambiguous (the case names a different shape per
    /// application), and none answers `None` for the caller's own
    /// resolution error. The lowerer reads the atom through the
    /// span-keyed directed-tag record, so both layers share one
    /// mapping.
    pub(super) fn applied_case_atom(
        &mut self,
        case_def: DefId,
        scrut: Ty,
        span: Span,
    ) -> Option<(TypeId, TypeId)> {
        let enum_def = self.decls.cases.get(&case_def).map(|case| case.enum_def)?;
        let shape = self.decls.enums.get(&enum_def)?;
        if shape.params.is_empty() {
            return None;
        }
        let head_atom = self.decls.atoms.get(&enum_def).copied()?;
        let apps = decls::applications_of_head(self.decls, scrut, head_atom);
        let app = match apps.as_slice() {
            [one] => *one,
            [] => return None,
            many => {
                let spelled: Vec<String> = many.iter().map(|&m| self.atom_name(m)).collect();
                self.error(
                    ErrorCode::AmbiguousTagMember,
                    format!(
                        "the case matches several applications of the head: {}; name the \
                         application",
                        spelled.join(", ")
                    ),
                    span,
                    "ambiguous application",
                );
                return None;
            },
        };
        let cases = decls::applied_enum_cases(self.package, self.decls, app)?;
        let case = cases.iter().find(|case| case.def == case_def)?;
        self.record_directed_tag(span, case.atom);
        Some((app, case.atom))
    }

    /// The per-application case atom an arm's annotation names: a
    /// pattern position carries no bracket-argument segment, so the arm's
    /// `: slot[int]` is the pattern side's spelling of the head's
    /// application. Only a scrutinee naming several applications of the
    /// case's head consults the annotation; every other shape keeps the
    /// unannotated resolution. An annotation naming a third application
    /// refuses with the binding annotation's intersection wording.
    fn annotated_case_atom(
        &mut self,
        case_def: DefId,
        scrut: Ty,
        ann: Option<&Type>,
        span: Span,
    ) -> AnnotatedCase {
        let Some(ann) = ann else {
            return AnnotatedCase::Undirected;
        };
        let Some(enum_def) = self.decls.cases.get(&case_def).map(|case| case.enum_def) else {
            return AnnotatedCase::Undirected;
        };
        let Some(shape) = self.decls.enums.get(&enum_def) else {
            return AnnotatedCase::Undirected;
        };
        if shape.params.is_empty() {
            return AnnotatedCase::Undirected;
        }
        let Some(head_atom) = self.decls.atoms.get(&enum_def).copied() else {
            return AnnotatedCase::Undirected;
        };
        if decls::applications_of_head(self.decls, scrut, head_atom).len() < 2 {
            // One application of the head keeps the unannotated
            // resolution, but a lying annotation still refuses: an
            // annotation intersecting the scrutinee emptily names a
            // reading this arm cannot take. An annotation that does
            // not solve keeps the unannotated reading exactly as
            // before.
            if let Some(solved) = self.solve_here(ann) {
                let refined = self.decls.universe.inter(scrut, solved);
                if self.decls.universe.is_empty(refined) {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "binding annotation `{}` intersects `{}` emptily",
                            decls::render_type(ann),
                            self.decls.universe.render(scrut)
                        ),
                        ann.span(),
                        "empty intersection",
                    );
                    self.pattern_label_reported = true;
                    return AnnotatedCase::Refused;
                }
            }
            return AnnotatedCase::Undirected;
        }
        let Some(solved) = self.solve_here(ann) else {
            // the solve reported its own refusal
            self.pattern_label_reported = true;
            return AnnotatedCase::Refused;
        };
        let refined = self.decls.universe.inter(scrut, solved);
        if self.decls.universe.is_empty(refined) {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "binding annotation `{}` intersects `{}` emptily",
                    decls::render_type(ann),
                    self.decls.universe.render(scrut)
                ),
                ann.span(),
                "empty intersection",
            );
            self.pattern_label_reported = true;
            return AnnotatedCase::Refused;
        }
        let apps = decls::applications_of_head(self.decls, refined, head_atom);
        let [app] = apps.as_slice() else {
            return AnnotatedCase::Undirected;
        };
        let Some(cases) = decls::applied_enum_cases(self.package, self.decls, *app) else {
            return AnnotatedCase::Undirected;
        };
        let Some(case) = cases.iter().find(|case| case.def == case_def) else {
            return AnnotatedCase::Undirected;
        };
        self.record_directed_tag(span, case.atom);
        AnnotatedCase::Resolved(case.atom)
    }

    fn pattern_path_atom(&mut self, path: &Path, scrut: Ty, ann: Option<&Type>) -> Option<TypeId> {
        match path.segments.as_slice() {
            [only] => {
                // the directed label: the scrutinee's own member
                // carrying the label is the atom — a same-label user
                // type loses the arm's reading to the position's
                // direction — while an operand carrying no such member
                // keeps the declaration reading
                match self.directed_arm_atom(&only.name, only.span, scrut) {
                    DirectedAnswer::Member(atom) => return Some(atom),
                    DirectedAnswer::Refused => return None,
                    DirectedAnswer::Undirected => {},
                }
                self.unit_pattern_atom(&only.name).or_else(|| {
                    let def = self
                        .type_def_of(&only.name)
                        .or_else(|| self.case_def_of(&only.name))?;
                    match self.annotated_case_atom(def, scrut, ann, only.span) {
                        AnnotatedCase::Resolved(atom) => Some(atom),
                        AnnotatedCase::Refused => None,
                        AnnotatedCase::Undirected => self
                            .applied_case_atom(def, scrut, only.span)
                            .map(|(_, atom)| atom),
                    }
                })
            },
            [head, tail] => {
                let def = self
                    .type_def_of(&head.name)
                    .or_else(|| self.decls.foreign_type(&head.name))?;
                if self.package.def(def).kind == DefKind::Enum {
                    // A qualified case path tests the CASE's own minted
                    // atom, never the enum's name. A linked enum and
                    // its cases answer through the name index the linked
                    // install filled; the cases are the enum's own written
                    // members, so they resolve under its declaring file.
                    // A tail naming no case falls through to the shared
                    // qualified-label report, the value spelling's own
                    // unknown-member wording.
                    let shape = self.decls.enums.get(&def)?.clone();
                    let Some(case_name) = shape
                        .cases
                        .iter()
                        .find(|(name, ..)| name == &tail.name)
                        .map(|(name, ..)| name.clone())
                    else {
                        return self.qualified_pattern_label(head, tail);
                    };
                    let enum_file = self.package.def(def).span.file;
                    let case_def = self
                        .package
                        .lookup_case_in(enum_file, &case_name)
                        .or_else(|| self.decls.foreign_type(&case_name))?;
                    let atom = match self.decls.atoms.get(&case_def).copied() {
                        Some(atom) => {
                            self.record_directed_tag(tail.span, atom);
                            atom
                        },
                        None => match self.annotated_case_atom(case_def, scrut, ann, tail.span) {
                            AnnotatedCase::Resolved(atom) => atom,
                            AnnotatedCase::Refused => return None,
                            AnnotatedCase::Undirected => self
                                .applied_case_atom(case_def, scrut, tail.span)
                                .map(|(_, atom)| atom)?,
                        },
                    };
                    return Some(atom);
                }
                if matches!(
                    self.package.def(def).kind,
                    DefKind::Tag | DefKind::TypeAlias
                ) {
                    return self.qualified_pattern_label(head, tail);
                }
                None
            },
            _ => None,
        }
    }

    /// The qualified `type::label` in a pattern: the head's own
    /// members carrying the label pick the atom, recorded at the
    /// label's span for the lowering. None reports unknown-member
    /// naming the head and several the ambiguity naming both
    /// declarations; the latch keeps the caller's unknown-pattern word
    /// from doubling the report.
    fn qualified_pattern_label(&mut self, head: &Ident, tail: &Ident) -> Option<TypeId> {
        let head_ty = self.head_type_of(head)?;
        let labeled = self.members_labeled(head_ty, &tail.name);
        match labeled.as_slice() {
            [one] => {
                self.record_directed_tag(tail.span, *one);
                Some(*one)
            },
            [] => {
                self.error(
                    ErrorCode::UnknownTagMember,
                    format!(
                        "the qualified `{}::{}` names no member of `{}`",
                        head.name,
                        tail.name,
                        self.decls.universe.render(head_ty)
                    ),
                    tail.span,
                    "unknown member",
                );
                self.pattern_label_reported = true;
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
                        self.decls.universe.render(head_ty)
                    ),
                )
                .with_primary(tail.span, "ambiguous member");
                self.finish_ambiguous_label(diag, many);
                self.pattern_label_reported = true;
                None
            },
        }
    }

    /// Which bool literal values a pattern tests, at any depth through
    /// tuples, struct fields, case payloads, and or-alternatives: the
    /// one literal vocabulary the exhaustiveness walk can close at the
    /// value level (both values tested exhaust the bool atom itself).
    pub(crate) fn tested_bool_literals(pat: &Pattern, tested: &mut [bool; 2]) {
        match pat {
            Pattern::Literal {
                lit: Literal::Bool(value),
                ..
            } => tested[usize::from(*value)] = true,
            Pattern::Tuple { pats, .. }
            | Pattern::Or { pats, .. }
            | Pattern::Call { args: pats, .. } => {
                for sub in pats {
                    Self::tested_bool_literals(sub, tested);
                }
            },
            Pattern::Struct { fields, .. } => {
                for (_, sub) in fields {
                    if let Some(sub) = sub {
                        Self::tested_bool_literals(sub, tested);
                    }
                }
            },
            _ => {},
        }
    }

    /// Whether one arm's pattern carries value-level tests — a literal
    /// or string anywhere in the pattern, at any depth through tuples,
    /// struct fields, case payloads, and or-alternatives. Such an arm
    /// can fail at run, so the remainder walk keeps the full scrutinee
    /// for later arms.
    pub(crate) fn carries_value_tests(pat: &Pattern) -> bool {
        match pat {
            Pattern::Literal { .. } | Pattern::Str { .. } | Pattern::RawStr { .. } => true,
            Pattern::Tuple { pats, .. } | Pattern::Or { pats, .. } => {
                pats.iter().any(Self::carries_value_tests)
            },
            Pattern::Struct { fields, .. } => fields
                .iter()
                .any(|(_, sub)| sub.as_ref().is_some_and(Self::carries_value_tests)),
            Pattern::Call { args, .. } => args.iter().any(Self::carries_value_tests),
            Pattern::Wildcard(_) | Pattern::Binding { .. } | Pattern::Path { .. } => false,
        }
    }

    /// The member atom a bare identifier names in a pattern: the
    /// predeclared `none`, or a type-namespace constructor's atom —
    /// aliases and traits carry none, so those names bind instead. The
    /// declaring file's own shadowing tag declaration answers first.
    /// The directed arm label over the scrutinee: one member carrying
    /// the label answers `Member(atom)`, recorded for the lowering;
    /// several refuse ambiguous and answer `Refused` (a refused arm,
    /// never a fallback to the declaration reading); none answers
    /// `Undirected`, leaving the arm to the declaration reading.
    fn directed_arm_atom(&mut self, name: &str, span: Span, scrut: Ty) -> DirectedAnswer<TypeId> {
        let labeled: Vec<TypeId> = self
            .decls
            .universe
            .members(scrut)
            .iter()
            .copied()
            .filter(|&atom| {
                self.decls
                    .universe
                    .atom_decl(atom)
                    .is_ok_and(|decl| decl.name == name)
            })
            .collect();
        match labeled.as_slice() {
            [one] => {
                self.record_directed_tag(span, *one);
                DirectedAnswer::Member(*one)
            },
            [] => DirectedAnswer::Undirected,
            many => {
                let diag = Diagnostic::error(
                    ErrorCode::AmbiguousTagMember,
                    format!(
                        "the arm label `{}` matches several members of `{}`; qualify which \
                         declaration you mean",
                        name,
                        self.decls.universe.render(scrut)
                    ),
                )
                .with_primary(span, "ambiguous member");
                self.finish_ambiguous_label(diag, many);
                self.pattern_label_reported = true;
                DirectedAnswer::Refused
            },
        }
    }

    fn unit_pattern_atom(&self, name: &str) -> Option<TypeId> {
        if name == "none" && !self.package.declares_serving(self.file, "none") {
            return Some(TypeId::NONE);
        }
        let def = self
            .type_def_of(name)
            .or_else(|| self.case_def_of(name))
            .or_else(|| self.decls.foreign_type(name))?;
        if !self.package.vis_serves(def, self.file) {
            return None;
        }
        self.decls.atoms.get(&def).copied()
    }

    /// The case atoms a bare non-generic enum head names: the head mints
    /// no atom of its own, so the label tests its whole case set. The
    /// case labels resolve under the enum's declaring file, the same
    /// scoped walk a type annotation's own expansion runs. `None` when
    /// the name spells no enum head (a generic head keeps its own atom;
    /// every other constructor keeps its earlier single-atom reading).
    fn enum_head_case_atoms(&mut self, name: &str) -> Option<Vec<TypeId>> {
        let def = self.type_def_of(name)?;
        // a foreign private head never names the arm's case set: the
        // label keeps its binder reading, the same boundary the
        // resolve-side override's gate draws
        if !self.package.vis_serves(def, self.file) {
            return None;
        }
        if self.package.def(def).kind != DefKind::Enum {
            return None;
        }
        if self.decls.atoms.contains_key(&def) {
            return None;
        }
        let shape = self.decls.enums.get(&def)?.clone();
        let decl_file = self.package.def(def).span.file;
        self.with_file(decl_file, |this| {
            let mut atoms = Vec::with_capacity(shape.cases.len());
            for (case_name, ..) in &shape.cases {
                let case_def = this
                    .case_def_of(case_name)
                    .or_else(|| this.decls.foreign_type(case_name))?;
                atoms.push(this.decls.atoms.get(&case_def).copied()?);
            }
            Some(atoms)
        })
    }

    /// The directed pattern label: the remaining scrutinee's
    /// members carrying the bare label pick the atom. One member wins —
    /// even when the label names no declaration of this compile; none
    /// or several report and leave the arm uncovered.
    fn directed_pattern_label(
        &mut self,
        name: &str,
        span: Span,
        members: &[TypeId],
        scrut: Ty,
        covered: &mut Vec<TypeId>,
    ) -> Option<()> {
        let labeled: Vec<TypeId> = members
            .iter()
            .copied()
            .filter(|&atom| {
                self.decls
                    .universe
                    .atom_decl(atom)
                    .is_ok_and(|decl| decl.name == name)
            })
            .collect();
        match labeled.as_slice() {
            [one] => {
                self.record_directed_tag(span, *one);
                self.case_cover(span, *one, members, scrut, covered);
                Some(())
            },
            [] => None,
            many => {
                let diag = Diagnostic::error(
                    ErrorCode::AmbiguousTagMember,
                    format!(
                        "the pattern label `{}` matches several members of `{}`; qualify which \
                         declaration you mean",
                        name,
                        self.decls.universe.render(scrut)
                    ),
                )
                .with_primary(span, "ambiguous member");
                self.finish_ambiguous_label(diag, many);
                Some(())
            },
        }
    }
}
