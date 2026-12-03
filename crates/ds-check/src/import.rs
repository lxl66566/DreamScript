//! The import surface's fact vocabulary: the const, type, trait, and
//! impl link facts a linked member crosses the seam with, beside the
//! encoded-word vocabulary they spell in and the graph the link walk
//! reads. The layout: `word.rs` carries the encoded-word vocabulary and
//! its solver, `graph.rs` the linked surface graph, `const_fact.rs` the
//! const fact and its extraction, `type_fact.rs` the type fact and the
//! type-namespace export walk, `impl_fact.rs` the trait-impl fact and
//! its walk, `inherent_fact.rs` the inherent fact and its walk,
//! `refused.rs` the producer-refusal rows and their walks, and
//! `tests.rs` the surface's cross-module tests.

use std::sync::Arc;

use ds_diag::Span;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{EffectRow, Vis, decls::FnSig};

mod const_fact;
mod graph;
mod impl_fact;
mod inherent_fact;
mod refused;
mod type_fact;
mod word;

pub use const_fact::ConstFact;
pub use graph::{
    ForeignEntry, ForeignKind, ImportGraph, ImportSurface, MemberSurface, TemplateRow,
    std_module_refusal,
};
pub use impl_fact::{ImplFact, ImplMemberFact, trait_member_name};
pub use inherent_fact::{InherentFact, InherentMemberFact};
pub use refused::{RefusedDefault, RefusedDeinit, refused_default_bodies, refused_deinit_bodies};
pub use type_fact::{
    CaseFact, CasePayload, TraitFact, TraitMemberFact, TypeCase, TypeFact, TypeField,
};
use word::WordSolver;
pub use word::{
    HeapRefSlots, HeapRefWord, PrimitiveWord, ScalarWord, TypeWord, heap_ref, is_reference_word,
    primitive_word, render_word,
};

#[cfg(test)]
mod tests;
