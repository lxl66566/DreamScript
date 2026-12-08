//! The one-word width face: whether a solved type's value span is one
//! frame word, the fact a generic-body dispatch's element staging and the
//! keyed union chain both demand of what they carry as a single Raw
//! word. The tier vocabulary mirrors the lowerer's shape walk
//! tier-for-tier — primitives and unit tags one word, a part-less
//! struct's reserved word, a heap-reference container its one Ref word
//! (the checked reference its two), tuples and structs the fields'
//! summed span, a union the tag word alone exactly when no member lays a
//! payload, an enum application its case atoms' tier — so a dispatch
//! refused here is one the lowerer's one-word boundary refuses there.
//! The walk answers `None` over every tier it cannot decide: a type
//! variable's runtime-kind word, an atom still reserved, a solved
//! signature the tables never recorded, a field graph revisiting itself
//! (the lowerer's depth budget refuses the cycle and the refusal names
//! the missing span itself). Those sites keep the lowerer's own voice,
//! and the gate skips them.

use super::super::super::*;
use crate::atom::AtomKind;

/// Whether the solved type's whole value span is one frame word:
/// `Some(false)` only where the span is certainly wider, `None` where
/// the walk cannot decide and the gate must keep its feet off.
pub(in crate::type_of) fn spans_one_word(decls: &mut Decls, ty: Ty) -> Option<bool> {
    ty_one_word(decls, ty, &mut Vec::new())
}

fn ty_one_word(decls: &mut Decls, ty: Ty, seen: &mut Vec<TypeId>) -> Option<bool> {
    let members = decls.universe.members(ty).to_vec();
    match members.as_slice() {
        // the empty type never flows
        [] => Some(true),
        [only] => atom_one_word(decls, *only, seen),
        // the union tier: the tag word is the whole span exactly when
        // every member lays no payload beside it
        _ => {
            let mut payloaded = false;
            for &atom in &members {
                if member_payload(decls, atom)? {
                    payloaded = true;
                }
            }
            Some(!payloaded)
        },
    }
}

fn atom_one_word(decls: &mut Decls, atom: TypeId, seen: &mut Vec<TypeId>) -> Option<bool> {
    // a revisit stays undecided: the field graph cycles, no finite span
    // exists, and the lowerer's depth budget refuses it at its own
    // staging
    if seen.contains(&atom) {
        return None;
    }
    seen.push(atom);
    let decl = decls.universe.atom_decl(atom).ok()?.clone();
    // a type variable's value is the body's own Raw word, the runtime
    // kind the caller's fact — never this face's decision
    if decl.name.starts_with('$') {
        return None;
    }
    match decl.kind {
        AtomKind::Unit | AtomKind::FnSig(..) => Some(true),
        // an atom still reserved has no shape, and an enum head never
        // reaches a solved span (an enum's name solves to its case
        // atoms' union): the lowerer's own voice answers both
        AtomKind::Reserved | AtomKind::Enum(_) => None,
        AtomKind::Struct(fields) => match fields.len() {
            // the part-less struct's one reserved word
            0 => Some(true),
            1 => expr_one_word(decls, &fields[0].ty, seen),
            _ => Some(false),
        },
        AtomKind::Tuple(elements) => match elements.as_slice() {
            // the `()` unit value
            [] => Some(true),
            [only] => atom_one_word(decls, *only, seen),
            _ => Some(false),
        },
        AtomKind::Apply(ctor, _) => apply_one_word(decls, atom, ctor, seen),
    }
}

fn expr_one_word(decls: &mut Decls, expr: &TypeExpr, seen: &mut Vec<TypeId>) -> Option<bool> {
    let ty = decls.universe.solve(expr).ok()?;
    ty_one_word(decls, ty, seen)
}

fn apply_one_word(
    decls: &mut Decls,
    atom: TypeId,
    ctor: TypeId,
    seen: &mut Vec<TypeId>,
) -> Option<bool> {
    let ctor_name = decls.universe.atom_decl(ctor).ok()?.name.clone();
    // a heap-reference container: one Ref word naming the runtime
    // object; the checked reference its two plain scalar words
    if let Some(row) = crate::import::heap_ref(&ctor_name) {
        return Some(matches!(row.slots, crate::import::HeapRefSlots::Object));
    }
    let enum_ctor = decls
        .defs_of_atoms
        .get(&ctor)
        .is_some_and(|def| decls.enums.contains_key(def));
    if enum_ctor {
        // the application's case tier: a sole case lays out as that
        // case's own shape, several cases a tagged union over the case
        // atoms — the bare cases' unit atoms and the payloaded cases'
        // own struct atoms
        let cases = decls.apply_enums.get(&atom)?.clone();
        if let [only] = cases.as_ref() {
            return atom_one_word(decls, only.atom, seen);
        }
        let mut payloaded = false;
        for case in cases.iter() {
            if member_payload(decls, case.atom)? {
                payloaded = true;
            }
        }
        return Some(!payloaded);
    }
    // a user-declared generic struct's application: its solved field
    // signature lays out as a bare struct
    let fields = decls.apply_structs.get(&atom)?.clone();
    match fields.as_ref() {
        [] => Some(true),
        [only] => ty_one_word(decls, only.ty, seen),
        _ => Some(false),
    }
}

/// Whether one union member lays a payload word beside the tag:
/// `Some(true)` the member certainly carries words, `Some(false)` its
/// payload is certainly empty, `None` the walk cannot decide.
fn member_payload(decls: &mut Decls, atom: TypeId) -> Option<bool> {
    let decl = decls.universe.atom_decl(atom).ok()?.clone();
    // a member over a type variable: the runtime word kind is the
    // caller's fact, a read the lowerer refuses at its own staging
    if decl.name.starts_with('$') {
        return None;
    }
    match decl.kind {
        // a bare unit tag lays no payload; a primitive member carries
        // its own word
        AtomKind::Unit => Some(crate::import::primitive_word(&decl.name).is_some()),
        // a part-less struct member lays its one reserved word; a
        // shaped struct its field words
        AtomKind::Struct(fields) => Some(!fields.is_empty()),
        AtomKind::Tuple(elements) => Some(!elements.is_empty()),
        // a callable member lays its one Fn word; an application member
        // claims its whole span as one positional claim — a heap
        // container's Ref word, a struct application's fields, an enum
        // application's own span
        AtomKind::FnSig(..) | AtomKind::Apply(..) => Some(true),
        AtomKind::Reserved | AtomKind::Enum(_) => None,
    }
}
