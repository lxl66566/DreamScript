//! The producer-refusal rows and their walks: the exported trait
//! members' default bodies and the exported structs' deinit bodies the
//! link seam refuses to carry, each row carrying the span and the seam
//! wording the producer's own diagnostic renders.

use super::*;

/// One exported trait member whose declared default body the
/// producer's walk refuses to carry: the member's own span and the
/// seam that named it.
#[derive(Clone, Debug)]
pub struct RefusedDefault {
    /// The member's name occurrence, the primary site the producer's
    /// own diagnostic renders.
    pub span: Span,
    /// The declaring trait's name.
    pub trait_name: String,
    /// The member's name.
    pub member: String,
    /// The seam the body reached: why the crossing refused.
    pub seam: &'static str,
}

/// Every `pub` trait member of the member files whose declared default
/// body cannot cross the link seam: a body the module never planned,
/// a body staging runtime evidence (its nested dispatches ride the
/// evidence-chain machinery a consumer cannot build over the
/// producer's bodies), or a body carrying an effect row the
/// consumer's dispatch would never union. The producer's own compile
/// refuses on these — a shape the surface cannot honestly serve fails
/// before any consumer sees it, never as a trap at a dispatch site.
#[must_use]
pub fn refused_default_bodies(
    analyzed: &crate::type_of::Analyzed,
    ambient_files: usize,
    effects: &crate::effects::Effects,
    functions: &[String],
    carried: &std::collections::HashMap<String, u32, std::hash::RandomState>,
) -> Vec<RefusedDefault> {
    let package = &analyzed.package;
    let mut out = Vec::new();
    for ast in analyzed.asts.iter().skip(ambient_files) {
        for block in &ast.blocks {
            for item in &block.items {
                let ds_parse::ItemKind::Trait(t) = &item.kind else {
                    continue;
                };
                let Some(def) = package
                    .lookup_type(&t.name.name)
                    .filter(|&def| package.def(def).span == t.name.span)
                else {
                    continue;
                };
                if package.def(def).vis != Vis::Pub {
                    continue; // a private trait never serves a consumer
                }
                for member in &t.members {
                    let ds_parse::TraitMember::Fn(f) = member else {
                        continue;
                    };
                    let Some(body) = &f.body else {
                        continue;
                    };
                    let mangle = format!("{}#{}", t.name.name, f.name.name);
                    let seam = if !carried.contains_key(&mangle) {
                        if functions.contains(&mangle) {
                            "the body stages runtime evidence a consumer cannot build over the \
                             producer's bodies"
                        } else {
                            "the body did not plan in this module"
                        }
                    } else if effects.rows_under(body.span).any(|row| !row.is_pure()) {
                        "the body carries an effect row the consumer's dispatch would never union"
                    } else {
                        continue;
                    };
                    out.push(RefusedDefault {
                        span: f.name.span,
                        trait_name: t.name.name.clone(),
                        member: f.name.name.clone(),
                        seam,
                    });
                }
            }
        }
    }
    out
}

/// One exported struct's declared `deinit` body the producer's walk
/// refuses to carry: the member's own span and the seam that named it.
#[derive(Clone, Debug)]
pub struct RefusedDeinit {
    /// The `deinit` member's name occurrence, the primary site the
    /// producer's own diagnostic renders.
    pub span: Span,
    /// The declaring struct's name.
    pub struct_name: String,
    /// The seam the body reached: why the crossing refused.
    pub seam: &'static str,
}

/// Every `pub` struct of the member files whose declared `deinit` body
/// cannot cross the link seam: a body the module never planned, a body
/// staging runtime evidence, or a body carrying a trap or nursery row
/// — the one effect class the death doors cannot drive, a hook
/// refusing at its own driver the teardown rule names. The producer's
/// own compile refuses on these — a shape the surface cannot honestly
/// serve fails before any consumer sees it, never as a silent hook
/// skip at a foreign death. The world and error rows ride: the hook's
/// plain-CALL transfer unions no caller row, so a body whose effects
/// the producer's own compile answered takes them along.
#[must_use]
pub fn refused_deinit_bodies(
    analyzed: &crate::type_of::Analyzed,
    ambient_files: usize,
    effects: &crate::effects::Effects,
    functions: &[String],
    carried: &std::collections::HashMap<String, u32, std::hash::RandomState>,
) -> Vec<RefusedDeinit> {
    let package = &analyzed.package;
    let mut out = Vec::new();
    for ast in analyzed.asts.iter().skip(ambient_files) {
        for block in &ast.blocks {
            for item in &block.items {
                let ds_parse::ItemKind::Struct(s) = &item.kind else {
                    continue;
                };
                if !s.generics.is_empty() {
                    continue; // a generic carrier's fact refuses whole; the CALL_GENERIC seam owns it
                }
                let Some(def) = package
                    .lookup_type(&s.name.name)
                    .filter(|&def| package.def(def).span == s.name.span)
                else {
                    continue;
                };
                if package.def(def).vis != Vis::Pub {
                    continue; // a private struct never serves a consumer
                }
                for member in &s.members {
                    let ds_parse::StructMember::Deinit { span, body } = member else {
                        continue;
                    };
                    let mangle = format!("{}$deinit", s.name.name);
                    let seam = if !carried.contains_key(&mangle) {
                        if functions.contains(&mangle) {
                            "the body stages runtime evidence a consumer cannot build over the \
                             producer's bodies"
                        } else {
                            "the body did not plan in this module"
                        }
                    } else if effects.rows_under(body.span).any(|row| {
                        row.contains(crate::effects::Effect::Trap)
                            || row.contains(crate::effects::Effect::Cancel)
                    }) {
                        "the body carries a trap or nursery row a death door refuses at its driver"
                    } else {
                        continue;
                    };
                    out.push(RefusedDeinit {
                        span: *span,
                        struct_name: s.name.name.clone(),
                        seam,
                    });
                }
            }
        }
    }
    out
}
