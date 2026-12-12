//! The operator table, checked over solved operands: trapping
//! defaults need no checker action (the VM traps); wrapping forms are
//! integer-only; mixed int/float arithmetic is an error suggesting the
//! explicit conversion; `==` is structural equality with its
//! carve-outs. The numeric vocabulary is data — a name-to-class table over
//! declared atoms, never builtin identity.

use super::*;

impl Bodies<'_> {
    pub(crate) fn unary(&mut self, op: UnaryOp, operand: &Expr, span: Span) -> Val {
        // `-` directly over one integer literal folds the sign into the
        // literal's i64 range check, so `-9223372036854775808` writes
        // i64::MIN; a parenthesized or wider magnitude keeps the operand
        // walk and its own refusal.
        if op == UnaryOp::Neg
            && let Expr::Literal {
                span: lit_span,
                lit: Literal::Int { suffix, text },
            } = operand
            && suffix.is_empty()
        {
            if int_literal_value(text, true).is_some() {
                let val = self.named_ty(*lit_span, "int", "integer literal");
                // The operand walk never runs, so its solved type is
                // recorded here for the span-keyed readers
                // (the lowerer's span lookup).
                self.expr_types.insert(*lit_span, val);
                return val;
            }
            self.error(
                ErrorCode::InvalidLiteral,
                format!("integer literal `{text}` negated does not fit the i64 range"),
                span,
                "out of range",
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        let val = self.expr(operand, None);
        // A poisoned operand already reported its root cause; the
        // operator's own shape complaint would be a cascade.
        if val.poisoned {
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        }
        let class = numeric_class(&self.decls.universe, val.ty);
        match op {
            UnaryOp::Neg => {
                if class.is_some() {
                    Val {
                        ty: val.ty,
                        diverges: false,
                        poisoned: false,
                    }
                } else {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "`-` needs a numeric operand, `{}` given",
                            self.decls.universe.render(val.ty)
                        ),
                        span,
                        "not numeric",
                    );
                    Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    }
                }
            },
            UnaryOp::WrapNeg => match class {
                Some((NumericClass::Int, _)) => Val {
                    ty: val.ty,
                    diverges: false,
                    poisoned: false,
                },
                Some((NumericClass::Float, _)) => {
                    self.error(
                        ErrorCode::TypeMismatch,
                        "`-%` wraps integers; floats negate with `-`".to_owned(),
                        span,
                        "wrapping negate on a float",
                    );
                    Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    }
                },
                None => {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "`-%` needs an integer operand, `{}` given",
                            self.decls.universe.render(val.ty)
                        ),
                        span,
                        "not numeric",
                    );
                    Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    }
                },
            },
            UnaryOp::Not => {
                let bool_ty = self.bool_ty();
                if self.decls.universe.contains(bool_ty, val.ty) {
                    Val {
                        ty: bool_ty,
                        diverges: false,
                        poisoned: false,
                    }
                } else {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "`!` needs `bool`, `{}` given",
                            self.decls.universe.render(val.ty)
                        ),
                        span,
                        "not a boolean",
                    );
                    Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    }
                }
            },
        }
    }

    pub(crate) fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr, span: Span) -> Val {
        // `x in a..b` / `x in a..=b`: the range fixes the element type;
        // every other right side refuses.
        if op == BinaryOp::In
            && let Expr::Range { start, end, .. } = peel_paren(right)
        {
            return self.in_range(left, start, end, span);
        }
        let left_val = self.expr(left, None);
        // `a && b`: b sees a's narrowing — `x is int && x >= 1` types
        // the comparison against the narrowed x.
        let right_val = if op == BinaryOp::And {
            let narrows = self.harvest(left);
            let saved = self.snapshot();
            for narrow in &narrows {
                self.apply_narrow(narrow);
            }
            let val = self.expr(right, None);
            self.restore(saved);
            val
        } else {
            self.expr(right, None)
        };
        self.binary_val(
            op,
            left_val.ty,
            right_val.ty,
            left.span(),
            right.span(),
            span,
            left_val.poisoned || right_val.poisoned,
        )
    }

    /// The operator table, checked over solved operands: trapping
    /// defaults need no checker action (the VM traps); wrapping forms
    /// are integer-only; mixed int/float arithmetic is an error suggesting
    /// the explicit conversion, and one string side with a non-string
    /// other names the concat native's conversion; `==` is structural
    /// equality with its carve-outs. A poisoned operand (its subtree
    /// already reported) suppresses the operator's own complaint — the
    /// root cause stands alone.
    pub(crate) fn binary_val(
        &mut self,
        op: BinaryOp,
        left: Ty,
        right: Ty,
        left_span: Span,
        right_span: Span,
        span: Span,
        poisoned: bool,
    ) -> Val {
        use BinaryOp::{
            Add, And, BitAnd, BitOr, BitXor, Div, Eq, Ge, Gt, In, Le, Lt, Mul, Ne, Or, Rem, Shl,
            Shr, Sub, WrapAdd, WrapMul, WrapSub,
        };
        if poisoned {
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: true,
            };
        }
        let l = numeric_class(&self.decls.universe, left).map(|(c, n)| (c, n.to_owned()));
        let r = numeric_class(&self.decls.universe, right).map(|(c, n)| (c, n.to_owned()));
        let same =
            self.decls.universe.contains(left, right) && self.decls.universe.contains(right, left);
        let bool_ty = self.bool_ty();
        match op {
            Add | Sub | Mul | WrapAdd | WrapSub | WrapMul => {
                let wrapping = matches!(op, WrapAdd | WrapSub | WrapMul);
                if op == Add && same && self.is_string_ty(left) {
                    return Val {
                        ty: left,
                        diverges: false,
                        poisoned: false,
                    }; // string concat
                }
                // One string side with a non-string other: `+` spells the
                // string concat native, so the mixed form refuses naming
                // the conversion instead of the generic arithmetic
                // complaint. A numeric other side carries the `str(...)`
                // replacement; other types keep the bare refusal.
                if op == Add && self.is_string_ty(left) != self.is_string_ty(right) {
                    return self.string_concat_mixed(left, right, left_span, right_span);
                }
                match (&l, &r) {
                    (Some((NumericClass::Int, ln)), Some((NumericClass::Int, rn))) => {
                        if ln == rn {
                            Val {
                                ty: left,
                                diverges: false,
                                poisoned: false,
                            }
                        } else {
                            self.error(
                                ErrorCode::TypeMismatch,
                                format!(
                                    "mixed integer widths `{ln}` and `{rn}`; conversions are \
                                     explicit: `{ln}(x)`"
                                ),
                                span,
                                "width mismatch",
                            );
                            Val {
                                ty: self.empty(),
                                diverges: false,
                                poisoned: false,
                            }
                        }
                    },
                    (Some((NumericClass::Float, _)), Some((NumericClass::Float, _)))
                        if !wrapping =>
                    {
                        Val {
                            ty: left,
                            diverges: false,
                            poisoned: false,
                        }
                    },
                    (Some((NumericClass::Float, _)), Some((NumericClass::Float, _))) => {
                        self.error(
                            ErrorCode::TypeMismatch,
                            "wrapping operators are integer-only; floats are IEEE".to_owned(),
                            span,
                            "wrapping operator on floats",
                        );
                        Val {
                            ty: self.empty(),
                            diverges: false,
                            poisoned: false,
                        }
                    },
                    (Some((lc, ln)), Some((_rc, rn))) => {
                        // Mixed int/float: suggest converting the
                        // integer side to the float type.
                        let (int_span, int_name) = if matches!(lc, NumericClass::Int) {
                            (left_span, ln.clone())
                        } else {
                            (right_span, rn.clone())
                        };
                        let float_name =
                            if matches!(lc, NumericClass::Float) { ln.clone() } else { rn.clone() };
                        let source = self.span_text(int_span);
                        self.diags.push(
                            Diagnostic::error(
                                ErrorCode::TypeMismatch,
                                format!(
                                    "mixed numeric operands `{}` and `{}`; conversions are \
                                     explicit",
                                    self.decls.universe.render(left),
                                    self.decls.universe.render(right)
                                ),
                            )
                            .with_primary(span, "mixed int and float")
                            .with_suggestion(ds_diag::Suggestion::Replace {
                                span: int_span,
                                with: format!("{float_name}({source})"),
                            })
                            .with_note(format!(
                                "the `{int_name}` side converts with `{float_name}(...)`"
                            )),
                        );
                        Val {
                            ty: self.empty(),
                            diverges: false,
                            poisoned: false,
                        }
                    },
                    _ => {
                        self.error(
                            ErrorCode::TypeMismatch,
                            format!(
                                "arithmetic needs numeric operands, `{}` and `{}` given",
                                self.decls.universe.render(left),
                                self.decls.universe.render(right)
                            ),
                            span,
                            "not numeric",
                        );
                        Val {
                            ty: self.empty(),
                            diverges: false,
                            poisoned: false,
                        }
                    },
                }
            },
            Div | Rem | Shl | Shr | BitAnd | BitOr | BitXor => {
                let integer_only = !matches!(op, Div | Rem);
                let class_ok = |c: &Option<(NumericClass, String)>| match c {
                    Some((NumericClass::Int, _)) => true,
                    Some((NumericClass::Float, _)) => !integer_only,
                    None => false,
                };
                if class_ok(&l) && class_ok(&r) && same {
                    Val {
                        ty: left,
                        diverges: false,
                        poisoned: false,
                    }
                } else if !class_ok(&l) || !class_ok(&r) {
                    let what = if integer_only { "integers" } else { "numbers" };
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "`{}` needs {}, `{}` and `{}` given",
                            op_text(op),
                            what,
                            self.decls.universe.render(left),
                            self.decls.universe.render(right)
                        ),
                        span,
                        "not numeric",
                    );
                    Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    }
                } else {
                    self.error(
                        ErrorCode::TypeMismatch,
                        "one numeric type on both sides; conversions are explicit".to_owned(),
                        span,
                        "mixed operands",
                    );
                    Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    }
                }
            },
            Eq | Ne => self.equality_val(left, right, span),
            Lt | Le | Gt | Ge => {
                let orderable = matches!((&l, &r), (Some(_), Some(_))) && same;
                if orderable {
                    Val {
                        ty: bool_ty,
                        diverges: false,
                        poisoned: false,
                    }
                } else {
                    self.error(
                        ErrorCode::TypeMismatch,
                        format!(
                            "ordering needs one numeric type on both sides (`{}` vs `{}`); a \
                             non-numeric operand orders through a declared or derived `ord` impl",
                            self.decls.universe.render(left),
                            self.decls.universe.render(right)
                        ),
                        span,
                        "not orderable",
                    );
                    Val {
                        ty: self.empty(),
                        diverges: false,
                        poisoned: false,
                    }
                }
            },
            In => {
                // `binary` routes the range spellings first, so every
                // right side here refuses: `in` is range-only, list
                // membership spelling the member call `xs.contains(x)`.
                // The answer types bool so the site's context keeps its
                // expected shape and no cascade grows past the refusal.
                self.error(
                    ErrorCode::NonRangeIn,
                    "`in` takes a bare range (`x in a..b`); list membership is `xs.contains(x)`"
                        .to_owned(),
                    span,
                    "not a range",
                );
                Val {
                    ty: bool_ty,
                    diverges: false,
                    poisoned: false,
                }
            },
            And | Or => {
                for (ty, at) in [(left, left_span), (right, right_span)] {
                    if !self.decls.universe.contains(bool_ty, ty) {
                        self.error(
                            ErrorCode::TypeMismatch,
                            format!(
                                "logical operators need `bool`, `{}` given",
                                self.decls.universe.render(ty)
                            ),
                            at,
                            "not a boolean",
                        );
                    }
                }
                Val {
                    ty: bool_ty,
                    diverges: false,
                    poisoned: false,
                }
            },
        }
    }

    /// One string side of a `+` with a non-string other: the mixed
    /// form refuses naming the conversion instead of the generic
    /// arithmetic complaint; a numeric other side carries the `str(...)`
    /// replacement, other types the bare refusal.
    fn string_concat_mixed(
        &mut self,
        left: Ty,
        right: Ty,
        left_span: Span,
        right_span: Span,
    ) -> Val {
        let (other, other_span) =
            if self.is_string_ty(left) { (right, right_span) } else { (left, left_span) };
        let mut diagnostic = Diagnostic::error(
            ErrorCode::TypeMismatch,
            format!(
                "string `+` concatenates two `string` operands; `{}` given",
                self.decls.universe.render(other)
            ),
        )
        .with_primary(other_span, "not a string");
        if numeric_class(&self.decls.universe, other).is_some() {
            let source = self.span_text(other_span);
            diagnostic = diagnostic
                .with_suggestion(ds_diag::Suggestion::Replace {
                    span: other_span,
                    with: format!("str({source})"),
                })
                .with_note(format!(
                    "the `{}` operand converts with `str(...)`",
                    self.decls.universe.render(other)
                ));
        }
        self.diags.push(diagnostic);
        Val {
            ty: self.empty(),
            diverges: false,
            poisoned: false,
        }
    }

    /// Structural equality over all data; carve-outs: (1) function
    /// comparison rejected statically; (2) disjoint operands make the
    /// comparison constant, rejected as dead.
    fn equality_val(&mut self, left: Ty, right: Ty, span: Span) -> Val {
        if self.fn_typed(left) || self.fn_typed(right) {
            self.error(
                ErrorCode::TypeMismatch,
                "function comparison is rejected".to_owned(),
                span,
                "function operand",
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        // The container's content compare descends into its element
        // channel, and a channel whose words carry no content equality
        // (a union over several members, a callable, a nested container
        // over either) only ever trapped DS4009 at lowering's chain —
        // the gate refuses at the comparison's own span. A direct union
        // operand keeps its keyed tag dispatch; a struct channel
        // carrying a union field stays the lowerer's own voice.
        for side in [left, right] {
            if self
                .content_channels(side)
                .iter()
                .any(|ch| self.content_eq_missing(*ch, 8))
            {
                self.error(
                    ErrorCode::TypeMismatch,
                    format!(
                        "a structural equality descends into `{}`'s contents, and a channel in it \
                         carries no content equality — the content compare covers the scalars, \
                         bytes, structs, tuples, and nested collections; narrow the union element \
                         through a match before collecting",
                        self.decls.universe.render(side)
                    ),
                    span,
                    "element without content equality",
                );
                return Val {
                    ty: self.empty(),
                    diverges: false,
                    poisoned: true,
                };
            }
        }
        if self.decls.universe.is_disjoint(left, right) {
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "`{}` and `{}` share no member; `==` would be constant",
                    self.decls.universe.render(left),
                    self.decls.universe.render(right)
                ),
                span,
                "always unequal",
            );
        }
        // A cell compares by identity (the equality decision's
        // carve-out): two whole-cell operands ride the identity
        // compare's row — the words name the same heap object or they
        // do not, the held values never read. Every other
        // cell-mentioning shape refuses: a cell beside a non-cell
        // operand already answered the disjointness error when the
        // types share no member, and a cell reached through a record,
        // collection, or union side rides no flattened cell word yet.
        if (crate::linearity::ty_mentions_cell(self.decls, left)
            || crate::linearity::ty_mentions_cell(self.decls, right))
            && !(self.whole_cell_typed(left) && self.whole_cell_typed(right))
        {
            self.error(
                ErrorCode::TypeMismatch,
                "a cell compares by identity, never by its held value; whole cells compare (`c1 \
                 == c2`), a cell beside a non-cell operand refusing"
                    .to_owned(),
                span,
                "cell operand",
            );
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: false,
            };
        }
        Val {
            ty: self.bool_ty(),
            diverges: false,
            poisoned: false,
        }
    }

    /// The content channels one structural-equality operand descends
    /// into: a list's elements, a box's held value, a map's keys and
    /// values. A non-container operand answers none — a direct union
    /// operand keeps its keyed tag dispatch.
    fn content_channels(&self, ty: Ty) -> Vec<Ty> {
        let members = self.decls.universe.members(ty);
        let [atom] = members else {
            return Vec::new();
        };
        let Ok(decl) = self.decls.universe.atom_decl(*atom) else {
            return Vec::new();
        };
        let AtomKind::Apply(ctor, args) = &decl.kind else {
            return Vec::new();
        };
        let name = self
            .decls
            .defs_of_atoms
            .get(ctor)
            .map(|def| self.package.def(*def).name.clone());
        if matches!(name.as_deref(), Some("list" | "box")) && args.len() == 1 {
            return vec![args[0]];
        }
        if name.as_deref() == Some("map") && args.len() == 2 {
            return vec![args[0], args[1]];
        }
        Vec::new()
    }

    /// Whether the channel's content-equality chain misses: a union over
    /// several members, a callable, or a container whose own channel
    /// misses. The walk descends the container applications only — a
    /// struct channel carrying a union field stays undecided here, the
    /// lowerer's chain refusing it at its own plan.
    fn content_eq_missing(&self, ty: Ty, depth: usize) -> bool {
        if depth == 0 {
            return false;
        }
        let members = self.decls.universe.members(ty);
        if members.len() >= 2 {
            return true;
        }
        let [atom] = members else {
            return false;
        };
        let Ok(decl) = self.decls.universe.atom_decl(*atom) else {
            return false;
        };
        if matches!(decl.kind, AtomKind::FnSig(..)) {
            return true;
        }
        let AtomKind::Apply(ctor, args) = &decl.kind else {
            return false;
        };
        let name = self
            .decls
            .defs_of_atoms
            .get(ctor)
            .map(|def| self.package.def(*def).name.clone());
        if matches!(name.as_deref(), Some("list" | "box")) && args.len() == 1 {
            return self.content_eq_missing(args[0], depth - 1);
        }
        if name.as_deref() == Some("map") && args.len() == 2 {
            return self.content_eq_missing(args[0], depth - 1)
                || self.content_eq_missing(args[1], depth - 1);
        }
        false
    }

    /// Types one range's endpoints and returns the element type both
    /// agree on: integers of one width. Mixed widths name the
    /// conversion; a float or non-numeric endpoint is rejected. A
    /// poisoned endpoint already reported and stays quiet.
    pub(crate) fn range_element(&mut self, start: &Expr, end: &Expr, span: Span) -> Option<Ty> {
        let start_val = self.expr(start, None);
        let end_val = self.expr(end, None);
        if start_val.poisoned || end_val.poisoned {
            return None;
        }
        if let (Some((NumericClass::Int, a)), Some((NumericClass::Int, b))) = (
            numeric_class(&self.decls.universe, start_val.ty),
            numeric_class(&self.decls.universe, end_val.ty),
        ) {
            if a == b {
                return Some(start_val.ty);
            }
            self.error(
                ErrorCode::TypeMismatch,
                format!("mixed integer widths `{a}` and `{b}`; conversions are explicit: `{a}(x)`"),
                span,
                "width mismatch",
            );
        } else {
            let s = self.decls.universe.render(start_val.ty);
            let e = self.decls.universe.render(end_val.ty);
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "range endpoints are integers, `{s}` and `{e}` given; conversions are explicit"
                ),
                span,
                "not integer endpoints",
            );
        }
        None
    }

    /// Range membership: the operand must carry the range's integer
    /// type; the result is bool.
    fn in_range(&mut self, left: &Expr, start: &Expr, end: &Expr, span: Span) -> Val {
        let bool_ty = self.bool_ty();
        let Some(element) = self.range_element(start, end, span) else {
            let _ = self.expr(left, None);
            return Val {
                ty: bool_ty,
                diverges: false,
                poisoned: false,
            };
        };
        let left_val = self.expr(left, None);
        let element_name = numeric_class(&self.decls.universe, element)
            .filter(|(class, _)| *class == NumericClass::Int)
            .map(|(_, name)| name.to_owned());
        let ok = numeric_class(&self.decls.universe, left_val.ty)
            .zip(element_name.as_deref())
            .is_some_and(|((lclass, lname), ename)| lclass == NumericClass::Int && lname == ename);
        if !ok {
            let rendered = self.decls.universe.render(left_val.ty);
            let suggestion = element_name
                .map(|name| format!(": `{name}(x)`"))
                .unwrap_or_default();
            self.error(
                ErrorCode::TypeMismatch,
                format!(
                    "range membership needs the range's integer type, `{rendered}` given; \
                     conversions are explicit{suggestion}"
                ),
                span,
                "operand mismatch",
            );
        }
        Val {
            ty: bool_ty,
            diverges: false,
            poisoned: false,
        }
    }
}

