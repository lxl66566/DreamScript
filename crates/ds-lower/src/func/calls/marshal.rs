//! The extern marshaling slice: the C words a written parameter
//! marshals, the return's marshaling shape, and the atoms both
//! directions read.

use super::*;

impl FnLower<'_, '_, '_> {
    /// The C words a written extern parameter marshals: the scalar words
    /// one, a `string` or `bytes` parameter its call-scoped (pointer,
    /// length) pair — two — and an opaque handle its one key word. `None`
    /// for every type outside the marshaling slice (aggregates, type
    /// variables), the same slice the callee resolution validated.
    pub(in crate::func) fn marshal_word(&self, ty: &Type) -> Option<usize> {
        if scalar_word(ty).is_some() || self.handle_word(ty) {
            return Some(1);
        }
        pair_atom(ty).map(|_| 2)
    }

    /// The return's marshaling shape a written return type names: the
    /// scalar words their own, a `string`/`bytes` return its answered
    /// (pointer, length) pair, an opaque handle its one key word, and
    /// anything else none — the unit return rides the absent word the
    /// caller spells. Shared with the pool constant's return payload, the
    /// same slice the callee resolution validated.
    pub(in crate::func) fn bound_ret_word(&self, ty: &Type) -> Option<BoundRet> {
        if self.handle_word(ty) {
            // the handle's opaque key is one GP word, the encoding `int`
            // takes: the wire shape carries no handle-ness, so no
            // marshaling variant spells one
            return Some(BoundRet::Int);
        }
        if let Some(word) = scalar_word(ty) {
            return match word {
                SlotType::I64 => Some(BoundRet::Int),
                SlotType::Bool => Some(BoundRet::Bool),
                SlotType::F64 => Some(BoundRet::Float),
                _ => None,
            };
        }
        match pair_atom(ty) {
            Some("string") => Some(BoundRet::Str),
            Some("bytes") => Some(BoundRet::Bytes),
            _ => None,
        }
    }

    /// Whether a written type names an opaque linear handle: a
    /// `~Copyable` struct declaring one `int` field and its `deinit`. The
    /// foreign side reads the field alone as the opaque key, so the value
    /// stages exactly one GP word, and the resource's owner is the
    /// interpreter binding that holds the value.
    fn handle_word(&self, ty: &Type) -> bool {
        let Type::Path { path, args, .. } = ty else {
            return false;
        };
        if !args.is_empty() {
            return false;
        }
        let [one] = &path.segments[..] else {
            return false;
        };
        let Some(atom) = self.path_atom(&one.name) else {
            return false;
        };
        let Some(def) = self.analyzed.decls.defs_of_atoms.get(&atom).copied() else {
            return false;
        };
        let Some(shape) = self.analyzed.decls.structs.get(&def) else {
            return false;
        };
        shape.linear
            && shape.params.is_empty()
            && shape.fields.len() == 1
            && scalar_word(&shape.fields[0].ty) == Some(SlotType::I64)
            && self.plan.declares_deinit(def)
    }
}

/// The borrowed pair a written type names, when it is one of the
/// marshaling slice's two pair atoms: `string`'s UTF-8 bytes or a
/// `bytes` buffer. Both marshaling directions read the one spelling.
pub(super) fn pair_atom(ty: &Type) -> Option<&'static str> {
    let Type::Path { path, args, .. } = ty else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    let [one] = &path.segments[..] else {
        return None;
    };
    match one.name.as_str() {
        "string" => Some("string"),
        "bytes" => Some("bytes"),
        _ => None,
    }
}

/// The scalar word a written type names, when it is one of the
/// marshaling slice's atoms: `int` the i64 word, `bool` the bool
/// word, `float` the f64 word. Shared with the pool constant's return
/// payload, the same slice the callee resolution validated.
pub(super) fn scalar_word(ty: &Type) -> Option<SlotType> {
    let Type::Path { path, args, .. } = ty else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    let [one] = &path.segments[..] else {
        return None;
    };
    match one.name.as_str() {
        "int" => Some(SlotType::I64),
        "bool" => Some(SlotType::Bool),
        "float" => Some(SlotType::F64),
        _ => None,
    }
}
