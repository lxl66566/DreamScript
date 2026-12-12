//! # Copyability
//!
//! `~Copyable` subtracts the default copyability constraint, so everything
//! copies by default. A type is non-copyable when any of its member atoms
//! is: a declaration carrying the `~Copyable` marker among its supers, a
//! struct or enum whose (solved) field or payload types are non-copyable,
//! a generic application of a non-copyable argument (a container of linear
//! values is linear), a tuple of a non-copyable element, or a minted type
//! variable whose generic parameter bound is the marker (`[t: ~Copyable]`).
//! The bidirectional walk records each local binder's copyability at
//! binding time ([`BinderFact`], in scope-sensitive positions), so this
//! pass consumes recorded facts instead of re-solving types.

use super::*;

// ---- copyability ------------------------------------------------------------

/// Whether a solved type copies freely: every member atom does.
pub(crate) fn ty_copyable(decls: &Decls, ty: Ty, linear_vars: &FxHashMap<TypeId, bool>) -> bool {
    ty_copyable_seen(decls, ty, linear_vars, &mut Vec::new())
}

fn ty_copyable_seen(
    decls: &Decls,
    ty: Ty,
    linear_vars: &FxHashMap<TypeId, bool>,
    seen: &mut Vec<TypeId>,
) -> bool {
    decls
        .universe
        .members(ty)
        .iter()
        .all(|atom| atom_copyable(decls, *atom, linear_vars, seen))
}

fn atom_copyable(
    decls: &Decls,
    atom: TypeId,
    linear_vars: &FxHashMap<TypeId, bool>,
    seen: &mut Vec<TypeId>,
) -> bool {
    // A cyclic type is illegal in v0; stopping as copyable on a
    // revisit keeps the recursion finite without deciding legality here.
    if seen.contains(&atom) {
        return true;
    }
    seen.push(atom);
    let Ok(decl) = decls.universe.atom_decl(atom) else {
        return true;
    };
    // A minted type variable: the generic parameter's bound decides.
    if decl.name.starts_with('$') {
        return linear_vars.get(&atom).copied().unwrap_or(true);
    }
    if decls
        .defs_of_atoms
        .get(&atom)
        .is_some_and(|def| struct_linear(decls, *def))
    {
        return false;
    }
    match &decl.kind {
        AtomKind::Unit | AtomKind::Reserved | AtomKind::FnSig(..) => true,
        AtomKind::Struct(fields) => fields
            .iter()
            .all(|f| field_copyable(decls, f, linear_vars, seen)),
        AtomKind::Enum(cases) => cases.iter().all(|c| {
            c.fields
                .iter()
                .all(|f| field_copyable(decls, f, linear_vars, seen))
        }),
        AtomKind::Tuple(elements) => elements
            .iter()
            .all(|e| atom_copyable(decls, *e, linear_vars, seen)),
        // A container of linear values is linear: the application copies
        // freely only when the constructor and every argument do. The
        // ambient's `chan` is the exception: a handle is one `Ref` word into
        // a shared heap object, so the word copies whatever payload `t`
        // carries — indexing the application head against the label's ambient
        // declaration, never against the spelling the site wrote.
        AtomKind::Apply(ctor, args) => {
            if ambient_handle(decls) == Some(*ctor) {
                return true;
            }
            args.iter()
                .all(|a| ty_copyable_seen(decls, *a, linear_vars, seen))
                && !decls
                    .defs_of_atoms
                    .get(ctor)
                    .is_some_and(|def| struct_linear(decls, *def))
        },
    }
}

/// The ambient's shared-handle constructor: a `chan[t]` value is one `Ref`
/// word naming an object every fiber shares, so its guards ride the payload
/// behind that object and the word itself copies whatever `t` carries — the
/// other containers keep the container rule (`list`, `map`, `box` plain
/// values; `arena` a shared object for mutation whose copyability still
/// follows the element, linear over a linear element because its own slots
/// hold the payload's counts and claims).
/// The declaration is the first holder of the label, which is the ambient's:
/// the ambient composes first, and a later same-label struct declaration is
/// the duplicate refusal rather than a second constructor.
fn ambient_handle(decls: &Decls) -> Option<TypeId> {
    decls.universe.atom_by_name("chan")
}

/// Which confined word a walk found: the domain diagnostics name it, so
/// a checked reference and a shared cell keep their own vocabulary at
/// every refusal. A type carrying both names the reference — the two
/// refuse at the same seams.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfinedWord {
    /// The checked reference: two scalar words naming one arena object.
    Reference,
    /// The shared mutable cell: one Ref word whose store writes in
    /// place at every alias count.
    Cell,
}