pub(crate) fn compound_op(op: ds_parse::AssignOp) -> BinaryOp {
    use ds_parse::AssignOp::{Add, Div, Mul, Plain, Rem, Shl, Shr, Sub};
    match op {
        Add | Plain => BinaryOp::Add,
        Sub => BinaryOp::Sub,
        Mul => BinaryOp::Mul,
        Div => BinaryOp::Div,
        Rem => BinaryOp::Rem,
        Shl => BinaryOp::Shl,
        Shr => BinaryOp::Shr,
    }
}

fn op_text(op: BinaryOp) -> &'static str {
    use BinaryOp::{Add, BitAnd, BitOr, BitXor, Div, Mul, Rem, Shl, Shr, Sub};
    match op {
        Add => "+",
        Sub => "-",
        Mul => "*",
        Div => "/",
        Rem => "%",
        Shl => "<<",
        Shr => ">>",
        BitAnd => "&",
        BitOr => "|",
        BitXor => "^",
        _ => "?",
    }
}

/// Numeric classes, modeled as data: a declared atom name to its class.
/// The checker never hardcodes a type identity — a numeric type is a
/// declared atom whose name sits in this table.
const NUMERIC_TABLE: &[(&str, NumericClass)] = &[
    ("int", NumericClass::Int),
    ("i8", NumericClass::Int),
    ("i16", NumericClass::Int),
    ("i32", NumericClass::Int),
    ("i64", NumericClass::Int),
    ("u8", NumericClass::Int),
    ("u16", NumericClass::Int),
    ("u32", NumericClass::Int),
    ("u64", NumericClass::Int),
    ("float", NumericClass::Float),
    ("f32", NumericClass::Float),
    ("f64", NumericClass::Float),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NumericClass {
    Int,
    Float,
}

fn numeric_class(
    universe: &crate::universe::Universe,
    ty: Ty,
) -> Option<(NumericClass, &'static str)> {
    let members = universe.members(ty);
    let [only] = members else { return None };
    let name = universe.atom_decl(*only).ok()?.name.as_str();
    NUMERIC_TABLE
        .iter()
        .find(|(entry, _)| *entry == name)
        .map(|(entry, class)| (*class, *entry))
}
