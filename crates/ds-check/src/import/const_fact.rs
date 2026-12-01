//! The const link fact: the literal vocabulary a linked `const`
//! binding crosses the seam with, beside the extraction that reads a
//! fact off an initializer expression and the type the fact carries in
//! the consuming compile.

use super::*;

/// The per-target link fact a linked `const` binding carries: the
/// literal value itself, content-addressable, so a binding site embeds
/// it exactly as the literal a user would have written — no linked-module
/// evaluation and no instantiation machinery behind it. A computed
/// initializer carries no fact (its value is an evaluation of the linked
/// module) and stays refused.
#[derive(Clone, PartialEq, Debug)]
pub enum ConstFact {
    /// An unsuffixed integer literal, radix prefixes included.
    Int(i64),
    /// An unsuffixed float literal.
    Float(f64),
    /// `true` / `false`.
    Bool(bool),
    /// A plain or raw string literal with no interpolation holes.
    Str(String),
    /// A char literal (rides the one-char string at runtime, as always).
    Char(char),
    /// A byte literal (stages as its 0-255 integer value).
    Byte(u8),
    /// A list literal of one scalar word's plain literals, non-empty and
    /// homogeneous: the list-typed initializer a local `const` of the
    /// same spelling carries, one Ref word the embed builds element by
    /// element over the same `list_new`/`list_push` seam a local list
    /// literal lowers through. An empty literal carries no fact (the
    /// local spelling itself has no element evidence to infer from), and
    /// a nested or mixed list carries none (each element must be a plain
    /// literal of the one word).
    List(Vec<Self>),
}

impl ConstFact {
    /// The fact one initializer expression carries, when the expression is
    /// a plain literal (parenthesization peels, a unary minus folds over a
    /// numeric literal) or a list of one scalar word's plain literals.
    /// Every other shape — a computed value, an interpolated string, a
    /// suffixed literal, an empty or nested or mixed list — answers
    /// `None` and keeps its selection refused.
    #[must_use]
    pub fn of_expr(expr: &ds_parse::Expr) -> Option<Self> {
        let mut expr = expr;
        loop {
            match expr {
                ds_parse::Expr::Paren { inner, .. } => expr = inner,
                ds_parse::Expr::List { items, .. } => {
                    // the local spelling's own rules: non-empty (an empty
                    // literal has no element evidence to infer from) and
                    // one scalar word across every element
                    let [first, rest @ ..] = &items[..] else {
                        return None;
                    };
                    let word = Self::of_expr(first)?.scalar_word()?;
                    let mut items = Vec::with_capacity(1 + rest.len());
                    for item in std::iter::once(first).chain(rest) {
                        let fact = Self::of_expr(item)?;
                        (fact.scalar_word() == Some(word)).then_some(())?;
                        items.push(fact);
                    }
                    return Some(Self::List(items));
                },
                ds_parse::Expr::Unary {
                    op, expr: operand, ..
                } => {
                    let ds_parse::Expr::Literal { lit, .. } = &**operand else {
                        return None;
                    };
                    return match (op, lit) {
                        (ds_parse::UnaryOp::Neg, ds_parse::Literal::Int { suffix, text })
                            if suffix.is_empty() =>
                        {
                            crate::type_of::int_literal_value(text, true).map(Self::Int)
                        },
                        (ds_parse::UnaryOp::Neg, ds_parse::Literal::Float { suffix, text })
                            if suffix.is_empty() =>
                        {
                            text.parse::<f64>().ok().map(|value| Self::Float(-value))
                        },
                        _ => None,
                    };
                },
                ds_parse::Expr::Literal { lit, .. } => return Self::of_literal(lit),
                ds_parse::Expr::Str { parts, .. } => {
                    let mut text = String::new();
                    for part in parts {
                        match part {
                            ds_parse::StrPart::Text { text: chunk, .. } => {
                                text.push_str(chunk);
                            },
                            _ => return None,
                        }
                    }
                    return Some(Self::Str(text));
                },
                ds_parse::Expr::RawStr { text, .. } => return Some(Self::Str(text.clone())),
                _ => return None,
            }
        }
    }

    /// The fact one literal carries; suffixed numerics answer `None`
    /// (explicit widths carry no fact).
    fn of_literal(lit: &ds_parse::Literal) -> Option<Self> {
        match lit {
            ds_parse::Literal::Int { suffix, text } if suffix.is_empty() => {
                crate::type_of::int_literal_value(text, false).map(Self::Int)
            },
            ds_parse::Literal::Float { suffix, text } if suffix.is_empty() => {
                text.parse::<f64>().ok().map(Self::Float)
            },
            ds_parse::Literal::Bool(value) => Some(Self::Bool(*value)),
            ds_parse::Literal::Char(c) => Some(Self::Char(*c)),
            ds_parse::Literal::Byte(b) => Some(Self::Byte(*b)),
            _ => None,
        }
    }

    /// The scalar word a scalar fact's value types as; `None` for the
    /// list fact (its vocabulary is the element word inside).
    const fn scalar_word(&self) -> Option<ScalarWord> {
        match self {
            Self::Int(_) => Some(ScalarWord::Int),
            Self::Float(_) => Some(ScalarWord::Float),
            Self::Bool(_) => Some(ScalarWord::Bool),
            Self::Str(_) => Some(ScalarWord::Str),
            Self::Char(_) => Some(ScalarWord::Char),
            Self::Byte(_) => Some(ScalarWord::Byte),
            Self::List(_) => None,
        }
    }

    /// The type the fact's value carries in the consuming compile, minted
    /// in that compile's own universe: a scalar fact's ambient atom, a
    /// list fact the applied `list` constructor over its element word's
    /// atom — the same mints a local initializer's own solving produces.
    /// `None` when a name resolves to no atom there (the uses then fail
    /// at their own sites rather than mis-shaping).
    pub(crate) fn ty(&self, universe: &mut crate::Universe) -> Option<crate::Ty> {
        match self {
            Self::List(items) => {
                let word = items.first()?.scalar_word()?;
                let element = scalar_ty(universe, word)?;
                let ctor = universe.atom_by_name("list")?;
                let apply = universe.apply_atom(ctor, &[element]).ok()?;
                universe.atom_ty(apply).ok()
            },
            fact => scalar_ty(universe, fact.scalar_word()?),
        }
    }
}

/// One scalar word's ambient atom type in the consuming universe.
fn scalar_ty(universe: &mut crate::Universe, word: ScalarWord) -> Option<crate::Ty> {
    let atom = universe.atom_by_name(word.atom_name())?;
    universe.atom_ty(atom).ok()
}
