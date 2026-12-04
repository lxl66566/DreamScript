//! The ambient `str` conversion's operand: the `show` dispatch an explicit
//! `str(v)` shares with the interpolation hole.

use super::super::super::*;

impl Bodies<'_> {
    /// Whether a def is the ambient `str` conversion's shape: the shared
    /// recognition row ([`STR_CONVERSION`] — the same row the lowerer's
    /// ambient-`str` routing reads), plus that sole parameter written as
    /// the one generic's whole type.
    pub(in crate::type_of) fn str_conversion(&self, def: DefId, sig: &FnSig) -> bool {
        let (name, generics, params) = STR_CONVERSION;
        self.package.def(def).name == name
            && sig.generics.len() == generics
            && sig.params.len() == params
            && matches!(
                sig.params[0].ty.as_ref(),
                Some(Type::Path { path, args, .. })
                    if args.is_empty()
                        && path.segments.len() == 1
                        && path.segments[0].name == sig.generics[0].name
            )
    }

    /// The explicit `str(v)` operand's proof, the one an interpolation hole
    /// runs: a printable primitive converts directly, every other operand
    /// needs the solved `show` dispatch the hole records at its own span. A
    /// refusal names the operand's type; the lowering stages the recorded
    /// dispatch exactly like the hole's.
    pub(in crate::type_of) fn str_show_proof(&mut self, val: Val, span: Span) {
        if self.direct_str_primitive(val.ty) {
            return;
        }
        // An empty or poisoned operand is an already-reported expression,
        // never a new mismatch: the cascade stays with its root cause.
        if self.decls.universe.is_empty(val.ty) || val.poisoned {
            return;
        }
        let Some(string_ty) = self.named_atom_ty(span, "string", "str call") else {
            return;
        };
        if !matches!(
            self.hole_show_dispatch(span, val.ty, string_ty, "`str` call"),
            HoleShow::Refused
        ) {
            return;
        }
        let note = if self.decls.universe.members(val.ty).len() == 1 {
            "derive `show` (`#[derive(show)]`) or implement `show` for this type"
        } else {
            "extract a member first, or implement `show` over the whole union"
        };
        self.diags.push(
            Diagnostic::error(
                ErrorCode::TypeMismatch,
                format!(
                    "`str` operand has type `{}`; the printable primitives (bool, byte, char, \
                     float, int, string) convert directly, every other type carries `show`",
                    self.decls.universe.render(val.ty)
                ),
            )
            .with_primary(span, "not a printable operand")
            .with_note(note),
        );
    }

    /// Whether the operand is one of the conversion's direct primitives:
    /// the interpolation hole's printable set plus `byte`, which a hole
    /// refuses and the explicit call renders as its 0-255 value.
    fn direct_str_primitive(&self, ty: Ty) -> bool {
        let [atom] = self.decls.universe.members(ty) else {
            return false;
        };
        let name = self
            .decls
            .universe
            .atom_decl(*atom)
            .map_or("", |decl| decl.name.as_str());
        matches!(name, "bool" | "byte" | "char" | "float" | "int" | "string")
    }
}
