//! Expectation checking: containment and argument checks at anchored
//! positions, and the diagnostics they report.

use super::*;

/// The scalar atoms carrying a show impl, the members the `str(...)` wrap
/// answers on at a string boundary.
const SHOWABLE_TABLE: &[&str] = &["int", "float", "bool", "byte", "char", "bytes"];

/// Whether the type is exactly one show-carrying scalar atom.
fn showable_scalar(universe: &crate::universe::Universe, ty: Ty) -> bool {
    let members = universe.members(ty);
    let [only] = members else {
        return false;
    };
    match universe.atom_decl(*only) {
        Ok(decl) => SHOWABLE_TABLE.contains(&decl.name.as_str()),
        Err(_) => false,
    }
}

impl Bodies<'_> {
    pub(super) fn error(&mut self, code: ErrorCode, message: String, span: Span, label: &str) {
        self.diags
            .push(Diagnostic::error(code, message).with_primary(span, label));
    }

    /// The ambiguous-label refusal's shared tail: the caller builds the
    /// diagnostic (code, message, primary on the use), the helper
    /// appends one secondary per candidate declaration and reports it.
    pub(super) fn finish_ambiguous_label(&mut self, mut diag: Diagnostic, atoms: &[TypeId]) {
        for atom in atoms {
            if let Some(decl) = self.decls.defs_of_atoms.get(atom) {
                diag = diag
                    .with_secondary(self.package.def(*decl).span, "one declaration of the label");
            }
        }
        self.diags.push(diag);
    }

    /// The same-spelling disambiguation: a mismatch whose two shown
    /// texts spell the same string over different type handles names no
    /// difference the reader can act on, so the diagnostic points at
    /// each side's own declaration instead — the atoms that differ
    /// resolve through the package tables, whose declaring defs cover
    /// the ambient's and the shadowing file's alike. A differing atom
    /// with no declaring def (a minted variable) stays silent, and a
    /// pair whose differences all stay defless leaves the diagnostic
    /// unchanged.
    pub(super) fn disambiguate_collision(
        &self,
        mut diagnostic: Diagnostic,
        have: Ty,
        have_text: &str,
        want: Ty,
        want_text: &str,
    ) -> Diagnostic {
        if have == want || have_text != want_text {
            return diagnostic;
        }
        let have_members = self.decls.universe.members(have);
        let want_members = self.decls.universe.members(want);
        let mut shared = String::new();
        let mut labels: Vec<(Span, String)> = Vec::new();
        for (side, members, other) in [
            ("the expected", want_members, have_members),
            ("this", have_members, want_members),
        ] {
            for &atom in members {
                if other.contains(&atom) {
                    continue;
                }
                let Ok(decl) = self.decls.universe.atom_decl(atom) else {
                    continue;
                };
                let Some(&def) = self.decls.defs_of_atoms.get(&atom) else {
                    continue;
                };
                if shared.is_empty() {
                    shared.clone_from(&decl.name);
                }
                labels.push((
                    self.package.def(def).span,
                    format!("{side} `{}`'s declaration", decl.name),
                ));
            }
        }
        if labels.is_empty() {
            return diagnostic;
        }
        diagnostic = diagnostic.with_note(format!(
            "two declarations share the `{shared}` spelling; the labels point at each side's own"
        ));
        for (at, label) in labels {
            diagnostic = diagnostic.with_secondary(at, label);
        }
        diagnostic
    }

    pub(super) fn expect_contains(
        &mut self,
        val: Val,
        expected: Ty,
        span: Span,
        what: &str,
    ) -> bool {
        // A poisoned operand already reported its root cause; a boundary
        // mismatch on top of it would be a cascade.
        if val.diverges || val.poisoned || self.decls.universe.contains(expected, val.ty) {
            true
        } else {
            let have_text = self.decls.universe.render(val.ty);
            let want_text = self.decls.universe.render(expected);
            let diagnostic = Diagnostic::error(
                ErrorCode::TypeMismatch,
                format!("`{what}` has type `{have_text}`, not contained in `{want_text}`"),
            )
            .with_primary(span, "not contained");
            // A string-boundary mismatch over one show-carrying scalar
            // carries the `str(...)` wrap, the same conversion the mixed
            // `+` complaint names.
            let diagnostic =
                if self.is_string_ty(expected) && showable_scalar(&self.decls.universe, val.ty) {
                    let source = self.span_text(span);
                    diagnostic
                        .with_suggestion(ds_diag::Suggestion::Replace {
                            span,
                            with: format!("str({source})"),
                        })
                        .with_note(format!("the `{have_text}` converts with `str(...)`"))
                } else {
                    diagnostic
                };
            let diagnostic =
                self.disambiguate_collision(diagnostic, val.ty, &have_text, expected, &want_text);
            self.diags.push(diagnostic);
            false
        }
    }

    /// One generic call's argument against its solved parameter type:
    /// the structural binder stays silent on a constructor mismatch (it
    /// binds nothing for `list_len("words")`), so the solved parameter has
    /// to contain the argument or the mismatch reports. A parameter that
    /// still carries an unbound variable renders its written spelling,
    /// never the internal `$t` name.
    pub(super) fn expect_param_contains(
        &mut self,
        val: Val,
        written: &Type,
        expected: Ty,
        span: Span,
    ) -> bool {
        // An empty side is an already-reported operand, and a poisoned one
        // reported inside its own subtree — never a new mismatch: the
        // cascade stays with its root cause.
        if val.diverges
            || val.poisoned
            || self.decls.universe.is_empty(val.ty)
            || self.decls.universe.is_empty(expected)
            || self.decls.universe.contains(expected, val.ty)
        {
            return true;
        }
        let expected_text = if self.has_free_vars(expected) {
            decls::render_type(written)
        } else {
            self.decls.universe.render(expected)
        };
        let have_text = self.decls.universe.render(val.ty);
        let diagnostic = Diagnostic::error(
            ErrorCode::TypeMismatch,
            format!("`argument` has type `{have_text}`, not contained in `{expected_text}`"),
        )
        .with_primary(span, "not contained");
        let diagnostic =
            self.disambiguate_collision(diagnostic, val.ty, &have_text, expected, &expected_text);
        self.diags.push(diagnostic);
        false
    }

    /// Whether a solved type still carries an inference variable: a bare
    /// minted variable, or a structural shape applied over one.
    pub(super) fn has_free_vars(&self, ty: Ty) -> bool {
        self.decls
            .universe
            .members(ty)
            .iter()
            .any(|atom| self.atom_has_free_vars(*atom))
    }

    pub(super) fn atom_has_free_vars(&self, atom: TypeId) -> bool {
        match self.decls.universe.atom_decl(atom) {
            Ok(decl) => {
                decl.name.starts_with('$')
                    || match &decl.kind {
                        AtomKind::Apply(_, args) => args.iter().any(|arg| self.has_free_vars(*arg)),
                        AtomKind::Tuple(elements) => {
                            elements.iter().any(|elem| self.atom_has_free_vars(*elem))
                        },
                        AtomKind::FnSig(params, ret) => {
                            params.iter().any(|param| self.has_free_vars(*param))
                                || self.has_free_vars(*ret)
                        },
                        _ => false,
                    }
            },
            Err(_) => false,
        }
    }

    pub(super) fn expect_bool(&mut self, val: Val, span: Span) -> bool {
        let bool_ty = self.bool_ty();
        if val.diverges || val.poisoned || self.decls.universe.contains(bool_ty, val.ty) {
            true
        } else {
            let have_text = self.decls.universe.render(val.ty);
            let diagnostic = Diagnostic::error(
                ErrorCode::TypeMismatch,
                format!("condition has type `{have_text}`, expected `bool`"),
            )
            .with_primary(span, "not a boolean");
            let diagnostic =
                self.disambiguate_collision(diagnostic, val.ty, &have_text, bool_ty, "bool");
            self.diags.push(diagnostic);
            false
        }
    }

    pub(super) fn check_args(&mut self, args: &[&Expr], param_tys: &[Option<Ty>], span: Span) {
        if args.len() > param_tys.len() {
            // The direct path reports extra arguments where they appear;
            // the fn-typed-value path matches it, and the dropped
            // expressions still walk so inner errors surface.
            self.error(
                ErrorCode::ArityMismatch,
                "more arguments than the function type takes".to_owned(),
                args[param_tys.len()].span(),
                "extra argument",
            );
            for arg in &args[param_tys.len()..] {
                self.expr(arg, None);
            }
        } else if args.len() < param_tys.len() {
            self.error(
                ErrorCode::ArityMismatch,
                format!(
                    "missing argument(s): the function type takes {}",
                    param_tys.len()
                ),
                span,
                "missing arguments",
            );
        }
        for (arg, param) in args.iter().zip(param_tys.iter()) {
            match param {
                Some(param) => {
                    let val = self.expr(arg, Some(*param));
                    self.expect_contains(val, *param, arg.span(), "argument");
                },
                None => {
                    self.expr(arg, None);
                },
            }
        }
    }
}