/// Which question the confined walk asks of an application head: the
/// arena's own storage refusal, a bare mention of the confined words,
/// or the shared cell alone.
#[derive(Clone, Copy)]
enum RefWalk {
    /// A `ref` head over an element the arena cannot store.
    Uncarriable,
    /// The confined words themselves count, whatever the element.
    Mentions,
    /// The shared cell alone counts, whatever the element.
    CellOnly,
}

/// Whether a solved type spells a checked reference over an element the
/// arena cannot store: the deref's borrowed answer would hand a
/// `~Copyable` or deinit-carrying value out of the arena's own edge,
/// which owns counts and never claims.
pub(crate) fn uncarriable_reference(decls: &Decls, ty: Ty) -> bool {
    ty_refers_confined(decls, ty, RefWalk::Uncarriable, &mut Vec::new()).is_some()
}

/// Whether a solved type's transitive mention carries a fiber-confined
/// word: the type's members walk struct fields, enum case fields, tuple
/// elements, and container arguments, so a record holding one — or a
/// collection of them — counts like the bare word. The reference and
/// the shared cell share the discipline: each names an object on one
/// fiber's own store, so a copy across a fiber seam would name a
/// foreign store.
pub(crate) fn ty_fiber_confined(decls: &Decls, ty: Ty) -> Option<ConfinedWord> {
    ty_refers_confined(decls, ty, RefWalk::Mentions, &mut Vec::new())
}

/// Whether a solved type's transitive mention carries the shared cell:
/// no `mut` window hands out over the shared-handle domain, whose
/// single-fiber exclusivity the named member calls own.
pub(crate) fn ty_mentions_cell(decls: &Decls, ty: Ty) -> bool {
    ty_refers_confined(decls, ty, RefWalk::CellOnly, &mut Vec::new()).is_some()
}

fn ty_refers_confined(
    decls: &Decls,
    ty: Ty,
    mode: RefWalk,
    seen: &mut Vec<TypeId>,
) -> Option<ConfinedWord> {
    decls
        .universe
        .members(ty)
        .iter()
        .find_map(|atom| atom_refers_confined(decls, *atom, mode, seen))
}

fn atom_refers_confined(
    decls: &Decls,
    atom: TypeId,
    mode: RefWalk,
    seen: &mut Vec<TypeId>,
) -> Option<ConfinedWord> {
    // A cyclic type is illegal in v0; stopping on a revisit keeps the
    // recursion finite without deciding legality here.
    if seen.contains(&atom) {
        return None;
    }
    seen.push(atom);
    let Ok(decl) = decls.universe.atom_decl(atom) else {
        return None;
    };
    match &decl.kind {
        AtomKind::Unit | AtomKind::Reserved | AtomKind::FnSig(..) => None,
        AtomKind::Struct(fields) => fields
            .iter()
            .find_map(|field| expr_refers_confined(decls, &field.ty, mode, seen)),
        AtomKind::Enum(cases) => cases.iter().find_map(|case| {
            case.fields
                .iter()
                .find_map(|field| expr_refers_confined(decls, &field.ty, mode, seen))
        }),
        AtomKind::Tuple(elements) => elements
            .iter()
            .find_map(|element| atom_refers_confined(decls, *element, mode, seen)),
        AtomKind::Apply(ctor, args) => {
            let head = decls.universe.atom_decl(*ctor).ok();
            let is_reference =
                head.is_some_and(|head| crate::import::is_reference_word(&head.name));
            let is_cell = head.is_some_and(|head| {
                crate::import::heap_ref(&head.name).is_some_and(|row| row.name == "cell")
            });
            match mode {
                // A heap word over an element the arena cannot store: a
                // bare reference over copyable ones stays legal.
                RefWalk::Uncarriable => {
                    let nested = args
                        .iter()
                        .find_map(|arg| ty_refers_confined(decls, *arg, mode, seen));
                    if is_reference
                        && args
                            .iter()
                            .any(|arg| !ty_copyable(decls, *arg, no_linear_vars()))
                    {
                        Some(nested.unwrap_or(ConfinedWord::Reference))
                    } else {
                        nested
                    }
                },
                // the confined words themselves: a heap word whose head
                // names one, or a container over one
                RefWalk::Mentions => {
                    if is_reference {
                        Some(ConfinedWord::Reference)
                    } else if is_cell {
                        Some(ConfinedWord::Cell)
                    } else {
                        args.iter()
                            .find_map(|arg| ty_refers_confined(decls, *arg, mode, seen))
                    }
                },
                RefWalk::CellOnly => {
                    if is_cell {
                        Some(ConfinedWord::Cell)
                    } else {
                        args.iter()
                            .find_map(|arg| ty_refers_confined(decls, *arg, mode, seen))
                    }
                },
            }
        },
    }
}

