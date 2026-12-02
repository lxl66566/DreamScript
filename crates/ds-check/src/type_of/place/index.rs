//! Subscript reads: the value-position read over the ambient collections, and the collection,
//! element and key types one index step resolves for the read and the assignment store alike.

use super::super::*;

impl Bodies<'_> {
    /// A value-position subscript read: the receiver must name one
    /// ambient collection, and the read carries the assignment place's
    /// resolution semantics — the probe checks against the collection's
    /// own parameter type (the list's `int` index, the map's key) and
    /// the answer is the element value itself, so an out-of-range list
    /// index traps and an absent map key halts at the read while the
    /// `get` members keep the checked `t | none` spelling.
    pub(in crate::type_of) fn index_read(&mut self, span: Span, recv: &Expr, index: &Expr) -> Val {
        let recv_val = self.expr(recv, None);
        let members = self.decls.universe.members(recv_val.ty).to_vec();
        let single = members.first().filter(|_| members.len() == 1).copied();
        let route = single.and_then(|single| {
            let AtomKind::Apply(ctor, args) = &self.decls.universe.atom_decl(single).ok()?.kind
            else {
                return None;
            };
            let def = self.decls.defs_of_atoms.get(ctor).copied()?;
            if Some(def) == self.package.lookup_type("list") {
                return Some((*args.first()?, None));
            }
            if Some(def) == self.package.lookup_type("map") {
                return Some((*args.get(1)?, args.first().copied()));
            }
            None
        });
        let Some((elem, key)) = route else {
            // A poisoned receiver already reported; the collection-shape
            // complaint on top of it would be a cascade.
            if !recv_val.poisoned {
                self.error(
                    ErrorCode::TypeMismatch,
                    format!(
                        "a subscript read rides the ambient collections; `{}` is not one",
                        self.decls.universe.render(recv_val.ty)
                    ),
                    span,
                    "not a collection",
                );
            }
            return Val {
                ty: self.empty(),
                diverges: false,
                poisoned: recv_val.poisoned,
            };
        };
        // The list's probe is the ambient `int`; the map's is its key.
        let probe_ty = match key {
            None => self.named_atom_ty(span, "int", "the list's index"),
            Some(key) => Some(key),
        };
        let probe_val = self.expr(index, probe_ty);
        if let Some(probe_ty) = probe_ty {
            self.expect_contains(probe_val, probe_ty, index.span(), "subscript probe");
        }
        Val {
            ty: elem,
            diverges: false,
            poisoned: false,
        }
    }

    /// One index step's collection and element type: the receiver must
    /// name the ambient `list[t]` (element `t`) or `map[k, v]` (value
    /// `v`) — the subscript store desugars to their `set` members alone.
    pub(super) fn index_step_ty(&mut self, recv_ty: Ty) -> Option<(StoreIndex, Ty)> {
        let members = self.decls.universe.members(recv_ty);
        let single = members.first().filter(|_| members.len() == 1).copied();
        let single = single?;
        let AtomKind::Apply(ctor, args) = &self.decls.universe.atom_decl(single).ok()?.kind else {
            return None;
        };
        let def = self.decls.defs_of_atoms.get(ctor).copied()?;
        if Some(def) == self.package.lookup_type("list") {
            return Some((StoreIndex::List, *args.first()?));
        }
        if Some(def) == self.package.lookup_type("map") {
            return Some((StoreIndex::Map, *args.get(1)?));
        }
        None
    }

    /// The map receiver's key type, the probe expression's expected type.
    pub(super) fn index_key_ty(&mut self, recv_ty: Ty) -> Option<Ty> {
        let members = self.decls.universe.members(recv_ty);
        let single = members.first().filter(|_| members.len() == 1).copied()?;
        let AtomKind::Apply(ctor, args) = &self.decls.universe.atom_decl(single).ok()?.kind else {
            return None;
        };
        let def = self.decls.defs_of_atoms.get(ctor).copied()?;
        (Some(def) == self.package.lookup_type("map"))
            .then(|| args.first().copied())
            .flatten()
    }
}
