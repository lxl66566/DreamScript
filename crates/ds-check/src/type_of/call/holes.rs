//! The hole predicates: a minted variable no enclosing generic binds.

use super::super::*;

impl Bodies<'_> {
    /// Whether a solved type still carries an inference hole: a minted
    /// variable no enclosing generic binds (an enclosing body's own type
    /// variables are runtime-evidenced facts, never holes).
    pub(super) fn has_hole(&self, ty: Ty) -> bool {
        self.decls
            .universe
            .members(ty)
            .iter()
            .any(|atom| self.atom_has_hole(*atom))
    }

    pub(super) fn atom_has_hole(&self, atom: TypeId) -> bool {
        match self.decls.universe.atom_decl(atom) {
            Ok(decl) if decl.name.starts_with('$') => !self.type_vars.iter().any(|scope| {
                scope
                    .values()
                    .any(|ty| self.decls.universe.members(*ty) == [atom])
            }),
            Ok(decl) => match &decl.kind {
                AtomKind::Apply(_, args) => args.iter().any(|arg| self.has_hole(*arg)),
                AtomKind::Tuple(elements) => elements.iter().any(|elem| self.atom_has_hole(*elem)),
                AtomKind::FnSig(params, ret) => {
                    params.iter().any(|param| self.has_hole(*param)) || self.has_hole(*ret)
                },
                _ => false,
            },
            Err(_) => false,
        }
    }
}