/// Whether a written type expression mentions a confined word.
fn expr_refers_confined(
    decls: &Decls,
    expr: &TypeExpr,
    mode: RefWalk,
    seen: &mut Vec<TypeId>,
) -> Option<ConfinedWord> {
    match expr {
        TypeExpr::Atom(atom) => atom_refers_confined(decls, *atom, mode, seen),
        TypeExpr::Trait(id) => decls.universe.trait_decl(*id).ok().and_then(|decl| {
            decl.members
                .iter()
                .find_map(|atom| atom_refers_confined(decls, *atom, mode, seen))
        }),
        TypeExpr::Not(_) | TypeExpr::Empty => None,
        TypeExpr::Union(a, b) | TypeExpr::Inter(a, b) | TypeExpr::Diff(a, b) => {
            expr_refers_confined(decls, a, mode, seen)
                .or_else(|| expr_refers_confined(decls, b, mode, seen))
        },
        TypeExpr::Tuple(elements) => elements
            .iter()
            .find_map(|element| expr_refers_confined(decls, element, mode, seen)),
    }
}
/// The shared empty bound table for copyability probes outside generic
/// scopes (field projections): one static map, never a fresh table per
/// call.
pub(super) fn no_linear_vars() -> &'static FxHashMap<TypeId, bool> {
    static NONE: std::sync::LazyLock<FxHashMap<TypeId, bool>> =
        std::sync::LazyLock::new(FxHashMap::default);
    &NONE
}

fn field_copyable(
    decls: &Decls,
    field: &Field,
    linear_vars: &FxHashMap<TypeId, bool>,
    seen: &mut Vec<TypeId>,
) -> bool {
    expr_copyable(decls, &field.ty, linear_vars, seen)
}

pub(super) fn expr_copyable(
    decls: &Decls,
    expr: &TypeExpr,
    linear_vars: &FxHashMap<TypeId, bool>,
    seen: &mut Vec<TypeId>,
) -> bool {
    match expr {
        TypeExpr::Atom(atom) => atom_copyable(decls, *atom, linear_vars, seen),
        // A trait used as a type copies when every member atom does.
        TypeExpr::Trait(id) => decls.universe.trait_decl(*id).map_or(true, |decl| {
            decl.members
                .iter()
                .all(|atom| atom_copyable(decls, *atom, linear_vars, seen))
        }),
        // A negated constraint in field position subtracts copyability.
        TypeExpr::Not(_) => false,
        TypeExpr::Union(a, b) | TypeExpr::Inter(a, b) | TypeExpr::Diff(a, b) => {
            expr_copyable(decls, a, linear_vars, seen) && expr_copyable(decls, b, linear_vars, seen)
        },
        TypeExpr::Tuple(elements) => elements
            .iter()
            .all(|e| expr_copyable(decls, e, linear_vars, seen)),
        // No inhabitant ever moves, so the empty set copies vacuously.
        TypeExpr::Empty => true,
    }
}

fn struct_linear(decls: &Decls, def: DefId) -> bool {
    decls.structs.get(&def).is_some_and(|s| s.linear)
        || decls.enums.get(&def).is_some_and(|e| e.linear)
}

// ---- deinit claims -------------------------------------------------------------

/// Whether one solved type's own words carry a deinit claim — the hook
/// rides the value's words, so a consuming hand-off door spends the
/// claim at exactly that use and a second use of one binding refuses.
/// A nominal `~Copyable` declaration claims; a tuple claims through a
/// claiming element; an unmarked declaration claims through a claiming
/// field; a generic application claims through a linear head or a
/// claiming argument; the shared-word containers (the value
/// containers, the channel handle, the cell) borrow their heap object
/// instead — the container's own drop owns the payload claims, so a
/// `list[res]` argument stays a borrowing share. A type variable's
/// claims are the call site's own fact (the solved argument decides
/// there), so the variable itself claims nothing here.
pub(crate) fn ty_claims_deinit(decls: &Decls, ty: Ty) -> bool {
    ty_walks_claims(decls, ty, ClaimTrigger::Linear)
}

/// Whether one solved type's members carry a declared `deinit` hook —
/// the atom's own def or application head declares one, or the claim
/// composes through a tuple element, a struct field, or a generic
/// application's case arguments. This is the runtime hook fact, not the
/// affine claim: a nominal `~Copyable` declaration without a `deinit`
/// body carries none, exactly the claim walk the lowering's guarded
/// doors read.
pub(crate) fn ty_carries_deinit_hook(decls: &Decls, ty: Ty) -> bool {
    ty_walks_claims(decls, ty, ClaimTrigger::DeinitHook)
}

fn ty_walks_claims(decls: &Decls, ty: Ty, trigger: ClaimTrigger) -> bool {
    decls
        .universe
        .members(ty)
        .iter()
        .any(|atom| atom_claims(decls, *atom, &mut Vec::new(), trigger))
}

/// The fact that makes an atom claim: any nominal `~Copyable`
/// declaration claims affinely (the staging spends the claim at the
/// consuming door), while a runtime deinit hook needs a declared
/// `deinit` body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClaimTrigger {
    Linear,
    DeinitHook,
}

fn head_triggers(decls: &Decls, trigger: ClaimTrigger, def: DefId) -> bool {
    match trigger {
        ClaimTrigger::Linear => struct_linear(decls, def),
        ClaimTrigger::DeinitHook => decls.deinit_decls.contains(&def),
    }
}

fn atom_claims(decls: &Decls, atom: TypeId, seen: &mut Vec<TypeId>, trigger: ClaimTrigger) -> bool {
    // A cyclic type is illegal in v0; stopping as claim-free on a
    // revisit keeps the recursion finite without deciding legality here.
    if seen.contains(&atom) {
        return false;
    }
    seen.push(atom);
    let Ok(decl) = decls.universe.atom_decl(atom) else {
        return false;
    };
    if decl.name.starts_with('$') {
        return false;
    }
    if decls
        .defs_of_atoms
        .get(&atom)
        .is_some_and(|def| head_triggers(decls, trigger, *def))
    {
        return true;
    }
    match &decl.kind {
        // A copyable atom never claims; an unmarked declaration claims
        // through its fields (the marker is the base-word claim): the
        // staging's element walk reads the same fields and spends an
        // embedded claim at the consuming door, so the word the door
        // takes is spent exactly when a field carries one. A cyclic
        // field graph is refused at the declaration; the `seen` walk
        // above keeps the recursion finite regardless.
        AtomKind::Unit | AtomKind::Reserved | AtomKind::FnSig(..) | AtomKind::Enum(_) => false,
        AtomKind::Struct(fields) => fields
            .iter()
            .any(|f| expr_claims(decls, &f.ty, seen, trigger)),
        AtomKind::Tuple(elements) => elements
            .iter()
            .any(|e| atom_claims(decls, *e, seen, trigger)),
        AtomKind::Apply(ctor, args) if shared_word_object(decls, *ctor) => false,
        AtomKind::Apply(ctor, args) => {
            decls
                .defs_of_atoms
                .get(ctor)
                .is_some_and(|def| head_triggers(decls, trigger, *def))
                // the application's solved fields: a generic head's
                // embedded claiming field claims under any argument,
                // the same instance rows the staging's field walk reads
                || decls.apply_structs.get(&atom).is_some_and(|fields| {
                    fields.iter().any(|f| ty_members_claim(decls, f.ty, seen, trigger))
                })
                || args.iter().any(|a| {
                    decls
                        .universe
                        .members(*a)
                        .iter()
                        .any(|atom| atom_claims(decls, *atom, seen, trigger))
                })
        },
    }
}

/// [`atom_claims`] over one written field type: an atom its own walk, a
/// union or tuple element-wise; any other spelling (a trait bound, a
/// negation, an intersection) claims nothing on its own.
fn expr_claims(
    decls: &Decls,
    expr: &TypeExpr,
    seen: &mut Vec<TypeId>,
    trigger: ClaimTrigger,
) -> bool {
    match expr {
        TypeExpr::Atom(id) => atom_claims(decls, *id, seen, trigger),
        TypeExpr::Union(left, right) => {
            expr_claims(decls, left, seen, trigger) || expr_claims(decls, right, seen, trigger)
        },
        TypeExpr::Tuple(elements) => elements
            .iter()
            .any(|e| expr_claims(decls, e, seen, trigger)),
        _ => false,
    }
}

/// [`atom_claims`] over one solved type's members.
fn ty_members_claim(decls: &Decls, ty: Ty, seen: &mut Vec<TypeId>, trigger: ClaimTrigger) -> bool {
    decls
        .universe
        .members(ty)
        .iter()
        .any(|atom| atom_claims(decls, *atom, seen, trigger))
}

/// The shared-word heads: one Ref (or scalar) word naming a heap object
/// every share aliases, so the word copies whatever the payload claims —
/// the container's own drop owns the payload claims, never the word.
fn shared_word_object(decls: &Decls, ctor: TypeId) -> bool {
    let Ok(decl) = decls.universe.atom_decl(ctor) else {
        return false;
    };
    matches!(
        decl.name.as_str(),
        "list" | "map" | "box" | "arena" | "chan" | "cell"
    )
}
